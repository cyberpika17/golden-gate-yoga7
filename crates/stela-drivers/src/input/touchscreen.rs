// SPDX-License-Identifier: GPL-2.0-or-later
// Linux hid-multitouch.c reference: Copyright (c) 2010-2012 Stephane
// Chatty, Benjamin Tissoires and Ecole Nationale de l'Aviation Civile.
// Linux wacom_wac.c and wacom_sys.c, hid-input.c: see NOTICE.
//! Touch screens and pens behind HID as the guest's absolute pointer: a
//! touch screen application (Digitizers 04h) that lists its fingers'
//! contacts, and a pen application (02h) with a tip switch. The guest has no
//! touch screen of its own, so the first finger to land is the pointer with
//! its left button held until it lifts, and the pen's tip and barrel
//! switches are the pointer's buttons.
//!
//! A touch frame is one report, or a first report whose contact count says
//! how many contacts follow and continuation reports with a count of 0, as
//! `wacom_wac_finger_pre_report` and `mt_touch_report` assemble them. A
//! contact is down while its tip switch and its confidence, if stated, are
//! set (`wacom_wac_finger_slot`). A pen in range has priority over fingers
//! (`report_touch_events`).
use super::{Input, POINTER_MAX};
use crate::usb::hid::{
    Descriptor, Frame, ReportType,
    descriptor::{ReportField, Value},
    events::{Contact, Event},
};
use alloc::vec::Vec;

const PEN: u32 = 0x000d_0002;
const TOUCH_SCREEN: u32 = 0x000d_0004;
const CONFIGURATION: u32 = 0x000d_000e;
const FINGER: u32 = 0x000d_0022;
const IN_RANGE: u32 = 0x000d_0032;
const TIP: u32 = 0x000d_0042;
const BARREL: u32 = 0x000d_0044;
const ERASER: u32 = 0x000d_0045;
const CONTACT_ID: u32 = 0x000d_0051;
const INPUT_MODE: u32 = 0x000d_0052;
const CONTACT_COUNT: u32 = 0x000d_0054;
const SECONDARY_BARREL: u32 = 0x000d_005a;
const X: u32 = 0x0001_0030;
const Y: u32 = 0x0001_0031;
const BUTTON_PAGE: u32 = 0x0009;
/// hid-multitouch's `MT_INPUTMODE_TOUCHSCREEN`, and what
/// `wacom_hid_set_device_mode` writes.
const MODE_TOUCHSCREEN: i64 = 2;
/// Contacts one frame holds at most, as hid-multitouch's slot limit.
const MAX_CONTACTS: usize = 250;
/// A finger or pen that stops reporting is lifted after this:
/// hid-multitouch's sticky-finger timer and wacom's idle-proximity timer.
const IDLE_US: u64 = 100_000;

/// The application collection `collection` belongs to.
fn application(descriptor: &Descriptor, mut collection: Option<usize>) -> Option<usize> {
    while let Some(index) = collection {
        let c = descriptor.collections.get(index)?;
        if c.kind == 1 {
            return Some(index);
        }
        collection = c.parent;
    }
    None
}

/// Whether `collection` lies in a collection of `usage`.
fn within(descriptor: &Descriptor, mut collection: Option<usize>, usage: u32) -> bool {
    while let Some(c) = collection.and_then(|index| descriptor.collections.get(index)) {
        if c.usage == usage {
            return true;
        }
        collection = c.parent;
    }
    false
}

/// One axis's logical range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Axis {
    minimum: i64,
    span: i64,
}

impl Axis {
    fn of(field: &ReportField) -> Option<Self> {
        let span = field.maximum.checked_sub(field.minimum)?;
        (span > 0 && field.flags & RELATIVE == 0).then_some(Self {
            minimum: field.minimum,
            span,
        })
    }

    /// `value` on the pointer's range, held to the screen as hid-input
    /// holds it to its logical range.
    fn scale(self, value: i64) -> u16 {
        let offset = value.saturating_sub(self.minimum).clamp(0, self.span);
        (i128::from(offset) * i128::from(POINTER_MAX) / i128::from(self.span)) as u16
    }
}

/// An Input item's Relative flag.
const RELATIVE: u32 = 4;

