// SPDX-License-Identifier: GPL-2.0-only
//! The laptop's built-in camera, lent whole to the guest (`--camera`).
//!
//! No picture is decoded here: the guest's own USB Video Class driver runs
//! the camera through its real descriptors, and this owner carries its
//! control requests and the packets of its isochronous and interrupt
//! endpoints. Only [`IDS`] on a root port is ever claimed, and only while
//! [`ENABLED`] is set, so no other USB device is reachable through it.
//!
//! The camera streams only while the guest has a streaming alternate
//! setting selected, as on a real cable: that selection is what lights its
//! lamp. This owner deselects it when the guest resets the port, when a
//! transfer fails, when the guest stops collecting for [`UNREAD_US`] and at
//! [`Camera::stop`]. Queues are bounded and never logged: when the guest
//! falls behind, pictures are dropped, not kept.
//!
//! What a camera application does not need is refused ([`Access`]): vendor
//! requests, the firmware update interface, and writes to extension units,
//! through which such modules reach their lamp and their flash memory.
use super::{
    descriptor::{
        CLEAR_FEATURE, Endpoint, GET_DESCRIPTOR, Interface, SET_CONFIGURATION, SET_INTERFACE,
        interfaces,
    },
    forwarding::{self, Request, Status},
    xhci::{self, IsoStatus},
};
use crate::{block::BlockError, bus::dma::DmaAllocator};
use alloc::{collections::VecDeque, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, Ordering};

/// Whether the camera is lent to the guest (`--camera`), set before the
/// first controller starts. Clear, no controller treats it differently from
/// any other device.
pub static ENABLED: AtomicBool = AtomicBool::new(false);

/// The one camera taken: the Lenovo Yoga 7 2-in-1 14AKP10's.
pub const IDS: (u16, u16) = (0x30c9, 0x00f7);

/// Why the class drivers leave the camera alone.
pub(crate) const RESERVED: &str = "the built-in camera, kept for macOS (--camera)";

const CLASS_VIDEO: u8 = 0x0e;
const CLASS_HID: u8 = 0x03;
const VIDEO_CONTROL: u8 = 1;
const VIDEO_STREAMING: u8 = 2;
const CS_INTERFACE: u8 = 0x24;
const ISOCHRONOUS: u8 = 1;
const INTERRUPT: u8 = 3;

/// Microframes a request covers: 21 of 3 x 1024 bytes fit its 64 KiB.
const REQUEST_PACKETS: usize = 21;
/// Requests queued for one stream, 15.75 ms of it, and for each of two.
const REQUESTS_ALONE: usize = 6;
const REQUESTS_SHARED: usize = 4;
/// How often a stream's oldest request is looked at.
const STREAM_POLL_US: u64 = 500;
/// How often the status and sensor endpoints are looked at.
const INTERRUPT_POLL_US: u64 = 8_000;
/// Packets kept for the guest: 64 ms, at most 1.5 MB.
const KEPT_PACKETS: usize = 512;
/// The guest's requests waiting for the one under way.
const KEPT_ORDERS: usize = 4;
/// A stream the guest has not read for this long is stopped.
pub const UNREAD_US: u64 = 10_000_000;
/// Requests that failed in a row before the stream counts as broken.
const STREAM_FAILURES: u32 = 8;
/// Requests the owner holds for all streams together.
const REQUESTS_HELD: usize = 8;
/// How long a camera that is asked to stop may take before its port is
/// turned off instead.
const PARK_US: u64 = 500_000;
/// How often a camera that failed is brought back with no stream working in
/// between, before it stays unplugged until the next boot.
const STRIKES: u32 = 4;
/// How often a camera that left the bus is taken up again: each time takes
/// new DMA pages of a pool that lasts the whole boot.
const RETURNS: u32 = 4;

