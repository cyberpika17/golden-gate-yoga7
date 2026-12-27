use super::*;
use alloc::rc::Rc;
use core::cell::RefCell;

const STEREO16: PcmFormat = PcmFormat {
    rate: 48_000,
    bits: 16,
    channels: 2,
};

/// What a fake output saw: the bytes written, and how many frames it still
/// holds, which a test drains to stand for the device playing.
#[derive(Default)]
struct Seen {
    bytes: Vec<u8>,
    queued: usize,
    /// Calls of `queued`: the router's looks.
    looks: usize,
    fail_queued: Option<String>,
    fail_write: Option<String>,
}

struct Fake {
    format: PcmFormat,
    seen: Rc<RefCell<Seen>>,
}

impl HostOutput for Fake {
    fn format(&self) -> PcmFormat {
        self.format
    }
    fn queued(&mut self) -> Result<usize, String> {
        let mut seen = self.seen.borrow_mut();
        seen.looks += 1;
        match &seen.fail_queued {
            Some(why) => Err(why.clone()),
            None => Ok(seen.queued),
        }
    }
    fn write(&mut self, pcm: &[u8]) -> Result<(), String> {
        let mut seen = self.seen.borrow_mut();
        if let Some(why) = &seen.fail_write {
            return Err(why.clone());
        }
        let frame = Encoder::new(self.format).unwrap().frame_bytes();
        assert_eq!(pcm.len() % frame, 0, "whole frames only");
        seen.bytes.extend_from_slice(pcm);
        seen.queued += pcm.len() / frame;
        Ok(())
    }
    fn describe(&self) -> String {
        String::from("codec=10ec0256 pin=0x14")
    }
}

fn routed(format: PcmFormat) -> (Router, Rc<RefCell<Seen>>) {
    let seen = Rc::new(RefCell::new(Seen::default()));
    let router = Router::new(Ok(Box::new(Fake {
        format,
        seen: seen.clone(),
    })));
    (router, seen)
}

/// Frames whose samples count up, MSB-aligned as the speaker keeps them.
fn frames(n: usize) -> Vec<[i32; 2]> {
    (0..n as i32)
        .map(|i| [(i + 1) << 16, -((i + 1) << 16)])
        .collect()
}

#[test]
fn frames_reach_the_output_in_order_in_its_format() {
    let (mut router, seen) = routed(STEREO16);
    assert_eq!(
        router.lines(),
        ["AUDIO host output codec=10ec0256 pin=0x14 rate=48000 bits=16 channels=2\n"]
    );
    assert!(router.playing());
    router.play(&frames(3));
    let expected: Vec<u8> = [1i16, -1, 2, -2, 3, -3]
        .iter()
        .flat_map(|s| s.to_le_bytes())
        .collect();
    assert_eq!(seen.borrow().bytes, expected);
    assert_eq!(
        router.counters(),
        Counters {
            played: 3,
            ..Counters::default()
        }
    );
    // Nothing more to say until something changes.
    assert!(router.lines().is_empty());
}

#[test]
fn each_format_takes_the_samples_as_hda_carries_them() {
    let frame = [[0x1234_5678i32, -0x0123_4567]];
    let encoded = |bits, channels| {
        let encoder = Encoder::new(PcmFormat {
            rate: 48_000,
            bits,
            channels,
        })
        .unwrap();
        let mut out = Vec::new();
        encoder.encode(&frame, &mut out);
        assert_eq!(out.len(), encoder.frame_bytes());
        out
    };
    let words =
        |samples: &[i32]| -> Vec<u8> { samples.iter().flat_map(|s| s.to_le_bytes()).collect() };
    // 16-bit: the top half of each sample.
    assert_eq!(
        encoded(16, 2),
        [0x1234i16, (-0x0123_4567i32 >> 16) as i16]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect::<Vec<_>>()
    );
    // 20, 24, 32-bit: a 32-bit container, MSB-justified, low bits cleared.
    assert_eq!(encoded(24, 2), words(&[0x1234_5600, -0x0123_4567 & !0xff]));
    assert_eq!(encoded(20, 2), words(&[0x1234_5000, -0x0123_4567 & !0xfff]));
    assert_eq!(encoded(32, 2), words(&[0x1234_5678, -0x0123_4567]));
    // Mono: the average; more channels: the pair first, the rest silent.
    let mono = (0x1234_5678 >> 1) + (-0x0123_4567 >> 1);
    assert_eq!(encoded(32, 1), words(&[mono]));
    assert_eq!(encoded(32, 4), words(&[0x1234_5678, -0x0123_4567, 0, 0]));
}