/// An absolute X and Y.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Surface {
    x: Axis,
    y: Axis,
}

/// The feature report that selects touch screen mode.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Mode {
    id: u8,
    payload: Vec<u8>,
}

/// What a descriptor describes of a touch screen and a pen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// The touch screen's application collection and its surface.
    touch: Option<(usize, Surface)>,
    /// The pen's application collection, its input reports and its surface.
    pen: Option<(usize, Vec<u8>, Surface)>,
    mode: Option<Mode>,
}

impl Profile {
    /// The touch screen and pen the descriptor describes, if it has either:
    /// a touch screen whose fingers state a contact ID, a tip switch, X and
    /// Y in a report that counts them, or a pen with a tip switch, an in
    /// range bit, X and Y and no mouse buttons.
    pub fn select(descriptor: &Descriptor) -> Option<Self> {
        let touch = Self::touch(descriptor);
        let pen = Self::pen(descriptor);
        if touch.is_none() && pen.is_none() {
            return None;
        }
        Some(Self {
            mode: touch.and_then(|_| Self::mode(descriptor)),
            touch,
            pen,
        })
    }

    /// Each input report of each application of `usage`, with the fields
    /// that belong to it.
    fn applications(
        descriptor: &Descriptor,
        usage: u32,
    ) -> impl Iterator<Item = (usize, u8, Vec<&ReportField>)> {
        descriptor
            .collections
            .iter()
            .enumerate()
            .filter(move |(_, c)| c.kind == 1 && c.usage == usage)
            .flat_map(move |(app, _)| {
                descriptor
                    .reports
                    .iter()
                    .filter(|report| report.kind == ReportType::Input)
                    .filter_map(move |report| {
                        let fields: Vec<_> = report
                            .fields
                            .iter()
                            .filter(|f| application(descriptor, f.collection) == Some(app))
                            .collect();
                        (!fields.is_empty()).then_some((app, report.id, fields))
                    })
            })
    }

    fn surface(fields: &[&ReportField]) -> Option<Surface> {
        let field = |usage| fields.iter().find(|f| f.usages.contains(&usage));
        Some(Surface {
            x: Axis::of(field(X)?)?,
            y: Axis::of(field(Y)?)?,
        })
    }

    fn touch(descriptor: &Descriptor) -> Option<(usize, Surface)> {
        Self::applications(descriptor, TOUCH_SCREEN).find_map(|(app, _, fields)| {
            let counted = fields.iter().any(|f| f.usages.contains(&CONTACT_COUNT));
            let fingers: Vec<_> = fields
                .into_iter()
                .filter(|f| within(descriptor, f.collection, FINGER))
                .collect();
            let states = |usage| fingers.iter().any(|f| f.usages.contains(&usage));
            (counted && states(TIP) && states(CONTACT_ID))
                .then(|| Self::surface(&fingers))
                .flatten()
                .map(|surface| (app, surface))
        })
    }

    fn pen(descriptor: &Descriptor) -> Option<(usize, Vec<u8>, Surface)> {
        let mut pen: Option<(usize, Vec<u8>, Surface)> = None;
        for (app, id, fields) in Self::applications(descriptor, PEN) {
            // Graphics tablets that state mouse buttons keep the shared
            // translator's reading of them.
            if fields
                .iter()
                .any(|f| f.usages.iter().any(|usage| usage >> 16 == BUTTON_PAGE))
            {
                return None;
            }
            let states = |usage| fields.iter().any(|f| f.usages.contains(&usage));
            if !states(TIP) || !states(IN_RANGE) {
                continue;
            }
            let Some(surface) = Self::surface(&fields) else {
                continue;
            };
            match &mut pen {
                None => pen = Some((app, alloc::vec![id], surface)),
                Some((of, ids, known)) if *of == app && *known == surface => ids.push(id),
                Some(_) => {}
            }
        }
        pen
    }

