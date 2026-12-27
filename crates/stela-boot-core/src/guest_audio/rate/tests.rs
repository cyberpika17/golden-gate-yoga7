use super::*;
use alloc::vec;
use core::f64::consts::TAU;

/// A sine of `hz` in both channels, the right one inverted, from `start`.
fn sine(hz: f64, amplitude: f64, start: usize, frames: usize) -> Vec<Frame> {
    (start..start + frames)
        .map(|n| {
            let sample = (amplitude * (TAU * hz * n as f64 / f64::from(RATE)).sin()) as i32;
            [sample, -sample]
        })
        .collect()
}

/// `batches` of 5 ms read while the output holds `level`; what came out.
fn run(rate: &mut RateMatch, level: usize, start: usize, batches: usize) -> Vec<Frame> {
    const BATCH: usize = 5 * MS;
    let mut out = Vec::new();
    for batch in 0..batches {
        rate.observe(level, BATCH);
        rate.read(&sine(1000.0, 1e9, start + batch * BATCH, BATCH), &mut out);
    }
    out
}

#[test]
fn frames_pass_bit_for_bit_near_the_target_and_while_a_start_settles() {
    let mut rate = RateMatch::new();
    // Far off, but only for the first second.
    assert_eq!(
        run(&mut rate, HIGH, 0, 199),
        sine(1000.0, 1e9, 0, 199 * 240)
    );
    let mut rate = RateMatch::new();
    for level in [REFILL_FRAMES - 19 * MS, REFILL_FRAMES + 19 * MS] {
        assert_eq!(
            run(&mut rate, level, 0, 2000),
            sine(1000.0, 1e9, 0, 2000 * 240)
        );
    }
    assert_eq!((rate.held(), rate.reset()), (0, 0));
}

const HIGH: usize = super::super::HIGH_FRAMES;

/// Engaged in both directions, across batches and through its end, a sine
/// stays a sine: no step from one frame to the next is larger than its own
/// steepest, and at the end the input passes bit for bit again.
#[test]
fn a_corrected_sine_has_no_clicks_and_ends_exact() {
    for (level, back) in [
        (REFILL_FRAMES + 40 * MS, REFILL_FRAMES - 10 * MS),
        (REFILL_FRAMES - 40 * MS, REFILL_FRAMES + 10 * MS),
    ] {
        let mut rate = RateMatch::new();
        let mut out = run(&mut rate, level, 0, 1000);
        assert_ne!(rate.correction, 0);
        assert!(rate.held() <= 3, "{}", rate.held());
        let read = 1000 * 240 - rate.held();
        let moved = out.len().abs_diff(read);
        assert_eq!(out.len() > read, level < REFILL_FRAMES);
        // 1.5 % of the four seconds after the first, of what goes out.
        assert!((2_830..=2_930).contains(&moved), "{moved}");
        out.extend(run(&mut rate, back, 240_000, 400));
        assert_eq!((rate.correction, rate.held()), (0, 0));
        let steepest = 1e9 * TAU * 1000.0 / f64::from(RATE) * 1.02;
        for pair in out.windows(2) {
            let step = f64::from(pair[1][0]) - f64::from(pair[0][0]);
            assert!(step.abs() <= steepest, "{pair:?}");
            assert!(pair[0][0].abs_diff(-pair[0][1]) <= 2, "{pair:?}");
        }
        assert!(
            out.ends_with(&sine(1000.0, 1e9, 1390 * 240, 10 * 240)),
            "exact again"
        );
    }
}

#[test]
fn full_scale_never_wraps() {
    let (low, high) = (i32::MIN, i32::MAX);
    for frames in [
        [low, high, high, low],
        [high, low, low, high],
        [low, high, low, high],
        [high; 4],
        [low; 4],
    ] {
        assert_eq!(between(frames, 0), frames[1]);
        // The curve may swing past the scale by an eighth: held at it, never
        // round to the other sign.
        let middle = i64::from(between(frames, ONE / 2));
        let line = (i64::from(frames[1]) + i64::from(frames[2])) / 2;
        assert!((middle - line).abs() <= 1 << 29, "{frames:?}: {middle}");
        let near = between(frames, ONE - 1);
        assert_eq!(near.signum(), frames[2].signum(), "{frames:?}: {near}");
    }
}

#[test]
fn what_is_taken_fits_the_room() {
    let mut rate = RateMatch::new();
    assert_eq!(rate.fits(500), 500);
    run(&mut rate, REFILL_FRAMES - 60 * MS, 0, 1000);
    assert!(rate.correction < 0);
    for room in [0, 3, 4, 100, 5_000, HIGH] {
        let mut out = vec![];
        let take = rate.fits(room);
        rate.read(&sine(1000.0, 1e9, 0, take), &mut out);
        assert!(out.len() <= room, "{} of {room}", out.len());
    }
}
