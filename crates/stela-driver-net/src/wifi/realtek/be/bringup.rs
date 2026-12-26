// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! RTL8922AE start-up, from power-on to a calibrated radio. [`start`] is
//! `rtw89_core_start` (`core.c`) through `rtw89_phy_init_rf_reg`, with the identity, efuse and
//! secure-boot reads of `rtw89_chip_info_setup` in the same power-on, as the
//! AX bring-up does it. The published firmware file has no
//! `rtw89_phy_init_bb_afe` sequence, and `rtw89_chip_reset_bb_rf` does
//! nothing for a BE chip. [`tune`] is the rest of `rtw89_core_start`: the
//! radio shared with Bluetooth, tuned and calibrated, on no channel yet.
//!
//! Nothing here has run on an RTL8922AE.
use super::dm::{self, Radio};
use super::efuse::{self, PHYCAP_ADDR, PHYCAP_SIZE, PHYSICAL_SIZE, Rf, Trims};
use super::fwdl::{self, Packets};
use super::phy::{self, Gain, Phy};
use super::regs::*;
use super::rfk::{self, Calibrator, Outcome, Report, Swings};
use super::{bb, coex, firmware, mac, pci, power};
use crate::wifi::realtek::ax::{
    Variant,
    bringup::BringUpError,
    c2h::{self, C2h},
    chan::{Chan, HwBand},
    command::{self, CommandError, H2cAck},
    elements::{self, PhyTables, Reg2, RfPath},
    h2c::H2c,
    io::{AxError, AxIo, clear32, poll_sample, set32},
    pci::{self as ring, Rings},
    rx::{self, RX_TYPE_C2H, RxBuffer},
};
use alloc::{boxed::Box, vec, vec::Vec};

/// `rtw89_fw_download`'s tries.
const DOWNLOAD_TRIES: usize = 5;
/// `RTW89_H2C_RF_PAGE_SIZE`.
const RF_PAGE_WORDS: usize = 500;

/// The command queue and its replies, as the start-up uses them.
pub trait Link<I: AxIo + ?Sized>: Packets<I> + Calibrator<I> {
    /// The PCIe pre-init, which also restarts a stopped queue.
    fn begin(&mut self, io: &mut I, cut: u8) -> Result<(), AxError>;
    /// Whether a failed submit stopped the queue.
    fn stopped(&self) -> bool;
    /// Send OFLD_CFG and wait for its acknowledgement.
    fn acknowledge(&mut self, io: &mut I, h2c: &mut H2c) -> Result<H2cAck, CommandError>;
}

/// The device's own rings.
pub struct RingLink<'r>(&'r mut Rings);

impl<'r> RingLink<'r> {
    /// # Safety
    /// The `ax::pci::pre_init`, `Ch12::submit` and `Rxq::poll` contracts, for
    /// `rings` and every window this link is later used with.
    pub unsafe fn new(rings: &'r mut Rings) -> Self {
        Self(rings)
    }
}

impl<I: AxIo + ?Sized> Packets<I> for RingLink<'_> {
    fn submit(&mut self, io: &mut I, packet: &[u8]) -> Result<(), AxError> {
        // SAFETY: `RingLink::new`'s contract.
        unsafe { self.0.ch12().submit(io, packet) }
    }
}

impl<I: AxIo + ?Sized> Link<I> for RingLink<'_> {
    fn begin(&mut self, io: &mut I, cut: u8) -> Result<(), AxError> {
        if self.0.variant() != Variant::Rtl8922A {
            return Err(AxError::Dma("the rings are another chip's"));
        }
        // SAFETY: `RingLink::new`'s contract.
        unsafe { ring::pre_init(io, cut, self.0) }
    }

    fn stopped(&self) -> bool {
        self.0.ch12_stopped()
    }

    fn acknowledge(&mut self, io: &mut I, h2c: &mut H2c) -> Result<H2cAck, CommandError> {
        // SAFETY: `RingLink::new`'s contract.
        unsafe { command::ofld_cfg(io, self.0, h2c) }
    }
}

