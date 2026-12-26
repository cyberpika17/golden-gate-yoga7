// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2023  Realtek Corporation
//! RTL8922AE channel switch: `rtw89_set_channel` (`core.c`) with the
//! `rtw8922a.c` and `rtw8922a_rfk.c` steps it calls, for one 20 MHz 2.4 or
//! 5 GHz channel, the only ones Stela uses. Both antennas serve the first
//! PHY ([`Mode::Joined`]), as Linux has them once an interface has a
//! channel, and the idle second PHY follows it.
use super::dm::{self, Mode, Radio, mac};
use super::efuse::Rf;
use super::phy::{self, Gain, PHYS, Phy, bb, own, read_rf, write_rf};
use super::regs::*;
use super::rfk::{self, Calibrator, Outcome, Swings};
use super::{CHIP_CAV, txpwr};
use crate::wifi::realtek::ax::{
    chan::{Chan, HwBand},
    channel::{ChannelError, TxPower},
    h2c::H2c,
    io::{AxError, AxIo, field32},
};

/// A register and its field.
type Cell = (u32, u32);
/// From path A's gain registers to path B's.
const PATH_B: u32 = 0x400;

/// `bb_gain_lna`: 2.4 GHz's cell on path A, then 5 GHz's.
const LNA: [[Cell; 2]; 7] = [
    [(0x409C, 0x0000_FF00), (0x406C, 0x0000_00FF)],
    [(0x409C, 0xFF00_0000), (0x406C, 0x00FF_0000)],
    [(0x40A0, 0x0000_FF00), (0x4070, 0x0000_00FF)],
    [(0x40A0, 0xFF00_0000), (0x4070, 0x00FF_0000)],
    [(0x40A4, 0x0000_FF00), (0x4074, 0x0000_00FF)],
    [(0x40A4, 0xFF00_0000), (0x4074, 0x00FF_0000)],
    [(0x40A8, 0x0000_FF00), (0x4078, 0x0000_00FF)],
];
/// `bb_gain_tia`.
const TIA: [[Cell; 2]; 2] = [
    [(0x4054, 0x07FC_0000), (0x4054, 0x0000_01FF)],
    [(0x4058, 0x0000_01FF), (0x4054, 0x0003_FE00)],
];
/// `bb_op1db_lna`.
const LNA_OP1DB: [[Cell; 2]; 7] = [
    [(0x40AC, 0x0000_FF00), (0x4078, 0xFF00_0000)],
    [(0x40AC, 0x00FF_0000), (0x407C, 0x0000_00FF)],
    [(0x40AC, 0xFF00_0000), (0x407C, 0x0000_FF00)],
    [(0x40B0, 0x0000_00FF), (0x407C, 0x00FF_0000)],
    [(0x40B0, 0x0000_FF00), (0x407C, 0xFF00_0000)],
    [(0x40B0, 0x00FF_0000), (0x4080, 0x0000_00FF)],
    [(0x40B0, 0xFF00_0000), (0x4080, 0x0000_FF00)],
];
/// `bb_op1db_tia_lna`.
const TIA_LNA_OP1DB: [[Cell; 2]; 8] = [
    [(0x40B4, 0x00FF_0000), (0x4080, 0xFF00_0000)],
    [(0x40B4, 0xFF00_0000), (0x4084, 0x0000_00FF)],
    [(0x40B8, 0x0000_00FF), (0x4084, 0x0000_FF00)],
    [(0x40B8, 0x0000_FF00), (0x4084, 0x00FF_0000)],
    [(0x40B8, 0x00FF_0000), (0x4084, 0xFF00_0000)],
    [(0x40B8, 0xFF00_0000), (0x4088, 0x0000_00FF)],
    [(0x40BC, 0x0000_00FF), (0x4088, 0x0000_FF00)],
    [(0x40BC, 0x0000_FF00), (0x4088, 0x00FF_0000)],
];
/// `rpl_comp_bw160`.
const RPL_160: [Cell; 8] = [
    (0x41E8, 0x0000_FF00),
    (0x41E8, 0x00FF_0000),
    (0x41E8, 0xFF00_0000),
    (0x41EC, 0x0000_00FF),
    (0x41EC, 0x0000_FF00),
    (0x41EC, 0x00FF_0000),
    (0x41EC, 0xFF00_0000),
    (0x41F0, 0x0000_00FF),
];
/// `rpl_comp_bw80`.
const RPL_80: [Cell; 4] = [
    (0x41F4, 0x0000_00FF),
    (0x41F4, 0x0000_FF00),
    (0x41F4, 0x00FF_0000),
    (0x41F4, 0xFF00_0000),
];
/// `rpl_comp_bw40`.
const RPL_40: [Cell; 2] = [(0x41F0, 0x00FF_0000), (0x41F0, 0xFF00_0000)];
/// `rpl_comp_bw20`.
const RPL_20: [Cell; 1] = [(0x41F0, 0x0000_FF00)];
/// `rtw8922a_sco_barker_threshold`, by channel.
const BARKER: [u32; 14] = [
    0x1_FE4F, 0x1_FF5E, 0x2_006C, 0x2_017B, 0x2_028A, 0x2_0399, 0x2_04A8, 0x2_05B6, 0x2_06C5,
    0x2_07D4, 0x2_08E3, 0x2_09F2, 0x2_0B00, 0x2_0D8A,
];
/// `rtw8922a_sco_cck_threshold`, by channel.
const CCK: [u32; 14] = [
    0x2_BDAC, 0x2_BF21, 0x2_C095, 0x2_C209, 0x2_C37E, 0x2_C4F2, 0x2_C666, 0x2_C7DB, 0x2_C94F,
    0x2_CAC3, 0x2_CC38, 0x2_CDAC, 0x2_CF21, 0x2_D29E,
];
/// `rtw8922a_set_cck_parameters`: the CCK filter of channel 14 and of the
/// others.
const CCK_FILTER: [(u32, u32, [u32; 2]); 8] = [
    (R_PCOEFF01, B_PCOEFF01, [0x003B_13FF, 0x003A_63CA]),
    (R_PCOEFF23, B_PCOEFF23, [0x001C_42DE, 0x002A_833F]),
    (R_PCOEFF45, B_PCOEFF45, [0x00FD_B0AD, 0x0014_91F8]),
    (R_PCOEFF67, B_PCOEFF67, [0x00F6_0F6E, 0x0003_C0B0]),
    (R_PCOEFF89, B_PCOEFF89, [0x00FD_8F92, 0x00FC_CFF1]),
    (R_PCOEFFAB, B_PCOEFFAB, [0x0002_D011, 0x00FC_CFC3]),
    (R_PCOEFFCD, B_PCOEFFCD, [0x0001_C02C, 0x00FE_BFDC]),
    (R_PCOEFFEF, B_PCOEFFEF, [0x00FF_F00A, 0x00FF_DFF7]),
];
/// `rtw8922a_digital_pwr_comp_2g_s0_val`, `_2g_s1_val` and `_val` for two
/// streams.
const POWER_COMPENSATION: [[u32; 22]; 3] = [
    [
        0x012C_0064,
        0x04B0_0258,
        0x0043_2710,
        0x0190_00A7,
        0x0640_0320,
        0x0D05_091D,
        0x14D5_0FA0,
        0x0000_0000,
        0x0101_0100,
        0x0000_0101,
        0x0100_0000,
        0x0101_0101,
        0x0101_0000,
        0x0202_0202,
        0x0000_0404,
        0x0302_0101,
        0x0404_0303,
        0x0201_0000,
        0x0303_0303,
        0x0000_0505,
        0x0303_0201,
        0x0505_0303,
    ],
    [
        0x012C_0064,
        0x04B0_0258,
        0x0043_2710,
        0x0190_00A7,
        0x0640_0320,
        0x0D05_091D,
        0x14D5_0FA0,
        0x0000_0000,
        0x0101_0100,
        0x0000_0101,
        0x0101_0000,
        0x0202_0201,
        0x0201_0100,
        0x0303_0202,
        0x0100_0404,
        0x0403_0201,
        0x0505_0404,
        0x0101_0100,
        0x0403_0303,
        0x0100_0505,
        0x0303_0101,
        0x0505_0404,
    ],
    [
        0x012C_0096,
        0x044C_02BC,
        0x0032_2710,
        0x015E_0096,
        0x03C8_028A,
        0x0BB8_0708,
        0x1770_1194,
        0x0403_0201,
        0x0505_0505,
        0x0100_0505,
        0x0706_0504,
        0x0909_0908,
        0x0907_0400,
        0x0E0D_0C0B,
        0x0300_0E0E,
        0x0D0B_0907,
        0x1010_100F,
        0x0B08_0500,
        0x1512_100D,
        0x0500_1515,
        0x100D_0B08,
        0x1515_1512,
    ],
];

