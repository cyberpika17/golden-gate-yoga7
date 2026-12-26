// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! RTL8922AE signal tuning: `rtw89_phy_dm_init` (`phy.c`) with the
//! `rtw8922a.c` steps it calls, and the register half of what
//! `rtw89_core_start` does after it. Linux runs these with both bands on
//! and no channel set, the default one being 2.4 GHz channel 1.
//!
//! Not ported: the periodic tracking that follows (DIG, crystal and noise
//! monitoring), so the values set here stay until the next start.
use super::efuse::{Rf, Trims};
use super::phy::{self, PHYS, Phy, at, bb, both, own};
use super::power::{xtal_si_read, xtal_si_write};
use super::regs::*;
use super::{CHIP_CAV, rfk};
use crate::wifi::realtek::ax::{
    chan::{Chan, HwBand},
    dm::ifs_clm_thresholds,
    elements::Reg2,
    io::{AxError, AxIo, clear32, field16, field32, set32},
};

/// `enum rtw89_mlo_dbcc_mode`: how the two antennas are shared out.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    /// `MLO_1_PLUS_1_1RF`: one antenna on each band, as the chip starts.
    Split = 0x1011,
    /// `MLO_2_PLUS_0_1RF`: both antennas on the first band, for one link.
    Joined = 0x1002,
}

/// What the driver keeps of the radio's state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Radio {
    pub cut: u8,
    pub mode: Mode,
    /// `rfk_mcc`'s first entry, the same for both paths. With one channel
    /// in use `rtw89_rfk_chan_lookup` finds it there or puts it there, so
    /// the other two stay empty.
    pub calibrated: Option<Chan>,
}

impl Radio {
    pub const fn new(cut: u8) -> Self {
        Self {
            cut,
            mode: Mode::Split,
            calibrated: None,
        }
    }

    /// `rtw89_phy_get_kpath`: the paths `phy` drives.
    pub const fn paths(&self, phy: Phy) -> [bool; 2] {
        match (self.mode, phy) {
            (Mode::Joined, _) => [true, true],
            (Mode::Split, Phy::Zero) => [true, false],
            (Mode::Split, Phy::One) => [false, true],
        }
    }

    fn each_path(&self, phy: Phy) -> impl Iterator<Item = Phy> + use<> {
        let on = self.paths(phy);
        PHYS.into_iter().filter(move |&path| on[path as usize])
    }
}

/// `rtw89_mac_reg_by_idx`: `phy`'s band's copy of a MAC register.
pub(super) const fn mac(phy: Phy, reg: u32) -> u32 {
    match phy {
        Phy::Zero => reg,
        Phy::One => reg + RTW89_MAC_BE_BAND_REG_OFFSET,
    }
}

/// `rtw89_phy_dm_init`. `nctl` is the calibration engine's table.
pub fn init<I: AxIo + ?Sized>(
    io: &mut I,
    radio: &mut Radio,
    nctl: &Reg2<'_>,
    rf: &Rf,
    trims: &Trims,
    chan: &Chan,
) -> Result<(), AxError> {
    let cut = radio.cut;
    set_hardware(io, radio.mode)?;
    for phy in PHYS {
        monitor_environment(io, phy)?;
    }
    for phy in PHYS {
        parse_status(io, phy)?;
    }
    for phy in PHYS {
        packet_detection(io, phy)?;
    }
    crystal(io, rf.xtal_cap)?;
    phy::init_power_block(io)?;
    energy_detection(io, cut)?;
    channel_information(io)?;
    rfk::share_radio(io, radio, chan)?;
    phy::init_pll(io)?;
    phy::init_calibration_engine(io, nctl, rf.rfe_type, cut)?;
    // rtw8922a_rfk_init forgets the entry just loaded.
    radio.calibrated = None;
    for phy in PHYS {
        power_reference(io, phy)?;
    }
    phy::power_trim(io, trims)?;
    antenna_paths(io, radio, chan.band)
}

/// `rtw8922a_bb_sethw`.
fn set_hardware<I: AxIo + ?Sized>(io: &mut I, mode: Mode) -> Result<(), AxError> {
    for reg in [R_EN_SND_WO_NDP, R_EN_SND_WO_NDP_C1] {
        clear32(io, at(Phy::Zero, reg), B_EN_SND_WO_NDP)?;
    }
    for phy in PHYS {
        field32(io, mac(phy, R_BE_PWR_BOOST), B_BE_PWR_CTRL_SEL, 0)?;
    }
    share_baseband(io, mode)
}

