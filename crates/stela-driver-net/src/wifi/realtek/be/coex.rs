// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2023  Realtek Corporation
//! How the RTL8922AE's radio is shared with its Bluetooth, for a Bluetooth
//! that is off: the registers `rtw89_btc_ntfy_init` (`coex.c`,
//! `rtw8922a.c`) leaves, as the AX chips' [`super::super::ax::coex`] writes
//! theirs. Linux has firmware 0.35.80 write the grants and receiver settings
//! from one command (`fcxosi`); they are written here directly, as Linux
//! does itself for older firmware, and no coexistence command is sent.
//!
//! So Wi-Fi keeps the antennas whatever Bluetooth asks for: nothing shares
//! them out over time.
use super::CHIP_CBV;
use super::dm::mac;
use super::phy::{PHYS, Phy, own, write_rf};
use super::regs::*;
use crate::wifi::realtek::ax::io::{AxError, AxIo, field32};

/// `BTC_WSCB_ACTIVE | BTC_WSCB_ON | BTC_WSCB_BTLOG`.
const WIFI_ON: u32 = 0x4003;

/// `rtw8922a_btc_set_rfe`'s antenna type: shared with Bluetooth unless the
/// front end has a third one.
const fn shared_antenna(rfe: u8, cut: u8) -> bool {
    rfe == 0 || rfe % 2 == 1 || cut < CHIP_CBV
}

/// `rtw89_btc_ntfy_init(BTC_MODE_NORMAL)`.
pub fn init<I: AxIo + ?Sized>(io: &mut I, rfe: u8, cut: u8) -> Result<(), AxError> {
    // rtw8922a_btc_init_cfg: what each path may do while Bluetooth is
    // granted, by the group it is in.
    for path in PHYS {
        write_rf(io, path, RR_LUTWE, RFREG_MASK, 1 << 17)?;
        let sending = if shared_antenna(rfe, cut) && path == Phy::One {
            0x55F
        } else {
            0x5FF
        };
        for (group, mask) in [
            (BTC_BT_SS_GROUP, 0x5FF),
            (BTC_BT_RX_GROUP, 0x5DF),
            (BTC_BT_TX_GROUP, sending),
        ] {
            write_rf(io, path, RR_LUTWA, RFREG_MASK, group)?;
            write_rf(io, path, RR_LUTWD0, RFREG_MASK, mask)?;
        }
        write_rf(io, path, RR_LUTWE, RFREG_MASK, 0)?;
    }
    io.write32(
        R_BTC_COEX_WL_REQ_BE,
        B_BTC_RSP_ACK_HI | B_BTC_TX_BCN_HI | B_BTC_TX_TRI_HI | B_BTC_TX_NULL_HI,
    )?;
    io.write32(R_BE_BT_BREAK_TABLE, BTC_BREAK_PARAM)?;
    io.write32(R_BTC_ZB_COEX_TBL_0, 0xDA5A_5A5A)?;
    io.write32(R_BTC_ZB_COEX_TBL_1, 0xDA5A_5A5A)?;
    io.write32(R_BTC_ZB_BREAK_TBL, 0xF0FF_FFFF)?;
    // rtw8922a_btc_set_wl_txpwr_ctrl(WL_TX_POWER_NO_BTC_CTRL).
    for (reg, mask) in [
        (R_BE_PWR_RATE_CTRL, B_BE_FORCE_PWR_BY_RATE_EN),
        (R_BE_PWR_RATE_CTRL, B_BE_FORCE_PWR_BY_RATE_VAL),
        (R_BE_PWR_REG_CTRL, B_BE_PWR_BT_EN),
        (R_BE_PWR_COEX_CTRL, B_BE_PWR_BT_VAL),
    ] {
        field32(io, reg, mask, 0)?;
    }
    grant(io, true)?;
    for phy in PHYS {
        receive_alone(io, phy)?;
    }
    scoreboard(io, WIFI_ON)
}

/// The coexistence half of `rtw89_core_stop`: the antennas to Bluetooth and
/// the driver's scoreboard cleared.
pub fn radio_off<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    grant(io, false)?;
    scoreboard(io, 0)
}