/// What a switch reads.
#[derive(Clone, Copy)]
pub struct Inputs<'a> {
    pub gain: &'a Gain,
    pub rf: &'a Rf,
    pub swings: &'a Swings,
    pub power: TxPower<'a>,
}

fn at(step: &'static str) -> impl Fn(AxError) -> ChannelError {
    move |error| ChannelError { step, error }
}

/// `rtw89_set_channel`. `previous` is the band of the last channel set, and
/// `None` before the first: on another band power tracking starts again from
/// its scan values. A failure leaves the PHY held, for the caller to power
/// the chip off.
#[allow(clippy::too_many_arguments)] // The driver's own parts, borrowed one by one.
pub fn set_channel<I: AxIo + ?Sized>(
    io: &mut I,
    link: &mut dyn Calibrator<I>,
    h2c: &mut H2c,
    radio: &mut Radio,
    outcome: &mut Outcome,
    previous: Option<HwBand>,
    chan: &Chan,
    inputs: &Inputs<'_>,
) -> Result<(), ChannelError> {
    let switching = at("set channel");
    Chan::new20(chan.band, chan.channel).map_err(&switching)?;
    // rtw89_entity_recalc.
    radio.mode = Mode::Joined;
    for phy in PHYS {
        prepare(io, radio, phy).map_err(&switching)?;
        let open = dm::hold(io, radio, phy).map_err(&switching)?;
        set_mac(io, phy, chan.band).map_err(&switching)?;
        set_baseband(io, radio, phy, chan, inputs).map_err(&switching)?;
        set_radio(io, radio, phy, chan).map_err(&switching)?;
        txpwr::set(io, radio.cut, phy, chan, inputs.power).map_err(at("tx power"))?;
        dm::release(io, radio, phy, chan.band, open).map_err(&switching)?;
        compensate(io, chan.band).map_err(&switching)?;
        dm::share_baseband(io, radio.mode).map_err(&switching)?;
        rfk::share_radio(io, radio, chan).map_err(&switching)?;
        if previous != Some(chan.band) {
            rfk::Run {
                io,
                link,
                h2c,
                radio,
                outcome,
            }
            .band_changed(phy, chan, inputs.rf, inputs.swings)
            .map_err(&switching)?;
        }
    }
    Ok(())
}

