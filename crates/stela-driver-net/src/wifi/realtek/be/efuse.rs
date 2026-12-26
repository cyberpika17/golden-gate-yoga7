// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2023  Realtek Corporation
//! RTL8922AE (PCIe) efuse, from `efuse_be.c`: the physical map read a word at
//! a time, its three-byte block headers that name a page, the RF page's
//! fields as `rtw8922a_read_efuse_rf` takes them, the trims of
//! `rtw8922a_read_phycap`, the cut `rtw89_efuse_read_ecv_be` reads and the
//! secure-boot cells of `rtw89_efuse_read_fw_secure_be`. The MAC address is
//! not in the map the driver parses: the chip loads it into registers
//! (`rtw8922a_read_efuse_mac_addr`). The chip has no DAV map
//! (`dav_phy_efuse_size` 0).
use super::CHIP_CAV;
use super::regs::*;
use crate::wifi::realtek::ax::io::{
    AxError, AxIo, clear8, clear16, clear32, poll32, poll32_value_atomic, set8, set16, set32,
};
use alloc::{vec, vec::Vec};

/// `physical_efuse_size` and `sec_ctrl_efuse_size` (`rtw8922a_chip_info`).
pub const PHYSICAL_SIZE: usize = 0x1300;
const SEC_CTRL_SIZE: usize = 4;
/// `phycap_addr` and `phycap_size`.
pub const PHYCAP_ADDR: u32 = 0x1700;
pub const PHYCAP_SIZE: usize = 0x38;
/// `rtw8922a_efuse_blocks[RTW89_EFUSE_BLOCK_RF]`.
const RF_PAGE: u32 = 1;
pub const RF_SIZE: usize = 0x240;
/// `EFUSE_SEC_BE_START` and `EF_FV_OFSET_BE_V1` down to its word.
const SECURE_ADDR: u32 = 0x1580;
const CUT_ADDR: u32 = 0x17C8;
/// Where the chip leaves its MAC address (`rtw8922a.c`, PCIe).
const MAC_ADDRESS: u32 = 0x3104;

/// `rtw89_cnv_efuse_state_be(false)`: Linux only warns when the state does
/// not change in time, then reads all the same.
fn wake<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    clear32(io, R_BE_WL_BT_PWR_CTRL, B_BE_BT_DISN_EN)?;
    let want = MAC_AX_SYS_ACT << B_BE_WHOLE_SYS_PWR_STE_MASK.trailing_zeros();
    match poll32(
        io,
        R_BE_IC_PWR_STATE,
        B_BE_WHOLE_SYS_PWR_STE_MASK,
        want,
        50,
        5_000,
    ) {
        Err(AxError::Timeout { .. }) => Ok(()),
        other => other,
    }
}

/// `rtw89_dump_physical_efuse_map_be` (DDV): `out` from physical address
/// `start`, both a multiple of 4.
pub fn read_physical<I: AxIo + ?Sized>(
    io: &mut I,
    cut: u8,
    start: u32,
    out: &mut [u8],
) -> Result<(), AxError> {
    if !start.is_multiple_of(4) || !out.len().is_multiple_of(4) {
        return Err(AxError::Efuse("efuse address or size is not a word's"));
    }
    wake(io)?;
    set8(io, R_BE_PMC_DBG_CTRL2, B_BE_SYSON_DIS_PMCR_BE_WRMSK as u8)?;
    if cut != CHIP_CAV {
        set16(io, R_BE_SYS_ISO_CTRL, B_BE_PWC_EV2EF_S as u16)?;
        io.delay_us(1_000);
        set16(io, R_BE_SYS_ISO_CTRL, B_BE_PWC_EV2EF_B as u16)?;
        clear16(io, R_BE_SYS_ISO_CTRL, B_BE_ISO_EB2CORE as u16)?;
    }
    set32(io, R_BE_EFUSE_CTRL_2_V1, B_BE_EF_BURST)?;
    for (address, word) in (start..).step_by(4).zip(out.chunks_exact_mut(4)) {
        let control = (address << B_BE_EF_ADDR_MASK.trailing_zeros()) & B_BE_EF_ADDR_MASK;
        io.write32(R_BE_EFUSE_CTRL, control & !B_BE_EF_RDY)?;
        poll32_value_atomic(
            io,
            R_BE_EFUSE_CTRL,
            B_BE_EF_RDY,
            B_BE_EF_RDY,
            1,
            1_000_000,
            true,
        )?;
        word.copy_from_slice(&io.read32(R_BE_EFUSE_CTRL_1_V1)?.to_le_bytes());
    }
    if cut != CHIP_CAV {
        set16(io, R_BE_SYS_ISO_CTRL, B_BE_ISO_EB2CORE as u16)?;
        clear16(io, R_BE_SYS_ISO_CTRL, B_BE_PWC_EV2EF_B as u16)?;
        io.delay_us(1_000);
        clear16(io, R_BE_SYS_ISO_CTRL, B_BE_PWC_EV2EF_S as u16)?;
    }
    clear8(io, R_BE_PMC_DBG_CTRL2, B_BE_SYSON_DIS_PMCR_BE_WRMSK as u8)?;
    clear32(io, R_BE_EFUSE_CTRL_2_V1, B_BE_EF_BURST)?;
    set32(io, R_BE_WL_BT_PWR_CTRL, B_BE_BT_DISN_EN)
}

