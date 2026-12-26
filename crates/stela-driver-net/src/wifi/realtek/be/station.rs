// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! The registers a station's life touches on the RTL8922AE: its port, the
//! receive filter, the energy detector of a scan and the packet detector.
//! All are the first MAC's and PHY's, the ones [`super::dm::Mode::Joined`]
//! leaves in use.
use super::phy::{Phy, own, read_own};
use super::regs::*;
use crate::wifi::realtek::ax::{
    io::{AxError, AxIo, clear32},
    vif::PortRegs,
};

/// `rtw89_port_base_be` for port 0, whose fields are the AX chips'.
pub const PORT: PortRegs = PortRegs {
    cfg: R_BE_PORT_CFG_P0,
    tbtt_prohib: R_BE_TBTT_PROHIB_P0,
    bcn_area: R_BE_BCN_AREA_P0,
    bcn_early: R_BE_BCNERLYINT_CFG_P0,
    tbtt_early: R_BE_TBTTERLYINT_CFG_P0,
    tbtt_agg: R_BE_TBTT_AGG_P0,
    bcn_space: R_BE_BCN_SPACE_CFG_P0,
    dtim: R_BE_DTIM_CTRL_P0,
    bcn_cnt: R_BE_BCN_CNT_TMR_P0,
    mbssid: R_BE_MBSSID_CTRL,
    hgq_window: R_BE_P0MB_HGQ_WINDOW_CFG_0,
    mbssid_drop: R_BE_MBSSID_DROP_0,
    bss_color: R_BE_PTCL_BSS_COLOR_0,
    tsft_stamp: R_BE_WMTX_MOREDATA_TSFT_STMP_CTL,
    bcn_psr: R_BE_BCN_PSR_RPT_P0,
};

/// `rtw89_mac_gid_tables`-order: MU group membership, then positions.
pub const GROUP_TABLE: [u32; 6] = [
    R_BE_GID_POSITION_EN0,
    R_BE_GID_POSITION_EN1,
    R_BE_GID_POSITION0,
    R_BE_GID_POSITION1,
    R_BE_GID_POSITION2,
    R_BE_GID_POSITION3,
];

/// `rtwdev->hal.rx_fltr` of a station: `DEFAULT_AX_RX_FLTR`, whose bits this
/// chip shares, with the user filter `rx_fltr_init_be` widens.
pub const RX_FILTER: u32 = 0x0F00_44BE;
pub const RX_FILTER_REG: u32 = R_BE_RX_FLTR_OPT;

/// `rtw89_ops_configure_filter`'s write on both bands: the start-up leaves
/// the receiver taking every frame in the air.
pub fn receive<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    // Not the field of the start-up's own length limit, as the scan's write.
    const KEPT: u32 = 0x003F_0000;
    for band in [0, 0x4000] {
        let reg = RX_FILTER_REG + band;
        let value = io.read32(reg)?;
        io.write32(reg, value & KEPT | RX_FILTER & !KEPT)?;
    }
    Ok(())
}

/// `rtw89_mac_check_mac_en_be` for the first CMAC.
pub fn check_cmac<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    let value = io.read32(R_BE_CMAC_FUNC_EN)?;
    if value == 0xEAEA_EAEA || value == 0xDEAD_BEEF || value & B_BE_CMAC_EN == 0 {
        return Err(AxError::Mac("CMAC function is not enabled"));
    }
    Ok(())
}

/// `rtw89_mac_set_he_tb` for an access point used without HE.
pub fn allow_triggers<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    clear32(io, R_BE_CLIENT_OM_CTRL, B_BE_TRIG_DIS_EHTTB)
}

/// `rtw89_mac_bfee_ctrl_be(false)`.
pub fn stop_sounding<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    clear32(io, R_BE_BFMEE_RESP_OPTION, 0xF)
}

/// The energy detector's three levels, each a register and its field.
const ENERGY: [(u32, u32); 3] = [
    (R_SEG0R_EDCCA_LVL_BE, B_EDCCA_LVL_MSK0),
    (R_SEG0R_EDCCA_LVL_BE, B_EDCCA_LVL_MSK1),
    (R_SEG0R_PPDU_LVL_BE, B_EDCCA_LVL_MSK1),
];

/// `rtw89_phy_config_edcca(true)`: the levels before it.
pub fn raise_energy_detection<I: AxIo + ?Sized>(io: &mut I) -> Result<[u8; 3], AxError> {
    const EDCCA_MAX: u32 = 249;
    let mut before = [0; 3];
    for (level, (reg, mask)) in before.iter_mut().zip(ENERGY) {
        *level = read_own(io, Phy::Zero, reg, mask)? as u8;
    }
    for (reg, mask) in ENERGY {
        own(io, Phy::Zero, reg, mask, EDCCA_MAX)?;
    }
    Ok(before)
}

/// `rtw89_phy_config_edcca(false)`.
pub fn restore_energy_detection<I: AxIo + ?Sized>(
    io: &mut I,
    before: [u8; 3],
) -> Result<(), AxError> {
    for ((reg, mask), level) in ENERGY.into_iter().zip(before) {
        own(io, Phy::Zero, reg, mask, u32::from(level))?;
    }
    Ok(())
}

/// `rtw89_phy_dig_dyn_pd_th` as `rtw89_phy_dig_ctrl` leaves it: no floor
/// under the packet detector, spatial reuse only when `linked`.
pub fn packet_floor<I: AxIo + ?Sized>(io: &mut I, linked: bool) -> Result<(), AxError> {
    let phy = Phy::Zero;
    own(io, phy, R_SEG0R_PD_V2, B_SEG0R_PD_LOWER_BOUND_MSK, 0)?;
    own(
        io,
        phy,
        R_SEG0R_PD_V2,
        B_SEG0R_PD_SPATIAL_REUSE_EN_MSK_V1,
        u32::from(linked),
    )
}
