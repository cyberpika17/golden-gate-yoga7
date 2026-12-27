use super::*;
use crate::{
    dwc3::xhci::tests::host,
    usb::{
        Speed,
        hub::{Hub, Ports},
    },
};

fn control(p: &mut Peripheral, setup: [u8; 8], out: &[u8]) -> Result<Vec<u8>, ()> {
    assert_eq!(
        p.packet(0, Token::Setup, &mut setup.clone()),
        Ok(Reply::Ack(8))
    );
    let length = usize::from(u16::from_le_bytes([setup[6], setup[7]]));
    let mut reply = Vec::new();
    if setup[0] & 0x80 != 0 {
        while reply.len() < length {
            let mut packet = [0; EP0_PACKET];
            match p.packet(0, Token::In, &mut packet).unwrap() {
                Reply::Ack(n) => {
                    reply.extend_from_slice(&packet[..n]);
                    if n < EP0_PACKET {
                        break;
                    }
                }
                Reply::Stall => return Err(()),
                Reply::Nak => panic!("control NAK"),
            }
        }
        match p.packet(0, Token::Out, &mut []).unwrap() {
            Reply::Ack(0) => Ok(reply),
            _ => Err(()),
        }
    } else {
        for chunk in out.chunks(EP0_PACKET) {
            if p.packet(0, Token::Out, &mut chunk.to_vec()).unwrap() == Reply::Stall {
                return Err(());
            }
        }
        match p.packet(0, Token::In, &mut []).unwrap() {
            Reply::Ack(0) => Ok(reply),
            _ => Err(()),
        }
    }
}

fn setup(kind: u8, request: u8, value: u16, index: u16, length: u16) -> [u8; 8] {
    let [v0, v1] = value.to_le_bytes();
    let [i0, i1] = index.to_le_bytes();
    let [l0, l1] = length.to_le_bytes();
    [kind, request, v0, v1, i0, i1, l0, l1]
}

fn enumerate(p: &mut Peripheral) {
    p.reset().unwrap();
    let device = control(p, setup(0x80, GET_DESCRIPTOR, 0x100, 0, 64), &[]).unwrap();
    assert_eq!(device, DEVICE_DESCRIPTOR);
    control(p, setup(0, SET_ADDRESS, 3, 0, 0), &[]).unwrap();
    assert_eq!(p.address, 3);
    control(p, setup(0, SET_CONFIGURATION, 1, 0, 0), &[]).unwrap();
    control(p, setup(0x21, SET_IDLE, 0, 0, 0), &[]).unwrap();
}

#[test]
fn peripheral_refuses_touch() {
    let mut p = Peripheral::new();
    enumerate(&mut p);
    let frame = stela_drivers::input::multitouch::Frame::lifted(0);
    assert!(p.input(Input::Touch(frame)).is_err());
    // Nothing queued on any interface.
    for endpoint in [KEYBOARD_ENDPOINT, POINTER_ENDPOINT, MOUSE_ENDPOINT] {
        assert_eq!(p.ready_at(endpoint), None);
    }
}

#[test]
fn descriptors_describe_a_composite_keyboard_and_pointer() {
    let mut p = Peripheral::new();
    let config = control(&mut p, setup(0x80, GET_DESCRIPTOR, 0x200, 0, 9), &[]).unwrap();
    assert_eq!(config[..5], [9, CONFIGURATION, 84, 0, 3]);
    let full = control(&mut p, setup(0x80, GET_DESCRIPTOR, 0x200, 0, 255), &[]).unwrap();
    assert_eq!(full, configuration_descriptor(false, false));
    // The HID descriptors name each report descriptor's length.
    for (n, report) in [
        &KEYBOARD_REPORT_DESCRIPTOR[..],
        &POINTER_REPORT_DESCRIPTOR[..],
        &MOUSE_REPORT_DESCRIPTOR[..],
    ]
    .into_iter()
    .enumerate()
    {
        let hid = control(
            &mut p,
            setup(0x81, GET_DESCRIPTOR, 0x2100, n as u16, 9),
            &[],
        );
        assert_eq!(hid.unwrap()[7], report.len() as u8);
        let got = control(
            &mut p,
            setup(0x81, GET_DESCRIPTOR, 0x2200, n as u16, 255),
            &[],
        );
        assert_eq!(got.unwrap(), report);
    }
    let product = control(
        &mut p,
        setup(0x80, GET_DESCRIPTOR, 0x302, ENGLISH, 255),
        &[],
    );
    assert_eq!(product.unwrap()[0], 2 + 2 * 27);
    // The mouse is a boot mouse.
    assert_eq!(&full[59..68], &[9, 4, 2, 0, 1, 3, 1, 2, 0]);
    // A full-speed-only device STALLs the device qualifier.
    assert!(control(&mut p, setup(0x80, GET_DESCRIPTOR, 0x600, 0, 10), &[]).is_err());
    // A STALL clears at the next SETUP.
    assert!(control(&mut p, setup(0x80, GET_STATUS, 0, 0, 2), &[]).is_ok());
}

