//! The guest's end of the host's built-in camera
//! (`stela_drivers::usb::camera`, `--camera`): the same device on the native
//! hub, with its own descriptors byte for byte, so that macOS's USB Video
//! Class driver runs it and asks for the user's permission as for any
//! camera.
//!
//! A real device answers a bus transaction in microseconds; this one's
//! answers come from the host's controller between two of the guest's
//! slices. A control transfer the camera must answer therefore NAKs until
//! its answer is here, as USB 2.0 8.5.3 lets a slow device do, where the
//! other functions' [`super::control`] answers at once. SET_ADDRESS, the
//! device and configuration descriptors and the settings are answered here,
//! the first since the camera keeps the host's address.
//!
//! A stream's packets go out one a microframe in the order they came. An
//! empty queue answers with a zero-length packet, as a camera between two
//! pictures does; a packet the host lost fails its transfer alone, by which
//! the guest's driver knows the picture is damaged. A guest that falls
//! behind loses whole stretches: the queue is bounded.
use super::{
    BusPeer, Function, Reply, Token,
    control::{
        CLEAR_FEATURE, CONFIGURATION, DEVICE, ENDPOINT_HALT, EP0_PACKET, GET_CONFIGURATION,
        GET_DESCRIPTOR, GET_INTERFACE, GET_STATUS, RECIPIENT_DEVICE, RECIPIENT_ENDPOINT,
        RECIPIENT_INTERFACE, SET_ADDRESS, SET_CONFIGURATION, SET_FEATURE, SET_INTERFACE, STANDARD,
        Setup, Stall,
    },
};
use crate::Result;
use alloc::{
    collections::{BTreeMap, VecDeque},
    vec::Vec,
};
use stela_contracts::refuse;
use stela_drivers::usb::{
    camera as host,
    descriptor::{Endpoint, Interface, interfaces},
    xhci,
};

const DEVICE_REMOTE_WAKEUP: u16 = 1;
const ISOCHRONOUS: u8 = 1;
/// Packets kept of one stream: 64 ms, at most 1.5 MB.
const KEPT_PACKETS: usize = 512;
/// From how many kept packets on those that say nothing are left out, so a
/// stream that waited catches up (4 ms).
const CATCH_UP: usize = 32;
/// How long the port stays empty before the camera is plugged in anew.
const REPLUG_US: u64 = 500_000;
/// The largest OUT data stage taken, the host owner's own limit.
const MAX_OUT: usize = 4096;

/// What a request changes once the camera accepted it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effect {
    None,
    Configured(u8),
    Selected(u8, u8),
    Cleared(u8),
}

enum Stage {
    Idle,
    In {
        data: Vec<u8>,
        sent: usize,
        /// The host's wLength.
        length: usize,
        done: bool,
    },
    Out {
        setup: [u8; 8],
        length: usize,
        data: Vec<u8>,
    },
    /// With the camera; every token but a new SETUP NAKs.
    Waiting {
        setup: Setup,
        effect: Effect,
    },
    /// The status stage; SET_ADDRESS takes effect after it (9.4.6).
    Status(Option<u8>),
    Stalled,
}

struct Queue {
    packets: VecDeque<Option<Vec<u8>>>,
    /// Bytes of the first packet already sent.
    sent: usize,
}

pub struct Camera {
    device: [u8; 18],
    configuration: Vec<u8>,
    interfaces: Vec<Interface>,
    address: u8,
    configured: u8,
    /// Each interface's selected setting, while configured.
    settings: Vec<(u8, u8)>,
    remote_wakeup: bool,
    stage: Stage,
    /// The request with the camera, or the last that was.
    serial: u64,
    order: Option<([u8; 8], Vec<u8>)>,
    reset: bool,
    queues: BTreeMap<u8, Queue>,
    events: Vec<host::Event>,
    halted: Vec<u8>,
    /// The streams the guest read since the last exchange.
    read: Vec<u8>,
    /// The plugging-in the guest sees, `None` while its port is empty.
    epoch: Option<u64>,
    unplugged_at: Option<u64>,
    overruns: u64,
}

