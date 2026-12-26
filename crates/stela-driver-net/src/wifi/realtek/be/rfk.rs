// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! RTL8922AE radio calibration, from `rtw8922a_rfk.c`, `rtw8922a.c`,
//! `phy.c` and `fw.c`: the chip's firmware runs every calibration, so the
//! driver picks the results' table, says which channel is in use and asks
//! for each in turn, waiting for its report. The commands are those the
//! firmware features of version 0.35.80 name (`RFK_PRE_NOTIFY_V2`,
//! `RFK_PRE_NOTIFY_MCC_V0`).
//!
//! As in Linux, a calibration that fails or never reports is counted and
//! the next one runs: the radio works uncalibrated, only worse.
use super::dm::{Mode, Radio, resume_queues, stop_queues};
use super::efuse::Rf;
use super::phy::{self, PHYS, Phy, bb, read_bb, read_rf, write_rf};
use super::regs::*;
use crate::wifi::realtek::ax::{
    chan::{Chan, HwBand, Subband},
    elements,
    h2c::H2c,
    io::{AxError, AxIo},
};
use alloc::{boxed::Box, vec::Vec};

/// `struct rtw89_c2h_rfk_report`'s body.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Report {
    pub state: u8,
    pub version: u8,
}

/// The command queue, with the reports calibrations end in.
pub trait Calibrator<I: AxIo + ?Sized> {
    /// Send a command that nothing answers.
    fn tell(&mut self, io: &mut I, packet: (u8, Vec<u8>)) -> Result<(), AxError>;
    /// Send a command and wait up to `budget_us` for a report that arrives
    /// after it; `None` when none does.
    fn ask(
        &mut self,
        io: &mut I,
        packet: (u8, Vec<u8>),
        budget_us: u64,
    ) -> Result<Option<Report>, AxError>;
}

/// What became of the calibrations asked for.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Outcome {
    pub done: u16,
    /// Reported another state than `RTW89_RFK_STATE_OK`.
    pub failed: u16,
    /// Never reported.
    pub silent: u16,
    /// The function code of the first that did not end well.
    pub first: Option<u8>,
}

/// `enum rfk_offload_h2c_func`.
const TSSI: u8 = 0;
const IQK: u8 = 1;
const DPK: u8 = 3;
const TXGAPK: u8 = 4;
const DACK: u8 = 5;
const RXDCK: u8 = 6;
const PRE_NOTIFY: u8 = 8;
/// `RF_AB`.
const BOTH_PATHS: u8 = 3;
/// `RTW89_CHANNEL_WIDTH_20`.
const WIDTH_20: u8 = 0;
/// `NUM_OF_RTW89_FW_RFK_TBL`.
const TABLES: usize = 3;
/// `DELTA_SWINGIDX_SIZE`.
const SWINGS: usize = 30;

/// `enum rtw89_tssi_mode`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tracking {
    Normal = 0,
    Scan = 1,
}

/// `rtw8922a_chan_to_rf18_val` at 20 MHz.
pub(super) fn rf18(chan: &Chan) -> u32 {
    let band = if chan.band == HwBand::G5 {
        CFGCH_BAND1_5G << RR_CFGCH_BAND1.trailing_zeros()
            | CFGCH_BAND0_5G << RR_CFGCH_BAND0.trailing_zeros()
    } else {
        0
    };
    u32::from(chan.channel) << RR_CFGCH_CH.trailing_zeros() & RR_CFGCH_CH | band
}

/// `rtw8922a_rfk_mlo_ctrl`: the synthesizers the mode needs, then both
/// paths' calibration results from the table of `chan`, always the first
/// ([`Radio::calibrated`]).
pub(super) fn share_radio<I: AxIo + ?Sized>(
    io: &mut I,
    radio: &mut Radio,
    chan: &Chan,
) -> Result<(), AxError> {
    phy::synthesizers(io, radio.cut, [true, radio.mode == Mode::Split])?;
    radio.calibrated = Some(*chan);
    for (path, select, lookup) in [
        (Phy::Zero, R_COEF_SEL, R_CFIR_LUT),
        (Phy::One, R_COEF_SEL_C1, R_CFIR_LUT_C1),
    ] {
        bb(io, select, B_COEF_SEL_EN, 1)?;
        bb(io, select, B_COEF_SEL_IQC_V1, 0)?;
        bb(io, select, B_COEF_SEL_MDPD_V1, 0)?;
        write_rf(io, path, RR_MODOPT, RR_TXG_SEL, 4)?;
        for (bit, mask) in [(1, B_CFIR_LUT_G3), (2, B_CFIR_LUT_G5)] {
            let selected = read_bb(io, select, bit)?;
            bb(io, lookup, mask, selected)?;
        }
    }
    Ok(())
}

