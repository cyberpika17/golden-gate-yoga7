//! The guest's sound on its way to the host (`--audio`). macOS plays into
//! the USB Audio Class 2.0 speaker on its native hub
//! (`stela_soc::usb::audio`), which holds 200 ms of 48 kHz stereo frames as
//! 32-bit samples, MSB-aligned. A service turn takes them and hands them to
//! a [`Router`], which either writes them to a host output in that
//! output's own format or drops them, counted, when no host output started,
//! saying why once.
//!
//! Service turns come late (50 to 90 ms between turns on a busy laptop), so
//! a stream starts on [`REFILL_FRAMES`] of silence ([`Router::prime`]) and
//! its sound stays that far ahead. The sound waiting at a late turn is what
//! played meanwhile, so it goes in as it is and brings the output back to
//! the target. Only when the output and that sound together are below
//! [`LOW_FRAMES`] is silence put in front, to the target, and an output
//! that ran dry or needed that is counted as an underrun. Frames past
//! [`HIGH_FRAMES`] are dropped. The guest's clock and the host's drift
//! apart: `rate` reads the sound slightly faster or slower to keep the
//! target. Every count is in stereo frames.
//!
//! The format is converted, never guessed: 16-bit output takes each
//! sample's top 16 bits; 20, 24 and 32-bit output a 32-bit container with
//! the sample MSB-justified and the bits below the resolution cleared (as
//! Linux's HDA PCM carries them); a mono output the average of the two
//! channels, and an output of more channels the stereo pair in its first
//! two, the rest silent. An output at another rate than 48 kHz, of 8-bit
//! samples or of no channels is refused with a line, and the frames then
//! dropped: there is no rate conversion.
use alloc::{boxed::Box, format, string::String, vec::Vec};
use core::fmt;
use stela_drivers::audio::PcmFormat;
use stela_soc::usb::audio::{CHANNELS, Counters as GuestCounters, RATE, RING_FRAMES};

mod rate;
use rate::RateMatch;

/// Frames per millisecond at the guest's rate.
const MS: usize = RATE as usize / 1000;
/// The least the output and the sound waiting for it should hold together
/// while the guest streams, 40 ms: less would run dry at the next turn that
/// is late.
pub const LOW_FRAMES: usize = 40 * MS;
/// How far ahead of the output the guest's sound is kept, and what silence
/// starts a stream or tops a starved one up to: 100 ms, over the 90 ms a
/// busy laptop's turns came apart, and under the 120 ms a running stream
/// was kept at before.
pub const REFILL_FRAMES: usize = 100 * MS;
/// The most an output holds; frames past it are dropped. The guest's whole
/// ring, 200 ms, so all that waited behind a late turn goes in; `rate`
/// brings the output back to the target from there.
pub const HIGH_FRAMES: usize = RING_FRAMES;

/// Whether macOS is listening to its microphone: it has the input open and
/// collects its packets, one a millisecond. A guest that hung or slept with
/// the input open collects none, and [`Listening::LAPSE`] later the
/// microphone is off until it does again.
#[derive(Clone, Copy, Debug, Default)]
pub struct Listening {
    open: bool,
    packets: u64,
    /// When the input opened or the last packet was seen collected.
    since: u64,
}

impl Listening {
    /// In thousandths of the counter's rate: half a second.
    const LAPSE: u64 = 500;

    /// `now` counts at `hz`; `packets` is the input's own count.
    pub fn observe(&mut self, open: bool, packets: u64, now: u64, hz: u64) -> bool {
        if (open && !self.open) || packets != self.packets {
            self.since = now;
        }
        (self.open, self.packets) = (open, packets);
        open && now.wrapping_sub(self.since) < hz / 1000 * Self::LAPSE
    }
}

/// Why a host output's format is not played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Another rate than the guest's 48 kHz: no rate conversion.
    Rate(u32),
    /// A resolution with no signed container (8-bit HDA PCM is unsigned).
    Bits(u8),
    Channels(u8),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rate(rate) => write!(
                f,
                "rate={rate}: the guest speaker runs at {RATE} Hz and nothing converts the rate"
            ),
            Self::Bits(bits) => write!(f, "bits={bits}: only 16, 20, 24 and 32-bit samples"),
            Self::Channels(channels) => write!(f, "channels={channels}"),
        }
    }
}

/// The guest's frames in one host output's format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoder {
    format: PcmFormat,
    /// Bytes of one sample's container.
    container: usize,
}

