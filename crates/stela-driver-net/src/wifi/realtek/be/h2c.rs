// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! The RTL8922AE's forms of the station's firmware commands (`fw.c`), each
//! what [`H2c`]'s builder of the same purpose sends for this chip. Those it
//! shares with the AX chips byte for byte stay with them.
use super::dm::Mode;
use crate::wifi::realtek::ax::{
    assoc::{CamKeys, RaInfo},
    chan::HwBand,
    h2c::{
        H2C_CAT_MAC, H2C_CAT_OUTSRC, H2C_CL_BA_CAM, H2C_CL_MAC_FR_EXCHG, H2C_CL_MAC_FW_OFLD,
        H2C_CL_MAC_MEDIA_RPT, H2C_CL_OUTSRC_RA, H2C_FUNC_ADD_SCANOFLD_CH, H2C_FUNC_MAC_JOININFO,
        H2C_FUNC_OUTSRC_RA_MACIDCFG, H2c, ScanChannel, field, le_words,
    },
    io::AxError,
};
use alloc::vec::Vec;

/// `H2C_FUNC_MAC_MACID_PAUSE_SLEEP`.
const FUNC_PAUSE_SLEEP: u8 = 0x28;
/// `H2C_FUNC_SCANOFLD_BE`.
pub const FUNC_SCANOFLD: u8 = 0x2C;
/// `H2C_FUNC_MAC_CCTLINFO_UD_G7`.
const FUNC_CMAC_TABLE: u8 = 0x11;
/// `H2C_FUNC_MAC_DCTLINFO_UD_V2`.
const FUNC_DMAC_TABLE: u8 = 0xC;
/// `H2C_FUNC_MAC_BA_CAM_V1`.
const FUNC_BA_CAM: u8 = 0x1;
/// `RTW89_SCAN_LIST_LIMIT_BE`.
pub const SCAN_LIST_LIMIT: usize = 60;
/// `bacam_num` and `bacam_dynamic_num`: the station's entries follow the
/// ones the firmware hands out.
pub const BA_CAM_ENTRIES: usize = 24;
const BA_CAM_DYNAMIC: u32 = 8;
/// A control table: c0, sixteen words and their sixteen masks.
const TABLE_WORDS: usize = 33;
const MASK: usize = 17;

/// `GENMASK(hi, lo)`.
const fn bits(hi: u32, lo: u32) -> u32 {
    field(u32::MAX, hi, lo)
}

fn table(macid: u8) -> [u32; TABLE_WORDS] {
    let mut t = [0; TABLE_WORDS];
    t[0] = field(u32::from(macid), 6, 0) | field(1, 7, 7);
    t
}

/// One field of word `n` with its mask.
fn put(t: &mut [u32; TABLE_WORDS], n: usize, value: u32, mask: u32) {
    t[1 + n] |= value & mask;
    t[MASK + n] |= mask;
}

impl H2c {
    /// `rtw89_fw_h2c_macid_pause` with MACID_PAUSE_SLEEP, which this
    /// firmware has: the station's transmission and its sleep together.
    pub(in crate::wifi::realtek) fn be_macid_pause(
        &mut self,
        macid: u8,
        pause: bool,
    ) -> (u8, Vec<u8>) {
        let bit = 1 << (macid & 0x1F);
        let group = usize::from(macid >> 5);
        let mut n = [0u32; 64];
        for set in [0, 8] {
            n[set + 4 + group] = bit;
            if pause {
                n[set + group] = bit;
            }
        }
        self.packet_with(
            H2C_CAT_MAC,
            H2C_CL_MAC_FW_OFLD,
            FUNC_PAUSE_SLEEP,
            true,
            false,
            &le_words(&n),
        )
    }

    /// `rtw89_fw_h2c_join_info`'s v1, whose first word is `w0`, for a
    /// station that is no multi-link device.
    pub(in crate::wifi::realtek) fn be_join_info(&mut self, macid: u8, w0: u32) -> (u8, Vec<u8>) {
        // MLO_MODE_MLSR, and mac80211's 256 us EMLSR padding and transition.
        let w1 =
            field(u32::from(macid), 11, 4) | field(1, 12, 12) | field(4, 18, 16) | field(5, 21, 19);
        self.packet(
            H2C_CAT_MAC,
            H2C_CL_MAC_MEDIA_RPT,
            H2C_FUNC_MAC_JOININFO,
            true,
            &le_words(&[w0, w1, 0]),
        )
    }

