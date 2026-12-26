//! The speaker function's optional input: a stereo microphone the machine
//! owner feeds from a host microphone.
//!
//! Evidence: USB Audio Class 2.0 4.7.2.1 (Clock Source), 4.7.2.4-5 (Input
//! and Output Terminals), 4.7.2.8 (Feature Unit), 4.9 (AudioStreaming
//! interface) and 4.10.1 (isochronous audio data endpoint); Termt20 2.2 for
//! the microphone terminal type 0x0201; USB 2.0 5.12.4.1 for asynchronous
//! endpoints. An asynchronous source needs no feedback endpoint: the host
//! learns its rate from the size of its packets (USB 2.0 5.12.4.2).
//!
//! The entities are a clock of its own (ID 5, 48 kHz, read-only), since the
//! host microphone's crystal is not the speaker's clock, a microphone input
//! terminal (ID 6), a feature unit with master mute and volume (ID 7) and a
//! USB streaming output terminal (ID 8). Interface 2 streams on isochronous
//! IN endpoint 2, with the speaker's two sample sizes.
//!
//! Every packet answers with frames: what the owner delivered, or silence
//! when it delivered nothing, never a missing packet. Delivered frames wait
//! until [`PRIME_FRAMES`] are queued, which covers a late owner, and a
//! stream that runs dry goes silent until that many are queued again. What
//! drift leaves in the queue is worked off by packets of 47 or 49 frames.
//! Frames are kept only while the host has a streaming setting selected and
//! are overwritten once they are sent or dropped.
use super::{
    AS_GENERAL, CHANNELS, CLOCK_SOURCE, CS_ENDPOINT, CS_INTERFACE, Controls, EP_GENERAL,
    FEATURE_UNIT, FORMAT_TYPE, INPUT_TERMINAL, OUTPUT_TERMINAL, PACKET_FRAMES, RATE, RING_FRAMES,
    SETTINGS,
};
use crate::usb::control::{
    CLEAR_FEATURE, ENDPOINT, ENDPOINT_HALT, GET_INTERFACE, GET_STATUS, INTERFACE, Outcome,
    RECIPIENT_ENDPOINT, RECIPIENT_INTERFACE, SET_FEATURE, SET_INTERFACE, STANDARD, Setup, Stall,
};
use alloc::{boxed::Box, vec, vec::Vec};

/// The endpoint's address, its direction bit included, as the bus names it.
pub(super) const STREAM: u8 = 0x82;
const ADDRESS: u16 = STREAM as u16;
pub(super) const STREAM_INTERFACE: u16 = 2;
pub(super) const CLOCK: u8 = 5;
const INPUT: u8 = 6;
pub(super) const FEATURE: u8 = 7;
const OUTPUT: u8 = 8;

/// Frames of one 1 ms packet at the nominal rate.
const NOMINAL: usize = RATE as usize / 1000;
/// Frames queued before a stream starts: 60 ms, as the speaker's router
/// keeps for the same late turns.
pub const PRIME_FRAMES: usize = 60 * NOMINAL;
/// The queue just before a delivery, outside which the packets are sized to
/// work the drift off.
const LOW_FRAMES: usize = 20 * NOMINAL;
const HIGH_FRAMES: usize = 80 * NOMINAL;
/// One packet in this many carries the correction: 0.26 percent, far more
/// than two crystals differ by, and no audible step.
const CORRECTION_PACKETS: u8 = 8;

/// Counters for the owner's diagnostics; none holds sound.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    /// Packets the host collected.
    pub packets: u64,
    /// Frames the owner delivered to an open stream.
    pub delivered: u64,
    /// Frames dropped at a full queue.
    pub overflowed: u64,
    /// Times a running stream ran dry.
    pub starved: u64,
}

/// What the owner reads of the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// The selected setting's bit resolution; 0 while the host has the
    /// input closed, when no sound may be captured for it.
    pub bits: u8,
    pub muted: bool,
    pub counters: Counters,
}

