//! A touch screen and pen through the I²C-HID input.
use super::*;
use crate::input::{
    POINTER_MAX,
    touchscreen::tests::{EMPTY, WACOM, touch},
};

const MODE_ID: u8 = 0x0e;

fn wacom() -> (Device<Model, Pin, Time>, Rc<RefCell<Hardware>>) {
    let (d, h) = device(0x056a, 0x53fc);
    {
        let mut h = h.borrow_mut();
        h.report_desc = WACOM.to_vec();
        h.desc[4..6].copy_from_slice(&(WACOM.len() as u16).to_le_bytes());
        h.desc[10..12].copy_from_slice(&64_u16.to_le_bytes());
        h.keyed = true;
    }
    (d, h)
}

fn feed(
    input: &mut HidInput<Model, Pin, Time>,
    h: &Rc<RefCell<Hardware>>,
    bytes: &[u8],
) -> Vec<Input> {
    h.borrow_mut().input.push_back(Hardware::frame(bytes));
    let mut inputs = Vec::new();
    input.poll(&mut inputs).unwrap();
    inputs
}

fn modes(h: &Rc<RefCell<Hardware>>) -> Vec<(u8, Vec<u8>)> {
    h.borrow().features.clone()
}

const DOWN: (bool, bool, u16, u16, u16) = (true, true, 1, 0x75e5, 0);

#[test]
fn a_touch_screen_is_set_to_its_mode_and_presses_the_pointer() {
    let (mut d, h) = wacom();
    d.initialize().unwrap();
    let mut input = HidInput::new(d, String::from("WACF2200")).unwrap();
    assert_eq!(input.name, "WACF2200 touch screen and pen");
    assert_eq!(modes(&h), [(MODE_ID, vec![2, 0])]);
    assert!(input.take_notices().is_empty());
    // It is no touchpad: the guest's trackpad is not fed from it.
    assert!(!input.is_precision_touchpad() && !input.set_touch_frames(true));
    assert_eq!(input.touch_surface(), None);
    assert_eq!(
        feed(&mut input, &h, &touch(1, [DOWN, EMPTY])),
        [
            Input::Move {
                x: POINTER_MAX,
                y: 0
            },
            Input::Buttons(1)
        ]
    );
    // The lift is lost: the button is not held for good.
    let time = h.borrow().time.clone();
    let mut inputs = Vec::new();
    input.poll(&mut inputs).unwrap();
    assert_eq!(inputs, []);
    time.set(time.get() + 100_000);
    input.poll(&mut inputs).unwrap();
    assert_eq!(inputs, [Input::Buttons(0)]);
}

#[test]
fn a_pen_out_of_range_moves_nothing() {
    let (mut d, h) = wacom();
    d.initialize().unwrap();
    let mut input = HidInput::new(d, String::from("WACF2200")).unwrap();
    let length = input
        .translator
        .descriptor()
        .unwrap()
        .reports
        .iter()
        .find(|report| report.kind == crate::usb::hid::ReportType::Input && report.id == 0x14)
        .unwrap()
        .wire_bytes();
    let pen = |switches: u8, x: u16| {
        let mut r = vec![0x14, switches];
        r.extend(x.to_le_bytes());
        r.resize(length, 0);
        r
    };
    assert_eq!(
        feed(&mut input, &h, &pen(0x21, 0x75e6)),
        [
            Input::Move {
                x: POINTER_MAX,
                y: 0
            },
            Input::Buttons(1)
        ]
    );
    assert_eq!(feed(&mut input, &h, &pen(0, 0)), [Input::Buttons(0)]);
    assert_eq!(feed(&mut input, &h, &pen(0, 9)), []);
}

#[test]
fn a_touch_screen_that_resets_lifts_and_gets_its_mode_again() {
    let (mut d, h) = wacom();
    d.initialize().unwrap();
    let mut input = HidInput::new(d, String::from("WACF2200")).unwrap();
    feed(&mut input, &h, &touch(1, [DOWN, EMPTY]));
    h.borrow_mut().device_reset();
    let mut inputs = Vec::new();
    input.poll(&mut inputs).unwrap();
    assert_eq!(inputs, [Input::Buttons(0)]);
    assert_eq!(modes(&h), [(MODE_ID, vec![2, 0])]);
    assert_eq!(input.take_notices(), [Notice::ResetDropped]);
}

#[test]
fn a_touch_screen_that_refuses_its_mode_is_started_again_and_read() {
    let (mut d, h) = wacom();
    d.initialize().unwrap();
    h.borrow_mut().fail_after_opcode = Some(SET_REPORT);
    let mut input = HidInput::new(d, String::from("WACF2200")).unwrap();
    assert_eq!(h.borrow().reset_count, 2);
    assert!(matches!(
        input.take_notices()[..],
        [Notice::TouchModeRefused(_)]
    ));
    assert_eq!(feed(&mut input, &h, &touch(1, [DOWN, EMPTY])).len(), 2);
}