#[test]
fn a_system_control_interface_is_opt_in_and_sends_sleep_as_a_press_and_release() {
    // The default device has none: its fourth interface and endpoint stall.
    let mut plain = Peripheral::new();
    enumerate(&mut plain);
    assert!(control(&mut plain, setup(0x81, GET_DESCRIPTOR, 0x2200, 3, 255), &[]).is_err());
    assert_eq!(plain.packet(0x84, Token::In, &mut [0; 8]), Ok(Reply::Stall));
    assert!(plain.system_sleep().is_err());
    let mut p = Peripheral::with_system_control();
    let full = control(&mut p, setup(0x80, GET_DESCRIPTOR, 0x200, 0, 255), &[]).unwrap();
    assert_eq!(full[..5], [9, CONFIGURATION, 109, 0, 4]);
    // The keyboard and pointers are described as on the default device.
    assert_eq!(full[9..84], configuration_descriptor(false, false)[9..]);
    assert_eq!(full[84..93], [9, 4, 3, 0, 1, 3, 0, 0, 0]);
    assert_eq!(
        full[93..102],
        hid_descriptor(SYSTEM_REPORT_DESCRIPTOR.len())
    );
    assert_eq!(full[102..109], [7, 5, 0x84, 3, 1, 0, 1]);
    let report = control(&mut p, setup(0x81, GET_DESCRIPTOR, 0x2200, 3, 255), &[]).unwrap();
    assert_eq!(report, SYSTEM_REPORT_DESCRIPTOR);
    // Generic Desktop System Control, usages System Power Down to Wake Up.
    assert_eq!(
        report[..10],
        [0x05, 0x01, 0x09, 0x80, 0xa1, 0x01, 0x19, 0x81, 0x29, 0x83]
    );
    // Unconfigured, a request reaches nothing.
    p.system_sleep().unwrap();
    enumerate(&mut p);
    let mut packet = [0; 8];
    assert_eq!(p.packet(0x84, Token::In, &mut packet), Ok(Reply::Nak));
    p.system_sleep().unwrap();
    // Sleep (82h) is the second usage: pressed, then released.
    for expected in [0x02, 0x00] {
        assert_eq!(p.packet(0x84, Token::In, &mut packet), Ok(Reply::Ack(1)));
        assert_eq!(packet[0], expected);
    }
    assert_eq!(p.packet(0x84, Token::In, &mut packet), Ok(Reply::Nak));
    let current = control(&mut p, setup(0xa1, GET_REPORT, 0x100, 3, 1), &[]).unwrap();
    assert_eq!(current, [0]);
    // The keyboard still works beside it.
    p.input(Input::Key {
        usage: 0x04,
        pressed: true,
    })
    .unwrap();
    assert_eq!(p.packet(0x81, Token::In, &mut packet), Ok(Reply::Ack(8)));
    assert_eq!(packet[2], 0x04);
}

/// The next report on `endpoint`, `None` when it has none.
fn next(p: &mut Peripheral, endpoint: u8) -> Option<Vec<u8>> {
    let mut packet = [0; 8];
    match p.packet(endpoint, Token::In, &mut packet).unwrap() {
        Reply::Ack(n) => Some(packet[..n].to_vec()),
        _ => None,
    }
}

