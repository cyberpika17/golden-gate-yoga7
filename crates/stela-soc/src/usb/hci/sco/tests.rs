use super::*;

const CALL: Link = Link {
    handle: 0x0102,
    generation: 1,
};

fn open() -> Sco {
    let mut sco = Sco::default();
    sco.follow(Some(CALL));
    sco
}

fn packet(handle: u16, data: &[u8]) -> Vec<u8> {
    let mut packet = handle.to_le_bytes().to_vec();
    packet.push(data.len() as u8);
    packet.extend_from_slice(data);
    packet
}

fn read(sco: &mut Sco) -> Vec<u8> {
    let mut frame = [0; 17];
    let n = sco.read(&mut frame, 17);
    frame[..n].to_vec()
}

#[test]
fn a_packet_is_three_frames_each_way() {
    let mut sco = open();
    let data: Vec<u8> = (0..48).collect();
    sco.deliver(Some(&packet(0x0102, &data)));
    let frames: Vec<_> = (0..3).map(|_| read(&mut sco)).collect();
    assert_eq!(frames.concat(), packet(0x0102, &data));
    assert!(frames.iter().all(|f| f.len() == 17));
    assert!(read(&mut sco).is_empty());
    for frame in packet(0x0102, &data).chunks(17) {
        assert_eq!(sco.take(), None);
        sco.write(frame);
    }
    assert_eq!(sco.take().unwrap()[..], data[..]);
    assert_eq!(sco.take(), None);
}

/// Whatever length the controller or guest uses, the sound is whole, in
/// order and in packets that keep up with it.
#[test]
fn other_packet_lengths_become_ones_that_keep_time() {
    let sound: Vec<u8> = (0..240).collect();
    let mut sco = open();
    for data in sound.chunks(60) {
        sco.deliver(Some(&packet(0x2102, data)));
    }
    let mut got = Vec::new();
    for _ in 0..5 {
        let whole = [read(&mut sco), read(&mut sco), read(&mut sco)].concat();
        assert_eq!(whole[..3], [0x02, 0x01, 48]);
        got.extend_from_slice(&whole[3..]);
    }
    assert_eq!(got, sound);
    // Packets that share a frame.
    let stream: Vec<u8> = sound.chunks(24).flat_map(|d| packet(0x0102, d)).collect();
    stream.chunks(17).for_each(|frame| sco.write(frame));
    let got: Vec<u8> = core::iter::from_fn(|| sco.take()).flatten().collect();
    assert_eq!(got, sound);
}

#[test]
fn the_queues_are_bounded_and_drop_the_oldest() {
    let mut sco = open();
    for n in 0..100 {
        sco.deliver(Some(&packet(0x0102, &[n; 48])));
        packet(0x0102, &[n; 48])
            .chunks(17)
            .for_each(|frame| sco.write(frame));
    }
    assert_eq!(sco.counters().dropped, 2 * (100 - PACKETS as u64));
    assert_eq!(sco.to_guest.ready.len(), PACKETS);
    assert_eq!(sco.take(), Some([100 - PACKETS as u8; 48]));
    assert_eq!(read(&mut sco)[3], 100 - PACKETS as u8);
}

/// A frame lost on the way costs its packet, not the call.
#[test]
fn a_lost_frame_costs_its_packet_alone() {
    for lost in 0..3 {
        let mut sco = open();
        for n in 1..=6 {
            for (at, frame) in packet(0x0102, &[n; 48]).chunks(17).enumerate() {
                let arrives = (n, at) != (2, lost);
                if arrives {
                    sco.write(frame);
                }
                sco.deliver(arrives.then_some(frame));
            }
        }
        // The controller's side is told of the loss, and loses no more.
        assert_eq!(sco.to_guest.ready.len(), 5, "{lost}");
        let got: Vec<_> = core::iter::from_fn(|| sco.take()).collect();
        assert!(got.contains(&[1; 48]), "{lost}");
        for n in 4..=6 {
            assert!(got.contains(&[n; 48]), "{lost}: {n}");
        }
        assert!(got.len() <= 6);
    }
}

#[test]
fn nothing_outlives_its_call_or_belongs_to_another() {
    let mut sco = open();
    // Another connection's, an odd length and none.
    for bad in [
        packet(0x0103, &[1; 48]),
        packet(0x0102, &[1; 47]),
        packet(0x0102, &[]),
    ] {
        sco.deliver(Some(&bad));
    }
    assert!(read(&mut sco).is_empty());
    sco.write(&packet(0x0103, &[1; 14]));
    assert_eq!(sco.take(), None);
    assert_eq!(sco.counters().discarded, 4);
    sco.deliver(Some(&packet(0x0102, &[1; 48])));
    sco.deliver(Some(&packet(0x0102, &[1; 48])));
    read(&mut sco);
    packet(0x0102, &[1; 48])
        .chunks(17)
        .for_each(|frame| sco.write(frame));
    // The same handle again, for the next call.
    sco.follow(Some(Link {
        generation: 2,
        ..CALL
    }));
    assert!(read(&mut sco).is_empty());
    assert_eq!(sco.take(), None);
    sco.follow(None);
    sco.deliver(Some(&packet(0x0102, &[1; 48])));
    sco.write(&packet(0x0102, &[1; 14]));
    assert!(read(&mut sco).is_empty());
    assert_eq!(sco.take(), None);
}

#[test]
fn no_sample_is_printed() {
    let mut sco = open();
    sco.deliver(Some(&packet(0x0102, &[0xab; 48])));
    let text = alloc::format!("{sco:?}");
    assert!(!text.contains("171") && !text.contains("ab"), "{text}");
}