impl Camera {
    /// The camera `device` as the guest first finds it, plugged in as
    /// `epoch` ([`host::Camera::plugged`]).
    pub fn new(device: &xhci::Device, epoch: u64) -> Self {
        Self {
            device: device.descriptor,
            configuration: device.configuration.clone(),
            interfaces: interfaces(&device.configuration),
            address: 0,
            configured: 0,
            settings: Vec::new(),
            remote_wakeup: false,
            stage: Stage::Idle,
            serial: 0,
            order: None,
            reset: false,
            queues: BTreeMap::new(),
            events: Vec::new(),
            halted: Vec::new(),
            read: Vec::new(),
            epoch: Some(epoch),
            unplugged_at: None,
            overruns: 0,
        }
    }

    /// Whether the guest finds the camera on its port.
    pub fn attached(&self) -> bool {
        self.epoch.is_some()
    }

    /// Whether the guest has a streaming setting selected.
    pub fn streaming(&self) -> bool {
        !self.queues.is_empty()
    }

    /// Times the guest fell a whole queue behind.
    pub fn overruns(&self) -> u64 {
        self.overruns
    }

    /// The hub no longer carries the port: it was disabled or lost its power,
    /// or the hub itself was reset. A camera in use is reset, as one whose
    /// cable went quiet.
    pub fn cut(&mut self) {
        if self.configured != 0 || matches!(self.stage, Stage::Waiting { .. }) {
            self.default_state();
            self.reset = true;
        }
    }

    /// Whether the guest asked for something the camera must answer.
    pub fn due(&self) -> bool {
        self.reset || self.order.is_some()
    }

    /// Move what each side has for the other; `now` is in microseconds. No
    /// controller is touched, so this runs under the devices' lock.
    pub fn exchange(&mut self, camera: &mut host::Camera, now: u64) {
        self.plug(camera.plugged(), now);
        if core::mem::take(&mut self.reset) {
            camera.reset();
        }
        if let Some((setup, data)) = self.order.take() {
            camera.request(self.serial, setup, data);
        }
        for endpoint in core::mem::take(&mut self.read) {
            camera.guest_read(endpoint);
        }
        while let Some(answer) = camera.take_answer() {
            self.answered(answer);
        }
        while let Some(packet) = camera.take_packet() {
            self.stream(packet);
        }
        while let Some(event) = camera.take_event() {
            if self.active(event.endpoint).is_some() {
                self.events.retain(|e| e.endpoint != event.endpoint);
                self.events.push(event);
            }
        }
    }

    /// Follow the camera's own plug. A camera that went and came back, or
    /// was brought back after a failure, leaves the port empty long enough
    /// for the guest to see it go.
    fn plug(&mut self, plugged: Option<u64>, now: u64) {
        if self.epoch == plugged {
            return;
        }
        if self.epoch.take().is_some() {
            self.default_state();
            self.reset = false;
            self.unplugged_at = Some(now);
        } else if self
            .unplugged_at
            .is_none_or(|at| now.wrapping_sub(at) >= REPLUG_US)
        {
            self.epoch = plugged;
        }
    }

    /// USB 2.0 9.1.1.3, after a bus reset.
    fn default_state(&mut self) {
        self.address = 0;
        self.stage = Stage::Idle;
        self.order = None;
        self.remote_wakeup = false;
        self.configure(0);
    }

    fn configure(&mut self, value: u8) {
        self.configured = value;
        self.settings.clear();
        if value != 0 {
            let first = self.interfaces.iter().filter(|i| i.alternate == 0);
            self.settings.extend(first.map(|i| (i.number, 0)));
        }
        self.queues.clear();
        self.events.clear();
        self.halted.clear();
        self.open();
    }

    /// A queue for each stream the settings carry, and none for the others.
    fn open(&mut self) {
        let active: Vec<Endpoint> = self.endpoints().copied().collect();
        let streams = |address: u8| {
            active
                .iter()
                .any(|e| e.address == address && e.kind() == ISOCHRONOUS && e.is_in())
        };
        self.queues.retain(|&address, _| streams(address));
        for endpoint in active.iter().filter(|e| streams(e.address)) {
            self.queues.entry(endpoint.address).or_insert(Queue {
                packets: VecDeque::new(),
                sent: 0,
            });
        }
        self.events
            .retain(|event| active.iter().any(|e| e.address == event.endpoint));
    }