/// `rtw89_mac_cfg_gnt_v2` for both bands, set by the driver rather than the
/// arbiter: all to Wi-Fi (`BTC_ANT_WINIT` without Bluetooth) or all to
/// Bluetooth (`BTC_ANT_WOFF`), then `rtw89_mac_cfg_plt_be`.
fn grant<I: AxIo + ?Sized>(io: &mut I, wifi: bool) -> Result<(), AxError> {
    const BY_DRIVER: u32 = B_BE_GNT_BT_BB0_SWCTRL
        | B_BE_GNT_BT_RX_BB0_SWCTRL
        | B_BE_GNT_BT_TX_BB0_SWCTRL
        | B_BE_GNT_BT_BB1_SWCTRL
        | B_BE_GNT_BT_RX_BB1_SWCTRL
        | B_BE_GNT_BT_TX_BB1_SWCTRL
        | B_BE_GNT_WL_BB0_SWCTRL
        | B_BE_GNT_WL_BB1_SWCTRL
        | B_BE_GNT_WL_RX_SWCTRL
        | B_BE_GNT_WL_TX_SWCTRL
        | B_BE_GNT_WL_BB_PWR_SWCTRL
        | B_BE_WL_ACT_SWCTRL;
    const WIFI: u32 = B_BE_GNT_WL_BB0_VAL
        | B_BE_GNT_WL_BB1_VAL
        | B_BE_GNT_WL_RX_VAL
        | B_BE_GNT_WL_TX_VAL
        | B_BE_GNT_WL_BB_PWR_VAL
        | B_BE_WL_ACT_VAL;
    const BLUETOOTH: u32 = B_BE_GNT_BT_BB0_VAL
        | B_BE_GNT_BT_RX_BB0_VAL
        | B_BE_GNT_BT_TX_BB0_VAL
        | B_BE_GNT_BT_BB1_VAL
        | B_BE_GNT_BT_RX_BB1_VAL
        | B_BE_GNT_BT_TX_BB1_VAL;
    let to = if wifi { WIFI } else { BLUETOOTH };
    io.write32(R_BE_GNT_SW_CTRL, BY_DRIVER | to)?;
    io.write16(
        R_BE_BT_PLT,
        (B_BE_TX_PLT_GNT_WL | B_BE_RX_PLT_GNT_WL | B_BE_PLT_EN) as u16,
    )
}

/// `rtw8922a_ctrl_btg_bt_rx(false)`, then `rtw8922a_ctrl_nbtg_bt_tx(false)`:
/// the receiver's gains for a radio Bluetooth does not use.
fn receive_alone<I: AxIo + ?Sized>(io: &mut I, phy: Phy) -> Result<(), AxError> {
    for (reg, mask, value) in [
        (R_BT_SHARE_A, B_BT_SHARE_A, 0),
        (R_BT_SHARE_A, B_BTG_PATH_A, 0),
        (R_BT_SHARE_B, B_BT_SHARE_B, 0),
        (R_BT_SHARE_B, B_BTG_PATH_B, 0),
        (R_LNA_OP, B_LNA6, 0x1A),
        (R_LNA_TIA, B_TIA0_B, 0x2A),
        (R_PMAC_GNT, B_PMAC_GNT_P1, 0xC),
        (R_ANT_CHBW, B_ANT_BT_SHARE, 0),
        (R_FC0INV_SBW, B_RX_BT_SG0, 0),
        (R_GNT_BT_WGT_EN, B_GNT_BT_WGT_EN, 0),
        (R_FORCE_FIR_A, B_FORCE_FIR_A, 0),
        (R_RXBY_WBADC_A, B_RXBY_WBADC_A, 0),
        (R_BT_RXBY_WBADC_A, B_BT_RXBY_WBADC_A, 1),
        (R_BT_SHARE_A, B_BT_TRK_OFF_A, 1),
        (R_OP1DB_A, B_OP1DB_A, 0x1A),
        (R_OP1DB1_A, B_TIA10_A, 0x2A2A),
        (R_BACKOFF_A, B_LNA_IBADC_A, 0x7A6),
        (R_BKOFF_A, B_BKOFF_IBADC_A, 0x26),
        (R_FORCE_FIR_B, B_FORCE_FIR_B, 0),
        (R_RXBY_WBADC_B, B_RXBY_WBADC_B, 0),
        (R_BT_RXBY_WBADC_B, B_BT_RXBY_WBADC_B, 1),
        (R_BT_SHARE_B, B_BT_TRK_OFF_B, 1),
        (R_LNA_OP, B_LNA6, 0x20),
        (R_LNA_TIA, B_TIA10_B, 0x2A30),
        (R_BACKOFF_B, B_LNA_IBADC_B, 0x7A6),
        (R_BKOFF_B, B_BKOFF_IBADC_B, 0x26),
    ] {
        own(io, phy, reg, mask, value)?;
    }
    Ok(())
}

/// `rtw89_mac_cfg_sb` with the chip on.
fn scoreboard<I: AxIo + ?Sized>(io: &mut I, driver: u32) -> Result<(), AxError> {
    let shift = B_MAC_AX_SB_FW_MASK.trailing_zeros();
    let firmware = (io.read32(mac(Phy::Zero, R_BE_SCOREBOARD))? & B_MAC_AX_SB_FW_MASK) >> shift;
    let firmware = firmware & !B_MAC_AX_BTGS1_NOTIFY | MAC_AX_NOTIFY_TP_MAJOR;
    io.write32(
        R_BE_SCOREBOARD,
        B_AX_TOGGLE | firmware << shift & B_MAC_AX_SB_FW_MASK | driver & B_MAC_AX_SB_DRV_MASK,
    )?;
    io.delay_us(1_000);
    Ok(())
}