/// `rtw8922a_pre_set_channel_bb`, then `rtw8922a_pre_set_channel_rf`: only
/// `phy`'s synthesizer runs while it is set.
fn prepare<I: AxIo + ?Sized>(io: &mut I, radio: &Radio, phy: Phy) -> Result<(), AxError> {
    bb(io, R_DBCC, B_DBCC_EN, 0)?;
    let steps: &[u32] = match phy {
        Phy::Zero => &[0x6180, 0xBBAB, 0xABA9, 0xEBA9, 0xEAA9],
        Phy::One => &[0xBBAB, 0xAFFF, 0xEFFF, 0xEEFF],
    };
    for &step in steps {
        bb(io, R_EMLSR, B_EMLSR_PARM, step)?;
    }
    phy::synthesizers(io, radio.cut, [phy == Phy::Zero, phy == Phy::One])?;
    io.delay_us(1_000);
    Ok(())
}

/// `rtw8922a_set_channel_mac`.
fn set_mac<I: AxIo + ?Sized>(io: &mut I, phy: Phy, band: HwBand) -> Result<(), AxError> {
    let width = mac(phy, R_BE_WMAC_RFMOD);
    let value = io.read8(width)? & !(B_BE_WMAC_RFMOD_MASK as u8);
    io.write8(width, value | BE_WMAC_RFMOD_20M as u8)?;
    // The primary 20 MHz is the first of its own channel.
    io.write32(
        mac(phy, R_BE_TX_SUB_BAND_VALUE),
        1 << B_BE_PRI20_BITMAP_MASK.trailing_zeros(),
    )?;
    let rates = mac(phy, R_BE_TXRATE_CHK);
    let no_cck = (B_BE_CHECK_CCK_EN | B_BE_RTS_LIMIT_IN_OFDM6) as u8;
    let cck = B_BE_BAND_MODE as u8;
    let value = io.read8(rates)? & !(no_cck | cck);
    io.write8(rates, value)?;
    let checks = if band == HwBand::G2 { cck } else { no_cck };
    io.write8(rates, value | checks)?;
    field32(
        io,
        mac(phy, R_BE_PREBKF_CFG_1),
        B_BE_SIFS_MACTXEN_T1_MASK,
        0x3F,
    )?;
    field32(
        io,
        mac(phy, R_BE_MUEDCA_EN),
        B_BE_SIFS_MACTXEN_TB_T1_MASK,
        0x3E,
    )
}

