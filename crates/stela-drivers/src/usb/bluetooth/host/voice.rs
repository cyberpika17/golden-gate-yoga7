// SPDX-License-Identifier: GPL-2.0-or-later
//! One call's sound over an initialized Realtek controller's synchronous
//! interface, for the owner that shares the controller with a guest.
//!
//! [`super::media`]'s sessions own the whole controller and close it on any
//! failure, a frame that missed its time included. A guest's music, keyboard
//! and mouse are on the same controller, so here a lost frame is a lost
//! frame, a stream that stopped is started again, and a failure ends voice
//! alone ([`Hci::exchange_voice`]); the HCI transport stays open.
//!
//! Only narrowband is carried: 16-bit samples the controller codes as CVSD,
//! one link, on the alternate setting Linux's btusb takes for it
//! (`Bindings::sco`), alternate 2: a packet of 48 bytes and its three-byte
//! header in three frames. All memory is taken by [`Hci::prepare_voice`],
//! which also has the xHCI allocate the endpoints' rings: a removed
//! endpoint's ring is kept for the next one, so calls allocate nothing.
use super::Host;
use crate::{
    block::BlockError,
    bus::dma::{DmaAllocator, DmaBuffer},
    usb::{
        bluetooth::{
            Hci, Io, State,
            mediatek::media::{AirMode, Bindings, Pair, Voice as Settings, service_bytes},
        },
        descriptor::Endpoint,
        xhci::{IsoCompletion, IsoStatus, IsoTransfer},
    },
};
use alloc::{collections::VecDeque, vec::Vec};
use core::sync::atomic::{Ordering, fence};

/// Data bytes of each packet to the controller: 24 samples, 3 ms.
pub const PACKET_DATA: usize = 48;
const HEADER: usize = 3;
/// Transfers each direction has at most: 64 ms of one-millisecond frames,
/// which a late service turn stays within.
const DEPTH: usize = 64;
/// Bytes of each direction's buffer a transfer has. The frames are 17 bytes.
const SLOT: usize = 64;
const AREA: usize = DEPTH * SLOT;
/// Packets that wait before the first goes, and again after the controller
/// ran out: 12 ms, for turns that come late.
const CUSHION: usize = 4;
/// Packets with the controller at most: 24 ms, so the call is not late.
const AHEAD: usize = 8;
/// Streams started again, with no frame carried between, at which voice is
/// given up.
const RESTARTS: u32 = 16;

/// What the synchronous endpoints do, for the pacing to run on.
trait Port {
    /// Queues the frame in `slot`: `length` bytes to send, or room for one.
    fn submit(&mut self, input: bool, slot: usize, length: usize) -> Result<(), BlockError>;
    /// What became of the frame in `slot`, once it has ended.
    fn completed(&mut self, input: bool, slot: usize) -> Option<Result<IsoCompletion, BlockError>>;
    /// Ends every frame queued; an error leaves the endpoint unusable.
    fn cancel(&mut self, input: bool) -> Result<(), BlockError>;
    /// The bytes of `slot`.
    fn bytes(&mut self, input: bool, slot: usize) -> &mut [u8];
}

/// What waits in each direction, and the frames queued.
#[derive(Default)]
struct Flow {
    /// The input slots queued, from the next to complete.
    reading: VecDeque<usize>,
    /// The output slots queued, from the next to complete; a slot is reused
    /// in turn.
    writing: VecDeque<usize>,
    next_output: usize,
    /// Whether output runs, past its cushion.
    flowing: bool,
    restarts: u32,
}

impl Flow {
    /// The direction stopped: its frames are ended, to be queued afresh.
    fn restart(&mut self, port: &mut impl Port, input: bool) -> Result<(), BlockError> {
        self.restarts += 1;
        if self.restarts > RESTARTS {
            return Err(BlockError::Unsupported(
                "Bluetooth voice stream that stops each time it starts",
            ));
        }
        port.cancel(input)?;
        if input {
            self.reading.clear();
        } else {
            self.writing.clear();
            self.flowing = false;
        }
        Ok(())
    }

