// SPDX-License-Identifier: GPL-2.0-only
//! The capture feed: records only while its consumer has it open, leaves
//! nothing captured in memory, and survives a late or failing turn.
use super::*;
use crate::acp70::{
    self, LEGACY_ONLY_DMIC,
    feed::{Feed, PERIOD_BYTES},
};

const PERIOD: usize = PERIOD_BYTES / 8;

fn feed(source: &Source) -> (Feed<'_, Model, Time>, Arc<Mutex<Device>>) {
    let (controller, device, _) = fixture70(0x71);
    let Ok(feed) = Feed::new(controller, source) else {
        panic!("the model admits a feed");
    };
    (feed, device)
}

/// Every word of the ring the device has mapped.
fn ring(device: &Arc<Mutex<Device>>) -> Vec<i32> {
    let device = device.lock().unwrap();
    let translation = device.translation.as_ref().unwrap();
    (0..translation.token.bytes)
        .step_by(4)
        .map(|offset| {
            let pointer = translation.cpu.address(offset, 4).unwrap();
            // SAFETY: the model's own live mapping, no concurrent writer.
            unsafe { pointer.as_ptr().cast::<i32>().read_volatile() }
        })
        .collect()
}

fn started(device: &Arc<Mutex<Device>>) -> usize {
    let device = device.lock().unwrap();
    device.writes.iter().filter(|w| **w == (0x2c08, 1)).count()
}

#[test]
fn nothing_is_recorded_until_the_consumer_opens_the_input() {
    let source = Source::new();
    let (mut feed, device) = feed(&source);
    let mut frames = Vec::new();
    for _ in 0..50 {
        feed.service(false, &mut frames).unwrap();
        device.lock().unwrap().advance(PERIOD);
    }
    assert!(frames.is_empty() && feed.idle() && !feed.recording());
    assert_eq!(started(&device), 0);
    assert!(!device.lock().unwrap().master);
    assert!(ring(&device).iter().all(|word| *word == 0));
}

#[test]
fn an_open_input_gets_the_samples_in_order_and_a_close_zeroes_the_ring() {
    let source = Source::new();
    let (mut feed, device) = feed(&source);
    let mut frames = Vec::new();
    let mut at = 0u64;
    for _ in 0..2 {
        feed.service(true, &mut frames).unwrap();
        assert!(feed.recording() && !feed.idle());
        frames.clear();
        let first = at;
        for _ in 0..10 {
            device.lock().unwrap().advance(PERIOD);
            at += PERIOD as u64;
            feed.service(true, &mut frames).unwrap();
        }
        assert_eq!(frames.len(), 10 * PERIOD);
        for (n, frame) in frames.iter().enumerate() {
            let n = first + n as u64;
            assert_eq!(*frame, [sample(n, 0), sample(n, 1)], "frame {n}");
        }
        assert!(ring(&device).iter().any(|word| *word != 0));
        frames.clear();
        feed.service(false, &mut frames).unwrap();
        assert!(frames.is_empty() && feed.idle() && !feed.recording());
        assert!(ring(&device).iter().all(|word| *word == 0));
        // The stopped engine moves nothing.
        device.lock().unwrap().advance(PERIOD);
        assert!(ring(&device).iter().all(|word| *word == 0));
    }
    assert_eq!(started(&device), 2);
    assert_eq!(feed.counters().starts, 2);
    assert_eq!(feed.counters().faults, 0);
}

#[test]
fn a_turn_later_than_the_ring_restarts_without_a_fault() {
    let source = Source::new();
    let (mut feed, device) = feed(&source);
    let mut frames = Vec::new();
    feed.service(true, &mut frames).unwrap();
    device.lock().unwrap().advance(4 * PERIOD);
    feed.service(true, &mut frames).unwrap();
    assert!(frames.is_empty(), "a lapped ring's sound is not delivered");
    assert!(feed.recording());
    let first = device.lock().unwrap().frames;
    device.lock().unwrap().advance(2 * PERIOD);
    feed.service(true, &mut frames).unwrap();
    assert_eq!(frames.len(), 2 * PERIOD);
    assert_eq!(frames[0], [sample(first, 0), sample(first, 1)]);
    let counters = feed.counters();
    assert_eq!((counters.late, counters.faults), (1, 0));
}