/// `rtw8922a_ctrl_mlo`, whose converters are set for channels of 80 MHz or
/// less.
pub(super) fn share_baseband<I: AxIo + ?Sized>(io: &mut I, mode: Mode) -> Result<(), AxError> {
    let split = mode == Mode::Split;
    bb(io, R_DBCC, B_DBCC_EN, u32::from(split))?;
    bb(io, R_DBCC_FA, B_DBCC_FA, u32::from(!split))?;
    for path in [0, 0x100] {
        bb(io, R_AFEDAC0 + path, B_AFEDAC0, 0xE)?;
        bb(io, R_AFEDAC1 + path, B_AFEDAC1, 0x7)?;
    }
    let steps: &[u32] = if split {
        &[0x6180, 0x7BAB, 0x3BAB, 0x3AAB]
    } else {
        &[0x6180, 0xBBAB, 0xABA9, 0xEBA9, 0xEAA9]
    };
    for &step in steps {
        bb(io, R_EMLSR, B_EMLSR_PARM, step)?;
    }
    Ok(())
}

/// `__rtw89_phy_env_monitor_init`.
fn monitor_environment<I: AxIo + ?Sized>(io: &mut I, phy: Phy) -> Result<(), AxError> {
    for (mask, value) in [
        (B_CCX_EN_MSK, 1),
        (B_CCX_TRIG_OPT_MSK, 1),
        (B_MEASUREMENT_TRIG_MSK, 1),
        (B_CCX_EDCCA_OPT_MSK_V1, 0),
    ] {
        own(io, phy, R_CCX, mask, value)?;
    }
    let (low, high) = ifs_clm_thresholds();
    let spans = [
        (R_IFS_T1, B_IFS_T1_TH_LOW_MSK, B_IFS_T1_TH_HIGH_MSK),
        (R_IFS_T2, B_IFS_T2_TH_LOW_MSK, B_IFS_T2_TH_HIGH_MSK),
        (R_IFS_T3, B_IFS_T3_TH_LOW_MSK, B_IFS_T3_TH_HIGH_MSK),
        (R_IFS_T4, B_IFS_T4_TH_LOW_MSK, B_IFS_T4_TH_HIGH_MSK),
    ];
    for ((reg, mask, _), value) in spans.into_iter().zip(low) {
        own(io, phy, reg, mask, u32::from(value))?;
    }
    for ((reg, _, mask), value) in spans.into_iter().zip(high) {
        own(io, phy, reg, mask, u32::from(value))?;
    }
    for (reg, mask) in [
        (R_IFS_COUNTER, B_IFS_COLLECT_EN),
        (R_IFS_T1, B_IFS_T1_EN_MSK),
        (R_IFS_T2, B_IFS_T2_EN_MSK),
        (R_IFS_T3, B_IFS_T3_EN_MSK),
        (R_IFS_T4, B_IFS_T4_EN_MSK),
    ] {
        own(io, phy, reg, mask, 1)?;
    }
    Ok(())
}

/// `__rtw89_physts_parsing_init` outside monitor mode: which parts of a
/// received frame's status each kind of frame reports.
fn parse_status<I: AxIo + ?Sized>(io: &mut I, phy: Phy) -> Result<(), AxError> {
    /// `enum rtw89_phy_status_bitmap`.
    const HE_MU: u32 = 6;
    const VHT_MU: u32 = 7;
    const RESERVED: u32 = 9;
    const TRIGGER_BASED: u32 = 10;
    const CCK: u32 = 11;
    const HT: u32 = 13;
    const EHT: u32 = 16;
    let settings = at(phy, R_PLCP_HISTOGRAM);
    set32(io, settings, B_STS_DIS_TRIG_BY_FAIL)?;
    set32(io, settings, B_STS_DIS_TRIG_BY_BRK)?;
    for page in (0..=EHT).filter(|&page| page != RESERVED) {
        let reg = at(
            phy,
            match page {
                EHT => R_PHY_STS_BITMAP_EHT,
                _ => R_PHY_STS_BITMAP_ADDR_START + 4 * page,
            },
        );
        let mut parts = io.read32(reg)?;
        match page {
            HE_MU | VHT_MU => parts |= 1 << 13,
            TRIGGER_BASED => parts |= 1 << 13 | 1 << 1,
            CCK.. => {
                parts &= !(0xF << 4);
                if page == CCK {
                    parts |= 1 << 1;
                } else if page >= HT {
                    parts |= 1 << 20;
                }
            }
            _ => {}
        }
        io.write32(reg, parts)?;
    }
    Ok(())
}