    /// The endpoints of the selected settings.
    fn endpoints(&self) -> impl Iterator<Item = &Endpoint> {
        self.interfaces
            .iter()
            .filter(|i| self.settings.contains(&(i.number, i.alternate)))
            .flat_map(|i| &i.endpoints)
    }

    fn active(&self, address: u8) -> Option<&Endpoint> {
        self.endpoints().find(|e| e.address == address)
    }

    fn stream(&mut self, packet: host::Packet) {
        let Some(queue) = self.queues.get_mut(&packet.endpoint) else {
            return;
        };
        if queue.packets.len() >= CATCH_UP && packet.data.as_deref().is_some_and(says_nothing) {
            return;
        }
        if queue.packets.len() >= KEPT_PACKETS {
            queue.packets.clear();
            queue.sent = 0;
            queue.packets.push_back(None);
            self.overruns += 1;
        }
        queue.packets.push_back(packet.data);
    }

    fn answered(&mut self, answer: host::Answer) {
        let Stage::Waiting { setup, effect } = self.stage else {
            return;
        };
        if answer.serial != self.serial {
            return;
        }
        let Some(data) = answer.data else {
            self.stage = Stage::Stalled;
            return;
        };
        match effect {
            Effect::None => {}
            Effect::Configured(value) => self.configure(value),
            Effect::Selected(number, alternate) => {
                let of: Vec<u8> = self
                    .interfaces
                    .iter()
                    .filter(|i| i.number == number)
                    .flat_map(|i| &i.endpoints)
                    .map(|e| e.address)
                    .collect();
                self.queues.retain(|address, _| !of.contains(address));
                self.halted.retain(|address| !of.contains(address));
                for setting in self.settings.iter_mut().filter(|s| s.0 == number) {
                    setting.1 = alternate;
                }
                self.open();
            }
            Effect::Cleared(address) => {
                self.halted.retain(|&halted| halted != address);
                self.events.retain(|e| e.endpoint != address);
            }
        }
        self.stage = if setup.device_to_host() {
            data_in(data, setup.length)
        } else {
            Stage::Status(None)
        };
    }

    fn setup(&mut self, bytes: [u8; 8]) {
        let setup = Setup::parse(bytes);
        // A new SETUP ends whatever the last one was waiting for (8.5.3.4).
        self.order = None;
        self.stage = if !setup.device_to_host() && setup.length != 0 {
            Stage::Out {
                setup: bytes,
                length: usize::from(setup.length),
                data: Vec::new(),
            }
        } else {
            match self.local(setup) {
                Some(Ok((data, address))) if setup.device_to_host() => {
                    debug_assert!(address.is_none());
                    data_in(data, setup.length)
                }
                Some(Ok((_, address))) => Stage::Status(address),
                Some(Err(Stall)) => Stage::Stalled,
                None => self.ask(bytes, Vec::new()),
            }
        };
    }

    /// Hand a request to the camera.
    fn ask(&mut self, bytes: [u8; 8], data: Vec<u8>) -> Stage {
        let setup = Setup::parse(bytes);
        let effect = match (
            setup.kind(),
            setup.recipient(),
            setup.request,
            setup.device_to_host(),
        ) {
            (STANDARD, RECIPIENT_DEVICE, SET_CONFIGURATION, false) => {
                Effect::Configured(setup.value as u8)
            }
            (STANDARD, RECIPIENT_INTERFACE, SET_INTERFACE, false) => {
                Effect::Selected(setup.index as u8, setup.value as u8)
            }
            (STANDARD, RECIPIENT_ENDPOINT, CLEAR_FEATURE, false) => {
                Effect::Cleared(setup.index as u8)
            }
            _ => Effect::None,
        };
        self.serial += 1;
        self.order = Some((bytes, data));
        Stage::Waiting { setup, effect }
    }

