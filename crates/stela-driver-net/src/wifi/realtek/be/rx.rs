// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2023  Realtek Corporation
//! The RTL8922AE's receive descriptor (`rtw89_core_query_rxdesc_v2`), read
//! into the fields every rtw89 chip shares ([`RxDesc`]).
use super::regs::*;
use crate::wifi::realtek::ax::{
    AxError,
    rx::{RX_TYPE_PPDU_STAT, RxBuffer, RxDesc, RxFrame},
};

/// `struct rtw89_pci_rxbd_info`, and its `WRITE_SIZE` field.
const INFO_BYTES: usize = 4;
const WRITE_SIZE: u32 = 0x3FFF;
/// `struct rtw89_rxdesc_short_v2` and `_long_v2`.
const SHORT_BYTES: usize = 24;
const LONG_BYTES: usize = 40;
const TOO_SHORT: AxError = AxError::Rx("RX buffer shorter than its descriptor");

fn field(word: u32, mask: u32) -> u32 {
    (word & mask) >> mask.trailing_zeros()
}

/// Where the payload starts in a buffer whose descriptor's first word is
/// `d0`: the info word, the descriptor, then the shift (2-byte units), the
/// driver information and PHY report (8) and the converted header (16).
pub fn payload_offset(d0: u32) -> usize {
    let descriptor = if d0 & BE_RXD_LONG_RXD != 0 {
        LONG_BYTES
    } else {
        SHORT_BYTES
    };
    let units = |mask, bytes| field(d0, mask) as usize * bytes;
    INFO_BYTES
        + descriptor
        + units(BE_RXD_SHIFT_MASK, 2)
        + units(BE_RXD_DRV_INFO_SZ_MASK, 8)
        + units(BE_RXD_PHY_RPT_SZ_MASK, 8)
        + units(BE_RXD_HDR_CNV_SZ_MASK, 16)
}

/// A `RTW89_HW_RATE_V1_*` as the AX chips number it, the form the rest of
/// the driver compares: the mode over the stream and MCS of it.
const fn ax_rate(rate: u16) -> u16 {
    let (mode, streams, mcs) = (rate >> 8 & 7, rate >> 5 & 7, rate & 0x1F);
    match mode {
        0 => mcs & 0xF,
        1 => 0x80 | mcs,
        // EHT, which no access point sends a station without it, as HE.
        4.. => 3 << 7 | (streams & 3) << 4 | mcs & 0xF,
        _ => mode << 7 | (streams & 3) << 4 | mcs & 0xF,
    }
}

/// `rtw8922a_phy_rpt_to_rssi`: quarters of a dB over -110 dBm.
fn rssi_dbm(raw: u32) -> Option<i8> {
    let level = raw >> 2;
    (raw > 1 && level <= 110).then(|| (level as i16 - 110) as i8)
}

/// One whole RXQ buffer. This chip's info word has no first-segment bit
/// (`no_rxbd_fs`), so the ring itself keeps back frames of several buffers.
/// The payload is capped at the descriptor's length, as the AX parser's is.
pub fn parse(buffer: &[u8]) -> Result<RxBuffer<'_>, AxError> {
    let word = |at: usize| -> Result<u32, AxError> {
        let bytes = buffer.get(at..at + 4).ok_or(TOO_SHORT)?;
        Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| TOO_SHORT)?))
    };
    let written = field(word(0)?, WRITE_SIZE) as usize;
    let d = |n: usize| word(INFO_BYTES + 4 * n);
    let (d0, d2, d3, d4, free_run) = (d(0)?, d(2)?, d(3)?, d(4)?, d(5)?);
    let flag = |mask| d3 & mask != 0;
    let pkt_type = field(d0, BE_RXD_RPKT_TYPE_MASK) as u8;
    let pkt_len = field(d0, BE_RXD_RPKT_LEN_MASK) as u16;
    // The PHY's own report leads what follows the descriptor.
    let descriptor = if d0 & BE_RXD_LONG_RXD != 0 {
        LONG_BYTES
    } else {
        SHORT_BYTES
    };
    let signal = if field(d0, BE_RXD_PHY_RPT_SZ_MASK) == 1 {
        rssi_dbm(field(word(INFO_BYTES + descriptor)?, BE_RXD_PHY_RSSI))
    } else {
        None
    };
    let desc = RxDesc {
        pkt_type,
        pkt_len,
        long: d0 & BE_RXD_LONG_RXD != 0,
        mac_info_valid: pkt_type == RX_TYPE_PPDU_STAT,
        ppdu_type: field(d4, BE_RXD_PPDU_TYPE_MASK) as u8,
        ppdu_cnt: field(d4, BE_RXD_PPDU_CNT_MASK) as u8,
        data_rate: ax_rate(field(d4, BE_RXD_RX_DATARATE_MASK) as u16),
        gi_ltf: field(d4, BE_RXD_RX_GI_LTF_MASK) as u8,
        bw: field(d4, BE_RXD_BW_MASK) as u8,
        free_run,
        a1_match: flag(BE_RXD_A1_MATCH),
        sw_dec: flag(BE_RXD_SW_DEC),
        hw_dec: flag(BE_RXD_HW_DEC),
        ampdu: flag(BE_RXD_AMPDU),
        crc32_err: flag(BE_RXD_CRC32_ERR),
        icv_err: flag(BE_RXD_ICV_ERR),
        frame_type: Some(field(d2, BE_RXD_TYPE_MASK) as u8),
        mac_id: field(d2, BE_RXD_MAC_ID_MASK) as u8,
        sec_type: field(d3, BE_RXD_SEC_TYPE_MASK) as u8,
        signal,
    };
    let offset = payload_offset(d0);
    let len = written.checked_sub(offset).ok_or(TOO_SHORT)?;
    let len = len.min(usize::from(pkt_len));
    let payload = buffer.get(offset..offset + len).ok_or(TOO_SHORT)?;
    Ok(RxBuffer::Frame(RxFrame {
        pkt_type,
        desc,
        payload,
    }))
}
