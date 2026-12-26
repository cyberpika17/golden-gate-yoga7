//! The speaker function with its input.
use super::*;
use crate::usb::audio::microphone::PRIME_FRAMES;

const INPUT_STREAM: u8 = microphone::STREAM;

fn configured() -> Audio {
    let mut a = Audio::with_microphone();
    transfer(&mut a, setup(0, SET_ADDRESS, 4, 0, 0), &[]).unwrap();
    transfer(&mut a, setup(0, SET_CONFIGURATION, 1, 0, 0), &[]).unwrap();
    a
}

fn open(a: &mut Audio, alternate: u16) {
    transfer(a, setup(0x01, SET_INTERFACE, alternate, 2, 0), &[]).unwrap();
}

fn packet(a: &mut Audio) -> Vec<u8> {
    let mut bytes = [0xaa; 512];
    let Ok(Reply::Ack(n)) = a.packet(INPUT_STREAM, Token::In, &mut bytes) else {
        panic!("an isochronous IN packet always answers");
    };
    bytes[..n].to_vec()
}

fn configuration(a: &mut Audio) -> Vec<u8> {
    transfer(a, setup(0x80, GET_DESCRIPTOR, 0x200, 0, 1024), &[]).unwrap()
}

/// The descriptors of `bytes`, whose lengths walk it exactly.
fn walk(mut bytes: &[u8]) -> Vec<&[u8]> {
    let mut found = Vec::new();
    while !bytes.is_empty() {
        let (one, rest) = bytes.split_at(usize::from(bytes[0]));
        found.push(one);
        bytes = rest;
    }
    found
}

#[test]
fn the_input_adds_its_descriptors_and_changes_none_of_the_speaker_s() {
    let speaker = configuration(&mut Audio::new());
    let both = configuration(&mut configured());
    assert_eq!(
        usize::from(u16::from_le_bytes([both[2], both[3]])),
        both.len()
    );
    assert_eq!((speaker[4], both[4]), (2, 3));
    let (speaker, both) = (walk(&speaker), walk(&both));
    // Each of the speaker's descriptors is there, in order, but for the
    // counts: the configuration, the association and the control header.
    let mut rest = both.iter();
    for descriptor in &speaker {
        let counts = matches!(descriptor[1], 2 | 0x0b)
            || (descriptor[1], descriptor[2]) == (CS_INTERFACE, 1) && descriptor.len() == 9;
        assert!(
            rest.any(|d| d == descriptor || (counts && d[..2] == descriptor[..2])),
            "{descriptor:02x?}"
        );
    }
    let association = both.iter().find(|d| d[1] == 0x0b).unwrap();
    assert_eq!(association[..4], [8, 0x0b, 0, 3]);
    // A microphone terminal and its streaming terminal.
    let terminals: Vec<_> = both
        .iter()
        .take_while(|d| !(d[1] == INTERFACE && d[2] == 1))
        .filter(|d| d[1] == CS_INTERFACE && matches!(d[2], INPUT_TERMINAL | OUTPUT_TERMINAL))
        .map(|d| (d[2], u16::from_le_bytes([d[4], d[5]])))
        .collect();
    assert_eq!(
        terminals,
        [
            (INPUT_TERMINAL, 0x0101),
            (OUTPUT_TERMINAL, 0x0301),
            (INPUT_TERMINAL, 0x0201),
            (OUTPUT_TERMINAL, 0x0101),
        ]
    );
    // Its endpoints: isochronous, asynchronous, IN, 49 frames at most.
    let endpoints: Vec<_> = both
        .iter()
        .filter(|d| d[1] == ENDPOINT && d[2] & 0x80 != 0)
        .map(|d| (d[2], d[3], u16::from_le_bytes([d[4], d[5]])))
        .collect();
    assert_eq!(endpoints, [(0x82, 0x05, 196), (0x82, 0x05, 294)]);
}

#[test]
fn the_speaker_alone_has_no_input_to_open_or_feed() {
    let mut a = super::configured();
    assert_eq!(a.microphone_status(), None);
    assert!(!a.deliver(&[[1, 1]; 4]));
    assert!(transfer(&mut a, setup(0x01, SET_INTERFACE, 1, 2, 0), &[]).is_err());
    assert_eq!(
        a.packet(INPUT_STREAM, Token::In, &mut [0; 196]),
        Ok(Reply::Stall)
    );
}