    /// The requests answered here: their IN data, or the address to take
    /// after the status stage. `None` for the camera's.
    #[allow(clippy::type_complexity, reason = "one local answer, matched once")]
    fn local(&mut self, setup: Setup) -> Option<Result<(Vec<u8>, Option<u8>), Stall>> {
        if setup.kind() != STANDARD {
            // The camera's functions exist only while configured.
            return (self.configured == 0).then_some(Err(Stall));
        }
        let read = setup.device_to_host();
        let data = |bytes: &[u8]| Some(Ok((bytes.to_vec(), None)));
        let done = Some(Ok((Vec::new(), None)));
        let attributes = self.configuration.get(7).copied().unwrap_or(0);
        match (setup.recipient(), setup.request, read) {
            (RECIPIENT_DEVICE, SET_ADDRESS, false)
                if setup.value <= 127 && self.configured == 0 =>
            {
                Some(Ok((Vec::new(), Some(setup.value as u8))))
            }
            (RECIPIENT_DEVICE, GET_DESCRIPTOR, true) => match setup.value.to_be_bytes() {
                [DEVICE, 0] => data(&self.device),
                [CONFIGURATION, 0] => data(&self.configuration),
                [CONFIGURATION, _] => Some(Err(Stall)),
                _ => None,
            },
            (RECIPIENT_DEVICE, GET_CONFIGURATION, true) => data(&[self.configured]),
            (RECIPIENT_DEVICE, SET_CONFIGURATION, false) if self.address != 0 => None,
            (RECIPIENT_DEVICE, GET_STATUS, true) => {
                data(&[attributes >> 6 & 1 | u8::from(self.remote_wakeup) << 1, 0])
            }
            // The camera itself never sleeps here, so it wakes nobody.
            (RECIPIENT_DEVICE, SET_FEATURE | CLEAR_FEATURE, false)
                if setup.value == DEVICE_REMOTE_WAKEUP && attributes & 1 << 5 != 0 =>
            {
                self.remote_wakeup = setup.request == SET_FEATURE;
                done
            }
            (RECIPIENT_ENDPOINT, GET_STATUS, true) if setup.index & 0x7f == 0 => data(&[0, 0]),
            (RECIPIENT_ENDPOINT, CLEAR_FEATURE, false) if setup.index & 0x7f == 0 => done,
            _ if self.configured == 0 => Some(Err(Stall)),
            (RECIPIENT_INTERFACE, GET_DESCRIPTOR, true) => None,
            (RECIPIENT_INTERFACE, GET_STATUS, true) => data(&[0, 0]),
            (RECIPIENT_INTERFACE, GET_INTERFACE, true) => self
                .settings
                .iter()
                .find(|s| u16::from(s.0) == setup.index)
                .map_or(Some(Err(Stall)), |s| data(&[s.1])),
            (RECIPIENT_INTERFACE, SET_INTERFACE, false) => None,
            (RECIPIENT_ENDPOINT, GET_STATUS, true) => {
                let address = setup.index as u8;
                match self.active(address) {
                    Some(_) => data(&[u8::from(self.halted.contains(&address)), 0]),
                    None => Some(Err(Stall)),
                }
            }
            (RECIPIENT_ENDPOINT, CLEAR_FEATURE, false)
                if setup.value == ENDPOINT_HALT && self.active(setup.index as u8).is_some() =>
            {
                None
            }
            _ => Some(Err(Stall)),
        }
    }

    fn control(&mut self, token: Token, buffer: &mut [u8]) -> Result<Reply> {
        if token == Token::Setup {
            let bytes = <[u8; 8]>::try_from(&*buffer)
                .map_err(|_| refuse!("a SETUP packet is 8 bytes"))?;
            self.setup(bytes);
            return Ok(Reply::Ack(8));
        }
        let (reply, next) = match (&mut self.stage, token) {
            (Stage::Waiting { .. }, _) => return Ok(Reply::Nak),
            (
                Stage::In {
                    data,
                    sent,
                    length,
                    done,
                },
                Token::In,
            ) if !*done => {
                let n = (data.len() - *sent).min(EP0_PACKET).min(buffer.len());
                buffer[..n].copy_from_slice(&data[*sent..*sent + n]);
                *sent += n;
                *done = n < EP0_PACKET || *sent == *length;
                return Ok(Reply::Ack(n));
            }
            // The guest's status stage, after all or part of the data.
            (Stage::In { .. }, Token::Out) if buffer.is_empty() => (Reply::Ack(0), Stage::Idle),
            (Stage::Status(address), Token::In) => {
                if let Some(address) = *address {
                    self.address = address;
                }
                (Reply::Ack(0), Stage::Idle)
            }
            (
                Stage::Out {
                    setup,
                    length,
                    data,
                },
                Token::Out,
            ) => {
                data.extend_from_slice(buffer);
                let n = buffer.len();
                if data.len() < *length && n == EP0_PACKET && data.len() <= MAX_OUT {
                    return Ok(Reply::Ack(n));
                }
                let (setup, length, data) = (*setup, *length, core::mem::take(data));
                let class = setup[0] & 0x60 != 0;
                let next = if class && self.configured != 0 && data.len() == length {
                    self.ask(setup, data)
                } else {
                    // No standard request the camera has carries OUT data.
                    Stage::Stalled
                };
                (Reply::Ack(n), next)
            }
            _ => (Reply::Stall, Stage::Stalled),
        };
        self.stage = next;
        Ok(reply)
    }