/// `rtw8922a_set_channel_bb`.
fn set_baseband<I: AxIo + ?Sized>(
    io: &mut I,
    radio: &Radio,
    phy: Phy,
    chan: &Chan,
    inputs: &Inputs<'_>,
) -> Result<(), AxError> {
    let cck = chan.band == HwBand::G2;
    // rtw8922a_ctrl_sco_cck, which refuses channel 14.
    if cck && chan.channel < 14 {
        let index = usize::from(chan.channel - 1);
        own(io, phy, R_BK_FC0INV, B_BK_FC0INV, BARKER[index])?;
        own(io, phy, R_CCK_FC0INV, B_CCK_FC0INV, CCK[index])?;
    }
    // rtw8922a_ctrl_ch.
    for path in PHYS {
        set_gain(io, phy, path, chan, inputs.gain)?;
    }
    for reg in [0x4160, 0x4560] {
        own(io, phy, reg, 1 << 26, u32::from(cck))?;
    }
    if inputs.rf.gain_valid {
        for path in PHYS {
            measured_gain(io, path, chan, &inputs.rf.gain[path as usize])?;
        }
    }
    own(io, phy, R_FC0, B_FC0, u32::from(chan.freq))?;
    own(io, phy, R_FC0INV_SBW, B_FC0_INV, u32::from(chan.sco()))?;
    if cck {
        for (reg, mask, [last, other]) in CCK_FILTER {
            let value = if chan.channel == 14 { last } else { other };
            own(io, phy, reg, mask, value)?;
        }
    }
    own(
        io,
        phy,
        R_MAC_PIN_SEL,
        B_CH_IDX_SEG0,
        u32::from(chan.chan_idx()),
    )?;
    let (on, off) = (u32::from(cck), u32::from(!cck));
    for (reg, mask, value) in [
        // rtw8922a_ctrl_bw.
        (R_ANT_CHBW, B_CHBW_BW, 0),
        (R_FC0INV_SBW, B_SMALLBW, 0),
        (R_ANT_CHBW, B_CHBW_PRICH, 0),
        (R_DAC_CLK, B_DAC_CLK, 1),
        (R_GAIN_MAP0, B_GAIN_MAP0_EN, 0),
        (R_GAIN_MAP1, B_GAIN_MAP1_EN, 0),
        (R_FC0, B_BW40_2XFFT, 0),
        // rtw8922a_ctrl_cck_en.
        (R_RXCCA_BE1, B_RXCCA_BE1_DIS, off),
        (R_UPD_CLK_ADC, B_ENABLE_CCK, on),
        (R_PD_ARBITER_OFF, B_PD_ARBITER_OFF, off),
        // rtw8922a_spur_elimination: this chip has none.
        (R_S0S1_CSI_WGT, B_S0S1_CSI_WGT_EN, 0),
        (0x41A0, 0x1000, 0),
        (0x41AC, 0x1000, 0),
        (0x45A0, 0x1000, 0),
        (0x45AC, 0x1000, 0),
        (R_RSTB_ASYNC, B_RSTB_ASYNC_ALL, 1),
    ] {
        own(io, phy, reg, mask, value)?;
    }
    dm::reset_power_tracking(io, radio, phy)
}

/// `rtw8922a_set_gain`: the gains `path`'s receiver has in `chan`'s part of
/// the band.
fn set_gain<I: AxIo + ?Sized>(
    io: &mut I,
    phy: Phy,
    path: Phy,
    chan: &Chan,
    gain: &Gain,
) -> Result<(), AxError> {
    let (part, index) = (chan.bb_gain_band(), path as usize);
    let offset = index as u32 * PATH_B;
    let mut set = |(reg, mask): Cell, value: i8| own(io, phy, reg + offset, mask, value as u32);
    // RTW89_BB_BW_20_40.
    let stage = &gain.stage[part][index][0];
    let column = usize::from(chan.band != HwBand::G2);
    let stages: [(&[[Cell; 2]], &[i8]); 4] = [
        (&LNA, &stage.lna),
        (&TIA, &stage.tia),
        (&LNA_OP1DB, &stage.lna_op1db),
        (&TIA_LNA_OP1DB, &stage.tia_lna_op1db),
    ];
    for (cells, values) in stages {
        for (cell, &value) in cells.iter().zip(values) {
            set(cell[column], value)?;
        }
    }
    let levels: [(&[Cell], &[i8]); 4] = [
        (&RPL_160, &gain.rpl_160[part][index]),
        (&RPL_80, &gain.rpl_80[part][index]),
        (&RPL_40, &gain.rpl_40[part][index]),
        (&RPL_20, &gain.rpl_20[part][index..=index]),
    ];
    for (cells, values) in levels {
        for (&cell, &value) in cells.iter().zip(values) {
            set(cell, value)?;
        }
    }
    Ok(())
}