/// Whether `device`, on a root port when `on_root`, is the camera.
pub(crate) fn is_camera(device: &xhci::Device, on_root: bool) -> bool {
    let d = &device.descriptor;
    let word = |at: usize| u16::from_le_bytes([d[at], d[at + 1]]);
    let video = |subclass: u8| {
        interfaces(&device.configuration)
            .iter()
            .any(|i| (i.class, i.subclass) == (CLASS_VIDEO, subclass))
    };
    on_root
        && device.speed == xhci::HIGH_SPEED
        && (word(8), word(10)) == IDS
        // A function made of interface associations, as a UVC one is.
        && d[4..7] == [0xef, 2, 1]
        && device.configurations.len() == 1
        && video(VIDEO_CONTROL)
        && video(VIDEO_STREAMING)
}

/// What becomes of a guest's request on endpoint 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    /// Sent to the camera as it is.
    Forward,
    /// Answered as done: it changes nothing on the camera.
    Done,
    /// Answered with a STALL.
    Refuse,
    Configure(u8),
    Select(u8, u8),
    ClearHalt(u8),
}

/// What the descriptors say the policy needs.
struct Shape {
    configuration: u8,
    interfaces: Vec<Interface>,
}

impl Shape {
    fn of(device: &xhci::Device) -> Self {
        Self {
            configuration: device.configuration_value(),
            interfaces: interfaces(&device.configuration),
        }
    }

    fn class(&self, number: u8) -> Option<(u8, u8)> {
        self.interfaces
            .iter()
            .find(|i| i.number == number)
            .map(|i| (i.class, i.subclass))
    }

    fn alternates(&self, number: u8) -> usize {
        self.interfaces
            .iter()
            .filter(|i| i.number == number)
            .count()
    }

    /// The kind (UVC table A-5) of the unit or terminal `id` of a
    /// VideoControl interface.
    fn entity(&self, number: u8, id: u8) -> Option<u8> {
        self.interfaces
            .iter()
            .filter(|i| i.number == number)
            .flat_map(|i| &i.extra)
            .find(|d| d.len() > 3 && d[1] == CS_INTERFACE && d[2] != 1 && d[3] == id)
            .map(|d| d[2])
    }

    fn endpoint(&self, address: u8) -> Option<&Endpoint> {
        self.interfaces
            .iter()
            .flat_map(|i| &i.endpoints)
            .find(|e| e.address == address)
    }

    fn access(&self, request: [u8; 8]) -> Access {
        const INPUT_TERMINAL: u8 = 2;
        const SELECTOR_UNIT: u8 = 4;
        const PROCESSING_UNIT: u8 = 5;
        const SET_CUR: u8 = 1;
        const SET_IDLE: u8 = 0x0a;
        const SET_PROTOCOL: u8 = 0x0b;
        let [kind, code, ..] = request;
        let word = |at: usize| u16::from_le_bytes([request[at], request[at + 1]]);
        let (value, index) = (word(2), word(4));
        let (number, entity) = (index as u8, (index >> 8) as u8);
        match (kind, code) {
            (0x80 | 0x81, GET_DESCRIPTOR) => Access::Forward,
            (0, SET_CONFIGURATION) if value == 0 || value == u16::from(self.configuration) => {
                Access::Configure(value as u8)
            }
            (1, SET_INTERFACE) if entity == 0 && value < 256 => match self.alternates(number) {
                0 => Access::Refuse,
                1 if value == 0 => Access::Done,
                _ if self
                    .interfaces
                    .iter()
                    .any(|i| (i.number, u16::from(i.alternate)) == (number, value)) =>
                {
                    Access::Select(number, value as u8)
                }
                _ => Access::Refuse,
            },
            (2, CLEAR_FEATURE) if value == 0 && entity == 0 => match self.endpoint(number) {
                Some(endpoint) if endpoint.kind() == ISOCHRONOUS => Access::Done,
                Some(_) => Access::ClearHalt(number),
                None => Access::Refuse,
            },
            // Class requests, to an interface only.
            (0xa1, _) => match self.class(number) {
                Some((CLASS_VIDEO | CLASS_HID, _)) => Access::Forward,
                _ => Access::Refuse,
            },
            (0x21, SET_CUR) => match self.class(number) {
                Some((CLASS_VIDEO, VIDEO_STREAMING)) if entity == 0 => Access::Forward,
                Some((CLASS_VIDEO, VIDEO_CONTROL))
                    if entity == 0
                        || matches!(
                            self.entity(number, entity),
                            Some(INPUT_TERMINAL | SELECTOR_UNIT | PROCESSING_UNIT)
                        ) =>
                {
                    Access::Forward
                }
                _ => Access::Refuse,
            },
            (0x21, SET_IDLE | SET_PROTOCOL)
                if self.class(number).is_some_and(|(class, _)| class == CLASS_HID) =>
            {
                Access::Forward
            }
            _ => Access::Refuse,
        }
    }
}