/// `__rtw89_phy_dig_init`, which ends with `rtw89_phy_dig_dyn_pd_th` off:
/// the least signal a packet needs is the lowest there is.
pub(super) fn packet_detection<I: AxIo + ?Sized>(io: &mut I, phy: Phy) -> Result<(), AxError> {
    for (reg, mask, value) in [
        (R_SEG0R_PD_V2, B_SEG0R_PD_LOWER_BOUND_MSK, 0),
        (R_SEG0R_PD_V2, B_SEG0R_PD_SPATIAL_REUSE_EN_MSK_V1, 0),
        (R_BMODE_PDTH_EN_V2, B_BMODE_PDTH_LIMIT_EN_MSK_V1, 0),
        (R_BMODE_PDTH_V2, B_BMODE_PDTH_LOWER_BOUND_MSK_V1, 0x80),
    ] {
        own(io, phy, reg, mask, value)?;
    }
    Ok(())
}

/// `rtw89_phy_cfo_init`: the crystal's load as the factory measured it.
/// Linux ignores its results.
fn crystal<I: AxIo + ?Sized>(io: &mut I, cap: u8) -> Result<(), AxError> {
    let cap = u32::from(cap & 0x7F);
    xtal_si_write(io, XTAL_SI_XTAL_SC_XO, cap, XTAL_SC_XO_MASK)?;
    xtal_si_write(io, XTAL_SI_XTAL_SC_XI, cap, XTAL_SC_XI_MASK)?;
    xtal_si_read(io, XTAL_SI_XTAL_SC_XO)?;
    xtal_si_read(io, XTAL_SI_XTAL_SC_XI)?;
    both(io, R_DCFO_OPT_BE, B_DCFO_OPT_EN_BE, 1)?;
    both(io, R_DCFO_WEIGHT_BE, B_DCFO_WEIGHT_MSK_BE, 8)
}

/// `rtw89_phy_edcca_init`.
fn energy_detection<I: AxIo + ?Sized>(io: &mut I, cut: u8) -> Result<(), AxError> {
    for phy in PHYS {
        if cut == CHIP_CAV {
            for (reg, mask, value) in [
                (R_TXGATING, B_TXGATING_EN, 0),
                (R_CTLTOP, B_CTLTOP_VAL, 2),
                (R_CTLTOP, B_CTLTOP_ON, 1),
                (R_SPOOF_CG, B_SPOOF_CG_EN, 0),
                (R_DFS_FFT_CG, B_DFS_CG_EN, 0),
                (R_DFS_FFT_CG, B_DFS_FFT_EN, 0),
                (R_SEGSND, B_SEGSND_EN, 0),
                (R_SEGSND, B_SEGSND_EN, 1),
                (R_DFS_FFT_CG, B_DFS_FFT_EN, 1),
            ] {
                both(io, reg, mask, value)?;
            }
        }
        own(
            io,
            phy,
            R_TX_COLLISION_T2R_ST_BE,
            B_TX_COLLISION_T2R_ST_BE_M,
            0x29,
        )?;
    }
    Ok(())
}

/// `rtw89_phy_ch_info_init_be`.
fn channel_information<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    bb(io, R_CHINFO_SEG, B_CHINFO_SEG_LEN, 0)?;
    bb(io, R_CHINFO_SEG, B_CHINFO_SEG, 0xF)?;
    bb(io, R_CHINFO_DATA, B_CHINFO_DATA_BITMAP, 1)?;
    both(io, R_CHINFO_ELM_SRC, B_CHINFO_ELM_BITMAP, 0x4_0303)?;
    both(io, R_CHINFO_ELM_SRC, B_CHINFO_SRC, 0)?;
    both(io, R_CHINFO_TYPE_SCAL, B_CHINFO_TYPE, 3)?;
    both(io, R_CHINFO_TYPE_SCAL, B_CHINFO_SCAL, 0)
}

/// `rtw8922a_set_txpwr_ref`.
pub(super) fn power_reference<I: AxIo + ?Sized>(io: &mut I, phy: Phy) -> Result<(), AxError> {
    let reg = mac(phy, R_BE_PWR_REF_CTRL);
    field32(io, reg, B_BE_PWR_REF_CTRL_OFDM, 0)?;
    field32(io, reg, B_BE_PWR_REF_CTRL_CCK, 0)
}

/// `rtw89_mac_cfg_ppdu_status_be`.
fn report_status<I: AxIo + ?Sized>(io: &mut I, phy: Phy, on: bool) -> Result<(), AxError> {
    let reg = mac(phy, R_BE_PPDU_STAT);
    if !on {
        return clear32(io, reg, B_BE_PPDU_STAT_RPT_EN);
    }
    field32(io, R_BE_HW_PPDU_STATUS, B_BE_FWD_PPDU_STAT_MASK, 3)?;
    io.write32(
        reg,
        B_BE_PPDU_STAT_RPT_EN
            | B_BE_APP_RX_CNT_RPT
            | B_BE_APP_PLCP_HDR_RPT
            | B_BE_PPDU_STAT_RPT_CRC32
            | B_BE_PPDU_STAT_RPT_DMA,
    )
}