impl Encoder {
    pub fn new(format: PcmFormat) -> Result<Self, Refusal> {
        if format.rate != RATE {
            return Err(Refusal::Rate(format.rate));
        }
        let container = match format.bits {
            16 => 2,
            20 | 24 | 32 => 4,
            bits => return Err(Refusal::Bits(bits)),
        };
        if format.channels == 0 {
            return Err(Refusal::Channels(0));
        }
        Ok(Self { format, container })
    }

    pub fn format(&self) -> PcmFormat {
        self.format
    }

    pub fn frame_bytes(&self) -> usize {
        self.container * usize::from(self.format.channels)
    }

    /// One sample, MSB-aligned in 32 bits, in the output's container.
    fn sample(&self, sample: i32, out: &mut Vec<u8>) {
        if self.container == 2 {
            out.extend_from_slice(&((sample >> 16) as i16).to_le_bytes());
        } else {
            let mask = (!0u32 << (32 - u32::from(self.format.bits))) as i32;
            out.extend_from_slice(&(sample & mask).to_le_bytes());
        }
    }

    /// Append `frames` in the output's layout.
    pub fn encode(&self, frames: &[[i32; CHANNELS]], out: &mut Vec<u8>) {
        out.reserve(frames.len() * self.frame_bytes());
        let channels = usize::from(self.format.channels);
        for &[left, right] in frames {
            if channels == 1 {
                self.sample((left >> 1) + (right >> 1), out);
                continue;
            }
            self.sample(left, out);
            self.sample(right, out);
            for _ in 2..channels {
                self.sample(0, out);
            }
        }
    }
}

/// A host device that plays PCM at its own pace: an HD Audio stream's
/// cyclic buffer, or a USB audio sink.
pub trait HostOutput {
    /// What it plays; [`Encoder::new`] decides whether the guest's sound
    /// can go to it.
    fn format(&self) -> PcmFormat;
    /// Frames written and not yet played. Also each turn's look
    /// ([`Router::service`]): a cyclic buffer zeroes what it played here, so
    /// it plays silence, never old sound, once nothing is written.
    fn queued(&mut self) -> Result<usize, String>;
    /// Queue whole frames of PCM in [`HostOutput::format`].
    fn write(&mut self, pcm: &[u8]) -> Result<(), String>;
    /// What it is, for the log: `codec=10ec0256 pin=0x14`.
    fn describe(&self) -> String;
}

/// What an output held at its last look, for a turn that finds the host
/// drivers busy: it played on since, so the old count would have the router
/// take a draining output for a full one and drop the guest's sound.
#[derive(Clone, Copy, Debug, Default)]
pub struct Held {
    frames: usize,
    at: u64,
}

impl Held {
    /// `frames` held when the counter read `at`.
    pub fn new(frames: usize, at: u64) -> Self {
        Self { frames, at }
    }

    /// What is left at `now`, the counter running at `hz`.
    pub fn left(&self, now: u64, hz: u64) -> usize {
        let elapsed = u128::from(now.saturating_sub(self.at));
        let played = elapsed * u128::from(RATE) / u128::from(hz.max(1));
        self.frames
            .saturating_sub(usize::try_from(played).unwrap_or(usize::MAX))
    }
}

/// What the router did since it was made, in stereo frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// Frames of the guest's sound written to the host output.
    pub played: u64,
    /// Frames dropped: past the high mark, or with no output to take them.
    pub dropped: u64,
    /// Times the output ran dry, or was topped up with silence, while the
    /// guest streamed: each a gap in the sound.
    pub underruns: u64,
    /// Silence written for those underruns.
    pub silence: u64,
    /// Frames fewer written than taken by reading them faster, and more by
    /// reading them slower: none of the sound is missing for them.
    pub trimmed: u64,
    pub stretched: u64,
}

enum Route {
    /// No output: the frames are dropped.
    Dropping,
    Playing {
        output: Box<dyn HostOutput>,
        encoder: Encoder,
        /// The guest's stream has played since it last stopped: an empty
        /// output is an underrun, not a start.
        started: bool,
        rate: RateMatch,
    },
}

/// The guest's frames to a host output, or nowhere.
pub struct Router {
    route: Route,
    counters: Counters,
    /// Lines for the boot log, each said once, taken by [`Router::lines`].
    lines: Vec<String>,
    scratch: Vec<u8>,
    /// A batch at the output's rate.
    matched: Vec<[i32; CHANNELS]>,
    /// The least and the last the output held as sound came for it, since
    /// the last [`Router::report_host`].
    seen: Option<(usize, usize)>,
}

