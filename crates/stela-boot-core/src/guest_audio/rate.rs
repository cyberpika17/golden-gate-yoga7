//! The guest's sound played at the host's pace. The two clocks differ: by
//! some parts in a million for good, and by up to one in a hundred while the
//! engine's count repays time it lost to a stall (its `SLEW_PARTS`), which
//! took minutes on a busy laptop. Frames past what the output holds would
//! have to be dropped then, a click each time. Instead the sound is read
//! slightly faster or slower ([`RateMatch`]), as PipeWire's `rate_match` and
//! Core Audio's drift correction do.
//!
//! While the clocks agree, frames pass bit for bit. Integers alone: the
//! loader is built without floating-point registers.
use super::{MS, REFILL_FRAMES};
use alloc::vec::Vec;
use stela_soc::usb::audio::{CHANNELS, RATE};

type Frame = [i32; CHANNELS];

/// One frame of position.
const ONE: i64 = 1 << 32;
/// How far the output may stray from [`REFILL_FRAMES`] before the rate is
/// touched: more than a service turn's batch moves it.
const ENGAGE: i64 = 20 * MS as i64;
/// The correction per frame astray: 1 % at [`ENGAGE`], so a guest 0.6 %
/// fast settles 12 ms over the target and a past error halves in 1.4 s.
const PER_FRAME: i64 = ONE / 100 / ENGAGE;
/// The most the rate moves, 1.5 %: over the engine's 1 %, and a quarter of
/// a semitone.
const MOST: i64 = ONE / 1000 * 15;
/// The least while it is engaged, so it comes to its end.
const LEAST: i64 = ONE / 1000;
/// The frames the level is averaged over, 500 ms: longer than a batch, and
/// shorter than the 2 s in which the correction acts.
const AVERAGE: i64 = RATE as i64 / 2;
/// Frames after a start or a refill that say nothing of the clocks.
const SETTLE: usize = RATE as usize;
/// Fraction bits of the averaged level.
const LEVEL_SHIFT: u32 = 16;

pub(super) struct RateMatch {
    /// What the output holds after each batch, averaged.
    level: i64,
    /// Frames since the start, up to [`SETTLE`].
    seen: usize,
    /// How much faster than one to one the frames are read, in parts of
    /// [`ONE`]; negative reads slower and 0 passes them through.
    correction: i64,
    /// While engaged: the last frame read, then those not yet read.
    /// Otherwise empty.
    window: Vec<Frame>,
    /// The last frame that passed through.
    last: Frame,
    /// Where between `window[1]` and `window[2]` the next frame is.
    phase: i64,
}

impl RateMatch {
    pub fn new() -> Self {
        Self {
            level: (REFILL_FRAMES as i64) << LEVEL_SHIFT,
            seen: 0,
            correction: 0,
            window: Vec::new(),
            last: [0; CHANNELS],
            phase: 0,
        }
    }

    /// Start anew, at a stream's start or after silence went in between:
    /// how many frames waited here and are gone.
    pub fn reset(&mut self) -> usize {
        let held = self.held();
        *self = Self::new();
        held
    }

    /// Frames taken in and not yet read: the few the next one needs.
    pub fn held(&self) -> usize {
        self.window.len().saturating_sub(1)
    }

    /// How many frames to take so that at most `room` come out.
    pub fn fits(&self, room: usize) -> usize {
        if self.correction == 0 {
            room
        } else {
            room.saturating_sub(room / 64 + 4)
        }
    }

    /// Note that the output holds `level` frames with this batch of
    /// `frames`, and choose the rate it is read at.
    pub fn observe(&mut self, level: usize, frames: usize) {
        let weight = (frames as i64).min(AVERAGE);
        self.level += (((level as i64) << LEVEL_SHIFT) - self.level) * weight / AVERAGE;
        self.seen = (self.seen + frames).min(SETTLE);
        let error = (self.level >> LEVEL_SHIFT) - REFILL_FRAMES as i64;
        let strength = (error.abs() * PER_FRAME).clamp(LEAST, MOST);
        self.correction = match self.correction.signum() {
            0 if self.seen < SETTLE || error.abs() < ENGAGE => return,
            0 => {
                self.window.push(self.last);
                self.phase = 0;
                strength * error.signum()
            }
            // Past the target the least correction goes on to the next
            // whole frame ([`Self::read`]).
            way if error * way <= 0 => LEAST * way,
            way => strength * way,
        };
    }

    /// Whether the correction has done its work and ends at the next frame
    /// it meets whole.
    fn ending(&self) -> bool {
        let error = (self.level >> LEVEL_SHIFT) - REFILL_FRAMES as i64;
        error * self.correction.signum() <= 0
    }

    /// Append `frames` to `out` at the chosen rate.
    pub fn read(&mut self, frames: &[Frame], out: &mut Vec<Frame>) {
        let Some(&last) = frames.last() else {
            return;
        };
        self.last = last;
        if self.correction == 0 {
            out.extend_from_slice(frames);
            return;
        }
        self.window.extend_from_slice(frames);
        let (ending, mut at) = (self.ending(), 1);
        while let Some(&[before, from, to, after]) = self.window[at - 1..].first_chunk::<4>() {
            out.push(core::array::from_fn(|channel| {
                between(
                    [before, from, to, after].map(|frame| frame[channel]),
                    self.phase,
                )
            }));
            let next = self.phase + ONE + self.correction;
            at += (next >> 32) as usize;
            let phase = next & (ONE - 1);
            // Reading faster the phase grows, and slower it shrinks, until
            // it passes a whole frame: less than [`LEAST`] of one off it.
            let wrapped = if self.correction > 0 {
                phase < self.phase
            } else {
                phase > self.phase
            };
            if ending && wrapped {
                at += usize::from(self.correction < 0);
                out.extend_from_slice(&self.window[at..]);
                self.window.clear();
                (self.correction, self.phase) = (0, 0);
                return;
            }
            self.phase = phase;
        }
        self.window.drain(..at - 1);
    }
}

/// The curve through `from` and `to` (Catmull-Rom, which takes its slopes
/// from the frames on either side) at `phase` parts of [`ONE`] between them.
fn between([before, from, to, after]: [i32; 4], phase: i64) -> i32 {
    // 15 bits of phase keep each product, of at most 35 bits more, in 64.
    let t = phase >> 17;
    let [before, from, to, after] = [before, from, to, after].map(i64::from);
    let cubic = after - before + 3 * (from - to);
    let square = 2 * before - 5 * from + 4 * to - after;
    let slope = to - before;
    let curve = (((((cubic * t) >> 15) + square) * t) >> 15) + slope;
    (from + ((curve * t) >> 16)).clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

#[cfg(test)]
mod tests;