#[test]
fn a_closed_input_stalls_and_takes_no_frames() {
    let mut a = configured();
    assert_eq!(a.microphone_status().unwrap().bits, 0);
    assert!(!a.deliver(&[[1 << 16; 2]; 4800]));
    assert_eq!(
        a.packet(INPUT_STREAM, Token::In, &mut [0; 196]),
        Ok(Reply::Stall)
    );
    // Nothing offered while it was closed is heard once it opens.
    open(&mut a, 1);
    for _ in 0..200 {
        assert!(packet(&mut a).iter().all(|byte| *byte == 0));
    }
}

#[test]
fn an_open_input_sends_silence_until_the_microphone_delivers_then_its_samples() {
    for (alternate, subslot, bits) in [(1, 2, 16), (2, 3, 24)] {
        let mut a = configured();
        open(&mut a, alternate);
        assert_eq!(a.microphone_status().unwrap().bits, bits);
        for _ in 0..20 {
            assert_eq!(packet(&mut a), vec![0; 48 * 2 * subslot]);
        }
        let frames: Vec<[i32; 2]> = (1..=PRIME_FRAMES as i32)
            .map(|n| [n << 16, -n << 16])
            .collect();
        // Short of the cushion it stays silent, and drops nothing.
        assert!(a.deliver(&frames[..PRIME_FRAMES - 1]));
        assert!(packet(&mut a).iter().all(|byte| *byte == 0));
        a.deliver(&frames[PRIME_FRAMES - 1..]);
        let mut heard = Vec::new();
        for _ in 0..PRIME_FRAMES / 48 {
            for sample in packet(&mut a).chunks_exact(subslot) {
                let mut word = [0; 4];
                word[4 - subslot..].copy_from_slice(sample);
                heard.push(i32::from_le_bytes(word));
            }
        }
        assert_eq!(heard, frames.as_flattened());
        // Dry again: silence, counted once.
        for _ in 0..5 {
            assert_eq!(packet(&mut a), vec![0; 48 * 2 * subslot]);
        }
        assert_eq!(a.microphone_status().unwrap().counters.starved, 1);
    }
}

#[test]
fn closing_or_reconfiguring_forgets_what_was_queued() {
    for reset in [false, true] {
        let mut a = configured();
        open(&mut a, 1);
        a.deliver(&vec![[0x1234_0000; 2]; 2 * PRIME_FRAMES]);
        assert!(packet(&mut a).iter().any(|byte| *byte != 0));
        if reset {
            transfer(&mut a, setup(0, SET_CONFIGURATION, 1, 0, 0), &[]).unwrap();
        } else {
            open(&mut a, 0);
        }
        let input = a.state.microphone.as_ref().unwrap();
        assert_eq!((input.alternate, input.queued()), (0, 0));
        open(&mut a, 1);
        for _ in 0..200 {
            assert!(packet(&mut a).iter().all(|byte| *byte == 0));
        }
    }
}

#[test]
fn the_input_s_mute_and_volume_are_its_own() {
    let mut a = configured();
    let feature = microphone::FEATURE;
    assert_eq!(
        transfer(
            &mut a,
            entity(0xa1, CUR, SAM_FREQ, microphone::CLOCK, 4),
            &[]
        )
        .unwrap(),
        RATE.to_le_bytes()
    );
    transfer(&mut a, entity(0x21, CUR, MUTE, feature, 1), &[1]).unwrap();
    assert!(a.microphone_status().unwrap().muted);
    assert!(!a.status().muted);
    open(&mut a, 1);
    a.deliver(&vec![[0x4000_0000; 2]; PRIME_FRAMES]);
    assert!(packet(&mut a).iter().all(|byte| *byte == 0));
    transfer(&mut a, entity(0x21, CUR, MUTE, feature, 1), &[0]).unwrap();
    transfer(
        &mut a,
        entity(0x21, CUR, VOLUME, feature, 2),
        &i16::to_le_bytes(-6 * 256),
    )
    .unwrap();
    let bytes = packet(&mut a);
    let half = f64::from(i16::from_le_bytes([bytes[0], bytes[1]])) / f64::from(0x4000);
    assert!((half - 0.501).abs() < 0.001, "{half}");
    assert_eq!(a.status().volume, 0);
}

