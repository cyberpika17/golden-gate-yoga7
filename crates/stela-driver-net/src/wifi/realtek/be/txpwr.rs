// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2023  Realtek Corporation
//! RTL8922AE TX power: `rtw8922a_set_txpwr` (`rtw8922a.c`, `phy_be.c`) for a
//! 20 MHz 2.4 or 5 GHz channel, from the same firmware tables and
//! regulatory rules as the AX chips' [`super::super::ax::txpwr`]. The units
//! are theirs too (`txpwr_factor_rf` 2, `_mac` 1), and as there no SAR,
//! antenna-gain or 6 GHz limit applies.
use super::CHIP_CAV;
use super::dm::{mac, power_reference};
use super::phy::{Phy, bb, own};
use super::regs::*;
use crate::wifi::realtek::ax::{
    chan::{Chan, HwBand},
    channel::TxPower,
    io::{AxError, AxIo},
    txpwr::{ch_idx, pack, read_limit, read_limit_ru, rf_to_mac},
    txpwr_tables::{BYR_BW_NUM, ByRate, RS_CCK, RS_MCS, RS_OFDM},
};
use alloc::vec::Vec;

/// `sizeof(struct rtw89_txpwr_limit_be)` and `_limit_ru_be`.
const LIMIT_PAGE: usize = RTW89_TXPWR_LMT_PAGE_SIZE_BE as usize;
const RU_PAGE: usize = RTW89_TXPWR_LMT_RU_PAGE_SIZE_BE as usize;

/// `rtw8922a_set_txpwr`.
pub(super) fn set<I: AxIo + ?Sized>(
    io: &mut I,
    cut: u8,
    phy: Phy,
    chan: &Chan,
    power: TxPower<'_>,
) -> Result<(), AxError> {
    let tables = power.tables;
    let regd = power.regds.txpwr(chan.band);

    // rtw89_phy_set_txpwr_byrate_be.
    let mut values = Vec::new();
    for width in 0..BYR_BW_NUM {
        for stream in 0..2 {
            by_rate(
                &tables.byr[chan.band as usize][width],
                &tables.byr[HwBand::G2 as usize][width],
                width,
                stream,
                &mut values,
            );
        }
    }
    write_page(io, mac(phy, R_BE_PWR_BY_RATE), &values)?;

    // rtw89_phy_set_txpwr_offset_be: CCK, OFDM, HT, VHT, HE, EHT, then the
    // downlink RUs of HE and EHT, by `enum rtw89_rate_offset_indexes`.
    let offsets = &tables.byr[chan.band as usize][0].offset;
    let word = [4, 3, 2, 1, 0, 7, 6, 5]
        .into_iter()
        .enumerate()
        .fold(0, |word, (at, index)| {
            word | u32::from(rf_to_mac(offsets[index]) as u8 & 0xF) << (4 * at)
        });
    io.write32(mac(phy, R_BE_PWR_RATE_OFST_CTRL), word)?;

    // rtw8922a_set_tx_shape.
    let shape = tables.tx_shape(chan.band, RS_OFDM, regd as u8);
    own(io, phy, R_BEDGE3, B_BEDGE_CFG, u32::from(shape != 0))?;

    // rtw89_phy_set_txpwr_limit_be, then _limit_ru_be, with everything a
    // 20 MHz channel does not have at zero.
    let channel = ch_idx(chan);
    let mut limits = [0; 2 * LIMIT_PAGE];
    let mut units = [0; 2 * RU_PAGE];
    for chains in 0..2 {
        let page = &mut limits[usize::from(chains) * LIMIT_PAGE..];
        // cck_20m, cck_40m, ofdm, mcs_20m[0].
        for (at, width, rates) in [
            (0, 0, RS_CCK),
            (2, 1, RS_CCK),
            (4, 0, RS_OFDM),
            (6, 0, RS_MCS),
        ] {
            for beam in 0..2 {
                page[at + usize::from(beam)] =
                    read_limit(tables, regd, chan.band, width, chains, rates, beam, channel);
            }
        }
        let page = &mut units[usize::from(chains) * RU_PAGE..];
        // ru26, ru52, ru106, ru52_26, ru106_26.
        for unit in 0..5 {
            page[usize::from(unit) * 16] =
                read_limit_ru(tables, regd, chan.band, unit, chains, channel);
        }
    }
    write_page(io, mac(phy, R_BE_PWR_LMT), &limits)?;
    write_page(io, mac(phy, R_BE_PWR_RU_LMT), &units)?;

    // rtw8922a_set_txpwr_diff without an antenna gain.
    let reference = if cut == CHIP_CAV { 16 << 2 } else { 0 };
    let (level, ofdm, cck, slope, slope_mask) = match phy {
        Phy::Zero => (
            R_TXAGC_REF_DBM_P0,
            B_TXAGC_OFDM_REF_DBM_P0,
            B_TXAGC_CCK_REF_DBM_P0,
            R_TSSI_K_P0,
            B_TSSI_K_OFDM_P0,
        ),
        Phy::One => (
            R_TXAGC_REF_DBM_RF1_P0,
            B_TXAGC_OFDM_REF_DBM_RF1_P0,
            B_TXAGC_CCK_REF_DBM_RF1_P0,
            R_TSSI_K_RF1_P0,
            B_TSSI_K_OFDM_RF1_P0,
        ),
    };
    for path in [0, 0x100] {
        bb(io, level + path, ofdm, reference)?;
        bb(io, level + path, cck, reference)?;
        bb(io, slope + path, slope_mask, 0x12)?;
    }
    power_reference(io, phy)?;

    // rtw8922a_set_txpwr_sar_diff: no SAR source, so the greatest power.
    if phy == Phy::Zero {
        for reg in [R_P0_TXPWRB_BE, R_P1_TXPWRB_BE] {
            bb(io, reg, B_TXPWRB_MAX_BE, 63 << 1)?;
        }
    }
    Ok(())
}

/// `rtw89_byr_spec_be`, as `__phy_set_txpwr_byrate_be` goes through it for
/// one width and `stream`. CCK is always 2.4 GHz's.
fn by_rate(table: &ByRate, low: &ByRate, width: usize, stream: usize, out: &mut Vec<i8>) {
    let mut add = |values: &[i8]| out.extend(values.iter().map(|&v| rf_to_mac(v)));
    if stream == 0 {
        // Not above 40 MHz.
        if width <= 1 {
            add(&low.cck);
        }
        add(&table.ofdm);
        for ofdma in 0..2 {
            add(&table.mcs[ofdma][0][14..]);
        }
    }
    for ofdma in 0..2 {
        add(&table.mcs[ofdma][stream][..14]);
        add(&table.hedcm[ofdma][stream]);
    }
}

/// Four values a word; what is left of a last word is not written, as in
/// Linux.
fn write_page<I: AxIo + ?Sized>(io: &mut I, first: u32, values: &[i8]) -> Result<(), AxError> {
    for (reg, word) in (first..).step_by(4).zip(values.chunks_exact(4)) {
        io.write32(reg, pack(word))?;
    }
    Ok(())
}