fn key(p: &mut Peripheral, usage: u8, pressed: bool) {
    p.input(Input::Key { usage, pressed }).unwrap();
}

#[test]
fn a_consumer_control_interface_is_opt_in_and_numbered_after_the_others() {
    for system in [false, true] {
        let without = || {
            if system {
                Peripheral::with_system_control()
            } else {
                Peripheral::new()
            }
        };
        let number = 3 + u16::from(system);
        let mut plain = without();
        enumerate(&mut plain);
        let descriptor = setup(0x81, GET_DESCRIPTOR, 0x2200, number, 255);
        assert!(control(&mut plain, descriptor, &[]).is_err());
        assert_eq!(plain.packet(0x85, Token::In, &mut [0; 8]), Ok(Reply::Stall));
        assert!(plain.consumer_tap(0x6f).is_err());

        let mut p = without().with_consumer_control();
        enumerate(&mut p);
        let full = control(&mut p, setup(0x80, GET_DESCRIPTOR, 0x200, 0, 255), &[]).unwrap();
        let before = configuration_descriptor(system, false);
        assert_eq!(
            full[..5],
            [
                9,
                CONFIGURATION,
                before.len() as u8 + 25,
                0,
                4 + system as u8
            ]
        );
        assert_eq!(full.len(), before.len() + 25);
        // Every other interface is described as without it.
        assert_eq!(full[9..before.len()], before[9..]);
        let own = &full[before.len()..];
        assert_eq!(own[..9], [9, 4, number as u8, 0, 1, 3, 0, 0, 0]);
        assert_eq!(own[9..18], hid_descriptor(CONSUMER_REPORT_DESCRIPTOR.len()));
        assert_eq!(own[18..], [7, 5, 0x85, 3, 1, 0, 1]);
        // Interface numbers have no gap.
        for n in 0..usize::from(full[4]) {
            assert_eq!(usize::from(full[9 + n * INTERFACE_BYTES + 2]), n);
        }
        // Its requests answer at that number and at none past it.
        let mut ask = |kind, request, value, index| {
            control(&mut p, setup(kind, request, value, index, 255), &[])
        };
        assert_eq!(
            ask(0x81, GET_DESCRIPTOR, 0x2200, number).unwrap(),
            CONSUMER_REPORT_DESCRIPTOR
        );
        assert_eq!(
            ask(0x81, GET_DESCRIPTOR, 0x2100, number).unwrap(),
            own[9..18]
        );
        assert_eq!(ask(0xa1, GET_REPORT, 0x100, number).unwrap(), [0]);
        assert_eq!(ask(0x81, GET_INTERFACE, 0, number).unwrap(), [0]);
        assert!(ask(0xa1, GET_PROTOCOL, 0, number).is_err());
        assert!(ask(0x81, GET_DESCRIPTOR, 0x2200, number + 1).is_err());
        assert!(ask(0xa1, GET_REPORT, 0x100, number + 1).is_err());
        control(&mut p, setup(0x21, SET_IDLE, 0, number, 0), &[]).unwrap();
        if system {
            // System Control keeps its number, endpoint and report.
            let report = control(&mut p, setup(0x81, GET_DESCRIPTOR, 0x2200, 3, 255), &[]);
            assert_eq!(report.unwrap(), SYSTEM_REPORT_DESCRIPTOR);
            p.system_sleep().unwrap();
            assert_eq!(next(&mut p, 0x84), Some(vec![SYSTEM_SLEEP]));
            assert_eq!(next(&mut p, 0x85), None);
        }
    }
    // The descriptor's usages are the report's bits in order; next and
    // previous track among them keep macOS from taking it for a headset.
    let usages: Vec<u8> = CONSUMER_REPORT_DESCRIPTOR[14..30]
        .chunks(2)
        .map(|item| {
            assert_eq!(item[0], 0x09);
            item[1]
        })
        .collect();
    assert_eq!(usages, CONSUMER_USAGES);
    assert!(usages.contains(&0xb5) && usages.contains(&0xb6));
}