    /// The report that holds Input Mode, as `mt_set_modes` and
    /// `wacom_hid_set_device_mode` set it: every other bit is 0.
    fn mode(descriptor: &Descriptor) -> Option<Mode> {
        let features = descriptor
            .reports
            .iter()
            .filter(|report| report.kind == ReportType::Feature);
        for report in features {
            for field in &report.fields {
                let configures = application(descriptor, field.collection).is_some_and(|app| {
                    matches!(
                        descriptor.collections[app].usage,
                        CONFIGURATION | TOUCH_SCREEN
                    )
                });
                let Some(element) = field
                    .usages
                    .iter()
                    .take(field.count)
                    .position(|usage| *usage == INPUT_MODE)
                else {
                    continue;
                };
                if !configures || !(field.minimum..=field.maximum).contains(&MODE_TOUCHSCREEN) {
                    continue;
                }
                let mut payload = alloc::vec![0; report.bits.div_ceil(8)];
                let offset = field.offset + element * field.size;
                for bit in (0..field.size.min(8)).filter(|bit| MODE_TOUCHSCREEN >> bit & 1 != 0) {
                    payload[(offset + bit) / 8] |= 1 << ((offset + bit) % 8);
                }
                return Some(Mode {
                    id: report.id,
                    payload,
                });
            }
        }
        None
    }

    /// The feature report that selects touch screen mode, if the device has
    /// one: its ID and its bytes after the ID.
    pub fn mode_report(&self) -> Option<(u8, &[u8])> {
        self.mode
            .as_ref()
            .map(|mode| (mode.id, mode.payload.as_slice()))
    }

    /// What the device is, for its name.
    pub fn kind(&self) -> &'static str {
        match (&self.touch, &self.pen) {
            (Some(_), Some(_)) => "touch screen and pen",
            (Some(_), None) => "touch screen",
            _ => "pen",
        }
    }
}

/// A finger that is down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Down {
    id: i64,
    x: i64,
    y: i64,
}

/// A touch screen and pen's state between reports.
pub struct Touchscreen {
    profile: Profile,
    /// The frame being assembled: how many contacts it states, how many
    /// came, and those that are down.
    expected: usize,
    received: usize,
    frame: Vec<Down>,
    /// The finger the pointer follows.
    primary: Option<i64>,
    /// Fingers are down that the pointer does not follow, so none is taken
    /// up until all have lifted.
    waiting: bool,
    pen_in_range: bool,
    /// When the finger or pen in contact last reported.
    heard: u64,
    position: Option<(u16, u16)>,
    buttons: u8,
}

