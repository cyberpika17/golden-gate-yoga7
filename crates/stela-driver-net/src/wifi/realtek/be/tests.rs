// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
use super::{efuse, power, regs::*};
use crate::wifi::realtek::ax::{
    AxError,
    tests::model::{Op, RegisterModel},
};
use alloc::{boxed::Box, vec, vec::Vec};

mod air;

/// A chip whose handshake bits answer at once: the XTAL SI command, the I/O
/// enables' status and the self-clearing on and off requests.
fn chip() -> RegisterModel {
    let mut io = RegisterModel::new();
    io.on_read(
        R_BE_WLAN_XTAL_SI_CTRL,
        Box::new(|io| io.get32(R_BE_WLAN_XTAL_SI_CTRL) & !B_BE_WL_XTAL_SI_CMD_POLL),
    );
    io.on_read(
        R_BE_SYS_PW_CTRL,
        Box::new(|io| {
            let value = io.get32(R_BE_SYS_PW_CTRL);
            value & !(B_BE_APFN_ONMAC | B_BE_APFM_OFFMAC) | B_BE_RDY_SYSPWR
        }),
    );
    io.on_read(
        R_BE_HCI_OPT_CTRL,
        Box::new(|io| {
            let mut value = io.get32(R_BE_HCI_OPT_CTRL);
            for (enable, status) in [
                (B_BE_HAXIDMA_IO_EN, B_BE_HAXIDMA_IO_ST),
                (B_BE_HCI_WLAN_IO_EN, B_BE_HCI_WLAN_IO_ST),
            ] {
                value = if value & enable != 0 {
                    value | status
                } else {
                    value & !status
                };
            }
            value
        }),
    );
    io.on_read(
        R_BE_EFUSE_CTRL,
        Box::new(|io| io.get32(R_BE_EFUSE_CTRL) | B_BE_EF_RDY),
    );
    io
}

/// The XTAL SI writes of a trace, as offset, value and mask.
fn si_writes(io: &RegisterModel) -> Vec<(u32, u32, u32)> {
    io.trace
        .iter()
        .filter_map(|op| match *op {
            Op::W32(R_BE_WLAN_XTAL_SI_CTRL, v) => Some((v & 0xFF, v >> 8 & 0xFF, v >> 16 & 0xFF)),
            _ => None,
        })
        .collect()
}

#[test]
fn power_on_runs_every_analog_step_in_order_and_ends_with_the_baseband_out_of_reset() {
    let mut io = chip();
    power::power_on(&mut io, 1).unwrap();
    assert_eq!(
        si_writes(&io),
        [
            (0xE0, 0x02, 0x02),
            (0xE0, 0x01, 0x01),
            (0x90, 0x40, 0x40),
            (0x90, 0x20, 0x20),
            (0x90, 0x04, 0x04),
            (0x90, 0x08, 0x08),
            (0x90, 0, 0x10),
            (0x80, 0xEB, 0xFF),
            (0x81, 0xEB, 0xFF),
            (0x90, 0x01, 0x01),
            (0x90, 0x02, 0x02),
            (0x90, 0, 0x80),
            (0x2D, 0, 0x40),
            (0x2E, 0, 0x40),
            (0xE1, 0x40, 0x60),
            (0xA1, 0, 0x02),
        ]
    );
    let reset = B_BE_FEN_BB_IP_RSTN | B_BE_FEN_BBPLAT_RSTB;
    assert_eq!(
        io.writes().last(),
        Some(&Op::W32(R_BE_FEN_RST_ENABLE, reset))
    );
    // The efuse power cut is only rewritten past the A cut.
    let isolation = |io: &RegisterModel| {
        io.writes()
            .iter()
            .filter(|op| matches!(op, Op::W32(R_BE_SYS_ISO_CTRL, _)))
            .count()
    };
    assert_eq!(isolation(&io), 3);
    let mut first = chip();
    power::power_on(&mut first, super::CHIP_CAV).unwrap();
    assert_eq!(isolation(&first), 0);
}

#[test]
fn power_on_stops_at_a_supply_that_never_reads_ready() {
    let mut io = RegisterModel::new();
    assert_eq!(
        power::power_on(&mut io, 1),
        Err(AxError::Timeout {
            register: R_BE_SYS_PW_CTRL,
            mask: B_BE_RDY_SYSPWR
        })
    );
    assert!(si_writes(&io).is_empty());
}

#[test]
fn power_off_ends_in_the_low_power_state_a_later_power_on_leaves() {
    let mut io = chip();
    power::power_on(&mut io, 1).unwrap();
    power::power_off(&mut io).unwrap();
    assert_eq!(io.get32(R_BE_WLLPS_CTRL), 0xA1B2);
    assert_ne!(io.get32(R_BE_SYS_PW_CTRL) & B_BE_APFM_SWLPS, 0);
    assert_eq!(
        io.get32(R_BE_HCI_OPT_CTRL) & (B_BE_HAXIDMA_IO_EN | B_BE_HCI_WLAN_IO_EN),
        0
    );
    assert_eq!(io.writes().last(), Some(&Op::W32(R_BE_UDM1, 0)));
}

#[test]
fn a_mac_left_on_or_in_power_save_is_stopped_before_power_on() {
    let offs = |state: u32| {
        let mut io = chip();
        io.set32(
            R_BE_IC_PWR_STATE,
            power::bits(B_BE_WLMAC_PWR_STE_MASK, state),
        );
        // Told to leave power save, the MAC reads on.
        io.on_read(
            R_BE_IC_PWR_STATE,
            Box::new(move |io| {
                if io.get32(R_BE_WLLPS_CTRL) & B_BE_FORCE_LEAVE_LPS != 0 {
                    power::bits(B_BE_WLMAC_PWR_STE_MASK, MAC_AX_MAC_ON)
                } else {
                    power::bits(B_BE_WLMAC_PWR_STE_MASK, state)
                }
            }),
        );
        power::reset_power_state(&mut io).unwrap();
        assert_eq!(io.get32(R_BE_SYS_PW_CTRL) & B_BE_EN_WLON, 0);
        assert_eq!(io.get32(R_BE_WLLPS_CTRL) & B_BE_FORCE_LEAVE_LPS, 0);
        io.writes()
            .iter()
            .filter(|op| matches!(op, Op::W32(R_BE_SYS_PW_CTRL, v) if v & B_BE_APFM_OFFMAC != 0))
            .count()
    };
    assert_eq!(offs(MAC_AX_MAC_OFF), 0);
    assert_eq!(offs(MAC_AX_MAC_ON), 1);
    assert_eq!(offs(MAC_AX_MAC_LPS), 1);
}

#[test]
fn a_device_that_reads_all_ones_is_refused() {
    let mut io = RegisterModel::new();
    io.set32(R_BE_IC_PWR_STATE, u32::MAX);
    assert_eq!(
        power::reset_power_state(&mut io),
        Err(AxError::AllOnes {
            register: R_BE_IC_PWR_STATE
        })
    );
}

#[test]
fn the_physical_map_is_read_a_word_at_a_time_from_its_address() {
    let mut io = chip();
    io.on_read(
        R_BE_EFUSE_CTRL_1_V1,
        Box::new(|io| (io.get32(R_BE_EFUSE_CTRL) & B_BE_EF_ADDR_MASK) * 0x0101),
    );
    let mut out = [0; 8];
    efuse::read_physical(&mut io, 1, 0x40, &mut out).unwrap();
    assert_eq!(out, [0x40, 0x40, 0, 0, 0x44, 0x44, 0, 0]);
    assert_eq!(io.get32(R_BE_EFUSE_CTRL_2_V1) & B_BE_EF_BURST, 0);
    assert!(efuse::read_physical(&mut io, 1, 0x41, &mut out).is_err());
}