#[test]
fn a_format_that_needs_converting_beyond_bits_and_channels_is_refused() {
    for (format, refusal) in [
        (
            PcmFormat {
                rate: 44_100,
                ..STEREO16
            },
            Refusal::Rate(44_100),
        ),
        (
            PcmFormat {
                bits: 8,
                ..STEREO16
            },
            Refusal::Bits(8),
        ),
        (
            PcmFormat {
                channels: 0,
                ..STEREO16
            },
            Refusal::Channels(0),
        ),
    ] {
        assert_eq!(Encoder::new(format), Err(refusal));
        let (mut router, seen) = routed(format);
        assert!(!router.playing());
        let lines = router.lines();
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].starts_with("AUDIO host output none: codec=10ec0256 pin=0x14 refused, "),
            "{}",
            lines[0]
        );
        // Refused, the frames are dropped and counted, never written.
        router.play(&frames(10));
        assert!(seen.borrow().bytes.is_empty());
        assert_eq!(router.counters().dropped, 10);
    }
    assert!(
        Refusal::Rate(44_100)
            .to_string()
            .contains("nothing converts the rate")
    );
}

/// No host output started: the guest keeps its speaker, its frames are
/// dropped and counted, and the boot log says why once.
#[test]
fn without_an_output_frames_are_dropped_and_why_said_once() {
    let mut router = Router::new(Err(no_output(0)));
    assert!(!router.playing());
    let lines = router.lines();
    assert_eq!(
        lines,
        [String::from(
            "AUDIO host output none: no host HD Audio controller is attached (the HOST PCI \
             and HD Audio native lines say why); the guest speaker's sound is dropped\n"
        )]
    );
    for _ in 0..5 {
        router.play(&frames(240));
    }
    assert!(router.lines().is_empty());
    assert_eq!(
        router.counters(),
        Counters {
            dropped: 1200,
            ..Counters::default()
        }
    );
    assert!(no_output(1).starts_with("1 host HD Audio controller(s) attached"));
    let guest = GuestCounters {
        received: 1300,
        overflowed: 100,
        split: 2,
    };
    assert_eq!(
        router.report(&guest),
        "AUDIO frames played=0 dropped=1200 underruns=0 guest_received=1300 \
         guest_overflowed=100 guest_split_bytes=2\n"
    );
}

#[test]
fn the_output_holds_at_most_the_high_mark_and_drops_the_rest() {
    let (mut router, seen) = routed(STEREO16);
    router.play(&frames(HIGH_FRAMES + 500));
    assert_eq!(seen.borrow().queued, HIGH_FRAMES);
    assert_eq!(router.counters().played, HIGH_FRAMES as u64);
    assert_eq!(router.counters().dropped, 500);
    // Full, the next frames are dropped until it plays some.
    router.play(&frames(10));
    assert_eq!(router.counters().dropped, 510);
    seen.borrow_mut().queued -= 100;
    router.play(&frames(150));
    assert_eq!(seen.borrow().queued, HIGH_FRAMES);
    assert_eq!(router.counters().played, HIGH_FRAMES as u64 + 100);
    assert_eq!(router.counters().underruns, 0);
}

#[test]
fn a_starved_output_is_topped_up_with_silence_and_counted() {
    let (mut router, seen) = routed(STEREO16);
    // The first frames start the stream: an empty output is no underrun.
    router.play(&frames(48));
    assert_eq!(router.counters().underruns, 0);
    // The device played everything before the next service.
    seen.borrow_mut().queued = 0;
    seen.borrow_mut().bytes.clear();
    router.play(&frames(48));
    let counters = router.counters();
    assert_eq!(
        (counters.underruns, counters.silence),
        (1, REFILL_FRAMES as u64)
    );
    let seen = seen.borrow();
    assert_eq!(seen.queued, REFILL_FRAMES + 48);
    // The silence goes before the frames.
    assert!(seen.bytes[..REFILL_FRAMES * 4].iter().all(|b| *b == 0));
    assert_eq!(&seen.bytes[REFILL_FRAMES * 4..][..4], &[1, 0, 0xff, 0xff]);
}