impl RingLink<'_> {
    /// Read the reply queue once: the last calibration report in it.
    fn report<I: AxIo + ?Sized>(&mut self, io: &mut I) -> Result<Option<Report>, AxError> {
        let variant = self.0.variant();
        let mut last = None;
        // SAFETY: `RingLink::new`'s contract.
        unsafe {
            self.0.rxq().poll(io, &mut |buffer| {
                if let RxBuffer::Frame(frame) = rx::parse_variant(buffer, variant)?
                    && frame.pkt_type == RX_TYPE_C2H
                    && let Some(C2h::Calibration { state, version }) = c2h::parse(frame.payload)
                {
                    last = Some(Report { state, version });
                }
                Ok(())
            })
        }?;
        Ok(last)
    }
}

impl<I: AxIo + ?Sized> Calibrator<I> for RingLink<'_> {
    fn tell(&mut self, io: &mut I, packet: (u8, Vec<u8>)) -> Result<(), AxError> {
        self.submit(io, &packet.1)
    }

    fn ask(
        &mut self,
        io: &mut I,
        packet: (u8, Vec<u8>),
        budget_us: u64,
    ) -> Result<Option<Report>, AxError> {
        // A report that came too late for its own wait ends no other.
        self.report(io)?;
        self.submit(io, &packet.1)?;
        let mut last = None;
        poll_sample(
            io,
            100,
            budget_us,
            |io| {
                last = self.report(io)?;
                Ok(last.is_some())
            },
            |done| done,
        )?;
        Ok(last)
    }
}

/// A chip whose firmware answers and whose radio tables are loaded.
pub struct Started {
    /// The cut its efuse names, or SYS_CFG1's without one.
    pub cut: u8,
    /// The chip's own number, which some of the file's tables name.
    pub aid: u16,
    pub firmware: [u8; 4],
    /// Whether the chip checks signatures.
    pub secure_boot: bool,
    pub mac: [u8; 6],
    pub rf: Rf,
    pub trims: Trims,
    pub gain: Box<Gain>,
    pub swings: Box<Swings>,
    pub radio: Radio,
    pub calibration: Outcome,
    pub h2c: H2c,
    pub ack: H2cAck,
}

fn at(step: &'static str) -> impl Fn(AxError) -> BringUpError {
    move |error| BringUpError::new(step, error)
}

/// Start the chip, whose SYS_CFG1 names cut `cut`, with the firmware file
/// `file`. On any failure its DMA is stopped and it is powered off.
pub fn start<I: AxIo + ?Sized>(
    io: &mut I,
    link: &mut dyn Link<I>,
    file: &[u8],
    cut: u8,
) -> Result<Started, BringUpError> {
    let result = run(io, link, file, cut);
    if result.is_err() {
        // Linux ignores the power-off's result too.
        let _ = pci::stop_dma(io);
        let _ = power_off(io);
    }
    result
}

/// `rtw89_core_stop` with its power-off, every result ignored as Linux
/// ignores them.
pub fn stop<I: AxIo + ?Sized>(io: &mut I) {
    let _ = coex::radio_off(io);
    let _ = pci::stop_dma(io);
    let _ = power_off(io);
}

/// `rtw89_mac_power_switch(false)`.
fn power_off<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    power::power_off(io)?;
    io.write8(R_BE_SCOREBOARD + 3, MAC_AX_NOTIFY_PWR_MAJOR as u8)
}

/// `rtw89_mac_pwr_on`: a failed try is powered off and made once more.
fn power_on<I: AxIo + ?Sized>(io: &mut I, cut: u8) -> Result<(), AxError> {
    let on = |io: &mut I| {
        power::reset_power_state(io)?;
        power::power_on(io, cut)
    };
    if on(io).is_ok() {
        return Ok(());
    }
    let _ = power_off(io);
    on(io)
}

/// `rtw89_read_chip_ver`'s `hal.aid`.
fn chip_aid<I: AxIo + ?Sized>(io: &mut I) -> Result<u16, AxError> {
    Ok(u16::from_le_bytes([
        power::xtal_si_read(io, XTAL_SI_CHIP_ID_L)?,
        power::xtal_si_read(io, XTAL_SI_CHIP_ID_H)?,
    ]))
}

fn image_error(error: firmware::Error) -> AxError {
    AxError::FirmwareFile(match error {
        firmware::Error::NoImage => "rtw89/rtw8922a_fw-4.bin has no image for this chip",
        firmware::Error::NoBasebandImage => {
            "rtw89/rtw8922a_fw-4.bin has no baseband image for this chip"
        }
        _ => "rtw89/rtw8922a_fw-4.bin is unreadable",
    })
}