/// A block header: page, block and the words present.
fn header(page: u32, block: u32, words: u32) -> [u8; 3] {
    let [_, a, b, c] = (page << 17 | block << 4 | !words & 0xF).to_be_bytes();
    [a, b, c]
}

fn physical(blocks: &[(u32, u32, u32, &[u8])]) -> Vec<u8> {
    let mut map = vec![0xFF; efuse::PHYSICAL_SIZE];
    let mut at = 4;
    for &(page, block, words, bytes) in blocks {
        for part in [&header(page, block, words)[..], bytes] {
            map[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        }
    }
    map
}

#[test]
fn only_the_rf_pages_blocks_reach_its_fields() {
    let map = physical(&[
        // Another page's block at the same place is passed over whole.
        (2, 0, 0b0001, &[b'X', b'X']),
        (1, 0, 0b0001, b"US"),
        // 0xB8..0xBA: channel plan and crystal cap.
        (1, 0x17, 0b0001, &[0x7F, 0x35]),
        // 0xCA: RFE type; 0xD0 thermals; 0xD4 path A's OFDM, then CCK.
        (1, 0x19, 0b0010, &[0x05, 0xFF]),
        (1, 0x1A, 0b0101, &[0x20, 0x21, 0x03, 0x82]),
    ]);
    let rf = efuse::rf(&map).unwrap();
    assert_eq!(rf.country, Some(*b"US"));
    assert_eq!((rf.rfe_type, rf.xtal_cap), (5, 0x35));
    assert_eq!([rf.tssi[0].thermal, rf.tssi[1].thermal], [0x20, 0x21]);
    // CCK first; 0x82 is minus 2 in sign and magnitude.
    assert_eq!(rf.gain[0][..2], [-2, 3]);
    assert!(rf.gain_valid);
}

#[test]
fn an_unprogrammed_or_cut_off_map_gives_no_false_fields() {
    let blank = efuse::rf(&vec![0xFF; efuse::PHYSICAL_SIZE]).unwrap();
    assert!(!blank.gain_valid && blank.country.is_none());
    let mut short = vec![0xFF; 4];
    short.extend(header(1, 0, 0b0011));
    short.extend(b"US");
    assert!(efuse::rf(&short).is_err());
}

#[test]
fn trims_are_signed_and_taken_only_when_programmed() {
    let mut window = [0xFF; efuse::PHYCAP_SIZE];
    assert_eq!(
        efuse::trims(&window),
        efuse::Trims {
            thermal: None,
            bias: None
        }
    );
    window[0] = 0;
    (window[0x06], window[0x33]) = (0x43, 0x03);
    (window[0x07], window[0x34], window[0x08], window[0x35]) = (1, 2, 3, 4);
    assert_eq!(
        efuse::trims(&window),
        efuse::Trims {
            thermal: Some([3, -3]),
            bias: Some(([1, 2], [3, 4]))
        }
    );
}

#[test]
fn secure_boot_names_its_signature_device_customer_and_key() {
    assert_eq!(efuse::decode_secure([0xFF; 4]), None);
    // Form 0xFF and index 1 with its complement; type 0xF, all others 0.
    assert_eq!(
        efuse::decode_secure([0xFF, 0xFF, 0xFF, 0xE1]),
        Some(efuse::Secure {
            sb_sel_mgn: 0x0C00_0180,
            device_type: 0xF,
            customer: 0,
            key: 0
        })
    );
    // Customer bit 4 is bit 6 of the second byte, the key its low nibble.
    let other = efuse::decode_secure([0xFC, 0xBE, 0xFF, 0xF0]).unwrap();
    assert_eq!((other.sb_sel_mgn, other.device_type), (0x0800_0100, 0xC));
    assert_eq!((other.customer, other.key), (16, 1));
    // An index without its complement, an unmirrored form, a bad type.
    for cells in [
        [0xFF, 0xFF, 0xFF, 0x11],
        [0xFF, 0xFF, 0xFE, 0xE1],
        [0xF0, 0xFF, 0xFF, 0xE1],
    ] {
        assert_eq!(efuse::decode_secure(cells), None);
    }
}

#[test]
fn the_mac_address_is_read_from_the_registers_the_chip_loads() {
    let mut io = RegisterModel::new();
    io.set32(0x3104, 0x3322_1100);
    io.set32(0x3108, 0x5544);
    assert_eq!(
        efuse::mac_address(&mut io),
        Ok([0, 0x11, 0x22, 0x33, 0x44, 0x55])
    );
}

mod download {
    extern crate std;
    use super::super::{
        efuse::Secure,
        firmware::{self, Error, Image, Images},
        fwdl,
    };
    use super::*;

    /// One plain section, then a security section with a pool of two keys:
    /// the bitmap names default key sets for customers 0 and 1, key 1.
    fn image(kinds: &[u32]) -> Vec<u8> {
        let count = kinds.len();
        let mut b = vec![0u8; 48 + 16 * count];
        b[4..8].copy_from_slice(&[0, 35, 80, 3]);
        b[15] = 1;
        b[25] = count as u8;
        b[27] = 1; // DSP checksum: eight more bytes a signature.
        b[28..30].copy_from_slice(&2020u16.to_le_bytes());
        for (i, &kind) in kinds.iter().enumerate() {
            let len: u32 = if kind == 9 { 776 } else { 3000 };
            let at = 48 + 16 * i;
            b[at + 4..at + 8].copy_from_slice(&(len | kind << 24).to_le_bytes());
            if kind == 9 {
                b[at + 8] = 0xFF;
            }
            let start = b.len();
            b.resize(start + len as usize, i as u8 + 1);
            if kind == 9 {
                b[start + 58..start + 62].fill(0);
                let mut pool = [0u8; 32];
                pool[..8].copy_from_slice(b"MSSKPOOL");
                pool[12..16].copy_from_slice(&40u32.to_le_bytes());
                pool[16] = 1;
                pool[21] = 0;
                pool[22] = 2;
                pool[24] = 32;
                pool[26] = 2;
                b.extend(pool);
                b.extend([0b1010, 0, 0, 0, 0, 0, 0, 0]);
                b.extend([0xA0; 520]);
                b.extend([0xA1; 520]);
            }
        }
        b
    }

    fn chip(customer: u8, key: u8) -> Secure {
        Secure {
            sb_sel_mgn: 0x0800_0100,
            device_type: 0xF,
            customer,
            key,
        }
    }

    #[test]
    fn a_secure_chip_gets_its_own_signature_and_any_other_chip_none() {
        let data = image(&[1, 9]);
        let open = Image::parse(&data, None).unwrap();
        assert_eq!(open.sections.len(), 2);
        assert_eq!(open.sections[1].key, None);
        for (customer, value) in [(0, 0xA0), (1, 0xA1)] {
            let chip = chip(customer, 1);
            let image = Image::parse(&data, Some(&chip)).unwrap();
            assert_eq!(image.sections[1].key, Some(&[value; 520][..]));
        }
        // Without a key for this chip the section is left out, and the
        // header no longer lists it.
        let none = Image::parse(&data, Some(&chip(0, 0))).unwrap();
        assert_eq!(
            (none.sections.len(), none.header[25], none.header.len()),
            (1, 1, 64)
        );
    }

    #[test]
    fn only_the_first_usable_security_section_is_sent() {
        let data = image(&[9, 1, 9]);
        let parsed = Image::parse(&data, None).unwrap();
        assert_eq!(
            parsed.sections.iter().map(|s| s.kind).collect::<Vec<_>>(),
            [9, 1]
        );
        assert_eq!(parsed.header.len(), 80);
    }

    #[test]
    fn a_short_long_or_older_image_is_refused() {
        let mut data = image(&[1, 9]);
        data.push(0);
        assert_eq!(Image::parse(&data, None), Err(Error::Length));
        data.truncate(data.len() - 2);
        assert_eq!(Image::parse(&data, None), Err(Error::Length));
        data[15] = 0;
        assert_eq!(Image::parse(&data, None), Err(Error::HeaderVersion(0)));
    }

    #[test]
    fn a_section_is_sent_in_parts_and_its_signature_replaces_the_last_bytes() {
        let data = image(&[1, 9]);
        let secure = chip(1, 1);
        let image = Image::parse(&data, Some(&secure)).unwrap();
        let plain: Vec<_> = fwdl::section_packets(image.sections[0], image.part_bytes).collect();
        assert_eq!(plain.iter().map(Vec::len).collect::<Vec<_>>(), [2044, 1004]);
        assert_eq!(plain[0][..4], (2020u32 | 14 << 24).to_le_bytes());
        let signed: Vec<_> = fwdl::section_packets(image.sections[1], image.part_bytes).collect();
        assert_eq!(signed.len(), 1);
        assert_eq!(signed[0][24 + 255], 2);
        assert_eq!(signed[0][24 + 256..], [0xA1; 520]);
    }

    struct Queue(Vec<Vec<u8>>);
    impl fwdl::Packets<RegisterModel> for Queue {
        fn submit(&mut self, io: &mut RegisterModel, packet: &[u8]) -> Result<(), AxError> {
            self.0.push(packet.to_vec());
            // The chip takes the header, then clears each enable in turn as
            // the image's last section, its security one, arrives.
            let control = io.get32(R_BE_WCPU_FW_CTRL);
            let next = if packet[3] == 13 {
                control | B_BE_DLFW_PATH_RDY
            } else if packet.len() == 24 + 776 {
                if control & B_BE_WLANCPU_FWDL_EN != 0 {
                    control & !B_BE_WLANCPU_FWDL_EN
                } else {
                    control & !B_BE_BBMCU0_FWDL_EN | power::bits(B_BE_WCPU_FWDL_STATUS_MASK, 3)
                }
            } else {
                control
            };
            io.set32(R_BE_WCPU_FW_CTRL, next);
            Ok(())
        }
    }

    #[test]
    fn a_download_sends_both_images_and_waits_for_the_firmware() {
        let data = image(&[1, 9]);
        let one = Image::parse(&data, None).unwrap();
        let images = Images {
            main: one.clone(),
            baseband: one,
        };
        let mut io = RegisterModel::new();
        io.on_read(
            R_BE_WCPU_FW_CTRL,
            Box::new(|io| io.get32(R_BE_WCPU_FW_CTRL) | B_BE_H2C_PATH_RDY),
        );
        let mut queue = Queue(Vec::new());
        fwdl::download(&mut io, &mut queue, &images, true).unwrap();
        assert_eq!(queue.0.len(), 8);
        assert_eq!(queue.0[0][24..32], [0x0D, 0, 0, 0, 88, 0, 0, 0]);
        // Without the baseband image only the first half goes out, and a chip
        // that never reports ready fails.
        let mut queue = Queue(Vec::new());
        let failed = fwdl::download(&mut io, &mut queue, &images, false);
        assert_eq!(queue.0.len(), 4);
        assert!(matches!(
            failed,
            Err(AxError::FirmwareStatus {
                what: "not ready",
                ..
            })
        ));
    }

    /// The published `rtw89/rtw8922a_fw-4.bin`.
    #[test]
    #[ignore = "oracle: STELA_RTL8922A_FIRMWARE"]
    fn the_published_file_gives_both_images_and_every_table() {
        let path = std::env::var("STELA_RTL8922A_FIRMWARE").unwrap();
        let file = std::fs::read(path).unwrap();
        for cut in [1, 2] {
            let images = firmware::images(&file, cut, None).unwrap();
            std::println!(
                "cut {cut}: main {:?} {:?}",
                images.main.version,
                images
                    .main
                    .sections
                    .iter()
                    .map(|s| (s.kind, s.bytes.len()))
                    .collect::<Vec<_>>()
            );
            std::println!(
                "  baseband {:?} {:?}",
                images.baseband.version,
                images
                    .baseband
                    .sections
                    .iter()
                    .map(|s| (s.kind, s.bytes.len()))
                    .collect::<Vec<_>>()
            );
            assert_eq!(images.main.sections.last().map(|s| s.kind), Some(9));
        }
        assert_eq!(firmware::images(&file, 0, None), Err(Error::NoImage));
        for device_type in [0xF, 0xC, 0xA, 0x9, 0x6] {
            for sb_sel_mgn in [0x0800_0100, 0x0C00_0180] {
                let secure = Secure {
                    sb_sel_mgn,
                    device_type,
                    customer: 0,
                    key: 0,
                };
                let images = firmware::images(&file, 1, Some(&secure)).unwrap();
                std::println!(
                    "secure {device_type:x} {sb_sel_mgn:x}: main key {:?} baseband key {:?}",
                    images
                        .main
                        .sections
                        .last()
                        .and_then(|s| s.key)
                        .map(<[u8]>::len),
                    images
                        .baseband
                        .sections
                        .last()
                        .and_then(|s| s.key)
                        .map(<[u8]>::len)
                );
            }
        }
        let mut seen = Vec::new();
        let stopped = crate::wifi::realtek::ax::elements::walk(&file, &mut |e| {
            seen.push((e.id, e.aid, e.contents.len()));
        });
        std::println!("{seen:?}");
        assert_eq!(stopped, Ok(None));
        // RTW89_BE_GEN_DEF_NEEDED_FW_ELEMENTS.
        for id in [0, 2, 4, 5, 8, 18].into_iter().chain(9..=17) {
            assert!(seen.iter().any(|e| e.0 == id), "element {id}");
        }
    }
}

mod setup {
    use super::super::{bb, mac, rx};
    use super::*;
    use crate::wifi::realtek::ax::rx::RxBuffer;

    /// A chip that answers the set-up's handshakes, with every public page
    /// free.
    pub(super) fn ready() -> RegisterModel {
        let mut io = chip();
        for (reg, value) in [
            (R_AX_WDE_INI_STATUS, WDE_MGN_INI_RDY),
            (R_AX_PLE_INI_STATUS, PLE_MGN_INI_RDY),
            (R_BE_PUB_PAGE_INFO2, 3302),
        ] {
            io.on_read(reg, Box::new(move |_| value));
        }
        io.on_read(
            R_BE_SS_CTRL,
            Box::new(|io| io.get32(R_BE_SS_CTRL) | B_BE_SS_INIT_DONE),
        );
        io.on_read(
            R_BE_MLO_INIT_CTL,
            Box::new(|io| io.get32(R_BE_MLO_INIT_CTL) | B_BE_MLO_TABLE_INIT_DONE),
        );
        for (reg, busy) in [
            (R_BE_ADDR_CAM_CTRL, B_BE_ADDR_CAM_CLR),
            (R_BE_RESPBA_CAM_CTRL, B_BE_BACAM_RST_MASK),
            (R_BE_PLE_BUFMGN_CTL, B_BE_PLE_AVAL_UPD_REQ),
        ] {
            io.on_read(reg, Box::new(move |io| io.get32(reg) & !busy));
        }
        io
    }

    #[test]
    fn the_download_layout_keeps_all_pages_for_the_command_queue() {
        let mut io = ready();
        mac::pre_init(&mut io).unwrap();
        // 2928 PLE pages from byte 212992, none of the WDE's; the processor's
        // minimum is already the running layout's.
        assert_eq!(io.get32(0x9008), 1 | 26 << 8 | 2928 << 16);
        assert_eq!(io.get32(0x8C08), 0);
        assert_eq!(io.get32(0x8C44), 6 | 6 << 16);
        assert_eq!(io.get32(0x904C), 256 | 256 << 16);
        let flow = io.get32(R_BE_HCI_FC_CTRL);
        assert_eq!(
            flow & (B_BE_HCI_FC_EN | B_BE_HCI_FC_CH12_EN),
            B_BE_HCI_FC_CH12_EN
        );
        assert_eq!(
            io.get32(R_BE_CH_PAGE_CTRL),
            power::bits(B_BE_PREC_PAGE_CH12_V1_MASK, 256)
        );
    }

    #[test]
    fn both_bands_are_set_up_and_the_firmware_is_told_in_between() {
        let mut io = ready();
        mac::sys_init(&mut io).unwrap();
        assert_eq!(io.get32(R_BE_FEN_RST_ENABLE) & B_BE_CMAC1_FEN, 0);
        let mut told = 0;
        mac::trx_init(&mut io, 1, &mut |io| {
            told += 1;
            // Band 1 runs, and its interrupts are on but band 0's are not.
            assert_ne!(io.get32(R_BE_FEN_RST_ENABLE) & B_BE_CMAC1_FEN, 0);
            assert_eq!(io.get32(R_BE_CMAC_ERR_IMR), 0);
            Ok(())
        })
        .unwrap();
        assert_eq!(told, 1);
        for band in [0, 0x4000] {
            assert_eq!(
                io.get32(R_BE_CMAC_FUNC_EN + band) & B_BE_CMAC_FUNC_EN_SET,
                B_BE_CMAC_FUNC_EN_SET
            );
            assert_eq!(io.get32(R_BE_MGNT_FLTR + band), 0xFFFF);
            // 11454 + 512 bytes in 512-byte units.
            assert_eq!(
                io.get32(R_BE_RX_FLTR_OPT + band) & B_BE_RX_MPDU_MAX_LEN_MASK,
                power::bits(B_BE_RX_MPDU_MAX_LEN_MASK, 23)
            );
        }
        // Each band's CSI pages follow the table's two and the other's 107.
        for (band, page) in [(0, 2690), (0x4000, 2797)] {
            assert_eq!(
                io.get32(R_BE_RESP_CSI_RESERVED_PAGE + band),
                power::bits(B_BE_CSI_RESERVED_START_PAGE_MASK, page)
                    | power::bits(B_BE_CSI_RESERVED_PAGE_NUM_MASK, 108)
            );
        }
        assert_eq!(io.get32(R_BE_CMAC_ERR_IMR_C1), u32::MAX);
    }

    #[test]
    fn public_pages_that_do_not_add_up_stop_the_set_up() {
        let mut io = ready();
        io.on_read(R_BE_PUB_PAGE_INFO2, Box::new(|_| 3301));
        let result = mac::trx_init(&mut io, 1, &mut |_| panic!("not reached"));
        assert!(matches!(result, Err(AxError::Mac(_))));
    }

    #[test]
    fn a_firmware_failure_in_between_ends_the_set_up() {
        let mut io = ready();
        let result = mac::trx_init(&mut io, 1, &mut |_| Err(AxError::Mac("refused")));
        assert_eq!(result, Err(AxError::Mac("refused")));
        assert_eq!(io.get32(R_BE_CMAC_ERR_IMR), 0);
    }

    #[test]
    fn both_baseband_processors_are_readied() {
        let mut io = ready();
        bb::preinit(&mut io).unwrap();
        for base in [RTW89_BBMCU_ADDR_OFFSET, RTW89_BBMCU_ADDR_OFFSET + 0x2_0000] {
            assert_eq!(io.get32(base + 0x6800), 0xC000_0FFF);
        }
        let resets = io.get32(R_BE_FEN_RST_ENABLE);
        assert_eq!(resets & B_BE_BOOT_RDY0, 0);
        assert_eq!(resets & B_BE_BOOT_RDY1, B_BE_BOOT_RDY1);
        assert_eq!(resets & (B_BE_FEN_BBPLAT_RSTB | B_BE_FEN_BB1PLAT_RSTB), 0);
    }

    #[test]
    fn a_received_frame_is_found_past_every_optional_part() {
        // Long descriptor, shift 1, driver information 1, PHY report 2,
        // converted header 1; 5 payload bytes in a buffer that wrote 7.
        let d0 = 5 | 1 << 14 | 1 << 18 | 1 << 20 | 2 << 22 | 1 << 31;
        let offset = 4 + 40 + 2 + 8 + 16 + 16;
        assert_eq!(rx::payload_offset(d0), offset);
        let mut buffer = vec![0u8; 128];
        let words = [
            (offset as u32 + 7) | 1 << 14,
            d0,
            0,
            0x21 | 2 << 10,
            4 | 1 << 8 | 1 << 10,
            2 << 8 | 3 << 12 | 0x105 << 20,
            0x1234_5678,
        ];
        for (i, word) in words.into_iter().enumerate() {
            buffer[4 * i..4 * i + 4].copy_from_slice(&word.to_le_bytes());
        }
        buffer[offset..offset + 5].copy_from_slice(b"frame");
        let RxBuffer::Frame(frame) = rx::parse(&buffer).unwrap() else {
            panic!("not one frame");
        };
        assert_eq!(frame.payload, b"frame");
        let d = frame.desc;
        assert_eq!((d.mac_id, d.frame_type, d.sec_type), (0x21, Some(2), 4));
        assert_eq!((d.ppdu_cnt, d.bw, d.data_rate), (2, 3, 0x85));
        assert!(d.hw_dec && d.a1_match && !d.sw_dec && !d.crc32_err && !d.icv_err);
        assert_eq!(d.free_run, 0x1234_5678);
        // A write size that ends inside the descriptor is refused.
        buffer[..4].copy_from_slice(&20u32.to_le_bytes());
        assert!(rx::parse(&buffer).is_err());
    }
}

mod radio {
    extern crate std;
    use super::super::efuse::Trims;
    use super::super::phy::{self, Phy};
    use super::*;
    use crate::wifi::realtek::ax::elements::phy_tables;
    use std::sync::{Arc, Mutex};

    /// A chip whose serial radio link answers with what was last written.
    pub(super) fn radio() -> (RegisterModel, Arc<Mutex<Vec<(u32, u32, u32)>>>) {
        let mut io = chip();
        let writes = answer_serial(&mut io);
        (io, writes)
    }

    pub(super) fn answer_serial(io: &mut RegisterModel) -> Arc<Mutex<Vec<(u32, u32, u32)>>> {
        let writes = Arc::new(Mutex::new(Vec::new()));
        for path in 0..2 {
            let bank = 0x100 * path;
            let log = writes.clone();
            io.on_read(
                0x2_2C24 + bank,
                Box::new(move |io| {
                    // The last word written, still unlogged: the model has no
                    // write hook, and every write polls idle first.
                    let word = io.get32(0x2_2AE0 + bank);
                    if word != 0 {
                        log.lock()
                            .unwrap()
                            .push((path, word & 0xFF, word >> 8 & 0xF_FFFF));
                        io.set32(0x2_2AE0 + bank, 0);
                    }
                    let addr = io.get32(0x2_2ADC + bank) >> 4 & 0xFF;
                    let value = log
                        .lock()
                        .unwrap()
                        .iter()
                        .rev()
                        .find(|w| (w.0, w.1) == (path, addr))
                        .map_or(0, |w| w.2);
                    1 << 31 | value
                }),
            );
        }
        writes
    }

    #[test]
    fn only_the_second_phys_own_pages_are_shifted() {
        for (addr, own) in [
            (0x3FF, false),
            (0x400, true),
            (0xFFF, true),
            (0x1000, false),
            (0x2BFF, true),
            (0x2C00, false),
            (0x6F00, true),
            (0xE5FC, true),
            (0xE600, false),
            (0xEDFC, true),
        ] {
            assert_eq!(phy::at(Phy::Zero, addr), 0x2_0000 + addr);
            let shift = if own { 0x1000 } else { 0 };
            assert_eq!(phy::at(Phy::One, addr), 0x2_0000 + shift + addr);
        }
    }

    #[test]
    fn a_radio_register_is_reached_by_the_half_its_address_names() {
        let (mut io, writes) = radio();
        phy::write_rf(&mut io, Phy::One, 0x1_0018, RFREG_MASK, 0x1_2345).unwrap();
        assert_eq!(io.get32(0x2_F060), 0x1_2345);
        assert_eq!(phy::read_rf(&mut io, Phy::One, 0x1_0018), Ok(0x1_2345));
        phy::write_rf(&mut io, Phy::One, 0x60, RFREG_MASK, 0xABCDE).unwrap();
        phy::write_rf(&mut io, Phy::One, 0x60, 0xF0, 0x7).unwrap();
        assert_eq!(phy::read_rf(&mut io, Phy::One, 0x60), Ok(0xABC7E));
        assert_eq!(phy::read_rf(&mut io, Phy::Zero, 0x60), Ok(0));
        assert_eq!(
            writes.lock().unwrap()[..],
            [(1, 0x60, 0xABCDE), (1, 0x60, 0xABC7E)]
        );
    }

    #[test]
    fn a_silent_radio_link_is_an_error() {
        let mut io = chip();
        io.on_read(0x2_2C24, Box::new(|_| 1 << 29));
        let result = phy::write_rf(&mut io, Phy::Zero, 0x60, RFREG_MASK, 1);
        assert!(matches!(result, Err(AxError::Timeout { .. })));
    }

    #[test]
    fn bias_trims_reach_their_own_fields() {
        let (mut io, _) = radio();
        let mut trims = Trims {
            thermal: None,
            bias: None,
        };
        phy::power_trim(&mut io, &trims).unwrap();
        assert!(io.writes().is_empty());
        trims.bias = Some(([0x21, 0x43], [0x65, 0x87]));
        phy::power_trim(&mut io, &trims).unwrap();
        assert_eq!(phy::read_rf(&mut io, Phy::Zero, 0x60), Ok(0x6251));
        assert_eq!(phy::read_rf(&mut io, Phy::One, 0x60), Ok(0x8473));
    }

    #[test]
    fn the_power_block_is_cleared_for_both_bands() {
        let mut io = chip();
        for band in [0, 0x4000] {
            io.set32(R_BE_PWR_BY_RATE_END + band, 0x5555_5555);
            io.set32(R_BE_PWR_BOOST + band, u32::MAX);
        }
        phy::init_power_block(&mut io).unwrap();
        for band in [0, 0x4000] {
            assert_eq!(io.get32(R_BE_PWR_BY_RATE_END + band), 0);
            assert_eq!(io.get32(R_BE_PWR_BOOST + band), !B_BE_PWR_FORCE_RATE_ON);
            assert_eq!(io.get32(R_BE_PWR_TH + band), 0x00FF_EC7E);
        }
    }

    /// Every table of the published file loads for each radio front end the
    /// file has a branch for, inside the chip's 1 MiB window.
    #[test]
    #[ignore = "oracle: STELA_RTL8922A_FIRMWARE"]
    fn the_published_tables_load_on_both_cuts() {
        let path = std::env::var("STELA_RTL8922A_FIRMWARE").unwrap();
        let file = std::fs::read(path).unwrap();
        let tables = phy_tables(&file, 0).unwrap();
        let (bb, gain) = (tables.bb.unwrap(), tables.bb_gain.unwrap());
        for (name, table) in [
            ("bb", bb),
            ("gain", gain),
            ("nctl", tables.nctl.unwrap()),
            ("radio 0", tables.radio[0].unwrap().table),
            ("radio 1", tables.radio[1].unwrap().table),
        ] {
            let heads: Vec<_> = table
                .iter()
                .take_while(|e| e.0 >> 28 == 0xF)
                .map(|e| (e.0 >> 16 & 0xFF, e.0 & 0xFF))
                .collect();
            std::println!("{name}: {} entries, rfe/cut {heads:x?}", table.len());
        }
        for cut in [1, 2] {
            for rfe in [1, 2, 3, 4, 5] {
                let (mut io, writes) = radio();
                let gains = match phy::init_baseband(&mut io, &bb, &gain, rfe, cut) {
                    Ok(gains) => gains,
                    Err(error) => {
                        std::println!("rfe {rfe} cut {cut}: {error:?}");
                        continue;
                    }
                };
                phy::post_init(&mut io).unwrap();
                let mut words = Vec::new();
                for radio in tables.radio.iter().flatten() {
                    let path = match radio.path {
                        crate::wifi::realtek::ax::elements::RfPath::A => Phy::Zero,
                        _ => Phy::One,
                    };
                    words.push(
                        phy::init_radio(&mut io, path, &radio.table, rfe, cut)
                            .unwrap()
                            .len(),
                    );
                }
                phy::init_calibration_engine(&mut io, &tables.nctl.unwrap(), rfe, cut).unwrap();
                phy::synthesizers(&mut io, cut, [true; 2]).unwrap();
                let highest = io
                    .writes()
                    .iter()
                    .map(|op| match *op {
                        Op::W8(r, _) => r,
                        Op::W16(r, _) => r,
                        Op::W32(r, _) => r,
                        _ => 0,
                    })
                    .max();
                std::println!(
                    "rfe {rfe} cut {cut}: {} writes to {highest:x?}, radio words {words:?}, {} serial, 2.4 GHz lna {:?}",
                    io.writes().len(),
                    writes.lock().unwrap().len(),
                    gains.stage[0][0][0].lna
                );
                assert!(highest.unwrap() < 0x10_0000);
                assert!(words.len() == 2 && words.iter().all(|&n| n > 0 && n < 1500));
                // 2.4 GHz has no wide channels, so the file no gains for them.
                for (band, paths) in gains.stage.iter().enumerate() {
                    for [narrow, wide] in paths {
                        assert_ne!(narrow.lna[0], 0);
                        assert_eq!(wide.lna[0] == 0, band == 0);
                    }
                }
                assert_eq!(gains.stage[0][0][0].lna[..4], [-72, -50, -23, 0]);
                assert_eq!(gains.stage[11][1][1].lna[..4], [-63, -39, -15, 4]);
            }
        }
    }
}

mod bringup {
    extern crate std;
    use super::super::{
        bringup::{self, Link},
        dm::{Mode, Radio},
        fwdl::Packets,
        phy::{self, Phy},
        rfk::{self, Calibrator, Outcome, Report, Swings, Tracking},
    };
    use super::*;
    use crate::wifi::realtek::ax::{
        Variant,
        chan::{Chan, HwBand},
        command::{CommandError, H2cAck},
        h2c::H2c,
    };

    /// A chip of cut 1 and RFE type 1 with an open boot, which answers every
    /// handshake of the start-up.
    pub(super) fn whole() -> RegisterModel {
        let mut io = setup::ready();
        radio::answer_serial(&mut io);
        let map = physical(&[(1, 0, 0b0001, b"US"), (1, 0x19, 0b0010, &[1, 0xFF])]);
        io.on_read(
            R_BE_EFUSE_CTRL_1_V1,
            Box::new(move |io| {
                let address = (io.get32(R_BE_EFUSE_CTRL) & B_BE_EF_ADDR_MASK)
                    >> B_BE_EF_ADDR_MASK.trailing_zeros();
                let at = address as usize;
                match map.get(at..at + 4) {
                    Some(word) => u32::from_le_bytes(word.try_into().unwrap()),
                    None if at == 0x17C8 => 0x0010_0000,
                    None => u32::MAX,
                }
            }),
        );
        io.on_read(
            R_BE_WCPU_FW_CTRL,
            Box::new(|io| io.get32(R_BE_WCPU_FW_CTRL) | B_BE_H2C_PATH_RDY),
        );
        io.set32(0x3104, 0x4433_2211);
        io.set32(0x3108, 0x6655);
        io
    }

    /// The command queue: the processor takes each image once all of its
    /// bytes have come.
    #[derive(Default)]
    struct Queue {
        begun: usize,
        /// The next submits that stop the queue.
        fail: usize,
        stopped: bool,
        headers: usize,
        sizes: [usize; 2],
        got: usize,
        commands: Vec<Vec<u8>>,
        /// Each calibration's function and how long it may take, in ms.
        asked: Vec<(u8, u64)>,
        /// The function that never reports, and the one that fails.
        silent: Option<u8>,
        failing: Option<u8>,
    }

    impl Calibrator<RegisterModel> for Queue {
        fn tell(&mut self, io: &mut RegisterModel, packet: (u8, Vec<u8>)) -> Result<(), AxError> {
            self.submit(io, &packet.1)
        }

        fn ask(
            &mut self,
            io: &mut RegisterModel,
            packet: (u8, Vec<u8>),
            budget_us: u64,
        ) -> Result<Option<Report>, AxError> {
            self.submit(io, &packet.1)?;
            let func = packet.1[25];
            self.asked.push((func, budget_us / 1_000));
            let state = 1 + u8::from(self.failing == Some(func));
            Ok((self.silent != Some(func)).then_some(Report { state, version: 0 }))
        }
    }

    impl Packets<RegisterModel> for Queue {
        fn submit(&mut self, io: &mut RegisterModel, packet: &[u8]) -> Result<(), AxError> {
            assert!(self.begun > 0 && !self.stopped);
            if self.fail > 0 {
                self.fail -= 1;
                self.stopped = true;
                return Err(AxError::Dma("stopped"));
            }
            let control = io.get32(R_BE_WCPU_FW_CTRL);
            if packet[3] == 14 {
                self.got += packet.len() - 24;
                if self.got == self.sizes[self.headers - 1] {
                    let next = if self.headers == 1 {
                        control & !B_BE_WLANCPU_FWDL_EN
                    } else {
                        control & !B_BE_BBMCU0_FWDL_EN | power::bits(B_BE_WCPU_FWDL_STATUS_MASK, 3)
                    };
                    io.set32(R_BE_WCPU_FW_CTRL, next);
                }
            } else if packet[24..28] == [0x0D, 0, 0, 0] {
                self.headers += 1;
                self.got = 0;
                io.set32(R_BE_WCPU_FW_CTRL, control | B_BE_DLFW_PATH_RDY);
            } else {
                self.commands.push(packet[24..].to_vec());
            }
            Ok(())
        }
    }

    impl Link<RegisterModel> for Queue {
        fn begin(&mut self, _: &mut RegisterModel, cut: u8) -> Result<(), AxError> {
            assert_eq!(cut, 1);
            self.begun += 1;
            self.stopped = false;
            Ok(())
        }

        fn stopped(&self) -> bool {
            self.stopped
        }

        fn acknowledge(
            &mut self,
            io: &mut RegisterModel,
            h2c: &mut H2c,
        ) -> Result<H2cAck, CommandError> {
            let (_, packet) = h2c.ofld_cfg();
            self.submit(io, &packet).map_err(CommandError::Submit)?;
            Ok(H2cAck {
                rec: false,
                done: true,
                other_c2h: 0,
                unmatched_ack: 0,
                skipped: 0,
                log: None,
            })
        }
    }

    pub(super) fn published() -> (Vec<u8>, [usize; 2]) {
        let path = std::env::var("STELA_RTL8922A_FIRMWARE").unwrap();
        let file = std::fs::read(path).unwrap();
        let images = super::super::firmware::images(&file, 1, None).unwrap();
        let size = |image: &super::super::firmware::Image<'_>| {
            image.sections.iter().map(|s| s.bytes.len()).sum()
        };
        let sizes = [size(&images.main), size(&images.baseband)];
        (file, sizes)
    }

    #[test]
    #[ignore = "oracle: STELA_RTL8922A_FIRMWARE"]
    fn the_published_file_starts_a_chip_through_its_radio_tables() {
        let (file, sizes) = published();
        // The first submit stops the queue: the second try restarts it.
        for fail in [0, 1] {
            let mut io = whole();
            let mut queue = Queue {
                sizes,
                fail,
                ..Queue::default()
            };
            // SYS_CFG1 names another cut than the efuse, which wins.
            let started =
                bringup::start(&mut io, &mut queue, &file, 2).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!((started.cut, started.rf.rfe_type), (1, 1));
            assert_eq!(started.firmware, [0, 35, 80, 3]);
            assert_eq!(started.mac, [0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);
            assert_eq!((queue.begun, queue.headers), (1 + fail, 2));
            // Class, function, sequence and first payload word, in order:
            // both bands on, the BA CAM of each, OFLD_CFG.
            let sent: Vec<_> = queue
                .commands
                .iter()
                .map(|c| {
                    let first = c[8..].iter().take(4).rev();
                    let first = first.fold(0, |word, &byte| word << 8 | u32::from(byte));
                    (c[0] >> 2, c[1], c[3], first)
                })
                .collect();
            assert_eq!(
                sent[..4],
                [
                    (8, 5, 0, 1),
                    (0xC, 2, 1, 1),
                    (0xC, 2, 2, 1 | 4 << 12 | 1 << 24),
                    (9, 0x14, 3, 9)
                ]
            );
            // Then each radio's words, in pages of 500 at most, and the
            // calibrations of both PHYs before the log's settings.
            let last: Vec<_> = sent
                .iter()
                .rev()
                .take(9)
                .rev()
                .map(|c| (c.0, c.1))
                .collect();
            let each = [(0xB, 8), (0xA, 0xF), (0xB, 5), (0xB, 6)];
            assert_eq!(last[..4], each);
            assert_eq!(last[4..8], each);
            let pages: Vec<_> = sent[4..sent.len() - 9].iter().map(|c| (c.0, c.1)).collect();
            assert!(pages.contains(&(8, 0)) && pages.contains(&(9, 0)));
            assert!(pages.is_sorted());
            let each = [(8, 5), (5, 58), (6, 128)];
            assert_eq!(queue.asked, [each, each].concat());
            assert_eq!(
                started.calibration,
                Outcome {
                    done: 6,
                    ..Outcome::default()
                }
            );
            assert_eq!(started.radio, Radio::new(1));
            for command in &queue.commands {
                assert!(command.len() <= 8 + 2000);
                // Every one but the radio's asks for DONE_ACK, none for
                // REC_ACK, whatever its sequence.
                let flags = u32::from_le_bytes(command[4..8].try_into().unwrap()) >> 14;
                assert_eq!(
                    flags,
                    if command[0] & 3 == 1 && command[0] >> 2 != 0 {
                        2
                    } else {
                        0
                    }
                );
            }
            // The radio is shared out as Linux leaves it for no Bluetooth.
            assert_eq!(io.get32(R_BE_SCOREBOARD), 0x8100_4003);
            let read =
                |phy, reg, mask: u32| (io.get32(phy::at(phy, reg)) & mask) >> mask.trailing_zeros();
            // Tuning, on both PHYs, which end out of reset and receiving.
            for phy in [Phy::Zero, Phy::One] {
                assert_eq!(
                    read(phy, R_BMODE_PDTH_V2, B_BMODE_PDTH_LOWER_BOUND_MSK_V1),
                    0x80
                );
                assert_eq!(read(phy, R_RSTB_ASYNC, B_RSTB_ASYNC_ALL), 1);
                assert_eq!(read(phy, R_PD_CTRL, B_PD_HIT_DIS), 0);
                assert_eq!(read(phy, R_RXCCA_BE1, B_RXCCA_BE1_DIS), 0);
                assert_eq!(read(phy, R_ANT_CHBW, B_ANT_RX_SG0), 3);
            }
            assert_eq!(read(Phy::Zero, R_ADC_FIFO_V1, B_ADC_FIFO_EN_V1), 0);
            assert_eq!(read(Phy::Zero, R_DBCC, B_DBCC_EN), 1);
            for band in [0, RTW89_MAC_BE_BAND_REG_OFFSET] {
                assert_eq!(io.get32(0x1_1A00 + band), 0x21C8_6900);
                assert_eq!(io.get32(0x1_1A18 + band), 0x201C_8600);
                assert_ne!(io.get32(R_BE_PPDU_STAT + band) & B_BE_PPDU_STAT_RPT_EN, 0);
                assert_eq!(io.get32(R_BE_AGG_LEN_HT_0 + band) & 0xFFFF, 0x02FF);
            }
        }
    }

    /// Every calibration of a channel, with one that fails and one that
    /// never reports.
    #[test]
    #[ignore = "oracle: STELA_RTL8922A_FIRMWARE"]
    fn a_channel_is_calibrated_in_order_whatever_each_step_reports() {
        let (file, _) = published();
        let swings = Swings::read(&file, 0x1).unwrap();
        let (mut io, _) = radio::radio();
        let queues = R_BE_CTN_DRV_TXEN;
        io.set32(queues, u32::MAX);
        let mut queue = Queue {
            begun: 1,
            silent: Some(1),
            failing: Some(3),
            ..Queue::default()
        };
        let chan = Chan::new20(HwBand::G5, 149).unwrap();
        let radio = Radio {
            cut: 1,
            mode: Mode::Joined,
            calibrated: Some(chan),
        };
        let mut rf = super::super::efuse::rf(&physical(&[])).unwrap();
        rf.rfe_type = 1;
        rf.tssi[0].thermal = 0x2A;
        rf.tssi[1].thermal = 0xFF;
        rf.tssi[0].mcs[15] = -3;
        rf.tssi[1].mcs[15] = 5;
        let mut outcome = Outcome::default();
        let mut h2c = H2c::after_download_variant(Variant::Rtl8922A);
        rfk::Run {
            io: &mut io,
            link: &mut queue,
            h2c: &mut h2c,
            radio: &radio,
            outcome: &mut outcome,
        }
        .channel(&chan, &rf, &swings)
        .unwrap();
        assert_eq!(
            queue.asked,
            [(8, 5), (4, 54), (1, 84), (0, 20), (3, 34), (6, 32)]
        );
        assert_eq!(
            outcome,
            Outcome {
                done: 4,
                failed: 1,
                silent: 1,
                first: Some(1)
            }
        );
        // What could be sent before can be again.
        assert_eq!(io.get32(queues), u32::MAX);

        let words = |c: &[u8]| -> Vec<u32> {
            c[8..]
                .chunks_exact(4)
                .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
                .collect()
        };
        let sent = &queue.commands;
        assert_eq!(
            words(&sent[0]),
            [
                149, 0, 0, 149, 0, 0, // the table's channels, by path
                1, 0, 0, 1, 0, 0, // and bands
                0x1002, 149, 149, 1, 1, 0, 0, 0, 0
            ]
        );
        let rf18 = 149 | 1 << 16 | 1 << 8;
        assert_eq!(
            words(&sent[1]),
            [rf18, rf18, 0, 0, 0, 0, rf18, rf18, 0x1002]
        );
        assert_eq!(sent[2][8..], [8, 2, 0, 3, 1, 0, 149, 1]);
        assert_eq!(sent[3][8..], [8, 0, 0, 3, 1, 0, 149, 1]);
        assert_eq!(sent[5][8..], [8, 0, 1, 3, 1, 0, 149, 0]);
        assert_eq!(sent[6][8..], [9, 0, 0, 3, 1, 0, 149, 0, 1]);

        // struct rtw89_h2c_rf_tssi, by its offsets.
        let tssi = &sent[4][8..];
        assert_eq!(tssi.len(), 300);
        assert_eq!(tssi[..8], [44, 1, 0, 149, 0, 1, 1, 1]);
        // An unprogrammed CCK error reads as -1.
        assert_eq!(tssi[8..18], [0, 0, 255, 255, 255, 255, 255, 255, 0, 0]);
        for pair in tssi[18..30].chunks(2) {
            assert_eq!(pair, [253, 5]);
        }
        assert_eq!(tssi[30..40], [0; 10]);
        assert_eq!(tssi[40..42], [0x2A, 0x38]);
        assert!(tssi[42..170].iter().any(|&b| b != 0));
        assert_eq!(tssi[170..298], [0; 128]);
        assert_eq!(tssi[298..], [Tracking::Normal as u8, 1]);
    }

    /// A made-up element whose rows count up from their type's number.
    #[test]
    fn power_tracking_rows_are_found_and_folded_into_the_firmwares_table() {
        let mut contents = Vec::new();
        for (kind, parts) in [
            (4, 3),
            (5, 3),
            (6, 3),
            (7, 3),
            (8, 1),
            (9, 1),
            (10, 1),
            (11, 1),
        ] {
            for part in 0..parts {
                contents.extend((0..30).map(|i| kind * 10 + part * 3 + i / 10));
            }
        }
        let swings = Swings::of(0xFF0, &contents).unwrap();
        // Path A at the second 5 GHz part: up is type 7, down type 6.
        let table = swings.table(0, 2);
        // Each group of four is reversed: entry 0 is the fourth byte.
        let step = |i: usize| table[i ^ 3] as i8;
        assert_eq!((step(0), step(9), step(10), step(29)), (73, 73, 74, 75));
        assert_eq!((step(30), step(63)), (75, 75));
        // Down starts from its second entry, at the table's end.
        assert_eq!((step(127), step(119), step(118)), (-63, -63, -64));
        assert_eq!(step(64), -65);
        assert!(Swings::of(0xFF0, &contents[1..]).is_err());
        assert!(Swings::of(0xEF0, &contents).is_err());
    }

    #[test]
    #[ignore = "oracle: STELA_RTL8922A_FIRMWARE"]
    fn a_failed_start_ends_with_the_chip_off() {
        let (file, sizes) = published();
        // A queue that never works, and a file that is not one.
        for (file, fail, step, begun) in [
            (&file[..], usize::MAX, "firmware download", 5),
            (&[0; 64][..], 0, "firmware file", 0),
        ] {
            let mut io = whole();
            let mut queue = Queue {
                sizes,
                fail,
                ..Queue::default()
            };
            let Err(error) = bringup::start(&mut io, &mut queue, file, 1) else {
                panic!("started");
            };
            assert_eq!((error.step, queue.begun), (step, begun));
            assert_eq!(io.get32(R_BE_SCOREBOARD) >> 24, MAC_AX_NOTIFY_PWR_MAJOR);
            assert_ne!(io.get32(R_BE_HAXI_DMA_STOP1) & B_BE_STOP_WPDMA, 0);
        }
    }

    /// A switch on both bands: the channel into each radio half, its gains
    /// and power, and both PHYs running again after it.
    #[test]
    #[ignore = "oracle: STELA_RTL8922A_FIRMWARE"]
    fn a_channel_is_set_on_both_phys_and_tracked_again_on_a_new_band() {
        use super::super::channel::{self, Inputs};
        use crate::wifi::realtek::ax::{channel::TxPower, regd, txpwr_tables::tx_power_tables};
        let (file, sizes) = published();
        let mut io = whole();
        let mut queue = Queue {
            sizes,
            ..Queue::default()
        };
        let mut started =
            bringup::start(&mut io, &mut queue, &file, 1).unwrap_or_else(|e| panic!("{e}"));
        started.rf.gain_valid = true;
        started.rf.gain = [[0; 13]; 2];
        // 2.4 GHz CCK, one register for both antennas that the second's has
        // last, and OFDM; then 5 GHz's upper part.
        started.rf.gain[1][0] = 3;
        started.rf.gain[0][1] = -40;
        started.rf.gain[1][4] = 2;
        let tables = tx_power_tables(&file, 1, 1).unwrap();
        let (regds, _) = regd::select(tables.regd_map(), Some(*b"US"), None);
        let mut previous = None;
        io.set32(R_BE_CTN_DRV_TXEN, 0x1234_5678);
        for (band, channel, rf18, freq) in [
            (HwBand::G2, 6, 6, 2437),
            (HwBand::G2, 11, 11, 2462),
            (HwBand::G5, 149, 149 | 1 << 16 | 1 << 8, 5745),
        ] {
            queue.asked.clear();
            for band in [0, RTW89_MAC_BE_BAND_REG_OFFSET] {
                io.set32(R_BE_PWR_BY_RATE + band + 424, 0x5555_5555);
            }
            let chan = Chan::new20(band, channel).unwrap();
            channel::set_channel(
                &mut io,
                &mut queue,
                &mut started.h2c,
                &mut started.radio,
                &mut started.calibration,
                previous,
                &chan,
                &Inputs {
                    gain: &started.gain,
                    rf: &started.rf,
                    swings: &started.swings,
                    power: TxPower {
                        tables: &tables,
                        regds,
                    },
                },
            )
            .unwrap();
            let changed: &[(u8, u64)] = if previous == Some(band) {
                &[]
            } else {
                &[(0, 6), (0, 6)]
            };
            assert_eq!(queue.asked, changed);
            previous = Some(band);
            assert_eq!(started.radio.mode, Mode::Joined);
            assert_eq!(started.radio.calibrated, Some(chan));

            let low = band == HwBand::G2;
            for path in [Phy::Zero, Phy::One] {
                for half in [RR_CFGCH, RR_CFGCH_V1] {
                    assert_eq!(phy::read_rf(&mut io, path, half).unwrap() & 0x3_1FFF, rf18);
                }
            }
            for phy in [Phy::Zero, Phy::One] {
                let read =
                    |reg, mask: u32| (io.get32(phy::at(phy, reg)) & mask) >> mask.trailing_zeros();
                assert_eq!(read(R_FC0, B_FC0), freq);
                assert_eq!(read(R_UPD_CLK_ADC, B_ENABLE_CCK), u32::from(low));
                assert_eq!(read(R_RXCCA_BE1, B_RXCCA_BE1_DIS), u32::from(!low));
                assert_eq!(read(R_RSTB_ASYNC, B_RSTB_ASYNC_ALL), 1);
                assert_eq!(read(R_PD_CTRL, B_PD_HIT_DIS), 0);
                // The first gain of the file's table for the band.
                let first = started.gain.stage[chan.bb_gain_band()][0][0].lna[0];
                let cell = if low {
                    (0x409C, 0xFF00)
                } else {
                    (0x406C, 0xFF)
                };
                assert_eq!(read(cell.0, cell.1), u32::from(first as u8));
            }
            for band in [0, RTW89_MAC_BE_BAND_REG_OFFSET] {
                assert_eq!(io.get32(R_BE_TX_SUB_BAND_VALUE + band), 1 << 16);
                let page = |reg: u32, at: u32| io.get32(reg + band + at);
                // Every width and stream count: 428 values.
                assert_ne!(page(R_BE_PWR_BY_RATE, 424), 0x5555_5555);
                assert_ne!(page(R_BE_PWR_BY_RATE, 4), 0);
                assert_ne!(page(R_BE_PWR_LMT, 4), 0);
                assert_ne!(page(R_BE_PWR_LMT, 76 + 4), 0);
                assert_ne!(page(R_BE_PWR_RU_LMT, 0), 0);
                // One 20 MHz limit in 16, none of a wider channel's.
                assert_eq!(page(R_BE_PWR_LMT, 8), 0);
                assert_eq!(page(R_BE_PWR_RU_LMT, 4), 0);
                assert_eq!(page(R_BE_PWR_LMT, 0) == 0, !low);
            }
            assert_eq!(io.get32(R_BE_CTN_DRV_TXEN), 0x1234_5678);
            assert_eq!(phy::read_bb(&mut io, R_DBCC, B_DBCC_EN).unwrap(), 0);
            assert_eq!(phy::read_bb(&mut io, R_DBCC_FA, B_DBCC_FA).unwrap(), 1);
            assert_eq!(
                phy::read_bb(&mut io, R_EMLSR, B_EMLSR_PARM).unwrap(),
                0xEAA9
            );
            assert_eq!(
                phy::read_bb(&mut io, R_P0_TXPWRB_BE, B_TXPWRB_MAX_BE).unwrap(),
                126
            );
            if low {
                // 0.75 dB too much: a quarter up from one whole step down.
                assert_eq!(
                    phy::read_bb(&mut io, R_MGAIN_BIAS, B_MGAIN_BIAS_BW20).unwrap(),
                    6
                );
                assert_eq!(
                    phy::read_bb(&mut io, R_CCK_RPL_OFST, B_CCK_RPL_OFST).unwrap(),
                    0xDC
                );
                // -40 * -4 = 127 + 33.
                assert_eq!(phy::read_bb(&mut io, 0x41E8, 0xFF).unwrap(), 127);
                assert_eq!(phy::read_bb(&mut io, 0x41F8, 0xFFFF).unwrap(), 33);
            } else {
                assert_eq!(phy::read_bb(&mut io, 0x44C8, 0xFF00_0000).unwrap(), 0xFA);
                assert_eq!(phy::read_bb(&mut io, 0x45E8, 0xFF).unwrap(), 0xF8);
            }
        }
    }
}