#[test]
fn a_guest_stream_that_stopped_starts_again_without_an_underrun() {
    let (mut router, seen) = routed(STEREO16);
    router.play(&frames(48));
    router.idle();
    seen.borrow_mut().queued = 0;
    router.play(&frames(48));
    assert_eq!(router.counters().underruns, 0);
}

#[test]
fn an_output_that_fails_stops_the_route_once() {
    for queued in [true, false] {
        let (mut router, seen) = routed(STEREO16);
        router.lines();
        router.play(&frames(4));
        let failure = Some(String::from("StreamDma { status: 8 }"));
        if queued {
            seen.borrow_mut().fail_queued = failure;
        } else {
            seen.borrow_mut().fail_write = failure;
        }
        router.play(&frames(6));
        assert!(!router.playing());
        assert_eq!(
            router.lines(),
            [String::from(
                "AUDIO host output none: the host output failed: StreamDma { status: 8 }; \
                 the guest speaker's sound is dropped\n"
            )]
        );
        router.play(&frames(5));
        assert!(router.lines().is_empty());
        assert_eq!(router.counters().played, 4);
        assert_eq!(router.counters().dropped, 11);
    }
}

#[test]
fn stream_lines_name_each_start_and_stop_once() {
    let mut stream = Stream::default();
    assert_eq!(stream.observe(0), None);
    assert_eq!(
        stream.observe(16).as_deref(),
        Some("AUDIO guest stream started bits=16 rate=48000 channels=2\n")
    );
    assert_eq!(stream.observe(16), None);
    assert_eq!(
        stream.observe(24).as_deref(),
        Some("AUDIO guest stream started bits=24 rate=48000 channels=2\n")
    );
    assert_eq!(
        stream.observe(0).as_deref(),
        Some("AUDIO guest stream stopped\n")
    );
}

/// Each service turn looks at the output, frames or not, so a cyclic
/// buffer clears what it played; a failed look stops the route once.
#[test]
fn each_turn_looks_at_the_output_and_a_failed_look_stops_the_route() {
    let (mut router, seen) = routed(STEREO16);
    router.lines();
    router.service();
    router.service();
    assert_eq!(seen.borrow().looks, 2);
    assert!(router.playing());
    seen.borrow_mut().fail_queued = Some(String::from("NeedsReset"));
    router.service();
    assert!(!router.playing());
    assert_eq!(
        router.lines(),
        [String::from(
            "AUDIO host output none: the host output failed: NeedsReset; the guest speaker's \
             sound is dropped\n"
        )]
    );
    router.service();
    assert_eq!(seen.borrow().looks, 3);
    assert!(router.lines().is_empty());
    // Without an output there is nothing to look at.
    let mut none = Router::new(Err(no_output(1)));
    none.service();
    assert!(!none.playing());
}

/// The microphone is on only while macOS has its input open and collects
/// from it, and off again half a second after it stops doing either.
#[test]
fn a_guest_that_stops_collecting_is_not_listening() {
    const HZ: u64 = 1_000_000;
    let mut listening = Listening::default();
    assert!(!listening.observe(false, 0, 5 * HZ, HZ));
    // Open, then given time for its first packet.
    assert!(listening.observe(true, 0, 6 * HZ, HZ));
    assert!(listening.observe(true, 0, 6 * HZ + 400_000, HZ));
    assert!(!listening.observe(true, 0, 6 * HZ + 500_000, HZ));
    assert!(listening.observe(true, 1, 9 * HZ, HZ));
    assert!(!listening.observe(false, 1, 9 * HZ + 1, HZ));
    // Hung with the input open; then collecting again.
    assert!(listening.observe(true, 1, 10 * HZ, HZ));
    assert!(listening.observe(true, 900, 11 * HZ, HZ));
    for second in 12..20 {
        assert!(!listening.observe(true, 900, second * HZ, HZ));
    }
    assert!(listening.observe(true, 901, 20 * HZ, HZ));
}

/// A turn 100 ms late: the sound that waited is what the output played
/// meanwhile, so all of it goes in, with no silence in front.
#[test]
fn a_late_turn_neither_drops_sound_nor_adds_silence() {
    let (mut router, seen) = routed(STEREO16);
    router.play(&frames(120 * MS));
    seen.borrow_mut().queued -= 100 * MS;
    seen.borrow_mut().bytes.clear();
    let waited = frames(100 * MS);
    router.play(&waited);
    let mut expected = Vec::new();
    Encoder::new(STEREO16)
        .unwrap()
        .encode(&waited, &mut expected);
    assert!(seen.borrow().bytes == expected, "the sound and no more");
    assert_eq!(seen.borrow().queued, 120 * MS);
    assert_eq!(
        router.counters(),
        Counters {
            played: 220 * MS as u64,
            ..Counters::default()
        }
    );
}