#[test]
fn volume_keys_go_through_consumer_control_alone() {
    let mut p = Peripheral::new().with_consumer_control();
    enumerate(&mut p);
    for (usage, bit) in [(0x80, 1), (0x81, 2)] {
        key(&mut p, usage, true);
        // A press that changes nothing sends nothing.
        key(&mut p, usage, true);
        assert_eq!(p.ready_at(0x85), Some(0));
        // Held, for macOS to repeat, and readable with GET_REPORT.
        assert_eq!(next(&mut p, 0x85), Some(vec![bit]));
        assert_eq!(next(&mut p, 0x85), None);
        let now = control(&mut p, setup(0xa1, GET_REPORT, 0x100, 3, 1), &[]);
        assert_eq!(now.unwrap(), [bit]);
        key(&mut p, usage, false);
        assert_eq!(next(&mut p, 0x85), Some(vec![0]));
    }
    // Mute is released at once, however long the key is held.
    key(&mut p, 0x7f, true);
    assert_eq!(next(&mut p, 0x85), Some(vec![4]));
    assert_eq!(next(&mut p, 0x85), Some(vec![0]));
    key(&mut p, 0x7f, false);
    assert_eq!(next(&mut p, 0x85), None);
    // The keyboard report never carried any of them.
    assert_eq!(next(&mut p, 0x81), None);
    // A letter and a mute beside a held volume key release neither.
    key(&mut p, 0x80, true);
    key(&mut p, 0x04, true);
    key(&mut p, 0x7f, true);
    key(&mut p, 0x04, false);
    for report in [1, 5, 1] {
        assert_eq!(next(&mut p, 0x85), Some(vec![report]));
    }
    assert_eq!(next(&mut p, 0x85), None);
    assert_eq!(next(&mut p, 0x81).unwrap()[2], 0x04);
    assert_eq!(next(&mut p, 0x81), Some(vec![0; 8]));

    // Without the interface they stay keyboard usages.
    let mut plain = Peripheral::new();
    enumerate(&mut plain);
    for usage in [0x7f, 0x80, 0x81] {
        key(&mut plain, usage, true);
        assert_eq!(next(&mut plain, 0x81).unwrap()[2], usage);
        key(&mut plain, usage, false);
        assert_eq!(next(&mut plain, 0x81), Some(vec![0; 8]));
    }
}

#[test]
fn a_consumer_tap_is_a_press_and_a_release_and_leaves_no_key_held() {
    let mut p = Peripheral::new().with_consumer_control();
    // Unconfigured, a tap reaches nothing.
    p.consumer_tap(0x6f).unwrap();
    enumerate(&mut p);
    assert_eq!(next(&mut p, 0x85), None);
    assert_eq!(p.consumer_reports(), (0, 0));
    for (usage, bit) in [(0x6f, 8), (0x70, 16)] {
        p.consumer_tap(usage).unwrap();
        assert_eq!(next(&mut p, 0x85), Some(vec![bit]));
        assert_eq!(next(&mut p, 0x85), Some(vec![0]));
        assert_eq!(next(&mut p, 0x85), None);
    }
    assert!(p.consumer_tap(0x6e).is_err());
    assert_eq!(p.consumer_reports(), (4, 4));
    // More taps than the queue holds still end released.
    for _ in 0..QUEUE {
        p.consumer_tap(0x70).unwrap();
    }
    let mut last = None;
    while let Some(report) = next(&mut p, 0x85) {
        last = Some(report);
    }
    assert_eq!(last, Some(vec![0]));
    // A reset drops what was queued.
    p.consumer_tap(0x6f).unwrap();
    enumerate(&mut p);
    assert_eq!(next(&mut p, 0x85), None);
}

#[test]
fn configuration_needs_an_address_and_unconfigured_endpoints_stall() {
    let mut p = Peripheral::new();
    assert!(control(&mut p, setup(0, SET_CONFIGURATION, 1, 0, 0), &[]).is_err());
    let mut report = [0; 8];
    assert_eq!(p.packet(0x81, Token::In, &mut report), Ok(Reply::Stall));
    enumerate(&mut p);
    assert_eq!(p.packet(0x81, Token::In, &mut report), Ok(Reply::Nak));
    assert!(control(&mut p, setup(0, SET_ADDRESS, 4, 0, 0), &[]).is_err());
    assert!(control(&mut p, setup(0, SET_CONFIGURATION, 2, 0, 0), &[]).is_err());
    assert!(p.packet(1, Token::Setup, &mut [0; 8]).is_err());
}

