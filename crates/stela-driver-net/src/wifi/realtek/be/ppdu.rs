// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! The RTL8922AE's status report of a received PPDU:
//! `rtw89_core_rx_process_mac_ppdu`, `rtw89_core_process_phy_status_ie*` and
//! `rtw8922a_convert_rpl_to_rssi`, for the signal of each antenna and the
//! channel it was heard on.
use crate::wifi::realtek::ax::{ppdu::PhyPpdu, rx::RxDesc};

const MAX_USERS: usize = 16;
/// An information element whose length its own header carries.
const VAR: usize = 0;
/// `physt_ie_len`'s BE table; element 23 has no length and ends the walk.
const LENGTHS: [usize; 32] = [
    32, 40, 24, 24, 8, 8, 8, 8, VAR, 8, VAR, 176, VAR, VAR, VAR, VAR, VAR, VAR, 88, 56, VAR, VAR,
    VAR, VAR, 24, 24, 24, 24, 32, 32, 32, 32,
];
const NO_LENGTH: usize = 23;
const OFDM6: u16 = 4;
/// `CCK_PKT`: statuses below it report failures and carry no elements.
const CCK: u32 = 11;

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// Where the PHY's status starts behind the MAC's.
fn status_start(payload: &[u8]) -> Option<usize> {
    let w0 = word(payload, 0)?;
    word(payload, 4)?;
    let users = (w0 & 0x1F) as usize;
    if w0 & 1 << 27 != 0 || users > MAX_USERS {
        return None;
    }
    let counters = if w0 & 1 << 29 != 0 { 128 } else { 0 };
    // Linux keeps this length in a byte.
    let plcp = ((w0 >> 16) as u8) << 3;
    Some(8 + users.next_multiple_of(2) * 4 + counters + usize::from(plcp))
}

/// The received power levels an accepted status names.
#[derive(Default)]
struct Levels {
    average: u8,
    paths: u8,
    narrow: [u8; 2],
    wide: [u8; 2],
    width: usize,
}

fn walk(status: &[u8], desc: &RxDesc, second: bool, chan_idx: &mut u8) -> Option<Levels> {
    let mut levels = Levels::default();
    let mut at = 8;
    if second {
        levels.paths = (word(status, 8)? >> 16 & 0x1F) as u8;
        at = 16;
    }
    let mut ftr = false;
    while at < status.len() {
        let w0 = word(status, at)?;
        if ftr && status.len() - at == 8 && w0 == 0 {
            break;
        }
        let kind = (w0 & 0x1F) as usize;
        let len = match LENGTHS[kind] {
            VAR if kind == NO_LENGTH => return None,
            VAR => (w0 >> 5 & 0x7F) as usize * 8,
            len => len,
        };
        let element = status.get(at..at.checked_add(len)?)?;
        if len == 0 {
            return None;
        }
        at += len;
        match kind {
            0 if desc.a1_match => {
                levels.average = ((w0 >> 7 & 0x1FF) >> 1) as u8;
                if !second {
                    levels.paths = (word(element, 12)? >> 28) as u8;
                }
                let w4 = word(element, 16)?;
                levels.narrow = [((w4 & 0x1FF) >> 1) as u8, ((w4 >> 9 & 0x1FF) >> 1) as u8];
            }
            1 => {
                *chan_idx = (w0 >> 16) as u8;
                if !second {
                    levels.paths = (w0 >> 28) as u8;
                }
                if desc.data_rate >= OFDM6 && desc.a1_match {
                    levels.average = (w0 >> 8) as u8;
                    let w8 = word(element, 32)?;
                    levels.wide = [(w8 >> 4) as u8, (w8 >> 16) as u8];
                    levels.width = (word(element, 20)? >> 29) as usize;
                }
            }
            9 if desc.a1_match => ftr = true,
            _ => {}
        }
    }
    Some(levels)
}

/// The status in `payload`. A path's level is 0 when it was not measured,
/// as on every frame for another station.
pub fn parse(desc: &RxDesc, payload: &[u8]) -> PhyPpdu {
    let mut ppdu = PhyPpdu::default();
    let start = if desc.mac_info_valid {
        status_start(payload)
    } else {
        Some(0)
    };
    let Some(status) = start.and_then(|start| payload.get(start..)) else {
        return ppdu;
    };
    let (Some(w0), Some(w1)) = (word(status, 0), word(status, 4)) else {
        return ppdu;
    };
    if w0 & 1 << 7 == 0 || (w0 >> 8 & 0xFF) as usize * 8 != status.len() {
        return ppdu;
    }
    ppdu.header = true;
    ppdu.rssi_avg = (w0 >> 24) as u8;
    ppdu.rssi = [w1 as u8, (w1 >> 8) as u8];
    if w0 & 0x1F < CCK {
        return ppdu;
    }
    let Some(levels) = walk(status, desc, w0 & 1 << 5 != 0, &mut ppdu.chan_idx) else {
        return ppdu;
    };
    ppdu.valid = true;
    // rpl_fd is of the whole width; one 20 MHz channel is wanted.
    let narrowed = [0, 0, 0, 6, 12, 18, 0, 0][levels.width & 7];
    for path in 0..2 {
        ppdu.rssi[path] = if levels.paths & 1 << path == 0 {
            0
        } else if desc.data_rate < OFDM6 {
            levels.narrow[path]
        } else if levels.wide[path] == 0 {
            0
        } else {
            levels.wide[path].wrapping_add(narrowed)
        };
    }
    ppdu.rssi_avg = levels.average;
    ppdu
}