/// One microframe of a stream for the guest: its bytes, or that they were
/// lost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub endpoint: u8,
    pub data: Option<Vec<u8>>,
}

/// What an interrupt endpoint said: a transfer's bytes, or that it halted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub endpoint: u8,
    pub data: Option<Vec<u8>>,
}

/// The camera's answer to the guest's request `serial`: its IN data, or
/// `None` for a STALL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub serial: u64,
    pub data: Option<Vec<u8>>,
}

struct Order {
    serial: u64,
    setup: [u8; 8],
    data: Vec<u8>,
}

struct Active {
    /// The guest's request, unless this owner started it.
    serial: Option<u64>,
    step: forwarding::Step,
    endpoints: bool,
    /// The interrupt endpoint whose halt it clears.
    clears: Option<u8>,
    /// When a camera being stopped has had its time.
    until: Option<u64>,
}

struct Stream {
    endpoint: u8,
    payload: usize,
    requests: VecDeque<Request>,
    polled: Option<u64>,
    failures: u32,
    /// When the guest last read it, or it started.
    read: u64,
}

struct Watch {
    endpoint: u8,
    length: usize,
    request: Option<Request>,
    halted: bool,
}

/// Moving counts for the boot log; none describes a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// Packets with bytes taken from the camera.
    pub packets: u64,
    /// Packets the bus or a late service lost.
    pub lost: u64,
    /// Times the guest fell a whole queue behind.
    pub overruns: u64,
    /// Requests refused by policy.
    pub refused: u64,
    /// Failures the camera was stopped and plugged in again for.
    pub recoveries: u32,
}

pub struct Camera {
    owner: forwarding::Device,
    shape: Shape,
    /// Off the bus, or given up: the guest sees its port empty.
    gone: bool,
    /// It could not even be cut off its port: tried again each turn.
    lit: bool,
    /// Stopped for good ([`Self::stop`]).
    stopped: bool,
    /// Counts each time the guest must find the camera plugged in anew.
    epoch: u64,
    /// A device that came back and could not be claimed.
    refused: Option<xhci::SlotId>,
    reset: bool,
    orders: VecDeque<Order>,
    active: Option<Active>,
    answers: VecDeque<Answer>,
    streams: Vec<Stream>,
    status: Vec<Watch>,
    status_polled: Option<u64>,
    packets: VecDeque<Packet>,
    events: VecDeque<Event>,
    /// The streams the guest read since the last turn.
    guest_read: Vec<u8>,
    strikes: u32,
    returns: u32,
    counters: Counters,
}

/// The one camera on `hosts`, its host and slot; `None` when there is none
/// or more than one.
fn find(hosts: &[xhci::Host]) -> Option<(usize, xhci::SlotId)> {
    let mut found = hosts.iter().enumerate().flat_map(|(n, host)| {
        host.inventory()
            .iter()
            .filter(|device| is_camera(device, host.on_root(device.id)))
            .map(move |device| (n, device.id))
    });
    let only = found.next()?;
    found.next().is_none().then_some(only)
}

impl Camera {
    /// Claim the camera on `hosts`: `None` when it is off ([`ENABLED`]),
    /// absent or ambiguous. The camera stays unconfigured and dark.
    pub fn claim(hosts: &mut [xhci::Host]) -> Option<Result<Self, BlockError>> {
        if !ENABLED.load(Ordering::Relaxed) {
            return None;
        }
        let (host, id) = find(hosts)?;
        Some(hosts[host].forward_device(id).map(Self::new))
    }