    /// One transaction of a stream: up to three carry one microframe's
    /// bytes, the last of them short unless the endpoint's whole payload
    /// went (USB 2.0 5.9.2).
    fn video(&mut self, endpoint: Endpoint, buffer: &mut [u8]) -> Reply {
        if !self.read.contains(&endpoint.address) {
            self.read.push(endpoint.address);
        }
        let Some(queue) = self.queues.get_mut(&endpoint.address) else {
            return Reply::Stall;
        };
        let packet = usize::from(endpoint.max_packet & 0x7ff);
        let payload = packet * (usize::from(endpoint.max_packet >> 11 & 3) + 1);
        let Some(front) = queue.packets.front() else {
            return Reply::Nak;
        };
        let Some(data) = front else {
            queue.packets.pop_front();
            queue.sent = 0;
            return Reply::Stall;
        };
        let n = (data.len() - queue.sent).min(packet).min(buffer.len());
        buffer[..n].copy_from_slice(&data[queue.sent..queue.sent + n]);
        queue.sent += n;
        if n < packet || queue.sent >= payload {
            queue.packets.pop_front();
            queue.sent = 0;
        }
        Reply::Ack(n)
    }

    fn event(&mut self, address: u8, buffer: &mut [u8]) -> Reply {
        if self.halted.contains(&address) {
            return Reply::Stall;
        }
        let Some(at) = self.events.iter().position(|e| e.endpoint == address) else {
            return Reply::Nak;
        };
        match self.events.remove(at).data {
            Some(data) => {
                let n = data.len().min(buffer.len());
                buffer[..n].copy_from_slice(&data[..n]);
                Reply::Ack(n)
            }
            None => {
                self.halted.push(address);
                Reply::Stall
            }
        }
    }
}

fn data_in(mut data: Vec<u8>, length: u16) -> Stage {
    data.truncate(usize::from(length));
    Stage::In {
        done: length == 0,
        data,
        sent: 0,
        length: usize::from(length),
    }
}

/// Whether a payload is a header alone that neither ends a picture nor
/// reports an error (UVC 1.5 2.4.3.3).
fn says_nothing(payload: &[u8]) -> bool {
    const END_OF_FRAME: u8 = 1 << 1;
    const ERROR: u8 = 1 << 6;
    matches!(payload, [length, info, ..]
        if usize::from(*length) == payload.len() && info & (END_OF_FRAME | ERROR) == 0)
}

impl BusPeer for Camera {
    fn reset(&mut self) -> Result<()> {
        self.default_state();
        self.reset = true;
        Ok(())
    }

    fn packet(&mut self, endpoint: u8, token: Token, data: &mut [u8]) -> Result<Reply> {
        if endpoint & 0xf == 0 {
            return self.control(token, data);
        }
        let Some(endpoint) = self
            .active(endpoint)
            .copied()
            .filter(|e| e.is_in() && token == Token::In)
        else {
            return Ok(Reply::Stall);
        };
        Ok(match endpoint.kind() {
            ISOCHRONOUS => self.video(endpoint, data),
            _ => self.event(endpoint.address, data),
        })
    }
}

impl Function for Camera {
    fn set_time(&mut self, _now: u64) {}

    fn ready_at(&self, endpoint: u8) -> Option<u64> {
        let ready = match self.active(endpoint) {
            Some(e) if e.kind() == ISOCHRONOUS => true,
            Some(_) => {
                self.halted.contains(&endpoint)
                    || self.events.iter().any(|e| e.endpoint == endpoint)
            }
            None => true,
        };
        ready.then_some(0)
    }
}

#[cfg(test)]
mod tests;