/// `rtw89_eeprom_parser_be` for one page from its start: `size` bytes, 0xFF
/// where nothing is programmed. A block's header is three bytes: page
/// `[19:17]`, block `[16:4]` and the words it leaves out `[3:0]`.
pub fn logical_page(physical: &[u8], page: u32, size: usize) -> Result<Vec<u8>, AxError> {
    let mut map = vec![0xFF; size];
    let mut at = SEC_CTRL_SIZE;
    while at < physical.len() {
        let Some(&[a, b, c]) = physical.get(at..at + 3) else {
            break;
        };
        if a == 0xFF || b == 0xFF || c == 0xFF {
            break;
        }
        at += 3;
        let header = u32::from_be_bytes([0, a, b, c]);
        let block = (header >> 4 & 0x1FFF) as usize;
        for word in (0..4).filter(|word| header & 1 << word == 0) {
            let Some(value) = physical.get(at..at + 2) else {
                return Err(AxError::Efuse("efuse block runs past the physical map"));
            };
            let to = block * 8 + word * 2;
            if header >> 17 & 7 == page
                && let Some(cell) = map.get_mut(to..to + 2)
            {
                cell.copy_from_slice(value);
            }
            at += 2;
        }
    }
    Ok(map)
}

/// `tssi_info` as `rtw8922a_efuse_parsing_tssi` fills it for one path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tssi {
    pub thermal: u8,
    pub cck: [i8; 6],
    /// 2.4 GHz groups, then 5 GHz.
    pub mcs: [i8; 19],
    pub mcs_6g: [i8; 32],
}

/// The RF page's fields (`struct rtw8922a_efuse`), path A then B.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rf {
    pub rfe_type: u8,
    pub xtal_cap: u8,
    /// The two letters, or `None` when they are not upper-case letters.
    pub country: Option<[u8; 2]>,
    pub tssi: [Tssi; 2],
    /// `efuse_gain.offset`, by `enum rtw89_gain_offset`, S(8, 2).
    pub gain: [[i8; 13]; 2],
    pub gain_valid: bool,
}

/// Offsets in `struct rtw8922a_efuse` (`rtw8922a.h`), path A then B.
const TSSI: [usize; 2] = [0x10, 0x3A];
const XTAL_K: usize = 0xB9;
const RFE_TYPE: usize = 0xCA;
const THERMAL: usize = 0xD0;
const GAIN: [usize; 2] = [0xD4, 0xD9];
const TSSI_6G: [usize; 2] = [0x100, 0x12A];
const GAIN_6G: [usize; 2] = [0x1A8, 0x1B0];

fn signed<const N: usize>(map: &[u8]) -> [i8; N] {
    core::array::from_fn(|i| map[i] as i8)
}

/// `rtw8922a_read_efuse_rf`.
pub fn rf(physical: &[u8]) -> Result<Rf, AxError> {
    let map = logical_page(physical, RF_PAGE, RF_SIZE)?;
    let tssi = core::array::from_fn(|path| {
        let at = TSSI[path];
        let mut mcs = [0; 19];
        mcs[..5].copy_from_slice(&signed::<5>(&map[at + 6..]));
        mcs[5..].copy_from_slice(&signed::<14>(&map[at + 18..]));
        Tssi {
            thermal: map[THERMAL + path],
            cck: signed(&map[at..]),
            mcs,
            mcs_6g: signed(&map[TSSI_6G[path]..]),
        }
    });
    // The file holds OFDM before CCK; the table takes CCK first.
    let raw: [[u8; 13]; 2] = core::array::from_fn(|path| {
        core::array::from_fn(|i| match i {
            0 => map[GAIN[path] + 1],
            1 => map[GAIN[path]],
            2..5 => map[GAIN[path] + i],
            _ => map[GAIN_6G[path] + i - 5],
        })
    });
    let all = |value| raw.iter().flatten().all(|&byte| byte == value);
    let country = [map[0], map[1]];
    Ok(Rf {
        rfe_type: map[RFE_TYPE],
        xtal_cap: map[XTAL_K],
        country: country
            .iter()
            .all(u8::is_ascii_uppercase)
            .then_some(country),
        tssi,
        // A sign bit and a 7-bit magnitude, to two's complement.
        gain: raw.map(|path| {
            path.map(|t| if t & 0x80 != 0 { (t ^ 0x7F).wrapping_add(1) } else { t } as i8)
        }),
        gain_valid: !all(0xFF) && !all(0),
    })
}

