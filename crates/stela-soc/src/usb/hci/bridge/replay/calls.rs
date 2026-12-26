//! Call audio through the bridge and the function, against the scripted
//! controller.
use super::super::super::{ACL_IN, ACL_OUT, SCO_IN, SCO_OUT};
use super::*;
use crate::usb::control::SET_INTERFACE;
use alloc::string::String;

const PEER: [u8; 6] = [0x10, 0x20, 0x30, 0x40, 0x50, 0x60];
const ACL: u16 = 0x0031;
const VOICE: u16 = 0x0102;

/// Setup Synchronous Connection as bluetoothd sends it, with `setting`.
fn setup_voice(setting: u16) -> Vec<u8> {
    let mut p = ACL.to_le_bytes().to_vec();
    p.extend_from_slice(&8000u32.to_le_bytes());
    p.extend_from_slice(&8000u32.to_le_bytes());
    p.extend_from_slice(&26u16.to_le_bytes());
    p.extend_from_slice(&setting.to_le_bytes());
    p.extend_from_slice(&[2, 0xbe, 0x02]);
    packet(0x0428, &p)
}

fn accept_voice(setting: u16) -> Vec<u8> {
    let mut p = PEER.to_vec();
    p.extend_from_slice(&8000u32.to_le_bytes());
    p.extend_from_slice(&u32::MAX.to_le_bytes());
    p.extend_from_slice(&[0xff, 0xff]);
    p.extend_from_slice(&setting.to_le_bytes());
    p.extend_from_slice(&[0xff, 0x3f, 0]);
    packet(0x0429, &p)
}

fn voice_complete(status: u8, handle: u16, air_mode: u8) -> Vec<u8> {
    let mut e = vec![0x2c, 17, status];
    e.extend_from_slice(&handle.to_le_bytes());
    e.extend_from_slice(&PEER);
    e.extend_from_slice(&[2, 12, 2, 60, 0, 60, 0, air_mode]);
    e
}

fn ended(handle: u16) -> Vec<u8> {
    let [low, high] = handle.to_le_bytes();
    vec![0x05, 4, 0, low, high, 0x13]
}

fn voice_request() -> Vec<u8> {
    let mut e = vec![0x04, 10];
    e.extend_from_slice(&PEER);
    e.extend_from_slice(&[0x04, 0x04, 0x24, 2]);
    e
}

fn sco(handle: u16, data: &[u8]) -> Vec<u8> {
    let mut packet = handle.to_le_bytes().to_vec();
    packet.push(data.len() as u8);
    packet.extend_from_slice(data);
    packet
}

/// A guest past bluetoothd's start-up and with a connection to the headset.
fn rig(calls: bool) -> Rig {
    let mut rig = Rig::new(Chip::new());
    if calls {
        rig.hci.offer_calls();
    }
    for command in commands(BRING_UP) {
        rig.command(&command);
    }
    let mut open = vec![0x03, 11, 0];
    open.extend_from_slice(&ACL.to_le_bytes());
    open.extend_from_slice(&PEER);
    open.extend_from_slice(&[1, 0]);
    rig.chip.inject(open.clone());
    assert!(rig.run(2).contains(&open));
    rig
}

fn alternate(rig: &mut Rig, setting: u16) {
    transfer(&mut rig.hci, setup(0x01, SET_INTERFACE, setting, 1, 0), &[]).unwrap();
}

/// A call the guest set up.
fn call() -> Rig {
    let mut rig = rig(true);
    rig.command(&setup_voice(0x0060));
    rig.chip.inject(voice_complete(0, VOICE, 2));
    assert!(rig.run(2).contains(&voice_complete(0, VOICE, 2)));
    alternate(&mut rig, 2);
    assert_eq!(rig.hci.call().unwrap().handle, VOICE);
    rig
}

fn frame_in(rig: &mut Rig) -> Reply {
    let mut frame = [0; 17];
    rig.hci.packet(SCO_IN, Token::In, &mut frame).unwrap()
}

fn say(rig: &mut Rig, byte: u8) {
    for frame in sco(VOICE, &[byte; 48]).chunks(17) {
        let mut frame = frame.to_vec();
        let sent = rig.hci.packet(SCO_OUT, Token::Out, &mut frame).unwrap();
        assert_eq!(sent, Reply::Ack(17));
    }
}