fn words(values: impl IntoIterator<Item = u32>) -> Vec<u8> {
    values.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// `struct rtw89_fw_h2c_rfk_pre_info_v2`.
fn pre_notify(radio: &Radio, phy: Phy) -> Vec<u8> {
    let (ch, band) = radio
        .calibrated
        .map_or((0, 0), |c| (u32::from(c.channel), c.band as u32));
    let table = |value| [value, 0, 0, value, 0, 0];
    let split = u32::from(radio.mode == Mode::Split);
    words(
        table(ch)
            .into_iter()
            .chain(table(band))
            .chain([radio.mode as u32, ch, ch, band, band, phy as u32, split])
            .chain([u32::from(WIDTH_20); 2]),
    )
}

/// `struct rtw89_fw_h2c_rfk_pre_info_mcc_v0`.
fn channels(radio: &Radio) -> Vec<u8> {
    let rf18 = radio.calibrated.as_ref().map_or(0, rf18);
    let mut values = [0; 2 * TABLES + 3];
    values[..2].fill(rf18);
    values[2 * TABLES..][..2].fill(rf18);
    values[2 * TABLES + 2] = radio.mode as u32;
    words(values)
}

const BAD: AxError =
    AxError::FirmwareFile("rtw89/rtw8922a_fw-4.bin has no usable power tracking table");

/// The firmware file's `txpwr_trk` element: how far each thermal step moves
/// the TX power, by path, direction and part of the band.
pub struct Swings {
    /// `[path][up][part]`, part 0 being 2.4 GHz and 1-3 the 5 GHz ones.
    rows: [[[[i8; SWINGS]; 4]; 2]; 2],
}

impl Swings {
    /// `rtw89_fw_elm_txpwr_trk` of the element meant for chip `aid`.
    pub fn read(file: &[u8], aid: u16) -> Result<Box<Self>, AxError> {
        const ID: u32 = RTW89_FW_ELEMENT_ID_TXPWR_TRK;
        let mut found = None;
        elements::walk(file, &mut |element| {
            if element.id == ID && (element.aid == 0 || element.aid == aid) {
                found = Some(element);
            }
        })
        .map_err(|_| BAD)?;
        let element = found.ok_or(BAD)?;
        let [a, b, c, d, ..] = element.head;
        Self::of(u32::from_le_bytes([a, b, c, d]), element.contents)
    }

    /// The rows of the types whose bits `present` has, in that order.
    pub(super) fn of(present: u32, mut rest: &[u8]) -> Result<Box<Self>, AxError> {
        /// The types before those of CCK, which this chip has none of.
        const TYPES: u32 = 12;
        let mut rows = [[[[0; SWINGS]; 4]; 2]; 2];
        for kind in (0..TYPES).filter(|kind| present & 1 << kind != 0) {
            // 6 GHz, 5 GHz, 2.4 GHz; in each B down, B up, A down, A up.
            let (parts, first) = match kind / 4 {
                0 => (4, None),
                1 => (3, Some(1)),
                _ => (1, Some(0)),
            };
            let (path, up) = (usize::from(kind % 4 < 2), (kind % 2) as usize);
            for part in 0..parts {
                let (row, after) = rest.split_at_checked(SWINGS).ok_or(BAD)?;
                rest = after;
                if let Some(first) = first {
                    for (to, &from) in rows[path][up][first + part].iter_mut().zip(row) {
                        *to = from as i8;
                    }
                }
            }
        }
        // The eight this driver uses.
        if present >> 4 & 0xFF != 0xFF {
            return Err(BAD);
        }
        Ok(Box::new(Self { rows }))
    }

    /// `rtw89_phy_rfk_tssi_fill_fwcmd_tmeter_tbl`'s `ftable` for one path.
    pub(super) fn table(&self, path: usize, part: usize) -> [u8; 128] {
        let [down, up] = [&self.rows[path][0][part], &self.rows[path][1][part]];
        let mut steps = [0_i8; 128];
        for (i, step) in steps[..64].iter_mut().enumerate() {
            *step = up[i.min(SWINGS - 1)];
        }
        for (i, step) in steps[64..].iter_mut().rev().enumerate() {
            *step = down[(i + 1).min(SWINGS - 1)].wrapping_neg();
        }
        let mut table = [0; 128];
        for (to, from) in table.chunks_exact_mut(4).zip(steps.chunks_exact(4)) {
            for (to, from) in to.iter_mut().zip(from.iter().rev()) {
                *to = *from as u8;
            }
        }
        table
    }
}

/// `phy_tssi_get_cck_group`.
fn cck_group(channel: u8) -> usize {
    match channel {
        3..=5 => 1,
        6..=8 => 2,
        9..=11 => 3,
        12..=13 => 4,
        14 => 5,
        _ => 0,
    }
}

/// `phy_tssi_get_ofdm_group` of a 20 MHz channel; the groups between two
/// others are only wider channels' centres.
fn ofdm_group(channel: u8) -> usize {
    match channel {
        3..=5 => 1,
        6..=8 => 2,
        9..=11 => 3,
        12..=14 => 4,
        36..=40 => 5,
        44..=48 => 6,
        52..=56 => 7,
        60..=64 => 8,
        100..=104 => 9,
        108..=112 => 10,
        116..=120 => 11,
        124..=128 => 12,
        132..=136 => 13,
        140..=144 => 14,
        149..=153 => 15,
        157..=161 => 16,
        165..=169 => 17,
        173..=177 => 18,
        _ => 0,
    }
}

/// `struct rtw89_h2c_rf_tssi`. This chip has no TSSI trims
/// (`rtw8922a_phycap_parsing` reads none), so those stay zero.
fn power_tracking(
    phy: Phy,
    cut: u8,
    chan: &Chan,
    mode: Tracking,
    rf: &Rf,
    swings: &Swings,
) -> Vec<u8> {
    const SIZE: usize = 8 + 16 * 2 + 2 + 2 * 128 + 2;
    let pair = |f: &dyn Fn(usize) -> i8| [f(0) as u8, f(1) as u8];
    let cck = pair(&|path| rf.tssi[path].cck[cck_group(chan.channel)]);
    let ofdm = pair(&|path| rf.tssi[path].mcs[ofdm_group(chan.channel)]);
    let mut out = Vec::with_capacity(SIZE);
    out.extend_from_slice(&(SIZE as u16).to_le_bytes());
    out.extend_from_slice(&[
        phy as u8,
        chan.channel,
        WIDTH_20,
        chan.band as u8,
        1, // hwtx_en
        cut,
    ]);
    // cck_de, then 20M, 40M and the efuse's; ofdm_de, 20M to 320M and the
    // efuse's; the four differences and the trim.
    for value in [[0; 2], cck, cck, cck]
        .into_iter()
        .chain([[0; 2], ofdm, ofdm, ofdm, ofdm, ofdm, ofdm])
        .chain([[0; 2]; 5])
    {
        out.extend_from_slice(&value);
    }
    let measured = |path: usize| Some(rf.tssi[path].thermal).filter(|&t| t != 0xFF);
    out.extend((0..2).map(|path| measured(path).unwrap_or(0x38)));
    let part = match chan.subband {
        Subband::G2 => 0,
        Subband::G5Band1 => 1,
        Subband::G5Band3 => 2,
        Subband::G5Band4 => 3,
    };
    for path in 0..2 {
        match measured(path) {
            Some(_) => out.extend_from_slice(&swings.table(path, part)),
            None => out.extend_from_slice(&[0; 128]),
        }
    }
    out.extend_from_slice(&[mode as u8, rf.rfe_type]);
    out
}

/// The calibrations, sent through one queue.
pub struct Run<'a, I: AxIo + ?Sized> {
    pub io: &'a mut I,
    pub link: &'a mut dyn Calibrator<I>,
    pub h2c: &'a mut H2c,
    pub radio: &'a Radio,
    pub outcome: &'a mut Outcome,
}