/// A queue of frames that leaves none behind.
struct Queue {
    frames: Box<[[i32; CHANNELS]]>,
    first: usize,
    len: usize,
}

impl Queue {
    fn new() -> Self {
        Self {
            frames: vec![[0; CHANNELS]; RING_FRAMES].into_boxed_slice(),
            first: 0,
            len: 0,
        }
    }
    fn pop(&mut self) -> Option<[i32; CHANNELS]> {
        if self.len == 0 {
            return None;
        }
        let frame = core::mem::take(&mut self.frames[self.first]);
        self.first = (self.first + 1) % self.frames.len();
        self.len -= 1;
        Some(frame)
    }
    /// Whether the oldest frame was dropped for it.
    fn push(&mut self, frame: [i32; CHANNELS]) -> bool {
        let dropped = self.len == self.frames.len() && self.pop().is_some();
        let at = (self.first + self.len) % self.frames.len();
        self.frames[at] = frame;
        self.len += 1;
        dropped
    }
    fn clear(&mut self) {
        while self.pop().is_some() {}
    }
}

pub(super) struct Microphone {
    pub(super) alternate: u8,
    pub(super) controls: Controls,
    queue: Queue,
    /// Whether the queue reached [`PRIME_FRAMES`] since it last ran dry.
    primed: bool,
    /// What the corrected packets add to the nominal size.
    correction: isize,
    /// Packets since the last corrected one.
    since: u8,
    pub(super) counters: Counters,
}

impl Microphone {
    pub(super) fn new() -> Self {
        Self {
            alternate: 0,
            controls: Controls::new(),
            queue: Queue::new(),
            primed: false,
            correction: 0,
            since: 0,
            counters: Counters::default(),
        }
    }

    /// Selects a streaming setting: nothing captured for the last one
    /// reaches the next.
    pub(super) fn select(&mut self, alternate: u8) {
        self.alternate = alternate;
        self.queue.clear();
        self.primed = false;
        self.correction = 0;
        self.since = 0;
    }

    #[cfg(test)]
    pub(super) fn queued(&self) -> usize {
        self.queue.len
    }

    /// Queues frames of the open stream.
    pub(super) fn deliver(&mut self, frames: &[[i32; CHANNELS]]) {
        if frames.is_empty() {
            return;
        }
        if self.primed {
            self.correction = match self.queue.len {
                ..LOW_FRAMES => -1,
                HIGH_FRAMES.. => 1,
                _ => 0,
            };
        }
        for &frame in frames {
            self.counters.overflowed += u64::from(self.queue.push(frame));
        }
        self.counters.delivered += frames.len() as u64;
        self.primed |= self.queue.len >= PRIME_FRAMES;
    }

    /// One isochronous IN packet of `subslot`-byte samples; its bytes.
    pub(super) fn send(&mut self, packet: &mut [u8], subslot: usize) -> usize {
        self.counters.packets += 1;
        self.since += 1;
        let mut frames = NOMINAL;
        if self.since >= CORRECTION_PACKETS {
            self.since = 0;
            if self.primed {
                frames = frames.saturating_add_signed(self.correction);
            }
        }
        let frame = subslot * CHANNELS;
        let frames = frames.min(packet.len() / frame);
        let packet = &mut packet[..frames * frame];
        packet.fill(0);
        if self.primed && self.queue.len < frames {
            self.primed = false;
            self.counters.starved += 1;
        }
        if self.primed {
            for bytes in packet.chunks_exact_mut(frame) {
                let samples = self.queue.pop().unwrap_or_default();
                for (raw, sample) in bytes.chunks_exact_mut(subslot).zip(samples) {
                    let sample = self.controls.apply(sample);
                    raw.copy_from_slice(&sample.to_le_bytes()[4 - subslot..]);
                }
            }
        }
        packet.len()
    }