/// `rtw89_mac_stop_sch_tx_v2(RTW89_SCH_TX_SEL_ALL)`: no queue of `phy`'s
/// band may send. Returns which could.
pub(super) fn stop_queues<I: AxIo + ?Sized>(io: &mut I, phy: Phy) -> Result<u32, AxError> {
    let reg = mac(phy, R_BE_CTN_DRV_TXEN);
    let open = io.read32(reg)?;
    clear32(io, reg, B_BE_CTN_TXEN_ALL_MASK)?;
    Ok(open)
}

/// `rtw89_mac_resume_sch_tx_v2`.
pub(super) fn resume_queues<I: AxIo + ?Sized>(
    io: &mut I,
    phy: Phy,
    open: u32,
) -> Result<(), AxError> {
    let reg = mac(phy, R_BE_CTN_DRV_TXEN);
    field32(
        io,
        reg,
        B_BE_CTN_TXEN_ALL_MASK,
        (open & B_BE_CTN_TXEN_ALL_MASK) >> B_BE_CTN_TXEN_ALL_MASK.trailing_zeros(),
    )
}

/// `rtw8922a_dfs_en`.
fn radar_detection<I: AxIo + ?Sized>(io: &mut I, phy: Phy, on: bool) -> Result<(), AxError> {
    for reg in [0x2800, 0x2900] {
        own(io, phy, reg, 1 << 1, u32::from(on))?;
    }
    Ok(())
}

/// `rtw8922a_tssi_cont_en_phyidx`.
fn power_tracking<I: AxIo + ?Sized>(
    io: &mut I,
    radio: &Radio,
    phy: Phy,
    on: bool,
) -> Result<(), AxError> {
    for path in radio.each_path(phy) {
        let reg = [R_TSSI_PWR_P0, R_TSSI_PWR_P1][path as usize];
        bb(io, reg, B_TSSI_CONT_EN, u32::from(!on))?;
    }
    Ok(())
}

/// `rtw8922a_adc_en`.
fn converters<I: AxIo + ?Sized>(
    io: &mut I,
    radio: &Radio,
    phy: Phy,
    on: bool,
) -> Result<(), AxError> {
    for path in radio.each_path(phy) {
        let off = phy::read_bb(io, R_ADC_FIFO_V1, B_ADC_FIFO_EN_V1)?;
        let bit = 1 << path as u32;
        let off = if on { off & !bit } else { off | bit };
        bb(io, R_ADC_FIFO_V1, B_ADC_FIFO_EN_V1, off)?;
    }
    Ok(())
}

/// `rtw8922a_hal_reset(enter = true)`: `phy` is held in reset. Returns the
/// queues [`release`] opens again.
pub(super) fn hold<I: AxIo + ?Sized>(io: &mut I, radio: &Radio, phy: Phy) -> Result<u32, AxError> {
    let open = stop_queues(io, phy)?;
    report_status(io, phy, false)?;
    radar_detection(io, phy, false)?;
    power_tracking(io, radio, phy, false)?;
    converters(io, radio, phy, false)?;
    io.delay_us(40);
    own(io, phy, R_RXCCA_BE1, B_RXCCA_BE1_DIS, 1)?;
    own(io, phy, R_PD_CTRL, B_PD_HIT_DIS, 1)?;
    io.delay_us(1);
    own(io, phy, R_RSTB_ASYNC, B_RSTB_ASYNC_ALL, 0)?;
    Ok(open)
}

/// `rtw8922a_hal_reset(enter = false)`.
pub(super) fn release<I: AxIo + ?Sized>(
    io: &mut I,
    radio: &Radio,
    phy: Phy,
    band: HwBand,
    open: u32,
) -> Result<(), AxError> {
    report_status(io, phy, true)?;
    converters(io, radio, phy, true)?;
    radar_detection(io, phy, true)?;
    power_tracking(io, radio, phy, true)?;
    own(io, phy, R_RSTB_ASYNC, B_RSTB_ASYNC_ALL, 1)?;
    if band == HwBand::G2 {
        own(io, phy, R_RXCCA_BE1, B_RXCCA_BE1_DIS, 0)?;
    }
    own(io, phy, R_PD_CTRL, B_PD_HIT_DIS, 0)?;
    resume_queues(io, phy, open)
}