/// A microphone crystal 200 ppm off either way, delivered in periods of
/// 1024 frames as the host's engine completes them: the queue neither runs
/// dry nor overflows, over ten minutes.
#[test]
fn packets_of_47_or_49_frames_follow_the_microphone_s_clock() {
    for offset in [-200i64, 0, 200] {
        let mut a = configured();
        open(&mut a, 1);
        let (mut made, mut given) = (0i64, 0i64);
        let period = [[1 << 16; 2]; 1024];
        for _ in 0..600_000 {
            made += 48 * (1_000_000 + offset);
            while made / 1_000_000 - given >= 1024 {
                a.deliver(&period);
                given += 1024;
            }
            let bytes = packet(&mut a).len();
            assert!(matches!(bytes / 4, 47..=49) && bytes.is_multiple_of(4));
        }
        let counters = a.microphone_status().unwrap().counters;
        assert_eq!((counters.starved, counters.overflowed), (0, 0), "{offset}");
    }
}

/// The host's UAC2 class driver finds the input behind the modeled xHCI,
/// and still plays through the speaker beside it.
#[test]
fn a_uac2_host_driver_finds_the_input_and_plays_beside_it() {
    let hub = Hub::new(One(Audio::with_microphone()), "HUB").unwrap();
    let mut bench = host::bench(hub);
    let mut found = host::run(&mut bench);
    assert!(found.failures.is_empty(), "{:?}", found.failures);
    assert_eq!(found.audio.len(), 1, "{:?}", found.unused);
    let mut audio = found.audio.remove(0);
    let formats: Vec<_> = audio
        .binding()
        .formats
        .iter()
        .map(|f| (f.direction, f.channels, f.subslot, f.bits, f.sync.clone()))
        .collect();
    assert_eq!(
        formats,
        [
            (Direction::Playback, 2, 2, 16, StreamSync::Adaptive),
            (Direction::Playback, 2, 3, 24, StreamSync::Adaptive),
            // What this driver calls a source that needs no feedback.
            (Direction::Capture, 2, 2, 16, StreamSync::Synchronous),
            (Direction::Capture, 2, 3, 24, StreamSync::Synchronous),
        ]
    );
    let pcm: Vec<u8> = (0..4800 * 4).map(|n| n as u8).collect();
    audio.start_playback(0, RATE, &pcm, true).unwrap();
    let drained = (0..20_000).any(|_| audio.poll().unwrap().playback_drained);
    assert!(drained, "{:?}", audio.progress());
    {
        let model = &mut bench.model.borrow_mut().function.ports.0;
        assert_eq!(model.take(&mut vec![[0; 2]; 4801]), 4800);
        assert_eq!(model.microphone_status().unwrap().bits, 0);
    }
    // Recording: silence first, then what the owner delivers, in order.
    audio.start_capture(2, RATE).unwrap();
    let frames: Vec<[i32; 2]> = (1..=4800).map(|n| [n << 16, -n << 16]).collect();
    bench.model.borrow_mut().function.ports.0.deliver(&frames);
    let mut heard: Vec<u8> = Vec::new();
    let mut buffer = [0; 4096];
    for _ in 0..20_000 {
        audio.poll().unwrap();
        let read = audio.read_capture(&mut buffer).unwrap();
        heard.extend_from_slice(&buffer[..read]);
        let queued = bench
            .model
            .borrow()
            .function
            .ports
            .0
            .state
            .microphone
            .as_ref()
            .unwrap()
            .queued();
        if queued < 48 && read == 0 {
            break;
        }
    }
    let sent: Vec<u8> = frames
        .iter()
        .flatten()
        .flat_map(|sample| ((sample >> 16) as i16).to_le_bytes())
        .collect();
    let status = bench.model.borrow().function.ports.0.microphone_status();
    let first = heard.iter().position(|byte| *byte != 0).unwrap_or_else(|| {
        panic!(
            "{} silent bytes, {status:?}, {:?}",
            heard.len(),
            audio.progress()
        )
    });
    let whole = (heard.len() - first).min(sent.len()) / 4 * 4;
    assert!(whole >= sent.len() / 2, "{whole} of {}", sent.len());
    assert_eq!(heard[first..first + whole], sent[..whole]);
    audio.stop_capture().unwrap();
    let model = &bench.model.borrow().function.ports.0;
    assert_eq!(model.microphone_status().unwrap().bits, 0);
}