/// `rtw8922a_read_phycap`'s trims, path A then B.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trims {
    /// Both thermal trims, when both are programmed.
    pub thermal: Option<[i8; 2]>,
    /// PA then pad bias, when the check cell says they are programmed.
    pub bias: Option<([u8; 2], [u8; 2])>,
}

/// The trims of a [`PHYCAP_SIZE`] window read from [`PHYCAP_ADDR`].
pub fn trims(window: &[u8; PHYCAP_SIZE]) -> Trims {
    let thermal = [window[0x06], window[0x33]];
    // Bit 6 set is positive, bits 5:0 the magnitude.
    let value = |cell: u8| {
        let magnitude = (cell & 0x3F) as i8;
        if cell & 0x40 != 0 {
            magnitude
        } else {
            -magnitude
        }
    };
    Trims {
        thermal: (!thermal.contains(&0xFF)).then(|| thermal.map(value)),
        bias: (window[0] != 0xFF)
            .then(|| ([window[0x07], window[0x34]], [window[0x08], window[0x35]])),
    }
}

/// `rtw89_efuse_read_ecv_be`: the cut the efuse names, which replaces the one
/// SYS_CFG1 reads; `None` when it names none.
pub fn cut<I: AxIo + ?Sized>(io: &mut I, cut: u8) -> Result<Option<u8>, AxError> {
    let mut word = [0; 4];
    read_physical(io, cut, CUT_ADDR, &mut word)?;
    let named = word[2] >> 4;
    Ok((named != 15).then_some(named))
}

/// What a secure-boot chip needs of its firmware file (`struct
/// rtw89_fw_secure`): which signature, and with which key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Secure {
    pub sb_sel_mgn: u32,
    /// The raw `mss_dev_type`, one `get_mss_dev_type_idx` knows.
    pub device_type: u8,
    pub customer: u8,
    pub key: u8,
}

/// `get_sb_cryp_sel_idx`: a one-hot-low nibble mirrored in the first byte,
/// then a nibble and its complement.
fn secure_index(select: u16) -> Option<usize> {
    let [form, index] = select.to_le_bytes();
    if form.reverse_bits() != form {
        return None;
    }
    let clear = !form & 0x0F;
    if clear.count_ones() > 1 || (index & 0x0F) ^ (index >> 4) != 0x0F {
        return None;
    }
    let group = if clear == 0 {
        0
    } else {
        clear.trailing_zeros() as usize * 16
    };
    Some(group + usize::from(index & 0x0F))
}

/// `rtw89_efuse_read_fw_secure_be`'s verdict on its four cells.
pub fn decode_secure(cells: [u8; 4]) -> Option<Secure> {
    let select = u16::from_le_bytes([cells[2], cells[3]]);
    if select == 0xFFFF {
        return None;
    }
    let sb_sel_mgn = *[0x0800_0100, 0x0C00_0180].get(secure_index(select)?)?;
    let device_type = cells[0] & 0x0F;
    matches!(device_type, 0xF | 0xC | 0xA | 0x9 | 0x6).then(|| Secure {
        sb_sel_mgn,
        device_type,
        customer: 0x1F - (cells[0] >> 4 | (cells[1] >> 6 & 1) << 4),
        key: 0xF - (cells[1] & 0x0F),
    })
}

/// `rtw89_efuse_read_fw_secure_be`; `None` for a chip without secure boot.
pub fn secure<I: AxIo + ?Sized>(io: &mut I, cut: u8) -> Result<Option<Secure>, AxError> {
    let mut cells = [0; 4];
    read_physical(io, cut, SECURE_ADDR, &mut cells)?;
    Ok(decode_secure(cells))
}

/// `rtw8922a_read_efuse_mac_addr` for PCIe.
pub fn mac_address<I: AxIo + ?Sized>(io: &mut I) -> Result<[u8; 6], AxError> {
    let mut address = [0; 6];
    for (reg, pair) in (MAC_ADDRESS..).step_by(2).zip(address.chunks_exact_mut(2)) {
        pair.copy_from_slice(&io.read16(reg)?.to_le_bytes());
    }
    Ok(address)
}