fn run<I: AxIo + ?Sized>(
    io: &mut I,
    link: &mut dyn Link<I>,
    file: &[u8],
    cut: u8,
) -> Result<Started, BringUpError> {
    let aid = chip_aid(io).map_err(at("chip version"))?;
    // rtw89_pci_basic_cfg at probe, with the MAC off.
    pci::disable_equalizer(io).map_err(at("pci link"))?;
    power_on(io, cut).map_err(at("power on"))?;
    let cut = efuse::cut(io, cut)
        .map_err(at("chip version"))?
        .unwrap_or(cut);
    let secure = efuse::secure(io, cut).map_err(at("secure boot"))?;
    io.write8(R_BE_SCOREBOARD + 3, MAC_AX_NOTIFY_TP_MAJOR as u8)
        .map_err(at("power on"))?;
    // clr_aon_intr_be.
    clear32(io, R_BE_FWS0IMR, B_BE_FS_GPIOA_INT_EN).map_err(at("power on"))?;
    set32(io, R_BE_FWS0ISR, B_BE_FS_GPIOA_INT).map_err(at("power on"))?;

    // The file is checked before the download touches the processor.
    let images = firmware::images(file, cut, secure.as_ref())
        .map_err(|error| at("firmware file")(image_error(error)))?;
    let tables = elements::phy_tables(file, aid).map_err(|_| {
        at("phy tables")(AxError::FirmwareFile(
            "rtw89/rtw8922a_fw-4.bin elements are unreadable",
        ))
    })?;

    // rtw89_mac_partial_init(include_bb = true).
    set32(io, R_BE_HCI_FUNC_EN, B_BE_HCI_TXDMA_EN | B_BE_HCI_RXDMA_EN)
        .map_err(at("mac pre-init"))?;
    bb::preinit(io).map_err(at("bb pre-init"))?;
    mac::pre_init(io).map_err(at("mac pre-init"))?;
    link.begin(io, cut).map_err(at("pci pre-init"))?;
    download(io, link, &images, cut)?;
    let mut h2c = H2c::after_download_variant(Variant::Rtl8922A);

    let mut physical = vec![0; PHYSICAL_SIZE];
    efuse::read_physical(io, cut, 0, &mut physical).map_err(at("efuse"))?;
    let rf = efuse::rf(&physical).map_err(at("efuse"))?;
    let mac = efuse::mac_address(io).map_err(at("efuse"))?;
    let mut window = [0; PHYCAP_SIZE];
    efuse::read_physical(io, cut, PHYCAP_ADDR, &mut window).map_err(at("phycap"))?;
    let trims = efuse::trims(&window);

    // The rest of rtw89_mac_init.
    mac::enable_bb_rf(io).map_err(at("bb rf enable"))?;
    mac::sys_init(io).map_err(at("sys init"))?;
    mac::trx_init(io, cut, &mut |io| {
        let (_, packet) = h2c.notify_dbcc(true);
        link.submit(io, &packet)
    })
    .map_err(at("trx init"))?;
    // rtw89_mac_feat_init: one user of four entries on each band.
    for (offset, band) in [(0, 0), (4, 1)] {
        let (_, packet) = h2c.ba_cam_users(1, offset, band);
        link.submit(io, &packet).map_err(at("h2c"))?;
    }
    pci::post_init(io).map_err(at("pci post-init"))?;
    let ack = link
        .acknowledge(io, &mut h2c)
        .map_err(|error| match error {
            CommandError::Submit(error) => at("h2c")(error),
            CommandError::Wait(error) => at("c2h")(error),
        })?;

    let gain = load_tables(io, link, &mut h2c, &tables, rf.rfe_type, cut)?;
    let swings = Swings::read(file, aid).map_err(at("phy tables"))?;
    let nctl = tables.nctl.as_ref().ok_or_else(missing_table)?;
    let mut radio = Radio::new(cut);
    let calibration = tune(io, link, &mut h2c, &mut radio, nctl, &rf, &trims)?;
    Ok(Started {
        cut,
        aid,
        firmware: images.main.version,
        secure_boot: secure.is_some(),
        mac,
        rf,
        trims,
        gain,
        swings,
        radio,
        calibration,
        h2c,
        ack,
    })
}

fn missing_table() -> BringUpError {
    at("phy tables")(AxError::FirmwareFile(
        "rtw89/rtw8922a_fw-4.bin lacks a baseband or radio table",
    ))
}