impl Touchscreen {
    pub fn new(profile: Profile) -> Self {
        Self {
            profile,
            expected: 0,
            received: 0,
            frame: Vec::new(),
            primary: None,
            waiting: false,
            pen_in_range: false,
            heard: 0,
            position: None,
            buttons: 0,
        }
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    /// Whether input report `id` is the pen's, whose position
    /// [`Self::report`] gives in place of the shared translator.
    pub fn reads_pen(&self, id: u8) -> bool {
        matches!(&self.profile.pen, Some((_, ids, _)) if ids.contains(&id))
    }

    /// Read one report, given as its samples and the events decoded from it.
    pub fn report(
        &mut self,
        descriptor: &Descriptor,
        frame: &Frame,
        events: &[Event],
        now_us: u64,
        inputs: &mut Vec<Input>,
    ) {
        if self.reads_pen(frame.id) {
            self.pen(descriptor, frame, now_us, inputs);
        }
        for event in events {
            if let Event::Touch(packet) = event
                && let Some((app, surface)) = self.profile.touch
                && packet.application == app
            {
                let count = packet.contact_count.unwrap_or(0);
                self.contacts(count, &packet.contacts, surface, now_us, inputs);
            }
        }
    }

    fn contacts(
        &mut self,
        count: i64,
        contacts: &[Contact],
        surface: Surface,
        now_us: u64,
        inputs: &mut Vec<Input>,
    ) {
        if count > 0 {
            self.expected = usize::try_from(count).map_or(MAX_CONTACTS, |n| n.min(MAX_CONTACTS));
            self.received = 0;
            self.frame.clear();
        }
        if self.expected == 0 {
            return;
        }
        for contact in contacts {
            // Slots past the stated count hold nothing.
            if self.received == self.expected {
                break;
            }
            self.received += 1;
            if contact.tip == Some(true)
                && contact.confidence != Some(false)
                && let (Some(id), Some(x), Some(y)) = (contact.id, contact.x, contact.y)
            {
                self.frame.push(Down { id, x, y });
            }
        }
        if self.received == self.expected {
            (self.expected, self.received) = (0, 0);
            let down = core::mem::take(&mut self.frame);
            self.touched(&down, surface, now_us, inputs);
        }
    }

    /// A whole frame of the fingers that are down.
    fn touched(&mut self, down: &[Down], surface: Surface, now_us: u64, inputs: &mut Vec<Input>) {
        if self.pen_in_range {
            self.waiting = !down.is_empty();
            return;
        }
        let followed = match self.primary {
            Some(id) => down.iter().find(|finger| finger.id == id),
            None if self.waiting => None,
            None => down.first(),
        };
        self.primary = followed.map(|finger| finger.id);
        self.waiting = followed.is_none() && !down.is_empty();
        match followed {
            Some(finger) => {
                self.heard = now_us;
                if self.buttons == 0 {
                    // Another pointer may have moved since the last touch.
                    self.position = None;
                }
                self.place(surface, finger.x, finger.y, inputs);
                self.press(1, inputs);
            }
            None => self.press(0, inputs),
        }
    }

    fn pen(
        &mut self,
        descriptor: &Descriptor,
        frame: &Frame,
        now_us: u64,
        inputs: &mut Vec<Input>,
    ) {
        let Some((app, _, surface)) = self.profile.pen else {
            return;
        };
        let value = |usage: u32| {
            frame
                .samples
                .iter()
                .filter(|sample| sample.usage == Some(usage) && !sample.null)
                .filter(|sample| application(descriptor, sample.collection) == Some(app))
                .find_map(|sample| match sample.value {
                    Value::Scalar(value) => Some(value),
                    Value::Bits(_) => None,
                })
        };
        let on = |usage| value(usage).is_some_and(|value| value != 0);
        if !on(IN_RANGE) {
            // Out of range its position means nothing.
            if core::mem::take(&mut self.pen_in_range) {
                self.press(0, inputs);
            }
            return;
        }
        if !core::mem::replace(&mut self.pen_in_range, true) {
            // A finger the pen takes over from ends where it was.
            self.waiting |= self.primary.take().is_some();
            self.position = None;
            self.press(0, inputs);
        }
        self.heard = now_us;
        if let (Some(x), Some(y)) = (value(X), value(Y)) {
            self.place(surface, x, y, inputs);
        }
        // hid-input's BTN_TOUCH, BTN_STYLUS and BTN_STYLUS2: a click, a
        // secondary click and a middle click.
        let tip = u8::from(on(TIP) || on(ERASER));
        self.press(
            tip | u8::from(on(BARREL)) << 1 | u8::from(on(SECONDARY_BARREL)) << 2,
            inputs,
        );
    }

    fn place(&mut self, surface: Surface, x: i64, y: i64, inputs: &mut Vec<Input>) {
        let position = (surface.x.scale(x), surface.y.scale(y));
        if self.position.replace(position) != Some(position) {
            let (x, y) = position;
            inputs.push(Input::Move { x, y });
        }
    }

    fn press(&mut self, buttons: u8, inputs: &mut Vec<Input>) {
        if core::mem::replace(&mut self.buttons, buttons) != buttons {
            inputs.push(Input::Buttons(buttons));
        }
    }

    /// Lift a finger or pen the device has said nothing of for [`IDLE_US`]:
    /// a lift that was lost would hold the button for good. Called only
    /// when the device has no report left to read.
    pub fn idle(&mut self, now_us: u64, inputs: &mut Vec<Input>) {
        if (self.primary.is_some() || self.pen_in_range)
            && now_us.wrapping_sub(self.heard) >= IDLE_US
        {
            self.release(inputs);
        }
    }

    /// Lift everything: the device stopped or lost its state.
    pub fn release(&mut self, inputs: &mut Vec<Input>) {
        (self.expected, self.received) = (0, 0);
        self.frame.clear();
        self.primary = None;
        self.waiting = false;
        self.pen_in_range = false;
        self.press(0, inputs);
    }
}

#[cfg(test)]
pub(crate) mod tests;