#[test]
fn keys_and_motion_queue_reports() {
    let mut p = Peripheral::new();
    enumerate(&mut p);
    p.input(Input::Key {
        usage: 0xe1,
        pressed: true,
    })
    .unwrap();
    p.input(Input::Key {
        usage: 0x04,
        pressed: true,
    })
    .unwrap();
    assert_eq!(p.ready_at(0x81), Some(0));
    let mut report = [0; 8];
    assert_eq!(p.packet(0x81, Token::In, &mut report), Ok(Reply::Ack(8)));
    assert_eq!(report, [2, 0, 0, 0, 0, 0, 0, 0]);
    p.packet(0x81, Token::In, &mut report).unwrap();
    assert_eq!(report, [2, 0, 4, 0, 0, 0, 0, 0]);
    assert_eq!(p.ready_at(0x81), None);
    // Seven keys report rollover.
    for usage in 5..11 {
        p.input(Input::Key {
            usage,
            pressed: true,
        })
        .unwrap();
    }
    let mut last = [0; 8];
    while let Ok(Reply::Ack(_)) = p.packet(0x81, Token::In, &mut last) {}
    assert_eq!(last[2..], [ERROR_ROLLOVER; 6]);
    assert!(
        p.input(Input::Key {
            usage: 0x02,
            pressed: true
        })
        .is_err()
    );
    // Motion coalesces; a button change does not.
    p.input(Input::Move { x: 1, y: 2 }).unwrap();
    p.input(Input::Move { x: 0x7fff, y: 3 }).unwrap();
    p.input(Input::Buttons(1)).unwrap();
    p.input(Input::Wheel(-2)).unwrap();
    p.input(Input::HWheel(5)).unwrap();
    let mut pointer = [0; POINTER_REPORT];
    p.packet(0x82, Token::In, &mut pointer).unwrap();
    assert_eq!(pointer, [0, 0xff, 0x7f, 3, 0, 0, 0]);
    p.packet(0x82, Token::In, &mut pointer).unwrap();
    assert_eq!(pointer, [1, 0xff, 0x7f, 3, 0, 0, 0]);
    p.packet(0x82, Token::In, &mut pointer).unwrap();
    assert_eq!(pointer[5..], [(-2i8) as u8, 0]);
    p.packet(0x82, Token::In, &mut pointer).unwrap();
    assert_eq!(pointer[5..], [0, 5]);
    assert!(p.input(Input::Move { x: 0x8000, y: 0 }).is_err());
}

#[test]
fn mouse_motion_splits_coalesces_and_follows_the_protocol() {
    let mut p = Peripheral::new();
    enumerate(&mut p);
    let read = |p: &mut Peripheral| {
        let mut report = [0; MOUSE_REPORT];
        match p.packet(MOUSE_ENDPOINT, Token::In, &mut report).unwrap() {
            Reply::Ack(n) => Some(report[..n].to_vec()),
            _ => None,
        }
    };
    // 300 counts right split into 127 + 127 + 46; queued motion of the
    // same buttons coalesces.
    p.input(Input::Motion { dx: 300, dy: -5 }).unwrap();
    p.input(Input::Motion { dx: 10, dy: -5 }).unwrap();
    assert_eq!(p.ready_at(MOUSE_ENDPOINT), Some(0));
    assert_eq!(read(&mut p).unwrap(), [0, 127, (-5i8) as u8, 0, 0]);
    assert_eq!(read(&mut p).unwrap(), [0, 127, 0, 0, 0]);
    assert_eq!(read(&mut p).unwrap(), [0, 56, (-5i8) as u8, 0, 0]);
    assert_eq!(read(&mut p), None);
    // A button change and wheel motion each send a report.
    p.input(Input::MouseButtons(2)).unwrap();
    p.input(Input::Motion { dx: -1, dy: 1 }).unwrap();
    p.input(Input::MouseWheel(3)).unwrap();
    p.input(Input::MouseHWheel(-4)).unwrap();
    assert_eq!(read(&mut p).unwrap(), [2, (-1i8) as u8, 1, 0, 0]);
    assert_eq!(read(&mut p).unwrap(), [2, 0, 0, 3, 0]);
    assert_eq!(read(&mut p).unwrap(), [2, 0, 0, 0, (-4i8) as u8]);
    assert!(p.input(Input::MouseHWheel(i8::MIN)).is_err());
    assert!(p.input(Input::MouseWheel(i8::MIN)).is_err());
    // The pointer's state is its own.
    assert_eq!(p.buttons, 0);
    // The boot protocol sends the three boot bytes.
    control(&mut p, setup(0x21, SET_PROTOCOL, 0, 2, 0), &[]).unwrap();
    p.input(Input::Motion { dx: 4, dy: 4 }).unwrap();
    assert_eq!(read(&mut p).unwrap(), [2, 4, 4]);
    let report = control(&mut p, setup(0xa1, GET_REPORT, 0x100, 2, 4), &[]).unwrap();
    assert_eq!(report, [2, 0, 0]);
    // The absolute pointer takes no protocol requests.
    assert!(control(&mut p, setup(0xa1, GET_PROTOCOL, 0, 1, 1), &[]).is_err());
}

