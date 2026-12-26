// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! The RTL8922AE's own part of a live chip: what its start-up leaves beside
//! what every rtw89 chip keeps, and its channel switches and calibrations
//! run through the live command session.
use super::bringup::{self, RingLink};
use super::channel::{self, Inputs};
use super::dm::Radio;
use super::efuse::Rf;
use super::phy::Gain;
use super::rfk::{Calibrator, Outcome, Report, Run, Swings};
use crate::bus::dma::{mapping::DmaDomain, memory::PageSource};
use crate::wifi::realtek::ax::{
    Variant,
    bringup::{BringUpError, Host, Running},
    c2h::C2h,
    chan::{Chan, HwBand},
    channel::{ChannelError, TxPower},
    command::Session,
    h2c::H2c,
    io::{AxError, AxIo},
    pci::Rings,
    receive::Event,
    regd::{self, Regds},
    txpwr_tables::{self, TxPowerTables},
};
use alloc::{boxed::Box, format, string::String, sync::Arc, vec::Vec};

/// What the start-up leaves for the switches and calibrations after it.
pub struct Station {
    gain: Box<Gain>,
    rf: Rf,
    swings: Box<Swings>,
    radio: Radio,
    outcome: Outcome,
}

/// A chip that has started, and the parts every rtw89 chip keeps.
pub struct Up {
    pub station: Station,
    pub running: Running,
    pub h2c: H2c,
    pub tables: TxPowerTables,
    pub regds: (Regds, [u8; 2]),
    pub rings: Rings,
}

/// The chip powered on, its firmware running and its radio calibrated on
/// the start-up channel. A failure powers it off, and hands back rings that
/// had been installed.
///
/// # Safety
/// `Rings::install`'s contract for `source` and `domain`, and
/// [`RingLink::new`]'s for the rings installed there, for the requester
/// behind `io`.
#[allow(clippy::result_large_err)] // The rings are handed back by value, never freed.
pub unsafe fn start<I: AxIo>(
    io: &mut I,
    source: &dyn PageSource,
    domain: Arc<dyn DmaDomain>,
    cut: u8,
    file: &[u8],
    host: Host,
    network_country: Option<[u8; 2]>,
) -> Result<Up, (BringUpError, Option<Rings>)> {
    // SAFETY: the caller's contract.
    let rings = unsafe { Rings::install_variant(source, domain, Variant::Rtl8922A) };
    let mut rings = rings.map_err(|error| (BringUpError::new("dma rings", error), None))?;
    // SAFETY: the caller's contract.
    let started = bringup::start(io, &mut unsafe { RingLink::new(&mut rings) }, file, cut);
    let started = match started {
        Ok(started) => started,
        Err(error) => return Err((error, Some(rings))),
    };
    let tables = match txpwr_tables::tx_power_tables(file, started.aid, started.rf.rfe_type) {
        Ok(tables) => tables,
        Err(error) => {
            bringup::stop(io);
            return Err((BringUpError::new("firmware elements", error), Some(rings)));
        }
    };
    let regds = regd::select(tables.regd_map(), started.rf.country, network_country);
    let [a, b, c, d] = started.firmware;
    Ok(Up {
        running: Running {
            cut: started.cut,
            firmware: (a, b, c, d),
            mac: started.mac,
            secure_boot: started.secure_boot,
            mac_init: true,
            ltr: host.ltr,
            bacam_reset_timed_out: false,
            h2c: started.ack,
            phy: None,
            rfk: None,
            rf18: None,
            scan: None,
        },
        station: Station {
            gain: started.gain,
            rf: started.rf,
            swings: started.swings,
            radio: started.radio,
            outcome: started.calibration,
        },
        h2c: started.h2c,
        tables,
        regds,
        rings,
    })
}

/// The live command session as the calibrations use it: whatever else
/// arrives while one is waited for goes to `sink`.
struct Calls<'c, 'r> {
    session: &'c mut Session<'r>,
    sink: &'c mut dyn FnMut(Event<'_>),
}

impl<I: AxIo + ?Sized> Calibrator<I> for Calls<'_, '_> {
    fn tell(&mut self, io: &mut I, packet: (u8, Vec<u8>)) -> Result<(), AxError> {
        // SAFETY: only `Station`'s methods make a `Calls`, under `send`'s
        // contract.
        unsafe { self.session.send(io, packet, self.sink) }.map(|_| ())
    }

    fn ask(
        &mut self,
        io: &mut I,
        packet: (u8, Vec<u8>),
        budget_us: u64,
    ) -> Result<Option<Report>, AxError> {
        // A report that came too late for its own wait ends no other. The
        // command goes out without the drain `send` ends with, which could
        // take this one's report from the wait.
        // SAFETY: as `tell`'s, for `drain`, `submit` and `wait`.
        unsafe { self.session.drain(io, self.sink) }?;
        // SAFETY: as above.
        unsafe { self.session.submit(io, &packet.1) }?;
        let mut last = None;
        let mut done = |event: &Event<'_>| {
            if let Event::C2h(C2h::Calibration { state, version }) = event {
                last = Some(Report {
                    state: *state,
                    version: *version,
                });
            }
            last.is_some()
        };
        // SAFETY: as above.
        unsafe { self.session.wait(io, budget_us, self.sink, &mut done) }?;
        Ok(last)
    }
}

impl Station {
    /// [`channel::set_channel`] through `session`.
    ///
    /// # Safety
    /// [`Session::send`]'s contract.
    pub unsafe fn tune<I: AxIo + ?Sized>(
        &mut self,
        io: &mut I,
        session: &mut Session<'_>,
        sink: &mut dyn FnMut(Event<'_>),
        previous: Option<HwBand>,
        chan: &Chan,
        power: TxPower<'_>,
    ) -> Result<(), ChannelError> {
        // The calibrations number their commands themselves, and what goes
        // through `Calls` is already numbered.
        let mut h2c = *session.h2c;
        let result = channel::set_channel(
            io,
            &mut Calls {
                session: &mut *session,
                sink,
            },
            &mut h2c,
            &mut self.radio,
            &mut self.outcome,
            previous,
            chan,
            &Inputs {
                gain: &self.gain,
                rf: &self.rf,
                swings: &self.swings,
                power,
            },
        );
        *session.h2c = h2c;
        result
    }

    /// `rtw8922a_rfk_channel` on `chan`, before the station joins there.
    ///
    /// # Safety
    /// [`Session::send`]'s contract.
    pub unsafe fn calibrate<I: AxIo + ?Sized>(
        &mut self,
        io: &mut I,
        session: &mut Session<'_>,
        sink: &mut dyn FnMut(Event<'_>),
        chan: &Chan,
    ) -> Result<(), AxError> {
        let mut h2c = *session.h2c;
        let result = Run {
            io,
            link: &mut Calls {
                session: &mut *session,
                sink,
            },
            h2c: &mut h2c,
            radio: &self.radio,
            outcome: &mut self.outcome,
        }
        .channel(chan, &self.rf, &self.swings);
        *session.h2c = h2c;
        result
    }

    /// The calibrations so far, for the driver's diagnostic line.
    pub fn line(&self) -> String {
        let Outcome {
            done,
            failed,
            silent,
            first,
        } = self.outcome;
        let mut line = format!(", rfk done {done} failed {failed} silent {silent}");
        if let Some(first) = first {
            line.push_str(&format!(" first {first}"));
        }
        line
    }
}