#[test]
fn a_fault_resets_the_block_and_repeated_faults_end_the_feed() {
    let source = Source::new();
    let (mut feed, device) = feed(&source);
    let mut frames = Vec::new();
    feed.service(true, &mut frames).unwrap();
    device.lock().unwrap().lost_read = Some(0x2c10);
    assert_eq!(
        feed.service(true, &mut frames),
        Err(Error::RegisterUnavailable(0x2c10))
    );
    assert!(!feed.recording() && feed.ended().is_none());
    // The reset let the old ring go and a new one is published.
    assert_eq!(source.drops.load(Ordering::Relaxed), 1);
    feed.service(true, &mut frames).unwrap();
    device.lock().unwrap().advance(PERIOD);
    feed.service(true, &mut frames).unwrap();
    assert_eq!(frames.len(), PERIOD);

    device.lock().unwrap().start_never = true;
    frames.clear();
    feed.service(false, &mut frames).unwrap();
    for _ in 0..3 {
        assert!(feed.service(true, &mut frames).is_err());
    }
    assert_eq!(feed.ended(), Some(Error::Timeout(Phase::DmaStart)));
    let writes = device.lock().unwrap().writes.len();
    feed.service(true, &mut frames).unwrap();
    assert!(frames.is_empty() && feed.idle());
    assert_eq!(device.lock().unwrap().writes.len(), writes);
}

/// The engine's own DMA error stays latched over the reset, as the shared
/// owner keeps it: the block is shut down for the boot.
#[test]
fn a_latched_dma_error_ends_the_feed_at_once() {
    let source = Source::new();
    let (mut feed, device) = feed(&source);
    let mut frames = Vec::new();
    feed.service(true, &mut frames).unwrap();
    device.lock().unwrap().words[0x1a0c / 4] |= 1 << 29;
    assert!(feed.service(true, &mut frames).is_err());
    assert!(matches!(feed.ended(), Some(Error::DmaFault(_))));
    assert!(frames.is_empty() && !feed.recording() && feed.idle());
    assert_eq!(source.drops.load(Ordering::Relaxed), 1);
    assert!(!device.lock().unwrap().master);
}

#[test]
fn only_the_dmic_only_selector_passes_the_board_s_claim() {
    for selector in [
        None,
        Some(0),
        Some(2),
        Some(4),
        Some(8),
        Some(0x10),
        Some(0x18),
    ] {
        let device = Arc::new(Mutex::new(Device::new(0x71)));
        let clock = device.lock().unwrap().clock.clone();
        let mut config = config();
        config.acp_config = selector;
        // SAFETY: the isolated model, as for `fixture70`.
        let claimed = unsafe {
            acp70::Controller::claim_dmic_only(
                Model(device.clone()),
                Time(clock),
                config,
                Arc::new(Domain(device.clone())),
            )
        };
        assert_eq!(claimed.is_ok(), selector == Some(LEGACY_ONLY_DMIC));
        assert!(device.lock().unwrap().writes.is_empty());
    }
    // The other conditions stay: no microphone child, or `_WOV` of zero.
    for absent in [true, false] {
        let device = Arc::new(Mutex::new(Device::new(0x71)));
        let clock = device.lock().unwrap().clock.clone();
        let mut config = config();
        config.acp_config = Some(LEGACY_ONLY_DMIC);
        if absent {
            config.child = None;
        } else {
            config.wov = WovObservation::Value(0);
        }
        // SAFETY: as above.
        let claimed = unsafe {
            acp70::Controller::claim_dmic_only(
                Model(device.clone()),
                Time(clock),
                config,
                Arc::new(Domain(device.clone())),
            )
        };
        assert!(matches!(claimed, Err(Error::MicrophoneAbsent)));
    }
}

#[test]
fn an_inherited_engine_is_reset_before_the_claim() {
    let device = Arc::new(Mutex::new(Device::new(0x71)));
    let time = Time(device.lock().unwrap().clock.clone());
    {
        let mut device = device.lock().unwrap();
        device.words[0x2c04 / 4] = 1;
        device.words[0x2c08 / 4] = 2;
        device.words[0x1a0c / 4] = 1 << 29;
    }
    let mut registers = Model(device.clone());
    // SAFETY: the isolated model, whose Bus Master is clear.
    unsafe { acp70::stop_inherited(&mut registers, &time) }.unwrap();
    {
        let device = device.lock().unwrap();
        assert_eq!(device.words[0x2c04 / 4], 0);
        assert_eq!(device.words[0x2c08 / 4], 0);
        assert_eq!(device.words[0x1a0c / 4], 0);
        assert!(!device.master);
        // Powered before anything else is touched.
        assert_eq!(device.writes[0], (0x1024, 0x1f));
        assert_eq!(device.resets, 1);
    }
    device.lock().unwrap().reset_never = true;
    // SAFETY: as above.
    assert!(matches!(
        unsafe { acp70::stop_inherited(&mut registers, &time) },
        Err(Error::Timeout(Phase::ResetClear))
    ));
}