    fn new(mut owner: forwarding::Device) -> Self {
        owner.batch_isochronous();
        Self {
            shape: Shape::of(owner.descriptors()),
            owner,
            gone: false,
            lit: false,
            stopped: false,
            epoch: 1,
            refused: None,
            reset: false,
            orders: VecDeque::new(),
            active: None,
            answers: VecDeque::new(),
            streams: Vec::new(),
            status: Vec::new(),
            status_polled: None,
            packets: VecDeque::new(),
            events: VecDeque::new(),
            guest_read: Vec::new(),
            strikes: 0,
            returns: 0,
            counters: Counters::default(),
        }
    }

    /// The camera's own descriptors, byte for byte.
    pub fn device(&self) -> &xhci::Device {
        self.owner.descriptors()
    }

    pub fn location(&self) -> &str {
        &self.device().location
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    /// Whether the camera has a streaming setting selected.
    pub fn streaming(&self) -> bool {
        !self.streams.is_empty()
    }

    /// Which plugging-in of the camera this is, `None` while it is out.
    pub fn plugged(&self) -> Option<u64> {
        (!self.gone && !self.stopped).then_some(self.epoch)
    }

    /// The guest reset the port: its requests are void and the camera goes
    /// back to its unconfigured state.
    pub fn reset(&mut self) {
        self.reset = true;
        self.void();
    }

    fn void(&mut self) {
        self.orders.clear();
        self.answers.clear();
        self.packets.clear();
        self.events.clear();
    }

    /// A guest's request with its OUT data; [`Self::take_answer`] gives the
    /// answer under the same `serial`. A new request replaces those waiting.
    pub fn request(&mut self, serial: u64, setup: [u8; 8], data: Vec<u8>) {
        if self.orders.len() >= KEPT_ORDERS {
            self.orders.pop_front();
        }
        self.orders.push_back(Order {
            serial,
            setup,
            data,
        });
    }

    pub fn take_answer(&mut self) -> Option<Answer> {
        self.answers.pop_front()
    }

    pub fn take_packet(&mut self) -> Option<Packet> {
        self.packets.pop_front()
    }

    pub fn take_event(&mut self) -> Option<Event> {
        self.events.pop_front()
    }

    /// Whether the guest's end has something to collect.
    pub fn has_output(&self) -> bool {
        !(self.answers.is_empty() && self.packets.is_empty() && self.events.is_empty())
    }

    /// The guest read the stream of `endpoint` since the last call.
    pub fn guest_read(&mut self, endpoint: u8) {
        if !self.guest_read.contains(&endpoint) {
            self.guest_read.push(endpoint);
        }
    }

    /// Whether [`Self::service`] has something to do at `now`, in
    /// microseconds, without a look at the controller.
    pub fn due(&self, now: u64) -> bool {
        let passed = |at: Option<u64>, us: u64| at.is_none_or(|at| now.wrapping_sub(at) >= us);
        !self.stopped
            && (self.gone
                || self.reset
                || self.active.is_some()
                || !self.orders.is_empty()
                || self.streams.iter().any(|s| passed(s.polled, STREAM_POLL_US))
                || !self.status.is_empty() && passed(self.status_polled, INTERRUPT_POLL_US))
    }

    /// One turn: the guest's orders, then the endpoints. It never waits for
    /// the camera; the controller's own commands take microseconds.
    pub fn service(&mut self, hosts: &mut [xhci::Host], now: u64, dma: &mut dyn DmaAllocator) {
        if self.stopped {
            return;
        }
        if self.gone {
            if self.lit {
                self.lit = self.owner.cut().is_err();
            } else {
                self.returned(hosts);
            }
            return;
        }
        if !self.owner.present() {
            self.leave();
            return;
        }
        for endpoint in core::mem::take(&mut self.guest_read) {
            for stream in self.streams.iter_mut().filter(|s| s.endpoint == endpoint) {
                stream.read = now;
            }
        }
        if core::mem::take(&mut self.reset) {
            self.unconfigure(now);
        }
        self.advance(now, dma);
        while !self.gone
            && self.active.is_none()
            && let Some(order) = self.orders.pop_front()
        {
            self.begin(order, now, dma);
            self.advance(now, dma);
        }
        // While endpoint 0 recovers from a request the camera refused, the
        // others go on by themselves: their queues outlast it.
        let recovering = self.active.as_ref().is_some_and(|a| a.step.recovering());
        if !self.gone && !recovering && self.pump(now, dma).is_err() {
            self.recover(now);
        }
        if !self.gone
            && self
                .streams
                .iter()
                .any(|s| now.wrapping_sub(s.read) >= UNREAD_US)
        {
            // The guest holds the setting but no longer reads: a stopped or
            // hung system must not leave the camera on.
            self.recover(now);
        }
    }

    /// The camera left the bus: nothing of it is left to stop.
    fn leave(&mut self) {
        self.gone = true;
        self.active = None;
        self.streams.clear();
        self.status.clear();
        self.reset = false;
        self.void();
    }

    /// The same camera, back on its port, as a new plugging-in.
    fn returned(&mut self, hosts: &mut [xhci::Host]) {
        if self.owner.present() || self.returns >= RETURNS {
            return;
        }
        let Some((host, id)) = find(hosts) else {
            return;
        };
        if self.refused == Some(id) {
            return;
        }
        let same = hosts[host].inventory().iter().any(|device| {
            device.id == id
                && device.descriptor == self.device().descriptor
                && device.configurations == self.device().configurations
        });
        match same.then(|| hosts[host].forward_device(id)) {
            Some(Ok(owner)) => {
                self.owner = owner;
                self.owner.batch_isochronous();
                self.gone = false;
                self.reset = false;
                self.epoch += 1;
                self.returns += 1;
                self.strikes = 0;
                self.void();
            }
            _ => self.refused = Some(id),
        }
    }

    /// Forget everything under way.
    fn drop_work(&mut self) {
        if let Some(active) = self.active.take() {
            self.owner.abandon(active.step);
        }
        self.streams.clear();
        self.status.clear();
        self.void();
    }

    /// Stop everything and have the guest find the camera plugged in anew.
    fn recover(&mut self, now: u64) {
        self.drop_work();
        self.counters.recoveries += 1;
        self.strikes += 1;
        self.epoch += 1;
        if self.strikes >= STRIKES {
            self.cut();
        } else {
            self.park(now);
        }
    }

    /// Have the camera stop, within [`PARK_US`] or by its port.
    fn park(&mut self, now: u64) {
        match self.owner.begin_park() {
            Ok(step) => {
                self.active = Some(Active {
                    serial: None,
                    step,
                    endpoints: true,
                    clears: None,
                    until: Some(now.wrapping_add(PARK_US)),
                });
            }
            Err(_) => self.cut(),
        }
    }

    /// Put a camera that does not stop by itself out by turning its port
    /// off. The controllers' next poll finds it there anew.
    fn cut(&mut self) {
        self.drop_work();
        self.gone = true;
        self.lit = self.owner.cut().is_err();
    }

    /// The guest's port reset.
    fn unconfigure(&mut self, now: u64) {
        // One already being stopped keeps its time.
        if self.active.as_ref().is_some_and(|a| a.until.is_some()) {
            return;
        }
        if let Some(active) = self.active.take() {
            self.owner.abandon(active.step);
        }
        self.streams.clear();
        self.status.clear();
        if self.owner.configuration() != Some(0) {
            self.park(now);
        }
    }

    /// Forget what the owner cancelled.
    fn discard(&mut self) {
        let _ = self.owner.take_completions();
    }

    fn answer(&mut self, serial: Option<u64>, data: Option<Vec<u8>>) {
        if let Some(serial) = serial {
            self.answers.push_back(Answer { serial, data });
        }
    }

    fn begin(&mut self, order: Order, now: u64, dma: &mut dyn DmaAllocator) {
        let serial = Some(order.serial);
        let access = self.shape.access(order.setup);
        let begun = match access {
            Access::Done => return self.answer(serial, Some(Vec::new())),
            Access::Refuse => {
                self.counters.refused += 1;
                return self.answer(serial, None);
            }
            Access::Forward => self.owner.begin_control(order.setup, &order.data),
            Access::Configure(value) => {
                self.halt_endpoints(None);
                self.owner.begin_configure(value, dma)
            }
            Access::Select(number, alternate) => {
                self.halt_endpoints(Some(number));
                self.owner.begin_set_interface(number, alternate, dma)
            }
            Access::ClearHalt(address) => {
                let _ = self.owner.cancel(address);
                // Left alone until the camera cleared it.
                for status in self.status.iter_mut().filter(|s| s.endpoint == address) {
                    status.request = None;
                    status.halted = true;
                }
                self.owner.begin_clear_halt(address)
            }
        };
        self.discard();
        match begun {
            Ok(step) => {
                self.active = Some(Active {
                    serial,
                    step,
                    endpoints: matches!(access, Access::Configure(_) | Access::Select(..)),
                    clears: match access {
                        Access::ClearHalt(address) => Some(address),
                        _ => None,
                    },
                    until: None,
                });
            }
            Err(_) => {
                self.answer(serial, None);
                if self.owner.fenced() {
                    self.recover(now);
                }
            }
        }
    }

    /// Forget the streams of interface `number`, or all, which the owner is
    /// about to retire.
    fn halt_endpoints(&mut self, number: Option<u8>) {
        let of = |address: u8| {
            number.is_none_or(|number| {
                self.shape
                    .interfaces
                    .iter()
                    .filter(|i| i.number == number)
                    .flat_map(|i| &i.endpoints)
                    .any(|e| e.address == address)
            })
        };
        self.streams.retain(|s| !of(s.endpoint));
        self.status.retain(|s| !of(s.endpoint));
        self.packets.retain(|p| !of(p.endpoint));
        self.events.retain(|e| !of(e.endpoint));
    }

    fn advance(&mut self, now: u64, dma: &mut dyn DmaAllocator) {
        let Some(mut active) = self.active.take() else {
            return;
        };
        let Some(result) = self.owner.step(&mut active.step, dma) else {
            let late = |until: u64| now.wrapping_sub(until) as i64 >= 0;
            let over = active.until.is_some_and(late);
            self.active = Some(active);
            if over {
                self.cut();
            }
            return;
        };
        if active.until.is_some() && result.is_err() {
            return self.cut();
        }
        if result.is_ok() {
            for status in self.status.iter_mut() {
                status.halted &= active.clears != Some(status.endpoint);
            }
        }
        let failed = result.is_err() && active.endpoints;
        self.answer(active.serial, result.ok());
        if failed || self.owner.fenced() {
            self.recover(now);
        } else if active.endpoints {
            self.adopt(now);
        }
    }

    /// Take up the endpoints a finished selection made active.
    fn adopt(&mut self, now: u64) {
        for endpoint in self.owner.endpoints() {
            if !endpoint.is_in() {
                continue;
            }
            let packet = usize::from(endpoint.max_packet & 0x7ff);
            let known = |address: u8| {
                self.streams.iter().any(|s| s.endpoint == address)
                    || self.status.iter().any(|s| s.endpoint == address)
            };
            if known(endpoint.address) {
                continue;
            }
            match endpoint.kind() {
                ISOCHRONOUS => {
                    self.streams.push(Stream {
                        endpoint: endpoint.address,
                        payload: packet * (usize::from(endpoint.max_packet >> 11 & 3) + 1),
                        requests: VecDeque::new(),
                        polled: None,
                        failures: 0,
                        read: now,
                    });
                }
                INTERRUPT => self.status.push(Watch {
                    endpoint: endpoint.address,
                    length: packet,
                    request: None,
                    halted: false,
                }),
                _ => {}
            }
        }
    }

    /// Collect what the endpoints finished and queue them again.
    fn pump(&mut self, now: u64, dma: &mut dyn DmaAllocator) -> Result<(), BlockError> {
        let passed = |at: Option<u64>, us: u64| at.is_none_or(|at| now.wrapping_sub(at) >= us);
        let queued = if self.streams.len() > 1 {
            REQUESTS_SHARED
        } else {
            REQUESTS_ALONE
        };
        for n in 0..self.streams.len() {
            if !passed(self.streams[n].polled, STREAM_POLL_US) {
                continue;
            }
            self.streams[n].polled = Some(now);
            while let Some(&request) = self.streams[n].requests.front() {
                let Some(done) = self.owner.poll(request)? else {
                    break;
                };
                self.streams[n].requests.pop_front();
                self.collect(n, done)?;
            }
            // A second stream finds the first one's queue still long, which
            // drains to its share as its requests end.
            let others: usize = self.streams.iter().map(|s| s.requests.len()).sum::<usize>()
                - self.streams[n].requests.len();
            let queued = queued.min(REQUESTS_HELD.saturating_sub(others));
            let stream = &mut self.streams[n];
            while stream.requests.len() < queued {
                let lengths = [stream.payload; REQUEST_PACKETS];
                let request =
                    self.owner
                        .submit_isochronous(stream.endpoint, &lengths, &[], dma)?;
                stream.requests.push_back(request);
            }
        }
        if passed(self.status_polled, INTERRUPT_POLL_US) {
            self.status_polled = Some(now);
            for n in 0..self.status.len() {
                self.watch(n)?;
            }
        }
        Ok(())
    }

    fn collect(&mut self, stream: usize, done: forwarding::Completion) -> Result<(), BlockError> {
        match done.status {
            Status::Complete => {
                self.streams[stream].failures = 0;
                self.strikes = 0;
            }
            // The owner cancelled the whole endpoint: the requests after
            // this one come back cancelled, each with what it had.
            Status::Failed(_) => {
                self.streams[stream].failures += 1;
                if self.streams[stream].failures >= STREAM_FAILURES {
                    return Err(BlockError::Protocol("the camera's stream keeps failing"));
                }
            }
            _ => {}
        }
        let endpoint = self.streams[stream].endpoint;
        for packet in done.packets {
            let data = match packet.status {
                Status::Isochronous(IsoStatus::Success | IsoStatus::Short) => Some(packet.data),
                _ => None,
            };
            match &data {
                // A microframe the camera had nothing for is not kept: the
                // guest reads one whenever nothing is queued, which takes up
                // the drift between the two clocks.
                Some(data) if data.is_empty() => continue,
                Some(_) => self.counters.packets += 1,
                None => self.counters.lost += 1,
            }
            if self.packets.len() >= KEPT_PACKETS {
                self.packets.clear();
                self.counters.overruns += 1;
                self.packets.push_back(Packet {
                    endpoint,
                    data: None,
                });
            }
            self.packets.push_back(Packet { endpoint, data });
        }
        Ok(())
    }

    /// One interrupt endpoint: what it said, and the next transfer once the
    /// guest took it.
    fn watch(&mut self, n: usize) -> Result<(), BlockError> {
        let endpoint = self.status[n].endpoint;
        if self.status[n].halted || self.events.iter().any(|e| e.endpoint == endpoint) {
            return Ok(());
        }
        if let Some(request) = self.status[n].request {
            let Some(done) = self.owner.poll(request)? else {
                return Ok(());
            };
            self.status[n].request = None;
            match done.status {
                Status::Complete if !done.data.is_empty() => {
                    self.events.push_back(Event {
                        endpoint,
                        data: Some(done.data),
                    });
                    return Ok(());
                }
                Status::Complete => {}
                _ => {
                    self.status[n].halted = true;
                    self.events.push_back(Event {
                        endpoint,
                        data: None,
                    });
                    return Ok(());
                }
            }
        }
        let length = self.status[n].length;
        self.status[n].request = Some(self.owner.submit(endpoint, 0, length, &[])?);
        Ok(())
    }

    /// Stop the camera for good: before the PC restarts or turns off, or
    /// when the guest is no longer served. Whether it is out: by its own
    /// answer, by its port, or because it is not there.
    pub fn stop(&mut self, dma: &mut dyn DmaAllocator) -> bool {
        if !core::mem::replace(&mut self.stopped, true) && !self.gone {
            self.drop_work();
            self.lit = self.owner.park(PARK_US, dma).is_err();
        }
        if self.lit {
            self.lit = self.owner.cut().is_err();
        }
        self.gone = true;
        !self.lit
    }
}

/// A line for the boot log.
pub fn describe(camera: &Camera) -> String {
    alloc::format!("{} {}", camera.location(), camera.device().name())
}

#[cfg(test)]
mod tests;