/// `rtw8922a_tssi_reset`.
pub(super) fn reset_power_tracking<I: AxIo + ?Sized>(
    io: &mut I,
    radio: &Radio,
    phy: Phy,
) -> Result<(), AxError> {
    for path in radio.each_path(phy) {
        let (reg, mask) = match path {
            Phy::Zero => (R_TXPWR_RSTA, B_TXPWR_RSTA),
            Phy::One => (R_TXPWR_RSTB, B_TXPWR_RSTB),
        };
        bb(io, reg, mask, 0)?;
        bb(io, reg, mask, 1)?;
    }
    Ok(())
}

/// `rtw8922a_bb_cfg_txrx_path`: both PHYs send and receive two streams on
/// both antennas.
fn antenna_paths<I: AxIo + ?Sized>(io: &mut I, radio: &Radio, band: HwBand) -> Result<(), AxError> {
    /// `rtw8922a_ctrl_tx_path_tmac`'s `path_com_cr` for `RF_PATH_AB`.
    const BOTH_ANTENNAS: [(u32, u32); 7] = [
        (0x1_1A00, 0x21C8_6900),
        (0x1_1A04, 0x00E4_E433),
        (0x1_1A08, 0x3939_0CC9),
        (0x1_1A0C, 0x4E43_3240),
        (0x1_1A10, 0x90CC_900E),
        (0x1_1A14, 0x0024_0393),
        (0x1_1A18, 0x201C_8600),
    ];
    let open = [hold(io, radio, Phy::Zero)?, hold(io, radio, Phy::One)?];
    for phy in PHYS {
        own(io, phy, R_MAC_SEL, B_MAC_SEL, 0)?;
        for (reg, value) in BOTH_ANTENNAS {
            io.write32(mac(phy, reg), value)?;
        }
        // Zero first, or the energy detector misreports.
        own(io, phy, R_ANT_CHBW, B_ANT_RX_SG0, 0)?;
        own(io, phy, R_ANT_CHBW, B_ANT_RX_SG0, 3)?;
        own(io, phy, R_FC0INV_SBW, B_RX_1RCCA, 3)?;
        two_streams(io, phy)?;
        reset_power_tracking(io, radio, phy)?;
        two_streams(io, phy)?;
    }
    for phy in PHYS {
        release(io, radio, phy, band, open[phy as usize])?;
    }
    Ok(())
}

/// `rtw8922a_cfg_rx_nss_limit(2)`.
fn two_streams<I: AxIo + ?Sized>(io: &mut I, phy: Phy) -> Result<(), AxError> {
    for (reg, mask, value) in [
        (R_BRK_R, B_HTMCS_LMT, 1),
        (R_BRK_R, B_VHTMCS_LMT, 1),
        (R_BRK_HE, B_N_USR_MAX, HE_N_USER_MAX_8922A),
        (R_BRK_HE, B_NSS_MAX, 1),
        (R_BRK_HE, B_TB_NSS_MAX, 1),
        (R_BRK_EHT, B_RXEHT_NSS_MAX, 1),
        (R_BRK_RXEHT, B_RXEHTTB_NSS_MAX, 1),
        (R_BRK_RXEHT, B_RXEHT_N_USER_MAX, HE_N_USER_MAX_8922A),
    ] {
        own(io, phy, reg, mask, value)?;
    }
    Ok(())
}

/// `rtw89_core_start` after `rtw89_phy_dm_init`, up to its late
/// calibration: status and PHY reports on, and the thresholds above which a
/// frame is sent behind RTS. The energy-detection mode does nothing on this
/// chip.
pub fn start_reports<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    for phy in PHYS {
        report_status(io, phy, true)?;
    }
    for phy in PHYS {
        let reg = mac(phy, R_BE_RCR);
        field32(io, reg, B_BE_PHY_RPT_SZ_MASK, MAC_AX_PHY_RPT_SIZE_8)?;
        field32(io, reg, B_BE_HDR_CNV_SZ_MASK, MAC_AX_HDR_CNV_SIZE_0)?;
        field32(
            io,
            mac(phy, R_BE_DRV_INFO_OPTION),
            B_BE_DRV_INFO_PHYRPT_EN,
            1,
        )?;
    }
    for phy in PHYS {
        let reg = mac(phy, R_BE_AGG_LEN_HT_0);
        field16(io, reg, B_BE_RTS_TXTIME_TH_MASK as u16, 88 >> 5)?;
        field16(io, reg, B_BE_RTS_LEN_TH_MASK as u16, 4080 >> 4)?;
    }
    Ok(())
}