fn answer(events: &[Vec<u8>], op: u16) -> Vec<u8> {
    events.iter().find(|e| answers(e, op)).unwrap().clone()
}

/// Without the option nothing differs: no voice command, feature or buffer,
/// the guest's own voice commands unknown and never forwarded, a peer's
/// refused, and the endpoints answer nothing.
#[test]
fn without_the_option_the_guest_has_no_voice() {
    let mut rig = rig(false);
    let sent = rig.chip.received.len();
    for command in [setup_voice(0x0060), accept_voice(0x0060)] {
        let op = opcode(&command);
        let got = answer(&rig.command(&command), op);
        assert_eq!(got, Model::new(ADDRESS).command(&command, 0)[0]);
    }
    assert_eq!(rig.chip.received.len(), sent);
    let commands = answer(&rig.command(&packet(0x1002, &[])), 0x1002);
    assert_eq!(commands[6 + 16] & 0x38, 0);
    let buffers = answer(&rig.command(&packet(0x1005, &[])), 0x1005);
    assert_eq!(buffers[6..], [0xfd, 0x03, 0, 6, 0, 0, 0]);
    alternate(&mut rig, 2);
    assert_eq!(frame_in(&mut rig), Reply::Stall);
    let mut frame = [0; 17];
    let out = rig.hci.packet(SCO_OUT, Token::Out, &mut frame).unwrap();
    assert_eq!(out, Reply::Stall);
    rig.chip.inject(voice_request());
    assert!(rig.run(20).is_empty());
    assert_eq!(rig.chip.opcodes().last(), Some(&0x042a));
    rig.hci.calls_failed();
    assert_eq!(rig.hci.call(), None);
}

/// With it the guest is shown exactly the voice commands, narrowband
/// features and buffers the controller has, and nothing else changes.
#[test]
fn the_option_shows_the_controllers_narrowband_voice_and_no_more() {
    let (mut off, mut on) = (rig(false), rig(true));
    for (command, adds) in [
        (packet(0x1002, &[]), vec![(16, 0x38)]),
        (
            packet(0x1003, &[]),
            vec![(1, 0x38), (2, 0x01), (3, 0x80), (4, 0x03), (5, 0xe0)],
        ),
        (
            packet(0x1004, &[0]),
            vec![(3, 0x38), (4, 0x01), (5, 0x80), (6, 0x03), (7, 0xe0)],
        ),
        (packet(0x1004, &[1]), vec![]),
        (packet(0x1005, &[]), vec![(2, 0xff), (5, 12)]),
        (packet(0x1001, &[]), vec![]),
        (packet(0x2003, &[]), vec![]),
    ] {
        let op = opcode(&command);
        let mut expected = answer(&off.command(&command), op);
        for (octet, bits) in adds {
            assert_eq!(expected[6 + octet] & bits, 0, "{op:#06x}");
            expected[6 + octet] |= bits;
        }
        assert_eq!(answer(&on.command(&command), op), expected, "{op:#06x}");
    }
    // And only what the controller has.
    let mut bare = Chip::new();
    bare.commands[16] &= !0x08;
    bare.features[5] &= !0x80;
    let mut rig = Rig::new(bare);
    rig.hci.offer_calls();
    let commands = answer(&rig.command(&packet(0x1002, &[])), 0x1002);
    assert_eq!(commands[6 + 16] & 0x38, 0x30);
    let features = answer(&rig.command(&packet(0x1003, &[])), 0x1003);
    assert_eq!(features[6 + 5] & 0xe0, 0x60);
}

#[test]
fn a_calls_sound_crosses_both_ways_and_stops_with_it() {
    let mut rig = call();
    assert_eq!(rig.chip.received.last(), Some(&setup_voice(0x0060)));
    assert_eq!(frame_in(&mut rig), Reply::Nak);
    rig.hci.deliver_call(Some(&sco(VOICE, &[7; 48])));
    for _ in 0..3 {
        assert_eq!(frame_in(&mut rig), Reply::Ack(17));
    }
    assert_eq!(frame_in(&mut rig), Reply::Nak);
    say(&mut rig, 9);
    assert_eq!(rig.hci.take_call(), Some([9; 48]));
    // Held in both directions when the guest hangs up.
    say(&mut rig, 9);
    rig.hci.deliver_call(Some(&sco(VOICE, &[7; 48])));
    let [low, high] = VOICE.to_le_bytes();
    rig.chip.inject(ended(VOICE));
    assert!(rig.run(2).contains(&ended(VOICE)));
    assert_eq!(rig.hci.call(), None);
    assert_eq!(rig.hci.take_call(), None);
    rig.hci.deliver_call(Some(&sco(VOICE, &[7; 48])));
    assert_eq!(frame_in(&mut rig), Reply::Nak);
    // The guest's own Disconnect of a voice link goes to the controller.
    rig.command(&packet(0x0406, &[low, high, 0x13]));
    assert_eq!(rig.chip.opcodes().last(), Some(&0x0406));
}