/// Both pointers report buttons 1 to 5 (back and forward included) in
/// their first byte's low five bits, three bits of padding after them.
#[test]
fn both_pointers_describe_five_buttons() {
    for report in [&POINTER_REPORT_DESCRIPTOR[..], &MOUSE_REPORT_DESCRIPTOR[..]] {
        // Button page, usages 1..5, logical 0..1, five one-bit Data fields,
        // then one three-bit Constant field.
        let buttons = [
            0x05, 0x09, 0x19, 0x01, 0x29, 0x05, 0x15, 0x00, 0x25, 0x01, 0x95, 0x05, 0x75, 0x01,
            0x81, 0x02, 0x95, 0x01, 0x75, 0x03, 0x81, 0x01,
        ];
        assert_eq!(report[10..32], buttons);
        // Every Input main item before X and Y adds up to the first byte.
        let x = report
            .windows(2)
            .position(|item| item == [0x09, 0x30])
            .unwrap();
        assert!(x > 32);
    }
}

/// Each of the five buttons is pressed and released by itself and while
/// the others are held, on the mouse and on the absolute pointer: each
/// change sends its report and every release reaches the host, so none
/// stays held. Buttons 6 to 8 are left out and refuse nothing, so a press
/// of the left button beside one still reaches the host, where a refused
/// report kept the left button's change (ShadowStrike's
/// `INPUT refused MouseButtons(8)`).
#[test]
fn every_button_presses_and_releases_with_the_others() {
    let mut p = Peripheral::new();
    enumerate(&mut p);
    let mouse = |p: &mut Peripheral| {
        let mut report = [0; MOUSE_REPORT];
        match p.packet(MOUSE_ENDPOINT, Token::In, &mut report).unwrap() {
            Reply::Ack(_) => Some(report[0]),
            _ => None,
        }
    };
    let pointer = |p: &mut Peripheral| {
        let mut report = [0; POINTER_REPORT];
        match p.packet(POINTER_ENDPOINT, Token::In, &mut report).unwrap() {
            Reply::Ack(_) => Some(report[0]),
            _ => None,
        }
    };
    for button in 0..5 {
        let bit = 1u8 << button;
        let others = 0x1f & !bit;
        // Alone, then with every other button held.
        for held in [0, others] {
            for (state, sent) in [(held, held), (held | bit, held | bit), (held, held)] {
                p.input(Input::MouseButtons(state)).unwrap();
                assert_eq!(mouse(&mut p), Some(sent), "mouse {button} {held:#x}");
                p.input(Input::Buttons(state)).unwrap();
                assert_eq!(pointer(&mut p), Some(sent), "pointer {button} {held:#x}");
            }
        }
        p.input(Input::MouseButtons(0)).unwrap();
        p.input(Input::Buttons(0)).unwrap();
        assert_eq!((mouse(&mut p), pointer(&mut p)), (Some(0), Some(0)));
    }
    assert_eq!((mouse(&mut p), pointer(&mut p)), (None, None));
    // Left with a sixth button: the left press arrives, and its release
    // too while the sixth is still held.
    for (state, sent) in [(0x20, 0), (0x21, 1), (0x20, 0), (0, 0)] {
        p.input(Input::MouseButtons(state)).unwrap();
        assert_eq!(mouse(&mut p), Some(sent));
        p.input(Input::Buttons(state)).unwrap();
        assert_eq!(pointer(&mut p), Some(sent));
    }
    assert_eq!((p.mouse_buttons, p.buttons), (0, 0));
    // The boot protocol carries back and forward in the same bits.
    control(&mut p, setup(0x21, SET_PROTOCOL, 0, 2, 0), &[]).unwrap();
    p.input(Input::MouseButtons(0x18)).unwrap();
    let mut report = [0; MOUSE_REPORT];
    assert_eq!(
        p.packet(MOUSE_ENDPOINT, Token::In, &mut report),
        Ok(Reply::Ack(BOOT_MOUSE_REPORT))
    );
    assert_eq!(report[0], 0x18);
}