    /// A standard request to the input's interface or endpoint; `None` for
    /// another's.
    pub(super) fn standard(&mut self, setup: Setup, read: bool) -> Option<Result<Outcome, Stall>> {
        let own = match (setup.kind(), setup.recipient()) {
            (STANDARD, RECIPIENT_INTERFACE) => STREAM_INTERFACE,
            (STANDARD, RECIPIENT_ENDPOINT) => ADDRESS,
            _ => return None,
        };
        if setup.index != own {
            return None;
        }
        Some(match (own, setup.request, read) {
            (_, GET_STATUS, true) => Ok(Outcome::Data(vec![0, 0])),
            (STREAM_INTERFACE, GET_INTERFACE, true) => Ok(Outcome::Data(vec![self.alternate])),
            (STREAM_INTERFACE, SET_INTERFACE, false) if setup.value <= 2 => {
                self.select(setup.value as u8);
                Ok(Outcome::Done)
            }
            // An isochronous endpoint has no halt; the requests succeed.
            (ADDRESS, CLEAR_FEATURE | SET_FEATURE, false) if setup.value == ENDPOINT_HALT => {
                Ok(Outcome::Done)
            }
            _ => Err(Stall),
        })
    }

    /// A class request to one of the input's entities.
    pub(super) fn entity(
        &mut self,
        (entity, selector, channel): (u8, u8, u8),
        request: u8,
        read: bool,
        data: &[u8],
    ) -> Result<Outcome, Stall> {
        match entity {
            CLOCK => super::clock(selector, channel, request, read, data),
            FEATURE => self
                .controls
                .request(selector, channel, request, read, data),
            _ => Err(Stall),
        }
    }
}

/// The input's descriptors in the AudioControl interface.
pub(super) fn control() -> Vec<u8> {
    let mut bytes = vec![8, CS_INTERFACE, CLOCK_SOURCE, CLOCK, 0x01, 0x05, 0, 0];
    bytes.extend_from_slice(&[17, CS_INTERFACE, INPUT_TERMINAL, INPUT]);
    // A microphone; two channels, front left and front right.
    bytes.extend_from_slice(&[0x01, 0x02, 0, CLOCK, CHANNELS as u8, 0x03, 0, 0, 0]);
    bytes.extend_from_slice(&[0, 0, 0, 0]);
    // Master mute and volume read-write.
    bytes.extend_from_slice(&[18, CS_INTERFACE, FEATURE_UNIT, FEATURE, INPUT, 0x0f]);
    bytes.extend_from_slice(&[0; 12]);
    bytes.extend_from_slice(&[12, CS_INTERFACE, OUTPUT_TERMINAL, OUTPUT]);
    // USB streaming.
    bytes.extend_from_slice(&[0x01, 0x01, 0, FEATURE, CLOCK, 0, 0, 0]);
    bytes
}

/// The input's streaming interface, its endpoint polled every `interval`.
pub(super) fn streams(interval: u8) -> Vec<u8> {
    let number = STREAM_INTERFACE as u8;
    let mut bytes = vec![9, INTERFACE, number, 0, 0, 1, 2, 0x20, 0];
    for (alternate, subslot, bits) in SETTINGS {
        let [low, high] = ((PACKET_FRAMES * CHANNELS * usize::from(subslot)) as u16).to_le_bytes();
        bytes.extend_from_slice(&[9, INTERFACE, number, alternate, 1, 1, 2, 0x20, 0]);
        // Format type I, PCM, two channels.
        bytes.extend_from_slice(&[16, CS_INTERFACE, AS_GENERAL, OUTPUT, 0, 1, 1, 0, 0, 0]);
        bytes.extend_from_slice(&[CHANNELS as u8, 0x03, 0, 0, 0, 0]);
        bytes.extend_from_slice(&[6, CS_INTERFACE, FORMAT_TYPE, 1, subslot, bits]);
        // Isochronous, asynchronous, data.
        bytes.extend_from_slice(&[7, ENDPOINT, STREAM, 0x05, low, high, interval]);
        bytes.extend_from_slice(&[8, CS_ENDPOINT, EP_GENERAL, 0, 0, 0, 0, 0]);
    }
    bytes
}

const _: () = assert!(PRIME_FRAMES < RING_FRAMES);