    fn cmac_table(&mut self, t: &[u32; TABLE_WORDS]) -> (u8, Vec<u8>) {
        self.packet(
            H2C_CAT_MAC,
            H2C_CL_MAC_FR_EXCHG,
            FUNC_CMAC_TABLE,
            true,
            &le_words(t),
        )
    }

    fn dmac_table(&mut self, t: &[u32; TABLE_WORDS]) -> (u8, Vec<u8>) {
        self.packet(
            H2C_CAT_MAC,
            H2C_CL_MAC_FR_EXCHG,
            FUNC_DMAC_TABLE,
            false,
            &le_words(t),
        )
    }

    /// `rtw89_fw_h2c_default_cmac_tbl_be`.
    pub(in crate::wifi::realtek) fn be_default_cmac_tbl(&mut self, macid: u8) -> (u8, Vec<u8>) {
        let mut t = table(macid);
        let all = u32::MAX;
        for (n, value, mask) in [
            (0, 4, bits(31, 20) | bits(18, 0)),
            (1, 4 | 0xA << 16 | 4 << 28, all),
            (2, 0, all),
            (3, 0, all),
            (4, 0xFFFF << 16, bits(31, 14) | bits(12, 0)),
            (5, 0x2AA, bits(31, 16) | bits(14, 0)),
            (6, 0xB << 12, bits(31, 31) | bits(23, 0)),
            (
                7,
                1 | 1 << 3 | 1 << 8 | 1 << 15 | 0xB << 16,
                bits(31, 29) | bits(27, 13) | bits(11, 0),
            ),
            (8, 0, bits(15, 0)),
            (14, 0, all),
            (15, 0, bits(27, 0)),
        ] {
            put(&mut t, n, value, mask);
        }
        self.cmac_table(&t)
    }

    /// `rtw89_fw_h2c_default_dmac_tbl_v2`: every field zero.
    pub(in crate::wifi::realtek) fn be_default_dmac_tbl(&mut self, macid: u8) -> (u8, Vec<u8>) {
        let mut t = table(macid);
        for n in 0..=12 {
            let mask = match n {
                4 => bits(31, 5),
                5 => bits(31, 8) | bits(3, 0),
                12 => bits(15, 0),
                _ => u32::MAX,
            };
            put(&mut t, n, 0, mask);
        }
        self.dmac_table(&t)
    }

    /// `rtw89_fw_h2c_assoc_cmac_tbl_be` for a peer without HE or EHT.
    pub(in crate::wifi::realtek) fn be_assoc_cmac_tbl(
        &mut self,
        macid: u8,
        port: u8,
        band: HwBand,
        aid: u16,
    ) -> (u8, Vec<u8>) {
        // RTW89_HW_RATE_CCK1, or OFDM6 off 2.4 GHz.
        let lowest = if band == HwBand::G2 { 0 } else { 4 };
        let mut t = table(macid);
        for (n, value, mask) in [
            (0, 3 << 25, bits(26, 25)),
            (1, lowest << 28, bits(31, 28)),
            (2, 0, bits(6, 6)),
            (3, 0, bits(30, 30)),
            (4, u32::from(port), bits(2, 0)),
            (5, 0, bits(9, 0)),
            (
                6,
                field(u32::from(aid), 11, 0) | 1 << 31,
                bits(31, 31) | bits(11, 0),
            ),
            (8, 0, bits(1, 1)),
        ] {
            put(&mut t, n, value, mask);
        }
        self.cmac_table(&t)
    }

    /// `rtw89_fw_h2c_dctl_sec_cam_v2`: the station's key slots, their key
    /// IDs and which hold a key.
    pub(in crate::wifi::realtek) fn be_dctl_sec(
        &mut self,
        macid: u8,
        keys: &CamKeys,
    ) -> (u8, Vec<u8>) {
        let [valid, e0, e1, e2] = keys.valid_and_ents.to_le_bytes();
        let [e3, e4, e5, e6] = keys.ents_hi.to_le_bytes();
        let mut t = table(macid);
        // Not a multi-link device's.
        put(&mut t, 2, 0, bits(31, 31));
        put(&mut t, 4, keys.keyids, bits(31, 18));
        put(
            &mut t,
            5,
            u32::from(valid) << 8 | u32::from(e0) << 24,
            bits(31, 8),
        );
        put(&mut t, 6, u32::from_le_bytes([e1, e2, e3, e4]), u32::MAX);
        put(&mut t, 7, u32::from_le_bytes([e5, e6, 0, 0]), bits(15, 0));
        self.dmac_table(&t)
    }

