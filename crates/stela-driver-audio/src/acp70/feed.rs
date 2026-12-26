// SPDX-License-Identifier: GPL-2.0-only
//! The internal microphone for a consumer that opens and closes it: the
//! engine records only between an open and a close, and a close zeroes the
//! DMA ring and the copy buffer. Sound is never logged or kept: a frame
//! exists in the ring, in the copy buffer and in the caller's vector.
use super::{CAPTURE_FORMAT, Controller, Error, Registers, State};
use crate::bus::{dma::memory::PageSource, i2c::Timer};
use alloc::{vec, vec::Vec};

/// One period of the four: 1024 frames, 21.3 ms, the largest the engine's
/// ring admits, so a caller may be 64 ms late between two services.
pub const PERIOD_BYTES: usize = 8192;
const RING_BYTES: u64 = PERIOD_BYTES as u64 * 4;
/// The most frames one service appends.
pub const RING_FRAMES: usize = RING_BYTES as usize / 8;
/// Faults in a row, without a period between them, that end the feed.
const MAX_FAULTS: u8 = 3;

/// Counters for the owner's diagnostics; none holds sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    pub starts: u64,
    pub frames: u64,
    /// Restarts because the caller came after the ring had wrapped.
    pub late: u64,
    /// Whole-block resets after an engine or register fault.
    pub faults: u64,
}

pub struct Feed<'a, R: Registers, T: Timer> {
    controller: Controller<R, T>,
    pages: &'a dyn PageSource,
    period: Vec<u8>,
    consumed: u64,
    faults: u8,
    /// The fault that ended the feed.
    ended: Option<Error>,
    counters: Counters,
}

impl<'a, R: Registers, T: Timer> Feed<'a, R, T> {
    /// Bring the block up and publish its ring, without recording. A
    /// refusal returns the controller, which may keep a published ring.
    #[expect(
        clippy::result_large_err,
        reason = "a refusal returns the owner of the hardware without allocating"
    )]
    pub fn new(
        mut controller: Controller<R, T>,
        pages: &'a dyn PageSource,
    ) -> Result<Self, (Error, Controller<R, T>)> {
        let ready = controller
            .initialize()
            .and_then(|()| controller.prepare_capture(pages, CAPTURE_FORMAT, PERIOD_BYTES));
        match ready {
            Ok(()) => Ok(Self {
                controller,
                pages,
                period: vec![0; PERIOD_BYTES],
                consumed: 0,
                faults: 0,
                ended: None,
                counters: Counters::default(),
            }),
            Err(error) => Err((error, controller)),
        }
    }

    pub fn recording(&self) -> bool {
        self.controller.state() == State::Running
    }

    /// Whether a service with the input closed has anything left to do.
    pub fn idle(&self) -> bool {
        self.ended.is_some() || matches!(self.controller.state(), State::Prepared | State::Stopped)
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    /// Why the feed gives no more sound, once it does.
    pub fn ended(&self) -> Option<Error> {
        self.ended
    }

    /// One turn: record while `open`, appending what completed to `frames`,
    /// MSB-aligned; stop and clear otherwise. An error is a fault the feed
    /// recovered from, or, with [`Self::ended`], the one that ended it.
    pub fn service(&mut self, open: bool, frames: &mut Vec<[i32; 2]>) -> Result<(), Error> {
        if self.ended.is_some() {
            return Ok(());
        }
        let result = if open {
            self.record(frames)
        } else {
            self.close()
        };
        if let Err(error) = result {
            self.period.fill(0);
            self.recover(error);
            return Err(error);
        }
        Ok(())
    }

    fn close(&mut self) -> Result<(), Error> {
        if self.recording() {
            self.controller.stop()?;
            self.controller.clear_stopped_ring()?;
        }
        self.period.fill(0);
        Ok(())
    }

    fn start(&mut self) -> Result<(), Error> {
        self.controller.start()?;
        self.consumed = 0;
        self.counters.starts += 1;
        Ok(())
    }

    fn record(&mut self, frames: &mut Vec<[i32; 2]>) -> Result<(), Error> {
        if !self.recording() {
            return self.start();
        }
        // Lapped: what the ring holds is torn, so it restarts empty. Asked
        // before the copy, whose own check would fault the engine.
        if self.controller.position()?.bytes - self.consumed >= RING_BYTES {
            self.close()?;
            self.counters.late += 1;
            return self.start();
        }
        while let Some(copied) = self.controller.capture_period(&mut self.period)? {
            self.consumed += PERIOD_BYTES as u64;
            self.faults = 0;
            self.counters.frames += copied.frames as u64;
            let (words, _) = self.period.as_chunks::<4>();
            frames.extend(
                words
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| pair.map(i32::from_le_bytes)),
            );
        }
        self.period.fill(0);
        Ok(())
    }

    /// Reset the block, which ends recording and zeroes the ring, and
    /// publish a new ring for the next turn; at the last fault, shut down.
    fn recover(&mut self, error: Error) {
        self.counters.faults += 1;
        self.faults += 1;
        let again = self.faults < MAX_FAULTS
            && self.controller.initialize().is_ok()
            && self
                .controller
                .prepare_capture(self.pages, CAPTURE_FORMAT, PERIOD_BYTES)
                .is_ok();
        if !again {
            // A refused shutdown keeps the ring and the owners.
            let _ = self.controller.shutdown();
            self.ended = Some(error);
        }
    }
}