#[test]
fn class_requests_set_leds_protocol_idle_and_halt() {
    let mut p = Peripheral::new();
    enumerate(&mut p);
    control(&mut p, setup(0x21, SET_REPORT, 0x200, 0, 1), &[0x23]).unwrap();
    assert_eq!(p.leds(), 3);
    control(&mut p, setup(0x21, SET_PROTOCOL, 0, 0, 0), &[]).unwrap();
    let protocol = control(&mut p, setup(0xa1, GET_PROTOCOL, 0, 0, 1), &[]).unwrap();
    assert_eq!(protocol, [BOOT_PROTOCOL]);
    assert!(control(&mut p, setup(0x21, SET_PROTOCOL, 0, 1, 0), &[]).is_err());
    let report = control(&mut p, setup(0xa1, GET_REPORT, 0x100, 1, 7), &[]).unwrap();
    assert_eq!(report.len(), POINTER_REPORT);
    // Any idle rate is acknowledged (DriverKit needs the status stage to
    // terminate its interfaces), but an unchanged report never repeats.
    control(&mut p, setup(0x21, SET_IDLE, 6 << 8, 0, 0), &[]).unwrap();
    control(&mut p, setup(0x21, SET_IDLE, 0, 0, 0), &[]).unwrap();
    assert_eq!(
        control(&mut p, setup(0xa1, GET_IDLE, 0, 0, 1), &[]).unwrap(),
        [0]
    );
    assert_eq!(p.ready_at(0x81), None);
    let mut buffer = [0; 8];
    assert_eq!(p.packet(0x81, Token::In, &mut buffer), Ok(Reply::Nak));
    // Halt and clear.
    control(&mut p, setup(0x02, SET_FEATURE, 0, 0x81, 0), &[]).unwrap();
    assert_eq!(p.packet(0x81, Token::In, &mut buffer), Ok(Reply::Stall));
    let status = control(&mut p, setup(0x82, GET_STATUS, 0, 0x81, 2), &[]).unwrap();
    assert_eq!(status, [1, 0]);
    control(&mut p, setup(0x02, CLEAR_FEATURE, 0, 0x81, 0), &[]).unwrap();
    assert_ne!(p.packet(0x81, Token::In, &mut buffer), Ok(Reply::Stall));
}

#[test]
fn a_nonzero_set_idle_reaches_its_status_stage() {
    let mut p = Peripheral::new();
    enumerate(&mut p);
    // macOS 26's DriverKit HID driver sends a nonzero idle rate. Stalling
    // it leaves three IOUSBHostInterface objects busy in kernelmanagerd,
    // which panics the guest 60 seconds into the userspace reboot.
    for interface in 0..INTERFACES {
        for rate in [1u16, 6, 0x14] {
            control(
                &mut p,
                setup(0x21, SET_IDLE, rate << 8, interface as u16, 0),
                &[],
            )
            .unwrap_or_else(|()| panic!("SET_IDLE rate {rate} stalled on interface {interface}"));
        }
    }
    // Keeping the request never promises idle repetitions.
    assert_eq!(
        control(&mut p, setup(0xa1, GET_IDLE, 0, 0, 1), &[]).unwrap(),
        [0]
    );
}