/// An output that ran dry with enough sound waiting is a gap, counted, but
/// not made longer with silence.
#[test]
fn a_dry_output_with_sound_waiting_gets_only_that() {
    let (mut router, seen) = routed(STEREO16);
    router.play(&frames(48));
    seen.borrow_mut().queued = 0;
    router.play(&frames(100 * MS));
    assert_eq!(seen.borrow().queued, 100 * MS);
    let counters = router.counters();
    assert_eq!(
        (counters.underruns, counters.silence, counters.dropped),
        (1, 0, 0)
    );
}

#[test]
fn a_stream_starts_on_silence_once() {
    let (mut router, seen) = routed(STEREO16);
    router.prime();
    assert_eq!(seen.borrow().queued, REFILL_FRAMES);
    router.play(&frames(48));
    seen.borrow_mut().queued -= 90 * MS;
    router.prime();
    assert_eq!(seen.borrow().queued, 10 * MS + 48);
    // Started again on what the output still holds.
    router.idle();
    router.prime();
    assert_eq!(seen.borrow().queued, REFILL_FRAMES);
    assert_eq!(
        router.counters(),
        Counters {
            played: 48,
            ..Counters::default()
        }
    );
    // An output that fails there stops the route as it does elsewhere.
    router.idle();
    seen.borrow_mut().fail_write = Some(String::from("gone"));
    router.prime();
    assert!(!router.playing());
    router.prime();
}

#[test]
fn what_an_output_held_plays_on_while_nobody_looks() {
    const HZ: u64 = 24_000_000;
    let held = Held::new(100 * MS, 5 * HZ);
    let after = |ms: u64| held.left(5 * HZ + ms * (HZ / 1000), HZ);
    assert_eq!(after(0), 100 * MS);
    assert_eq!(after(30), 70 * MS);
    assert_eq!(after(100), 0);
    assert_eq!(after(100_000), 0);
    // Another processor's counter a little behind.
    assert_eq!(held.left(5 * HZ - 7, HZ), 100 * MS);
}

/// An output that plays 48 frames each millisecond. While the drivers are
/// busy it keeps what is written and answers as [`Held`] does.
#[derive(Default)]
struct Device {
    now: u64,
    ring: usize,
    held: Held,
    pending: usize,
    busy: bool,
}

struct Live(Rc<RefCell<Device>>);

impl Device {
    fn exchange(&mut self) {
        if !self.busy {
            self.ring += core::mem::take(&mut self.pending);
            self.held = Held::new(self.ring, self.now);
        }
    }
}

impl HostOutput for Live {
    fn format(&self) -> PcmFormat {
        STEREO16
    }
    fn queued(&mut self) -> Result<usize, String> {
        let mut device = self.0.borrow_mut();
        device.exchange();
        Ok(device.held.left(device.now, 1000) + device.pending)
    }
    fn write(&mut self, pcm: &[u8]) -> Result<(), String> {
        let mut device = self.0.borrow_mut();
        device.pending += pcm.len() / 4;
        device.exchange();
        Ok(())
    }
    fn describe(&self) -> String {
        String::from("live")
    }
}

/// `seconds` of a guest whose clock runs `parts` in a thousand fast, with
/// the milliseconds to the next turn, and whether it finds the drivers
/// busy, from `turn`. The counters, what was received and the least and
/// most the ring held after the first two seconds.
fn stream(
    seconds: u64,
    parts: i64,
    mut turn: impl FnMut() -> (u64, bool),
) -> (Counters, u64, (usize, usize)) {
    let device = Rc::new(RefCell::new(Device::default()));
    let mut router = Router::new(Ok(Box::new(Live(device.clone()))));
    let (mut sent, mut taken, mut next) = (0u64, 0u64, 0);
    let (mut least, mut most) = (usize::MAX, 0);
    for now in 0..seconds * 1000 {
        {
            let mut device = device.borrow_mut();
            device.now = now;
            device.ring = device.ring.saturating_sub(MS);
            if now > 2000 {
                least = least.min(device.ring);
                most = most.max(device.ring);
            }
        }
        sent = now * MS as u64 * (1000 + parts) as u64 / 1000;
        if now == next {
            let (gap, busy) = turn();
            next += gap;
            device.borrow_mut().busy = busy;
            router.prime();
            router.play(&frames((sent - taken) as usize));
            router.service();
            taken = sent;
        }
    }
    let _ = sent;
    // What waits for the rate ends with the stream.
    router.idle();
    let counters = router.counters();
    assert_eq!(
        taken + counters.stretched,
        counters.played + counters.dropped + counters.trimmed
    );
    (counters, taken, (least, most))
}