/// `rtw8922a_set_rx_gain_normal`: the error of `path`'s gain, as measured
/// for its efuse.
fn measured_gain<I: AxIo + ?Sized>(
    io: &mut I,
    path: Phy,
    chan: &Chan,
    offsets: &[i8],
) -> Result<(), AxError> {
    if chan.band == HwBand::G2 {
        // RTW89_GAIN_OFFSET_2G_CCK, in quarters of a dB.
        let value = offsets[0].wrapping_neg();
        let fraction = u32::from(value as u8 & 3);
        let (bias, carry) = match fraction {
            0 => (0, 0),
            _ => ((4 - fraction) << 1, 1),
        };
        bb(io, R_MGAIN_BIAS, B_MGAIN_BIAS_BW20, bias)?;
        bb(io, R_MGAIN_BIAS, B_MGAIN_BIAS_BW40, bias)?;
        let whole = i32::from(value >> 2) + carry + 0xDC;
        bb(io, R_CCK_RPL_OFST, B_CCK_RPL_OFST, whole as u32)?;
    }
    let base = path as u32 * PATH_B;
    let value = i32::from(offsets[chan.ofdm_gain_offset()]);
    bb(io, base + 0x40C8, 0xFF00_0000, (value + 0xF8) as u32)?;
    // What does not fit one signed byte goes on in the next.
    let mut rest = value * -4;
    let [v1, v2, v3] = [(); 3].map(|()| {
        let part = rest.clamp(-128, 127);
        rest -= part;
        part as u32
    });
    for (reg, mask, value) in [
        (0x41E8, 0x0000_00FF, v1),
        (0x41F8, 0x0000_00FF, v2),
        (0x41F8, 0x0000_FF00, v3),
        (0x41F8, 0x00FF_0000, v1),
        (0x4208, 0x00FF_0000, v2),
        (0x4208, 0xFF00_0000, v3),
    ] {
        bb(io, base + reg, mask, value)?;
    }
    Ok(())
}

/// `rtw8922a_ctl_band_ch_bw`: the channel into both of each path's radio
/// halves. Linux only warns of a radio that reads as absent; here the switch
/// fails, as the channel would not be the one asked for.
fn set_radio<I: AxIo + ?Sized>(
    io: &mut I,
    radio: &Radio,
    phy: Phy,
    chan: &Chan,
) -> Result<(), AxError> {
    const HALVES: [u32; 2] = [RR_CFGCH, RR_CFGCH_V1];
    let mut held = [[0; 2]; 2];
    for (path, held) in PHYS.into_iter().zip(&mut held) {
        for (reg, held) in HALVES.into_iter().zip(held) {
            *held = read_rf(io, path, reg)?;
            if *held == RFREG_MASK {
                return Err(AxError::AllOnes { register: reg });
            }
        }
    }
    let drives = radio.paths(phy);
    for (path, held) in PHYS.into_iter().zip(held) {
        if !drives[path as usize] {
            continue;
        }
        for (reg, held) in HALVES.into_iter().zip(held) {
            let kept = held & !(RR_CFGCH_BAND1 | RR_CFGCH_BW_V2 | RR_CFGCH_BAND0 | RR_CFGCH_CH);
            write_rf(io, path, reg, RFREG_MASK, kept | rfk::rf18(chan))?;
            io.delay_us(100);
        }
    }
    if radio.cut == CHIP_CAV {
        let low = if chan.band == HwBand::G2 {
            0x0_C990
        } else {
            0x0_C190
        };
        for (reg, value) in [
            (RR_LUTWE, 0x8_0000),
            (RR_LUTWA, 3),
            (RR_LUTWD1, low),
            (RR_LUTWD0, 0xE_BE38),
            (RR_LUTWE, 0),
        ] {
            write_rf(io, Phy::Zero, reg, RFREG_MASK, value)?;
        }
    }
    Ok(())
}

/// `rtw8922a_digital_pwr_comp`.
fn compensate<I: AxIo + ?Sized>(io: &mut I, band: HwBand) -> Result<(), AxError> {
    let [low_a, low_b, high] = &POWER_COMPENSATION;
    let tables = if band == HwBand::G2 {
        [low_a, low_b]
    } else {
        [high, high]
    };
    for (first, table) in [R_BE_LTPC_T0_PATH0, R_BE_LTPC_T0_PATH1]
        .into_iter()
        .zip(tables)
    {
        for (reg, &value) in (first..).step_by(4).zip(table) {
            io.write32(phy::at(Phy::Zero, reg), value)?;
        }
    }
    Ok(())
}
