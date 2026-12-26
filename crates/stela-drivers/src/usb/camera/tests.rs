use super::*;
use alloc::vec;
use crate::usb::{descriptor::setup, xhci::model};

/// A camera shaped as the laptop's: picture and infrared functions, a
/// sensor and a firmware update interface.
pub(crate) fn configuration() -> Vec<u8> {
    let mut bytes = vec![9, 2, 0, 0, 6, 1, 0, 0x80, 250];
    for part in [
        &[8, 11, 0, 2, 14, 3, 0, 0][..],
        &[9, 4, 0, 0, 1, 14, 1, 0, 0],
        &[13, 0x24, 1, 0x10, 1, 0, 0, 0, 0, 0, 0, 1, 1],
        &[17, 0x24, 2, 1, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0],
        &[11, 0x24, 5, 2, 1, 0, 0, 2, 0, 0, 0],
        &[9, 0x24, 6, 4, 0, 0, 0, 0, 0],
        &[7, 5, 0x87, 3, 16, 0, 8],
        &[9, 4, 1, 0, 0, 14, 2, 0, 0],
        &[9, 4, 1, 1, 1, 14, 2, 0, 0],
        &[7, 5, 0x81, 5, 0xfc, 0x13, 1],
        &[9, 4, 2, 0, 0, 3, 0, 0, 0],
        &[9, 4, 3, 0, 0, 0xfe, 1, 1, 0],
        &[9, 4, 4, 0, 0, 0xff, 0, 0, 0],
        &[9, 4, 5, 0, 0, 14, 2, 0, 0],
    ] {
        bytes.extend_from_slice(part);
    }
    bytes[2] = bytes.len() as u8;
    bytes
}

fn device() -> xhci::Device {
    let mut device = model::device(vec![configuration()]);
    device.configuration = configuration();
    device.speed = xhci::HIGH_SPEED;
    device.descriptor = [
        18, 1, 1, 2, 0xef, 2, 1, 64, 0xc9, 0x30, 0xf7, 0, 0x20, 0x10, 3, 1, 2, 1,
    ];
    device
}

#[test]
fn only_the_built_in_camera_is_taken() {
    assert!(is_camera(&device(), true));
    assert!(!is_camera(&device(), false), "behind a hub");
    for (at, value) in [(8, 0xca), (10, 0xf6), (4, 0), (6, 0)] {
        let mut other = device();
        other.descriptor[at] = value;
        assert!(!is_camera(&other, true), "descriptor byte {at}");
    }
    let mut other = device();
    other.speed = xhci::SUPER_SPEED;
    assert!(!is_camera(&other, true));
    let mut other = device();
    // The camera's IDs on a device with no video function.
    other.configuration = vec![9, 2, 18, 0, 1, 1, 0, 0x80, 50, 9, 4, 0, 0, 0, 3, 1, 1, 0];
    assert!(!is_camera(&other, true));
}

#[test]
fn requests_that_only_a_picture_does_not_need_are_refused() {
    let shape = Shape::of(&device());
    let access = |kind, code, value, index, length| {
        shape.access(setup(kind, code, value, index, length))
    };
    use Access::*;
    for (expected, kind, code, value, index) in [
        (Forward, 0x80, 6, 0x301, 0x409), // a string
        (Forward, 0x81, 6, 0x2200, 2),    // the sensor's report descriptor
        (Configure(1), 0, 9, 1, 0),
        (Configure(0), 0, 9, 0, 0),
        (Refuse, 0, 9, 2, 0),
        (Refuse, 0, 5, 9, 0), // SET_ADDRESS belongs to the host's controller
        (Refuse, 0, 3, 2, 0), // a USB test mode
        (Select(1, 1), 1, 11, 1, 1),
        (Select(1, 0), 1, 11, 0, 1),
        (Refuse, 1, 11, 2, 1),
        (Done, 1, 11, 0, 0),
        (ClearHalt(0x87), 2, 1, 0, 0x87),
        (Done, 2, 1, 0, 0x81),
        (Refuse, 2, 1, 0, 0x83),
        (Forward, 0xa1, 0x81, 0x100, 1),    // probe
        (Forward, 0x21, 1, 0x100, 1),       // probe
        (Forward, 0x21, 1, 0x200, 1),       // commit
        (Forward, 0x21, 1, 0x200, 0x200),   // brightness
        (Forward, 0x21, 1, 0x200, 0x100),   // exposure
        (Forward, 0xa1, 0x86, 0x100, 0x400), // an extension unit's GET_INFO
        (Refuse, 0x21, 1, 0x100, 0x400),    // and a write to it
        (Refuse, 0x21, 1, 0x100, 0x900),    // a unit that does not exist
        (Refuse, 0x21, 0, 1000, 3),         // DFU_DETACH
        (Refuse, 0x21, 1, 0, 3),            // DFU_DNLOAD
        (Refuse, 0xa1, 2, 0, 3),            // DFU_UPLOAD
        (Refuse, 0x21, 9, 0x300, 2),        // the sensor's SET_REPORT
        (Forward, 0x21, 0x0a, 0, 2),
        (Refuse, 0x40, 1, 0, 0),
        (Refuse, 0xc0, 1, 0, 0),
        (Refuse, 0x41, 1, 0, 1),
        (Refuse, 0xa1, 1, 0, 4),
        (Refuse, 0xa1, 1, 0, 9),
    ] {
        assert_eq!(
            access(kind, code, value, index, 1),
            expected,
            "{kind:#x} {code:#x} {value:#x} {index:#x}"
        );
    }
}