#[test]
fn a_headsets_request_reaches_the_guest_which_accepts_it() {
    let mut rig = rig(true);
    rig.chip.inject(voice_request());
    assert_eq!(rig.run(2), [voice_request()]);
    let taken = answer(&rig.command(&accept_voice(0x0060)), 0x0429);
    assert_eq!(taken[2], 0);
    rig.chip.inject(voice_complete(0, VOICE, 2));
    rig.run(2);
    let first = rig.hci.call().unwrap();
    // A second voice link, asked for or set up, is refused.
    rig.chip.inject(voice_request());
    assert!(rig.run(20).is_empty());
    assert_eq!(rig.chip.opcodes().last(), Some(&0x042a));
    let sent = rig.chip.received.len();
    let refused = answer(&rig.command(&setup_voice(0x0060)), 0x0428);
    assert_eq!(refused, [0x0f, 4, 0x0d, 1, 0x28, 0x04]);
    assert_eq!(rig.chip.received.len(), sent);
    // The next call with the same handle is another one.
    rig.chip.inject(ended(VOICE));
    rig.run(2);
    rig.command(&setup_voice(0x0060));
    rig.chip.inject(voice_complete(0, VOICE, 2));
    rig.run(2);
    assert_ne!(rig.hci.call().unwrap(), first);
}

/// Wideband is refused before it reaches the controller, and the headset's
/// request it answered is refused there, its end hidden; a failed set-up and
/// one of another coding leave no call.
#[test]
fn a_voice_link_that_cannot_be_carried_is_refused() {
    let mut rig = rig(true);
    let sent = rig.chip.received.len();
    for setting in [0x0063, 0x0003, 0x0043, 0x0040, 0x0061, 0x0160] {
        let refused = answer(&rig.command(&setup_voice(setting)), 0x0428);
        assert_eq!(refused, [0x0f, 4, 0x11, 1, 0x28, 0x04], "{setting:#06x}");
    }
    assert_eq!(rig.chip.received.len(), sent);
    rig.chip.inject(voice_request());
    rig.run(2);
    let refused = answer(&rig.command(&accept_voice(0x0063)), 0x0429);
    assert_eq!(refused[2], 0x11);
    assert!(rig.run(20).is_empty());
    assert_eq!(rig.chip.opcodes().last(), Some(&0x042a));
    // Then narrowband works, once it does.
    rig.command(&setup_voice(0x0060));
    rig.chip.inject(voice_complete(0x10, 0, 2));
    assert_eq!(rig.run(2), [voice_complete(0x10, 0, 2)]);
    assert_eq!(rig.hci.call(), None);
    rig.command(&setup_voice(0x0060));
    rig.chip.inject(voice_complete(0, VOICE, 3));
    rig.run(2);
    assert_eq!(rig.hci.call(), None);
    let [low, high] = VOICE.to_le_bytes();
    let end = packet(0x0406, &[low, high, 0x13]);
    assert_eq!(rig.chip.received.last(), Some(&end));
    assert_eq!(rig.hci.fallback(), None);
}

/// A controller that does not know the command says so with Command
/// Complete: the call fails and nothing else does.
#[test]
fn a_controller_that_does_not_know_a_voice_command_stays_lent() {
    let mut bridge = super::super::Bridge::new(ADDRESS);
    bridge.offer_calls();
    let read = packet(0x1005, &[]);
    bridge.command(&read, 0);
    let mut buffers = vec![0x0e, 11, 1, 0x05, 0x10, 0];
    buffers.extend_from_slice(&chip::BUFFERS);
    bridge.chip_event(&buffers, 1);
    bridge.command(&setup_voice(0x0060), 2);
    let steps = bridge.chip_event(&[0x0e, 4, 1, 0x28, 0x04, 0x01], 3);
    assert_eq!(
        steps,
        [super::super::Step::Guest(vec![
            0x0f, 4, 0x01, 1, 0x28, 0x04
        ])]
    );
    assert_eq!(bridge.fallen(), None);
}