struct One(Peripheral);
impl Ports for One {
    fn count(&self) -> usize {
        1
    }
    fn speed(&self, _: usize) -> Speed {
        Speed::Full
    }
    fn function(&mut self, _: usize) -> &mut dyn Function {
        &mut self.0
    }
    fn function_ref(&self, _: usize) -> &dyn Function {
        &self.0
    }
}

/// Polls a host device makes for a report to arrive. The bench's controller
/// runs only when the driver touches a register, and the driver's owned
/// polls read only the event ring in memory until every 64th quiet look
/// samples the controller's status, so it takes that many more.
const POLLS: usize = 50 * 64;

#[test]
fn the_native_keyboard_and_pointer_reach_the_host_through_a_hub() {
    let hub = Hub::new(One(Peripheral::new()), "HUB").unwrap();
    let mut bench = host::bench(hub);
    let mut found = host::run(&mut bench);
    assert!(found.failures.is_empty(), "{:?}", found.failures);
    assert_eq!(found.inputs.len(), 3);
    let mut keyboard = found.inputs.remove(0);
    let mut pointer = found.inputs.remove(0);
    let mut mouse = found.inputs.remove(0);
    assert!(keyboard.poll().is_empty());
    assert!(pointer.poll().is_empty());
    assert!(mouse.poll().is_empty());
    let feed = |input: Input| {
        bench
            .model
            .borrow_mut()
            .function
            .ports
            .0
            .input(input)
            .unwrap();
    };
    feed(Input::Key {
        usage: 0x04,
        pressed: true,
    });
    feed(Input::Key {
        usage: 0xe1,
        pressed: true,
    });
    feed(Input::Move { x: 100, y: 0x7000 });
    feed(Input::Buttons(1));
    let mut keys = Vec::new();
    let mut motion = Vec::new();
    for _ in 0..POLLS {
        keys.extend(keyboard.poll());
        motion.extend(pointer.poll());
    }
    assert_eq!(
        keys,
        [
            Input::Key {
                usage: 0x04,
                pressed: true
            },
            Input::Key {
                usage: 0xe1,
                pressed: true
            },
        ]
    );
    assert!(
        motion.contains(&Input::Move { x: 100, y: 0x7000 }),
        "{motion:?}"
    );
    assert_eq!(motion.last(), Some(&Input::Buttons(1)));
    feed(Input::Key {
        usage: 0x04,
        pressed: false,
    });
    let mut released = Vec::new();
    for _ in 0..POLLS {
        released.extend(keyboard.poll());
    }
    assert_eq!(
        released,
        [Input::Key {
            usage: 0x04,
            pressed: false
        }]
    );
    // The native mouse runs the report protocol: its counts and wheel
    // arrive as they were sent.
    feed(Input::Motion { dx: -20, dy: 7 });
    feed(Input::MouseButtons(4));
    feed(Input::MouseWheel(-1));
    let mut moved = Vec::new();
    for _ in 0..POLLS {
        moved.extend(mouse.poll());
    }
    assert_eq!(
        moved,
        [
            Input::Motion { dx: -20, dy: 7 },
            Input::MouseButtons(4),
            Input::MouseWheel(-1),
        ]
    );
    assert!(!keyboard.failed() && !pointer.failed() && !mouse.failed());
}

#[test]
fn a_press_waits_until_the_guest_read_it() {
    let mut device = Peripheral::new();
    device.configuration = 1;
    device.input(Input::Move { x: 5, y: 5 }).unwrap();
    assert!(!device.buttons_wait());
    device.input(Input::Buttons(1)).unwrap();
    device.input(Input::Buttons(0)).unwrap();
    let mut report = [0; POINTER_REPORT];
    for (buttons, waits) in [(0, true), (1, true), (0, false)] {
        assert!(matches!(
            device.interrupt_in(POINTER_ENDPOINT, &mut report),
            Reply::Ack(POINTER_REPORT)
        ));
        assert_eq!((report[0], device.buttons_wait()), (buttons, waits));
    }
}
