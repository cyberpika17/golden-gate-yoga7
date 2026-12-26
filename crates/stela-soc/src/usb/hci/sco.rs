//! The synchronous endpoints' data: one call's samples between the guest's
//! isochronous pipes and the host controller's packets (`bridge::calls`).
//!
//! Each direction is a stream of 16-bit samples at 8 kHz, 16 bytes a
//! millisecond, held as whole packets of [`PACKET_DATA`] bytes, at most
//! [`PACKETS`] of them. When the reader falls behind, the oldest are dropped:
//! a call is better short of a few milliseconds than late. Nothing is held
//! while no call is open, and a call's samples never outlive it; none is
//! captured, traced or printed.
//!
//! On the guest's side a packet is its three-byte header (handle and status,
//! length; Bluetooth Core v5.4 Vol 4 Part E 5.4.3) and data, cut into frames
//! of the alternate setting's packet size, as on the controller's. With 48 data bytes that is three
//! frames of 17 bytes, 3 ms of sound in 3 ms.
use super::bridge::calls::Link;
use alloc::{collections::VecDeque, vec::Vec};
use core::fmt;

/// Data bytes of each synchronous packet, both ways: 24 samples, 3 ms, as
/// alternate setting 2 carries them (Vol 4 Part B 2.1.1).
pub const PACKET_DATA: usize = 48;
/// Handle (2) and data length (1).
pub const HEADER: usize = 3;
/// Whole packets each direction holds: 48 ms.
pub const PACKETS: usize = 16;

/// Counters for the owner's log: how much, never what.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    /// Packets of [`PACKET_DATA`] bytes the guest and the controller got.
    pub to_guest: u64,
    pub to_chip: u64,
    /// Those dropped because their reader was behind.
    pub dropped: u64,
    /// Frames that were no part of the open call's.
    pub discarded: u64,
}

/// One direction's samples, taken from its USB frames and held as whole
/// packets.
#[derive(Clone, Default)]
struct Samples {
    /// The packet being put together, header included.
    assembling: Vec<u8>,
    /// Its samples' part of the next whole packet.
    partial: Vec<u8>,
    ready: VecDeque<[u8; PACKET_DATA]>,
}

impl Samples {
    /// One frame. A header that does not name the call `handle` drops the
    /// rest of its frame, so that a lost frame costs its packet and the next
    /// packet, which starts a frame, is found again (Linux
    /// `btusb_recv_isoc` finds it the same way).
    fn frame(&mut self, handle: u16, mut frame: &[u8], counters: &mut Counters) {
        while !frame.is_empty() {
            let whole = match *self.assembling.as_slice() {
                [_, _, length, ..] => HEADER + usize::from(length),
                _ => HEADER,
            };
            let n = (whole - self.assembling.len()).min(frame.len());
            self.assembling.extend_from_slice(&frame[..n]);
            frame = &frame[n..];
            let [low, high, length, ..] = *self.assembling.as_slice() else {
                continue;
            };
            let named = u16::from_le_bytes([low, high]) & 0x0fff;
            if named != handle || length == 0 || length % 2 != 0 {
                self.assembling.clear();
                counters.discarded += 1;
                return;
            }
            if self.assembling.len() == HEADER + usize::from(length) {
                let packet = core::mem::take(&mut self.assembling);
                self.push(&packet[HEADER..], counters);
            }
        }
    }

    fn push(&mut self, mut data: &[u8], counters: &mut Counters) {
        while !data.is_empty() {
            let n = (PACKET_DATA - self.partial.len()).min(data.len());
            self.partial.extend_from_slice(&data[..n]);
            data = &data[n..];
            if let Ok(whole) = self.partial.as_slice().try_into() {
                if self.ready.len() == PACKETS {
                    self.ready.pop_front();
                    counters.dropped += 1;
                }
                self.ready.push_back(whole);
                self.partial.clear();
            }
        }
    }
}

/// Both directions of the open call.
#[derive(Clone, Default)]
pub struct Sco {
    call: Option<Link>,
    to_guest: Samples,
    /// The packet on the guest's IN pipe, header included, and how much of
    /// it went.
    sending: Vec<u8>,
    sent: usize,
    to_chip: Samples,
    counters: Counters,
}

/// No sample is ever printed.
impl fmt::Debug for Sco {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sco")
            .field("call", &self.call)
            .field("counters", &self.counters)
            .finish_non_exhaustive()
    }
}

impl Sco {
    /// The guest's open voice link is `call`: another one, or none, drops
    /// everything the last one left.
    pub fn follow(&mut self, call: Option<Link>) {
        if self.call != call {
            *self = Self {
                call,
                counters: self.counters,
                ..Self::default()
            };
        }
    }

    /// The guest changed the alternate setting, or starts again: what its
    /// pipes held is gone, the call stays.
    pub fn restart(&mut self) {
        *self = Self {
            call: self.call,
            counters: self.counters,
            ..Self::default()
        };
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    /// One frame for the guest, at most `maximum` bytes: 0 when there is
    /// none. A packet always starts a frame, so the frame holds its header.
    pub fn read(&mut self, data: &mut [u8], maximum: usize) -> usize {
        if self.sent == self.sending.len() {
            self.sending.clear();
            self.sent = 0;
            let Some(call) = self.call else { return 0 };
            let Some(samples) = self.to_guest.ready.pop_front() else {
                return 0;
            };
            self.sending.extend_from_slice(&call.handle.to_le_bytes());
            self.sending.push(PACKET_DATA as u8);
            self.sending.extend_from_slice(&samples);
            self.counters.to_guest += 1;
        }
        let n = (self.sending.len() - self.sent)
            .min(data.len())
            .min(maximum);
        data[..n].copy_from_slice(&self.sending[self.sent..self.sent + n]);
        self.sent += n;
        n
    }

    /// One frame of the guest's.
    pub fn write(&mut self, frame: &[u8]) {
        match self.call {
            Some(call) => self.to_chip.frame(call.handle, frame, &mut self.counters),
            None => self.counters.discarded += u64::from(!frame.is_empty()),
        }
    }

    /// One frame of the controller's, `None` for one that was lost.
    pub fn deliver(&mut self, frame: Option<&[u8]>) {
        match (self.call, frame) {
            (Some(call), Some(frame)) => {
                self.to_guest.frame(call.handle, frame, &mut self.counters)
            }
            (Some(_), None) => self.to_guest.assembling.clear(),
            (None, _) => self.counters.discarded += 1,
        }
    }

    /// The next [`PACKET_DATA`] bytes of the call for the controller.
    pub fn take(&mut self) -> Option<[u8; PACKET_DATA]> {
        let samples = self.to_chip.ready.pop_front()?;
        self.counters.to_chip += 1;
        Some(samples)
    }
}

#[cfg(test)]
mod tests;