    /// Queues every input slot that is free.
    fn read_ahead(&mut self, port: &mut impl Port, frame: usize) -> Result<(), BlockError> {
        while self.reading.len() < DEPTH {
            let slot = self.reading.back().map_or(0, |last| (last + 1) % DEPTH);
            port.submit(true, slot, frame)?;
            self.reading.push_back(slot);
        }
        Ok(())
    }

    /// The frames that came since the last turn, in order: `None` for one
    /// lost.
    fn receive(
        &mut self,
        port: &mut impl Port,
        frame: usize,
        heard: &mut Vec<Option<Vec<u8>>>,
    ) -> Result<(), BlockError> {
        // At most what was queued: what completes while this runs is the
        // next turn's.
        for _ in 0..self.reading.len() {
            let Some(&slot) = self.reading.front() else {
                break;
            };
            let Some(done) = port.completed(true, slot) else {
                break;
            };
            match done {
                Ok(IsoCompletion {
                    bytes,
                    status: IsoStatus::Success | IsoStatus::Short,
                }) => {
                    self.restarts = 0;
                    self.reading.pop_front();
                    let bytes = bytes.min(frame);
                    if bytes > 0 {
                        heard.push(Some(port.bytes(true, slot)[..bytes].to_vec()));
                    }
                }
                Ok(IsoCompletion { status, .. }) if status != IsoStatus::MissedService => {
                    self.reading.pop_front();
                    heard.push(None);
                }
                // The schedule is behind, or its events did not add up.
                _ => {
                    heard.push(None);
                    self.restart(port, true)?;
                    break;
                }
            }
        }
        self.read_ahead(port, frame)
    }

    /// Ends the output frames that went, then sends what waits as far as
    /// the controller may have it.
    fn send(
        &mut self,
        port: &mut impl Port,
        frame: usize,
        handle: u16,
        spoken: &mut VecDeque<[u8; PACKET_DATA]>,
    ) -> Result<(), BlockError> {
        while let Some(&slot) = self.writing.front() {
            match port.completed(false, slot) {
                None => break,
                Some(Ok(done)) if done.status != IsoStatus::MissedService => {
                    if done.status == IsoStatus::Success {
                        self.restarts = 0;
                    }
                    self.writing.pop_front();
                }
                Some(_) => self.restart(port, false)?,
            }
        }
        if self.writing.is_empty() {
            self.flowing = false;
        }
        if !self.flowing && spoken.len() < CUSHION {
            return Ok(());
        }
        let frames = (HEADER + PACKET_DATA).div_ceil(frame);
        while self.writing.len() + frames <= (AHEAD * frames).min(DEPTH) {
            let Some(data) = spoken.pop_front() else {
                break;
            };
            let mut packet = [0; HEADER + PACKET_DATA];
            packet[..2].copy_from_slice(&handle.to_le_bytes());
            packet[2] = PACKET_DATA as u8;
            packet[HEADER..].copy_from_slice(&data);
            for part in packet.chunks(frame) {
                let slot = self.next_output;
                port.bytes(false, slot)[..part.len()].copy_from_slice(part);
                port.submit(false, slot, part.len())?;
                self.next_output = (slot + 1) % DEPTH;
                self.writing.push_back(slot);
            }
            self.flowing = true;
        }
        Ok(())
    }
}

/// One direction's buffer and the transfers that name it.
struct Area {
    dma: DmaBuffer,
    queued: Vec<Option<IsoTransfer>>,
}

impl Area {
    fn new(dma: &mut dyn DmaAllocator) -> Result<Self, BlockError> {
        Ok(Self {
            dma: dma.allocate(AREA, AREA)?,
            queued: (0..DEPTH).map(|_| None).collect(),
        })
    }
}

/// Voice's memory and state, for the rest of the boot: as the transport's
/// own buffers, none is ever freed, so a transfer that could not be ended
/// names no other's memory.
pub(super) struct Voice {
    pair: Pair,
    input: Area,
    output: Area,
    /// The open link's handle and number, and its frames.
    link: Option<((u16, u32), Flow)>,
    /// Whether the endpoints are configured.
    configured: bool,
    /// A failure ended voice for good.
    failed: bool,
}

/// The endpoints of `voice` on `host`.
struct Endpoints<'a> {
    host: &'a Host,
    pair: Pair,
    input: &'a mut Area,
    output: &'a mut Area,
}