/// The line for an output the frames go to.
fn output_line(output: &dyn HostOutput) -> String {
    let format = output.format();
    format!(
        "AUDIO host output {} rate={} bits={} channels={}\n",
        output.describe(),
        format.rate,
        format.bits,
        format.channels
    )
}

/// The line for frames that go nowhere, and why.
fn dropping_line(why: &str) -> String {
    format!("AUDIO host output none: {why}; the guest speaker's sound is dropped\n")
}

/// Why no host output took the guest's sound, by how many host HD Audio
/// controllers the probe attached.
pub fn no_output(hda_controllers: usize) -> String {
    match hda_controllers {
        0 => String::from(
            "no host HD Audio controller is attached (the HOST PCI and HD Audio native lines \
             say why)",
        ),
        n => format!(
            "{n} host HD Audio controller(s) attached, but no output was started on them \
             (the HOST HD AUDIO output line says why)"
        ),
    }
}

impl Router {
    /// A router to `output`, or, with `Err(why)`, to nowhere.
    pub fn new(output: Result<Box<dyn HostOutput>, String>) -> Self {
        let mut router = Self {
            route: Route::Dropping,
            counters: Counters::default(),
            lines: Vec::new(),
            scratch: Vec::new(),
            matched: Vec::new(),
            seen: None,
        };
        match output {
            Err(why) => router.lines.push(dropping_line(&why)),
            Ok(output) => match Encoder::new(output.format()) {
                Ok(encoder) => {
                    router.lines.push(output_line(&*output));
                    router.route = Route::Playing {
                        output,
                        encoder,
                        started: false,
                        rate: RateMatch::new(),
                    };
                }
                Err(refusal) => router.lines.push(dropping_line(&format!(
                    "{} refused, {refusal}",
                    output.describe()
                ))),
            },
        }
        router
    }