    /// `rtw89_fw_h2c_ba_cam_v1`.
    pub(in crate::wifi::realtek) fn be_ba_cam(
        &mut self,
        macid: u8,
        tid: u8,
        ssn: u16,
        window: u16,
        entry: u8,
        start: bool,
    ) -> (u8, Vec<u8>) {
        let size = match window {
            513.. => 10,
            257.. => 8,
            65.. => 4,
            _ => 0,
        };
        let w0 = field(u32::from(start), 0, 0)
            | field(1, 1, 1)
            | field(u32::from(tid), 7, 4)
            | field(u32::from(macid), 15, 8)
            | field(size, 19, 16)
            | field(u32::from(ssn), 31, 20);
        let w1 = field(u32::from(entry) + BA_CAM_DYNAMIC, 31, 24) | field(1, 8, 8);
        self.packet(
            H2C_CAT_MAC,
            H2C_CL_BA_CAM,
            FUNC_BA_CAM,
            true,
            &le_words(&[w0, w1]),
        )
    }

    /// `rtw89_fw_h2c_ra`'s v1, whose first three words are the AX chips'.
    pub(in crate::wifi::realtek) fn be_ra(
        &mut self,
        w: [u32; 3],
        ra: &RaInfo,
        band: HwBand,
    ) -> (u8, Vec<u8>) {
        self.packet(
            H2C_CAT_OUTSRC,
            H2C_CL_OUTSRC_RA,
            H2C_FUNC_OUTSRC_RA_MACIDCFG,
            false,
            &le_words(&[
                w[0],
                w[1],
                w[2],
                field(band as u32, 30, 29),
                field(u32::from(ra.mode), 6, 0),
                0,
            ]),
        )
    }

    /// `rtw89_fw_h2c_scan_list_offload_be`: channels listened to only.
    pub(in crate::wifi::realtek) fn be_add_scanofld_ch(
        &mut self,
        list: &[ScanChannel],
    ) -> Result<(u8, Vec<u8>), AxError> {
        if list.len() > SCAN_LIST_LIMIT {
            return Err(AxError::Scan("scan list past 60 channels"));
        }
        let mut payload = Vec::with_capacity(4 + 32 * list.len());
        payload.extend_from_slice(&[list.len() as u8, 8, 0, 0]);
        for c in list {
            let channel = u32::from(c.channel);
            let w0 =
                field(u32::from(c.dwell), 15, 8) | field(channel, 23, 16) | field(channel, 31, 24);
            // The data queues paused, every step reported.
            let w1 = field(c.band as u32, 4, 3)
                | field(u32::from(c.dfs), 5, 5)
                | field(1, 6, 6)
                | field(0x1F, 13, 9);
            payload.extend_from_slice(&le_words(&[
                w0,
                w1,
                0,
                u32::MAX,
                u32::MAX,
                0,
                0,
                u32::from(c.period),
            ]));
        }
        Ok(self.packet_with(
            H2C_CAT_MAC,
            H2C_CL_MAC_FW_OFLD,
            H2C_FUNC_ADD_SCANOFLD_CH,
            true,
            true,
            &payload,
        ))
    }

    /// `rtw89_fw_h2c_scan_offload_be` for a station that is on no channel to
    /// come back to. Every scan follows a channel switch, so the antennas
    /// are [`Mode::Joined`].
    pub(in crate::wifi::realtek) fn be_scanofld(
        &mut self,
        macid: u8,
        port: u8,
        start: bool,
    ) -> (u8, Vec<u8>) {
        let w0 = field(u32::from(start), 1, 0)
            | field(1, 6, 6)
            | field(1, 7, 7)
            | field(u32::from(macid), 23, 8)
            | field(u32::from(port), 26, 24);
        // The words of this command, of a role and of a home channel.
        let sizes = 10 | 1 << 8 | 5 << 16;
        self.packet_with(
            H2C_CAT_MAC,
            H2C_CL_MAC_FW_OFLD,
            FUNC_SCANOFLD,
            true,
            true,
            &le_words(&[
                w0,
                0,
                // No home channel, and no probe request template.
                0xFF << 24,
                0xFF << 24,
                0xFFFF,
                Mode::Joined as u32,
                0,
                0,
                0,
                sizes,
            ]),
        )
    }
}