impl Endpoints<'_> {
    fn side(&mut self, input: bool) -> (Endpoint, &mut Area) {
        match input {
            true => (self.pair.input, self.input),
            false => (self.pair.output, self.output),
        }
    }
}

impl Port for Endpoints<'_> {
    fn submit(&mut self, input: bool, slot: usize, length: usize) -> Result<(), BlockError> {
        let host = self.host;
        let (endpoint, area) = self.side(input);
        if area.queued[slot].is_some() {
            return Err(BlockError::Unsupported("Bluetooth voice frame in use"));
        }
        fence(Ordering::Release);
        area.queued[slot] = Some(host.controller.borrow_mut().device(host.id)?.submit_iso(
            endpoint.dci(),
            area.dma.physical() + (slot * SLOT) as u64,
            length,
        )?);
        Ok(())
    }

    fn completed(&mut self, input: bool, slot: usize) -> Option<Result<IsoCompletion, BlockError>> {
        let host = self.host;
        let (_, area) = self.side(input);
        let ticket = area.queued[slot].as_ref()?;
        let done = match host.controller.borrow_mut().device(host.id) {
            Ok(mut device) => device.completed_iso(ticket)?,
            Err(error) => Err(error),
        };
        if done.is_ok() {
            area.queued[slot] = None;
            fence(Ordering::Acquire);
        }
        Some(done)
    }

    fn cancel(&mut self, input: bool) -> Result<(), BlockError> {
        let host = self.host;
        let (endpoint, area) = self.side(input);
        host.controller
            .borrow_mut()
            .device(host.id)?
            .cancel(endpoint.dci())?;
        area.queued.fill_with(|| None);
        Ok(())
    }

    fn bytes(&mut self, input: bool, slot: usize) -> &mut [u8] {
        &mut self.side(input).1.dma.bytes_mut()[slot * SLOT..(slot + 1) * SLOT]
    }
}

/// The rings are kept from [`Hci::prepare_voice`].
struct NoMemory;
impl DmaAllocator for NoMemory {
    fn allocate(&mut self, _: usize, _: usize) -> Result<DmaBuffer, BlockError> {
        Err(BlockError::NoDmaMemory)
    }
}

impl Voice {
    fn configure(&mut self, host: &mut Host, dma: &mut dyn DmaAllocator) -> Result<(), BlockError> {
        // Before the command: one that fails may still have configured them.
        self.configured = true;
        host.controller
            .borrow_mut()
            .device(host.id)?
            .configure(&self.pair.endpoints(), None, dma)
    }

    fn deconfigure(&mut self, host: &mut Host) -> Result<(), BlockError> {
        if self.configured {
            host.controller
                .borrow_mut()
                .device(host.id)?
                .deconfigure(&self.pair.endpoints())?;
            self.configured = false;
            for area in [&mut self.input, &mut self.output] {
                area.queued.fill_with(|| None);
            }
        }
        Ok(())
    }

    fn select(&self, host: &mut Host, alternate: u8) -> Result<(), BlockError> {
        let interface = u16::from(self.pair.interface);
        host.control(
            crate::usb::descriptor::setup(1, 11, u16::from(alternate), interface, 0),
            &[],
        )
    }

    /// Ends the open link's streams, as btusb does when the last link goes.
    fn stop(&mut self, host: &mut Host) -> Result<(), BlockError> {
        if self.link.take().is_none() {
            return Ok(());
        }
        self.deconfigure(host)?;
        self.select(host, 0)
    }

    fn start(&mut self, host: &mut Host, link: (u16, u32)) -> Result<(), BlockError> {
        host.controller
            .borrow_mut()
            .device(host.id)?
            .preflight_endpoints(&self.pair.endpoints())?;
        self.link = Some((link, Flow::default()));
        self.select(host, self.pair.alternate)?;
        self.configure(host, &mut NoMemory)
    }