/// The laptop's guest while its count repaid lost time: 0.6 % fast for
/// minutes. All of the sound plays, that much faster, and the delay stays.
#[test]
fn a_guest_clock_that_runs_off_loses_no_sound() {
    for parts in [6, 10, -6, -10] {
        let (counters, taken, (least, most)) = stream(120, parts, || (5, false));
        assert_eq!(
            (counters.dropped, counters.underruns, counters.silence),
            (0, 0, 0)
        );
        let moved = (taken as i64 * parts / 1000).unsigned_abs();
        let (way, other) = if parts > 0 {
            (counters.trimmed, counters.stretched)
        } else {
            (counters.stretched, counters.trimmed)
        };
        assert!(way > moved * 9 / 10 && way < moved * 11 / 10, "{way}");
        assert!(other < 8, "{other}");
        assert!(least > 60 * MS && most < 135 * MS, "{least} {most}");
    }
    let (counters, taken, _) = stream(60, 0, || (5, false));
    assert_eq!(counters.played, taken);
    assert_eq!((counters.trimmed, counters.stretched), (0, 0));
}

/// Turns 5 to 90 ms apart, one in four finding the drivers busy, on a
/// guest 0.6 % fast: no gap and nothing dropped.
#[test]
fn late_turns_and_busy_drivers_lose_no_sound() {
    let mut random = 0x2545_f491u32;
    let mut next = move || {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        random
    };
    let mut was_busy = false;
    let (counters, _, _) = stream(300, 6, || {
        // A busy turn's sound waits for the next, which is not late too.
        let busy = !was_busy && next().is_multiple_of(4);
        was_busy = busy;
        let gap = if busy || !next().is_multiple_of(8) {
            5
        } else {
            5 + u64::from(next() % 86)
        };
        (gap, busy)
    });
    assert_eq!(
        (counters.dropped, counters.underruns, counters.silence),
        (0, 0, 0)
    );
}

#[test]
fn the_host_line_says_how_near_it_came_to_running_dry() {
    let (mut router, seen) = routed(STEREO16);
    assert_eq!(router.report_host(5), None);
    router.prime();
    router.play(&frames(48));
    seen.borrow_mut().queued = 7 * MS;
    router.play(&frames(50 * MS));
    router.play(&frames(48));
    assert_eq!(
        router.report_host(94).as_deref(),
        Some(
            "AUDIO host queue_ms=57 least_ms=7 longest_gap_ms=94 silence=0 trimmed=0 \
             stretched=0 codec=10ec0256 pin=0x14\n"
        )
    );
    assert_eq!(router.report_host(5), None, "nothing since");
    assert_eq!(Router::new(Err(no_output(0))).report_host(5), None);
}

#[test]
fn volume_lines_say_changes_once_a_second_and_keep_the_last() {
    let mut level = Level::default();
    assert_eq!(
        level.observe(0, false, 5).as_deref(),
        Some("AUDIO guest volume 0.0 dB muted=false\n")
    );
    assert_eq!(level.observe(0, false, 5000), None);
    assert_eq!(
        level.observe(-128, false, 5001).as_deref(),
        Some("AUDIO guest volume -0.5 dB muted=false\n")
    );
    // A burst waits for its second, and then only its end is said.
    assert_eq!(level.observe(-256, false, 5002), None);
    assert_eq!(level.observe(-3200, false, 6000), None);
    assert_eq!(
        level.observe(-3200, false, 6001).as_deref(),
        Some("AUDIO guest volume -12.5 dB muted=false\n")
    );
    // Mute alone is a change.
    assert_eq!(
        level.observe(-3200, true, 9000).as_deref(),
        Some("AUDIO guest volume -12.5 dB muted=true\n")
    );
}