/// `rtw89_core_start` from `rtw89_btc_ntfy_init` to its end, on the channel
/// Linux takes for a radio without one. Its timer H2C for TX power
/// averaging, which Stela does not do, is not sent.
fn tune<I: AxIo + ?Sized>(
    io: &mut I,
    link: &mut dyn Link<I>,
    h2c: &mut H2c,
    radio: &mut Radio,
    nctl: &Reg2<'_>,
    rf: &Rf,
    trims: &Trims,
) -> Result<Outcome, BringUpError> {
    let chan = Chan::new20(HwBand::G2, 1).map_err(at("tuning"))?;
    let cut = radio.cut;
    coex::init(io, rf.rfe_type, cut).map_err(at("coex init"))?;
    dm::init(io, radio, nctl, rf, trims, &chan).map_err(at("tuning"))?;
    dm::start_reports(io).map_err(at("tuning"))?;
    let mut outcome = Outcome::default();
    rfk::Run {
        io,
        link: &mut Calls(link),
        h2c,
        radio,
        outcome: &mut outcome,
    }
    .late(&chan)
    .map_err(at("calibration"))?;
    let (_, packet) = h2c.fw_log();
    link.submit(io, &packet).map_err(at("h2c"))?;
    Ok(outcome)
}

/// A [`Link`] as the calibrations' queue.
struct Calls<'l, I: AxIo + ?Sized>(&'l mut dyn Link<I>);

impl<I: AxIo + ?Sized> Calibrator<I> for Calls<'_, I> {
    fn tell(&mut self, io: &mut I, packet: (u8, Vec<u8>)) -> Result<(), AxError> {
        self.0.tell(io, packet)
    }

    fn ask(
        &mut self,
        io: &mut I,
        packet: (u8, Vec<u8>),
        budget_us: u64,
    ) -> Result<Option<Report>, AxError> {
        self.0.ask(io, packet, budget_us)
    }
}

/// `rtw89_fw_download`: five tries, a stopped queue restarted before the
/// next, as the AX bring-up restarts it.
fn download<I: AxIo + ?Sized>(
    io: &mut I,
    link: &mut dyn Link<I>,
    images: &firmware::Images<'_>,
    cut: u8,
) -> Result<(), BringUpError> {
    let mut result = Ok(());
    for _ in 0..DOWNLOAD_TRIES {
        if link.stopped() {
            link.begin(io, cut).map_err(at("pci pre-init"))?;
        }
        result = fwdl::download(io, &mut Queue(&mut *link), images, true);
        if result.is_ok() {
            break;
        }
    }
    result.map_err(at("firmware download"))
}

/// A [`Link`] as the download's queue.
struct Queue<'l, I: AxIo + ?Sized>(&'l mut dyn Link<I>);

impl<I: AxIo + ?Sized> Packets<I> for Queue<'_, I> {
    fn submit(&mut self, io: &mut I, packet: &[u8]) -> Result<(), AxError> {
        self.0.submit(io, packet)
    }
}

/// `rtw89_phy_init_bb_reg`, `rtw89_chip_bb_postinit` and
/// `rtw89_phy_init_rf_reg`, whose radio words the firmware is sent too.
fn load_tables<I: AxIo + ?Sized>(
    io: &mut I,
    link: &mut dyn Link<I>,
    h2c: &mut H2c,
    tables: &PhyTables<'_>,
    rfe: u8,
    cut: u8,
) -> Result<Box<Gain>, BringUpError> {
    let baseband = tables.bb.as_ref().ok_or_else(missing_table)?;
    let gains = tables.bb_gain.as_ref().ok_or_else(missing_table)?;
    let gain = phy::init_baseband(io, baseband, gains, rfe, cut).map_err(at("bb tables"))?;
    phy::post_init(io).map_err(at("bb post-init"))?;
    for (slot, path) in [Phy::Zero, Phy::One].into_iter().enumerate() {
        let radio = tables.radio[slot].as_ref().ok_or_else(missing_table)?;
        let words =
            phy::init_radio(io, path, &radio.table, rfe, cut).map_err(at("radio tables"))?;
        let to = if slot == 0 { RfPath::A } else { RfPath::B };
        for (page, words) in words.chunks(RF_PAGE_WORDS).enumerate() {
            let (_, packet) = h2c.rf_reg(to, page as u8, words);
            link.submit(io, &packet).map_err(at("radio tables"))?;
        }
    }
    Ok(gain)
}