#[test]
fn a_controller_without_synchronous_buffers_carries_no_call() {
    let mut chip = Chip::new();
    chip.buffers[2] = 0;
    let mut rig = Rig::new(chip);
    rig.hci.offer_calls();
    for command in commands(BRING_UP) {
        rig.command(&command);
    }
    let refused = answer(&rig.command(&setup_voice(0x0060)), 0x0428);
    assert_eq!(refused[2], 0x0d);
    // Once its buffers are known the guest is shown no voice.
    let commands = answer(&rig.command(&packet(0x1002, &[])), 0x1002);
    assert_eq!(commands[6 + 16] & 0x38, 0);
}

/// A controller silent to a voice command costs the call alone, the
/// bridge's own voice commands included.
#[test]
fn an_unanswered_voice_command_ends_calls_and_keeps_the_controller() {
    for own in [false, true] {
        let mut rig = if own { call() } else { rig(true) };
        if own {
            rig.chip.stall = Some((0x0406, 1));
            rig.hci.calls_failed();
            rig.run(2100);
        } else {
            rig.chip.stall = Some((0x0428, 1));
            let got = answer(&rig.command(&setup_voice(0x0060)), 0x0428);
            assert_ne!(got[2], 0);
        }
        rig.chip.stall = None;
        assert_eq!(rig.hci.call(), None);
        assert_eq!(rig.hci.fallback(), None);
        assert_eq!(rig.hci.bridge_counters().unwrap().connections, 1);
        let address = answer(&rig.command(&packet(0x1009, &[])), 0x1009);
        assert_eq!(address[6..], chip::ADDRESS);
        // It answers late after all: the link is not kept.
        rig.chip.inject(voice_complete(0, VOICE + 1, 2));
        rig.run(2);
        assert_eq!(rig.hci.call(), None);
        assert_eq!(rig.chip.opcodes().last(), Some(&0x0406));
    }
}

/// A refusal whose end never came does not hide a later call's failure.
#[test]
fn a_refusal_the_controller_refused_hides_nothing_later() {
    for resets in [false, true] {
        let mut rig = rig(true);
        rig.chip.refuse = (!resets).then_some((0x042a, 1, 0x02));
        rig.command(&accept_voice(0x0063));
        if resets {
            rig.command(&packet(0x0c03, &[]));
        }
        rig.run(1);
        rig.command(&setup_voice(0x0060));
        rig.chip.inject(voice_complete(0x10, 0, 2));
        let events = rig.run(2);
        assert!(events.contains(&voice_complete(0x10, 0, 2)), "{resets}");
        let again = answer(&rig.command(&setup_voice(0x0060)), 0x0428);
        assert_eq!(again[2], 0, "{resets}");
    }
}

/// An accepted link ends with its connection, though the controller says
/// nothing of the link itself.
#[test]
fn an_accepted_link_ends_with_its_connection() {
    let mut rig = rig(true);
    rig.chip.inject(voice_request());
    rig.run(2);
    rig.command(&accept_voice(0x0060));
    rig.chip.inject(voice_complete(0, VOICE, 2));
    rig.run(2);
    assert!(rig.hci.call().is_some());
    rig.chip.inject(ended(ACL));
    rig.run(2);
    assert_eq!(rig.hci.call(), None);
}