    /// Whether frames reach a host output.
    pub fn playing(&self) -> bool {
        matches!(self.route, Route::Playing { .. })
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    /// The lines to log since the last call.
    pub fn lines(&mut self) -> Vec<String> {
        core::mem::take(&mut self.lines)
    }

    /// The guest stopped streaming: the output may drain without an
    /// underrun.
    pub fn idle(&mut self) {
        if let Route::Playing { started, rate, .. } = &mut self.route {
            *started = false;
            self.counters.trimmed += rate.reset() as u64;
        }
    }

    /// The guest streams: at its start, silence up to [`REFILL_FRAMES`]
    /// goes in front of its sound, so the first turn that is late leaves no
    /// gap in it. Nothing once it has started.
    pub fn prime(&mut self) {
        let Route::Playing {
            output,
            encoder,
            started,
            ..
        } = &mut self.route
        else {
            return;
        };
        if *started {
            return;
        }
        *started = true;
        let primed = output.queued().and_then(|queued| {
            let silence = REFILL_FRAMES.saturating_sub(queued);
            self.scratch.clear();
            self.scratch.resize(silence * encoder.frame_bytes(), 0);
            output.write(&self.scratch)
        });
        if let Err(why) = primed {
            self.fail(&why);
        }
    }

    /// An output that failed stops the route, said once.
    fn fail(&mut self, why: &str) {
        let line = dropping_line(&format!("the host output failed: {why}"));
        self.lines.push(line);
        self.route = Route::Dropping;
    }

    /// Look at the output each service turn, frames or not, so what it
    /// played is cleared behind it ([`HostOutput::queued`]).
    pub fn service(&mut self) {
        let Route::Playing { output, .. } = &mut self.route else {
            return;
        };
        if let Err(why) = output.queued() {
            self.fail(&why);
        }
    }

    /// Frames the guest sent, to the output as far as it has room.
    pub fn play(&mut self, frames: &[[i32; CHANNELS]]) {
        let Route::Playing {
            output,
            encoder,
            started,
            rate,
        } = &mut self.route
        else {
            self.counters.dropped += frames.len() as u64;
            return;
        };
        if frames.is_empty() {
            return;
        }
        let mut queued = match output.queued() {
            Ok(queued) => queued,
            Err(why) => {
                self.counters.dropped += frames.len() as u64;
                self.fail(&why);
                return;
            }
        };
        let least = self.seen.map_or(queued, |(least, _)| least.min(queued));
        self.seen = Some((least, queued));
        self.scratch.clear();
        let starved = queued + frames.len() < LOW_FRAMES;
        if *started && (queued == 0 || starved) {
            self.counters.underruns += 1;
        }
        if *started && starved {
            let silence = REFILL_FRAMES - queued;
            self.scratch.resize(silence * encoder.frame_bytes(), 0);
            self.counters.silence += silence as u64;
            self.counters.trimmed += rate.reset() as u64;
            queued = REFILL_FRAMES;
        }
        *started = true;
        let take = frames
            .len()
            .min(rate.fits(HIGH_FRAMES.saturating_sub(queued)));
        rate.observe(queued + take, take);
        let taken = rate.held() + take;
        self.matched.clear();
        rate.read(&frames[..take], &mut self.matched);
        let read = taken - rate.held();
        encoder.encode(&self.matched, &mut self.scratch);
        if let Err(why) = output.write(&self.scratch) {
            self.counters.dropped += frames.len() as u64;
            self.fail(&why);
            return;
        }
        let played = self.matched.len();
        self.counters.played += played as u64;
        self.counters.trimmed += read.saturating_sub(played) as u64;
        self.counters.stretched += played.saturating_sub(read) as u64;
        self.counters.dropped += (frames.len() - take) as u64;
    }

    /// The periodic counters line, with the guest speaker's own.
    pub fn report(&self, guest: &GuestCounters) -> String {
        let Counters {
            played,
            dropped,
            underruns,
            ..
        } = self.counters;
        format!(
            "AUDIO frames played={played} dropped={dropped} underruns={underruns} \
             guest_received={} guest_overflowed={} guest_split_bytes={}\n",
            guest.received, guest.overflowed, guest.split
        )
    }

    /// How close the output came to running dry since the last such line,
    /// `gap_ms` being the longest between two turns meanwhile, and which
    /// output it is, as the start's lines may be gone from a long log.
    /// `None` when no sound came for an output.
    pub fn report_host(&mut self, gap_ms: u64) -> Option<String> {
        let Route::Playing { output, .. } = &self.route else {
            return None;
        };
        let (least, last) = self.seen.take()?;
        let Counters {
            silence,
            trimmed,
            stretched,
            ..
        } = self.counters;
        Some(format!(
            "AUDIO host queue_ms={} least_ms={} longest_gap_ms={gap_ms} silence={silence} \
             trimmed={trimmed} stretched={stretched} {}\n",
            last / MS,
            least / MS,
            output.describe()
        ))
    }
}

/// The guest's streaming setting, as the speaker's status reports it, for a
/// line at each start and stop.
#[derive(Default)]
pub struct Stream {
    bits: u8,
}

impl Stream {
    /// The line for a change to `bits` (0 while idle); `None` without one.
    pub fn observe(&mut self, bits: u8) -> Option<String> {
        let before = core::mem::replace(&mut self.bits, bits);
        match (before, bits) {
            (a, b) if a == b => None,
            (_, 0) => Some(String::from("AUDIO guest stream stopped\n")),
            (_, bits) => Some(format!(
                "AUDIO guest stream started bits={bits} rate={RATE} channels={CHANNELS}\n"
            )),
        }
    }
}

/// The guest's volume and mute, as the speaker's status reports them, for a
/// line at each change, which tells whether the volume keys change it: at
/// most one a second, the last of a burst always among them.
#[derive(Default)]
pub struct Level {
    /// The volume in 1/256 dB and mute last said, and when.
    said: Option<(i16, bool, u64)>,
}

impl Level {
    /// The line for `volume` and `muted` at `millis`; `None` without a
    /// change or within a second of the last line, where a later call says
    /// it.
    pub fn observe(&mut self, volume: i16, muted: bool, millis: u64) -> Option<String> {
        if let Some((said, mute, at)) = self.said
            && ((said, mute) == (volume, muted) || millis.wrapping_sub(at) < 1000)
        {
            return None;
        }
        self.said = Some((volume, muted, millis));
        let tenths = i32::from(volume).unsigned_abs() * 10 / 256;
        Some(format!(
            "AUDIO guest volume {}{}.{} dB muted={muted}\n",
            if volume < 0 { "-" } else { "" },
            tenths / 10,
            tenths % 10
        ))
    }
}

#[cfg(test)]
mod tests;