    fn exchange(
        &mut self,
        host: &mut Host,
        link: Option<(u16, u32)>,
        spoken: &mut VecDeque<[u8; PACKET_DATA]>,
        heard: &mut Vec<Option<Vec<u8>>>,
    ) -> Result<(), BlockError> {
        if self.link.as_ref().map(|(open, _)| *open) != link {
            self.stop(host)?;
            if let Some(link) = link {
                self.start(host, link)?;
            }
        }
        let Some(((handle, _), flow)) = &mut self.link else {
            spoken.clear();
            return Ok(());
        };
        let mut port = Endpoints {
            host,
            pair: self.pair,
            input: &mut self.input,
            output: &mut self.output,
        };
        flow.receive(&mut port, service_bytes(self.pair.input), heard)?;
        flow.send(&mut port, service_bytes(self.pair.output), *handle, spoken)
    }

    /// The transport closes: every transfer ends.
    pub(super) fn close(&mut self, host: &mut Host) -> Result<(), BlockError> {
        self.failed = true;
        self.stop(host)?;
        self.deconfigure(host)
    }
}

impl Hci<Host> {
    /// Takes everything a call needs from `dma`, so that voice can start and
    /// stop later without it. An error leaves the controller as it was, but
    /// for memory, and without voice.
    pub fn prepare_voice(&mut self, dma: &mut dyn DmaAllocator) -> Result<(), BlockError> {
        self.io.validate()?;
        if self.state != State::Open || self.io.voice.is_some() || self.io.media.is_some() {
            return Err(BlockError::Unsupported("Bluetooth voice ownership"));
        }
        let unusable = |_| BlockError::Unsupported("Bluetooth voice interface");
        let pair = Bindings::realtek_sco(&self.binding)
            .and_then(|bindings| {
                bindings.sco(Settings {
                    connections: 1,
                    air_mode: AirMode::Cvsd,
                    voice_setting: 0x0060,
                })
            })
            .map_err(unusable)?
            .ok_or(BlockError::Unsupported("Bluetooth voice alternate"))?;
        if pair
            .endpoints()
            .iter()
            .any(|&endpoint| service_bytes(endpoint) > SLOT)
        {
            return Err(BlockError::Unsupported("Bluetooth voice frame size"));
        }
        let mut voice = Voice {
            pair,
            input: Area::new(dma)?,
            output: Area::new(dma)?,
            link: None,
            configured: false,
            failed: false,
        };
        // The interface stays on its empty alternate setting: the endpoints
        // are only configured in the xHCI, which allocates their rings.
        let result = voice
            .configure(&mut self.io, dma)
            .and_then(|()| voice.deconfigure(&mut self.io));
        // Kept on a failure too: the xHCI may know the endpoints.
        voice.failed = result.is_err();
        self.io.voice = Some(voice);
        result
    }

    /// Whether a call can be carried.
    pub fn voice_ready(&self) -> bool {
        self.state == State::Open && self.io.voice.as_ref().is_some_and(|voice| !voice.failed)
    }

    /// Whether a call's streams run.
    pub fn voice_active(&self) -> bool {
        self.io
            .voice
            .as_ref()
            .is_some_and(|voice| voice.link.is_some())
    }

    /// One turn of the voice link `link`, its handle and a number that
    /// differs for each link, `None` while there is none: streams start and
    /// stop with it. `spoken` goes to the controller as far as it may;
    /// `heard` gains the controller's frames, `None` for each lost. An error
    /// ends voice for the boot, the streams stopped as far as they can be;
    /// the transport stays open.
    pub fn exchange_voice(
        &mut self,
        link: Option<(u16, u32)>,
        spoken: &mut VecDeque<[u8; PACKET_DATA]>,
        heard: &mut Vec<Option<Vec<u8>>>,
    ) -> Result<(), BlockError> {
        if !self.voice_ready() {
            spoken.clear();
            return match link {
                Some(_) => Err(BlockError::Unsupported("Bluetooth voice not ready")),
                None => Ok(()),
            };
        }
        let Some(mut voice) = self.io.voice.take() else {
            return Ok(());
        };
        let mut result = voice.exchange(&mut self.io, link, spoken, heard);
        if result.is_err() {
            spoken.clear();
            voice.failed = true;
            // The first error is the one to tell.
            if let Err(stopped) = voice.stop(&mut self.io) {
                result = result.or(Err(stopped));
            }
        }
        self.io.voice = Some(voice);
        result
    }
}

#[cfg(test)]
mod tests;