/// Everything that ends the session, the connection or the controller ends
/// the call, and no sound comes after.
#[test]
fn nothing_ends_a_session_and_leaves_its_call() {
    type End = fn(&mut Rig);
    let ends: [(End, bool); 5] = [
        (|rig| rig.chip.inject(ended(ACL)), false),
        (
            |rig| {
                rig.command(&packet(0x0c03, &[]));
            },
            false,
        ),
        (|rig| rig.hci.reset().unwrap(), false),
        (|rig| rig.hci.host_failed(), true),
        (|rig| rig.chip.inject(vec![0x10, 1, 0]), true),
    ];
    for (index, (end, tells)) in ends.into_iter().enumerate() {
        let mut rig = call();
        say(&mut rig, 9);
        rig.hci.deliver_call(Some(&sco(VOICE, &[7; 48])));
        end(&mut rig);
        let events = rig.run(2);
        assert_eq!(rig.hci.call(), None, "{index}");
        assert_eq!(rig.hci.take_call(), None, "{index}");
        rig.hci.deliver_call(Some(&sco(VOICE, &[7; 48])));
        assert!(!matches!(frame_in(&mut rig), Reply::Ack(_)), "{index}");
        // The fallback ends the voice link before its connection.
        if tells {
            let ends: Vec<_> = events
                .iter()
                .filter(|e| e[0] == 0x05)
                .map(|e| u16::from_le_bytes([e[3], e[4]]))
                .collect();
            assert_eq!(ends, [VOICE, ACL], "{index}");
        }
    }
}

/// The owner cannot carry it any more: the call ends on the controller,
/// later ones are refused, and the connection's data go on.
#[test]
fn a_failed_carrier_ends_calls_and_nothing_else() {
    let mut rig = call();
    rig.hci.calls_failed();
    rig.turn();
    let [low, high] = VOICE.to_le_bytes();
    let end = packet(0x0406, &[low, high, 0x13]);
    assert_eq!(rig.chip.received.last(), Some(&end));
    rig.chip.inject(ended(VOICE));
    assert!(rig.run(2).contains(&ended(VOICE)));
    let refused = answer(&rig.command(&setup_voice(0x0060)), 0x0428);
    assert_eq!(refused[2], 0x0d);
    rig.chip.inject(voice_request());
    assert!(rig.run(20).is_empty());
    assert_eq!(rig.hci.fallback(), None);
    assert_eq!(rig.hci.bridge_counters().unwrap().connections, 1);
}

/// Music's packets cross during a call as they do without one.
#[test]
fn music_and_input_data_cross_unchanged_during_a_call() {
    let crossed = |mut rig: Rig, talk: bool| {
        let (mut to_chip, mut to_guest) = (Vec::new(), Vec::new());
        for n in 0..40u8 {
            if talk {
                say(&mut rig, n);
                rig.hci.deliver_call(Some(&sco(VOICE, &[n; 48])));
                frame_in(&mut rig);
            }
            let mut out = vec![ACL as u8, 0x20, 5, 0, 1, 0, 0x41, 0, n];
            let sent = rig.hci.packet(ACL_OUT, Token::Out, &mut out);
            assert_eq!(sent.unwrap(), Reply::Ack(9));
            let data = vec![ACL as u8, 0x20, 5, 0, 1, 0, 0x41, 0, n];
            rig.chip.inject_acl(data);
            let [low, high] = ACL.to_le_bytes();
            rig.chip.inject(vec![0x13, 5, 1, low, high, 1, 0]);
            to_guest.push(rig.run(1));
            let mut data = [0; 512];
            let got = rig.hci.packet(ACL_IN, Token::In, &mut data).unwrap();
            to_guest.push(vec![match got {
                Reply::Ack(n) => data[..n].to_vec(),
                _ => vec![],
            }]);
            to_chip.push(rig.chip.acl.len());
        }
        (to_chip, rig.chip.acl.clone(), to_guest)
    };
    let without = crossed(rig(false), false);
    assert_eq!(without.1.len(), 40);
    assert_eq!(crossed(call(), true), without);
}

/// The capture, the trace and the notes hold none of a call's sound.
#[test]
fn a_calls_sound_is_in_no_log() {
    let mut rig = rig(true);
    rig.hci.capture();
    rig.command(&setup_voice(0x0060));
    rig.chip.inject(voice_complete(0, VOICE, 2));
    rig.run(2);
    alternate(&mut rig, 2);
    rig.hci.take_captured();
    rig.hci.take_trace();
    for _ in 0..30 {
        say(&mut rig, 0xc7);
        rig.hci.deliver_call(Some(&sco(VOICE, &[0xc7; 48])));
        frame_in(&mut rig);
        rig.turn();
    }
    assert!(rig.hci.take_captured().is_empty());
    assert!(rig.hci.take_trace().is_empty());
    let notes: Vec<String> = rig.hci.take_notes().iter().map(|n| n.to_string()).collect();
    assert_eq!(notes.iter().filter(|n| n.starts_with("voice: ")).count(), 1);
}