impl<I: AxIo + ?Sized> Run<'_, I> {
    /// `rtw89_phy_rfk_report_prep`, the command, `rtw89_phy_rfk_report_wait`.
    fn ask(&mut self, func: u8, payload: &[u8], ms: u64) -> Result<bool, AxError> {
        let packet = self.h2c.calibration(func, payload);
        let ended = match self.link.ask(self.io, packet, ms * 1_000)? {
            Some(Report { state: 1, .. }) => {
                self.outcome.done = self.outcome.done.saturating_add(1);
                return Ok(true);
            }
            Some(_) => &mut self.outcome.failed,
            None => &mut self.outcome.silent,
        };
        *ended = ended.saturating_add(1);
        self.outcome.first.get_or_insert(func);
        Ok(false)
    }

    /// `rtw89_phy_rfk_pre_ntfy_and_wait`: the table of channels follows only
    /// a report that it was taken.
    fn pre_notify(&mut self, phy: Phy) -> Result<(), AxError> {
        if self.ask(PRE_NOTIFY, &pre_notify(self.radio, phy), 5)? {
            let packet = self.h2c.calibration_channels(&channels(self.radio));
            self.link.tell(self.io, packet)?;
        }
        Ok(())
    }

    /// `rtw8922a_rfk_init_late`, once per start.
    pub fn late(&mut self, chan: &Chan) -> Result<(), AxError> {
        for phy in PHYS {
            self.pre_notify(phy)?;
            self.ask(DACK, &[3, phy as u8, 0], 58)?;
            self.rx_offset(phy, chan, false, 128)?;
        }
        Ok(())
    }

    fn rx_offset(&mut self, phy: Phy, chan: &Chan, moved: bool, ms: u64) -> Result<(), AxError> {
        let payload = [
            9,
            phy as u8,
            0,
            BOTH_PATHS,
            chan.band as u8,
            WIDTH_20,
            chan.channel,
            0,
            u8::from(moved),
        ];
        self.ask(RXDCK, &payload, ms).map(|_| ())
    }

    /// `rtw8922a_rfk_band_changed`.
    pub fn band_changed(
        &mut self,
        phy: Phy,
        chan: &Chan,
        rf: &Rf,
        swings: &Swings,
    ) -> Result<(), AxError> {
        let payload = power_tracking(phy, self.radio.cut, chan, Tracking::Scan, rf, swings);
        self.ask(TSSI, &payload, 6).map(|_| ())
    }

    /// `rtw8922a_rfk_channel` for the first PHY, before a network is
    /// joined, with nothing sent meanwhile.
    pub fn channel(&mut self, chan: &Chan, rf: &Rf, swings: &Swings) -> Result<(), AxError> {
        let phy = Phy::Zero;
        let cut = self.radio.cut;
        let open = stop_queues(self.io, phy)?;
        self.wait_receiving()?;
        self.pre_notify(phy)?;
        let (band, ch) = (chan.band as u8, chan.channel);
        let gain = [8, 2, phy as u8, BOTH_PATHS, band, WIDTH_20, ch, cut];
        self.ask(TXGAPK, &gain, 54)?;
        let [a, b] = self.radio.paths(phy).map(u8::from);
        let balance = [8, 0, phy as u8, a | b << 1, band, WIDTH_20, ch, cut];
        self.ask(IQK, &balance, 84)?;
        let tracking = power_tracking(phy, cut, chan, Tracking::Normal, rf, swings);
        self.ask(TSSI, &tracking, 20)?;
        let distortion = [8, phy as u8, 1, BOTH_PATHS, band, WIDTH_20, ch, 0];
        self.ask(DPK, &distortion, 34)?;
        self.rx_offset(phy, chan, true, 32)?;
        resume_queues(self.io, phy, open)
    }

    /// `_wait_rx_mode(RF_AB)`: up to 5 ms for each path to stop sending,
    /// which Linux only notes when it does not.
    fn wait_receiving(&mut self) -> Result<(), AxError> {
        for path in PHYS {
            let deadline = self.io.now_us()?.saturating_add(5_000);
            while (read_rf(self.io, path, 0)? & RR_MOD_MASK) >> RR_MOD_MASK.trailing_zeros() == 2
                && self.io.now_us()? < deadline
            {
                self.io.delay_us(2);
            }
        }
        Ok(())
    }
}
