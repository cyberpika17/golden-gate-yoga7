//! The whole path with a simulated camera: a UVC device on Stela's modelled
//! xHCI, run by the host's own xHCI driver and claimed by the host's camera
//! owner, whose guest end is driven packet by packet as a controller would.
use super::*;
use crate::{
    dwc3::xhci::tests::{host as bench, iso_in},
    usb::control::{
        Control, Descriptors, Outcome, Requests, configuration, tests::setup,
    },
};
use alloc::{string::String, vec};

const VIDEO: u8 = 0x81;
const INFRARED: u8 = 0x82;
const STATUS: u8 = 0x87;
/// 3 x 1020 bytes, as the sibling 30c9:0052's largest setting.
const PAYLOAD: usize = 3060;

#[derive(Default)]
struct Film {
    /// Each microframe's payload, or a transaction error.
    packets: VecDeque<Result<Vec<u8>, ()>>,
    sent: usize,
    alternate: u8,
    infrared: u8,
    status: Option<Vec<u8>>,
    status_stalled: bool,
    /// Every request that changes the device, in order.
    log: Vec<(u8, u8, u16, u16)>,
    probe: Vec<u8>,
    refuse_interface: bool,
    /// Endpoint 0 takes requests and answers none.
    mute: bool,
}

impl Film {
    /// Whether the camera's lamp is lit.
    fn lamp(&self) -> bool {
        self.alternate != 0 || self.infrared != 0
    }
}

/// The simulated camera.
struct Uvc {
    control: Control,
    film: Film,
    bus_reset: u32,
}

fn parts() -> Vec<Vec<u8>> {
    vec![
        vec![8, 11, 0, 2, 14, 3, 0, 0],
        vec![9, 4, 0, 0, 1, 14, 1, 0, 0],
        vec![13, 0x24, 1, 0x10, 1, 0, 0, 0, 0, 0, 0, 1, 1],
        vec![17, 0x24, 2, 1, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0],
        vec![11, 0x24, 5, 2, 1, 0, 0, 2, 0, 0, 0],
        vec![9, 0x24, 6, 4, 0, 0, 0, 0, 0],
        vec![7, 5, STATUS, 3, 16, 0, 1],
        vec![9, 4, 1, 0, 0, 14, 2, 0, 0],
        vec![9, 4, 1, 1, 1, 14, 2, 0, 0],
        vec![7, 5, VIDEO, 5, 192, 0, 1],
        vec![9, 4, 1, 2, 1, 14, 2, 0, 0],
        vec![7, 5, VIDEO, 5, 0xfc, 0x13, 1],
        vec![9, 4, 2, 0, 0, 14, 2, 0, 0],
        vec![9, 4, 2, 1, 1, 14, 2, 0, 0],
        vec![7, 5, INFRARED, 5, 0x80, 0x0a, 1],
        vec![9, 4, 3, 0, 0, 0xfe, 1, 1, 0],
    ]
}

impl Uvc {
    fn new() -> Self {
        let parts = parts();
        let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
        Self {
            control: Control::new(Descriptors {
                device: [
                    18, 1, 1, 2, 0xef, 2, 1, 64, 0xc9, 0x30, 0xf7, 0, 0x20, 0x10, 3, 1, 2, 1,
                ],
                configuration: configuration(1, 500, &parts),
                other_speed: None,
                strings: vec![
                    String::from("Integrated Camera"),
                    String::from("0001"),
                    String::from("Maker"),
                ],
            }),
            film: Film::default(),
            bus_reset: 0,
        }
    }
}

impl Requests for Film {
    fn configure(&mut self, value: u8) -> Result<(), Stall> {
        self.alternate = 0;
        self.infrared = 0;
        self.packets.clear();
        self.log.push((0, 9, u16::from(value), 0));
        Ok(())
    }
    fn request(&mut self, setup: Setup, data: &[u8]) -> Result<Outcome, Stall> {
        if !setup.device_to_host() {
            self.log
                .push((setup.request_type, setup.request, setup.value, setup.index));
        }
        match (setup.request_type, setup.request, setup.index) {
            (1, 11, _) if self.refuse_interface => Err(Stall),
            (1, 11, 1) => {
                self.alternate = setup.value as u8;
                self.packets.clear();
                self.sent = 0;
                Ok(Outcome::Done)
            }
            (1, 11, 2) => {
                self.infrared = setup.value as u8;
                Ok(Outcome::Done)
            }
            (2, 1, _) => {
                self.status_stalled = false;
                Ok(Outcome::Done)
            }
            (0x21, 1, 1) => {
                self.probe = data.to_vec();
                Ok(Outcome::Done)
            }
            (0xa1, 0x81, 1) => Ok(Outcome::Data(self.probe.clone())),
            // A control the camera refuses, and why (the Request Error Code).
            (0xa1, 0x81, 0x200) => Err(Stall),
            (0xa1, 0x81, 0) => Ok(Outcome::Data(vec![6])),
            _ => Err(Stall),
        }
    }
}

impl BusPeer for Uvc {
    fn reset(&mut self) -> Result<()> {
        self.bus_reset += 1;
        self.control.reset(&mut self.film)
    }
    fn packet(&mut self, endpoint: u8, token: Token, data: &mut [u8]) -> Result<Reply> {
        let film = &mut self.film;
        Ok(match endpoint {
            VIDEO if film.alternate != 0 => match film.packets.front() {
                None => Reply::Ack(0),
                Some(Err(())) => {
                    film.packets.pop_front();
                    Reply::Stall
                }
                Some(Ok(packet)) => {
                    let mps = if film.alternate == 1 { 192 } else { 1020 };
                    let n = (packet.len() - film.sent).min(mps).min(data.len());
                    data[..n].copy_from_slice(&packet[film.sent..film.sent + n]);
                    film.sent += n;
                    if n < mps || film.sent >= PAYLOAD {
                        film.packets.pop_front();
                        film.sent = 0;
                    }
                    Reply::Ack(n)
                }
            },
            INFRARED if film.infrared != 0 => Reply::Ack(0),
            STATUS if film.status_stalled => Reply::Stall,
            STATUS => match film.status.take() {
                Some(bytes) => {
                    data[..bytes.len()].copy_from_slice(&bytes);
                    Reply::Ack(bytes.len())
                }
                None => Reply::Nak,
            },
            0 if film.mute && token == Token::Setup => Reply::Ack(8),
            0 if film.mute => Reply::Nak,
            0 => return self.control.packet(token, data, film),
            _ => Reply::Stall,
        })
    }
}

impl Function for Uvc {
    fn set_time(&mut self, _: u64) {}
    fn ready_at(&self, _: u8) -> Option<u64> {
        Some(0)
    }
}

struct Rig {
    bench: bench::Bench<Uvc>,
    hosts: Vec<xhci::Host>,
    camera: host::Camera,
    guest: Camera,
    now: u64,
}

fn rig() -> Rig {
    // Only the simulated camera's IDs are affected by it, in no other test.
    host::ENABLED.store(true, core::sync::atomic::Ordering::Relaxed);
    let mut bench = bench::bench(Uvc::new());
    let found = bench::run(&mut bench);
    assert!(found.failures.is_empty(), "{:?}", found.failures);
    // The class drivers leave it alone, unconfigured and dark.
    assert_eq!(found.unused.len(), 1);
    assert!(found.inputs.is_empty());
    let mut hosts = found.hosts;
    let camera = host::Camera::claim(&mut hosts).unwrap().unwrap();
    assert!(
        host::Camera::claim(&mut hosts).unwrap().is_err(),
        "claimed once"
    );
    let guest = Camera::new(camera.device(), camera.plugged().unwrap());
    let rig = Rig {
        bench,
        hosts,
        camera,
        guest,
        now: 0,
    };
    assert!(!rig.film(|film| film.lamp() || film.log.iter().any(|r| r.1 == 9 && r.2 != 0)));
    rig
}

impl Rig {
    fn film<T>(&self, look: impl FnOnce(&mut Film) -> T) -> T {
        look(&mut self.bench.model.borrow_mut().function.film)
    }

    /// One turn of the host's service, a millisecond after the last.
    fn turn(&mut self) {
        self.now += 1000;
        self.bench.pass(24_000);
        self.guest.exchange(&mut self.camera, self.now);
        self.camera
            .service(&mut self.hosts, self.now, self.bench.dma());
        self.guest.exchange(&mut self.camera, self.now);
    }

    fn stop(&mut self) -> bool {
        self.camera.stop(self.bench.dma())
    }

    /// Whether the PC's own port still carries the camera.
    fn enabled(&self) -> bool {
        self.bench.enabled()
    }

    fn turns(&mut self, n: usize) {
        for _ in 0..n {
            self.turn();
        }
    }

    fn token(&mut self, endpoint: u8, token: Token, data: &mut [u8]) -> Reply {
        for _ in 0..10_000 {
            match self.guest.packet(endpoint, token, data).unwrap() {
                Reply::Nak => self.turn(),
                reply => return reply,
            }
        }
        panic!("no answer");
    }

    /// A guest's control transfer, retried while it NAKs.
    fn control(&mut self, setup: [u8; 8], out: &[u8]) -> Result<Vec<u8>, Stall> {
        assert_eq!(
            self.token(0, Token::Setup, &mut setup.clone()),
            Reply::Ack(8)
        );
        let length = usize::from(u16::from_le_bytes([setup[6], setup[7]]));
        let mut data = Vec::new();
        if setup[0] & 0x80 != 0 {
            while data.len() < length {
                let mut packet = [0; EP0_PACKET];
                match self.token(0, Token::In, &mut packet) {
                    Reply::Ack(n) => {
                        data.extend_from_slice(&packet[..n]);
                        if n < EP0_PACKET {
                            break;
                        }
                    }
                    _ => return Err(Stall),
                }
            }
            assert_eq!(self.token(0, Token::Out, &mut []), Reply::Ack(0));
            return Ok(data);
        }
        for chunk in out.chunks(EP0_PACKET) {
            assert_eq!(
                self.token(0, Token::Out, &mut chunk.to_vec()),
                Reply::Ack(chunk.len())
            );
        }
        match self.token(0, Token::In, &mut []) {
            Reply::Ack(0) => Ok(data),
            _ => Err(Stall),
        }
    }

    fn enumerate(&mut self) {
        self.guest.reset().unwrap();
        self.control(setup(0, SET_ADDRESS, 7, 0, 0), &[]).unwrap();
        self.control(setup(0, SET_CONFIGURATION, 1, 0, 0), &[])
            .unwrap();
    }

    fn select(&mut self, alternate: u16) -> Result<Vec<u8>, Stall> {
        self.control(setup(1, SET_INTERFACE, alternate, 1, 0), &[])
    }

    /// One microframe as the guest's controller collects it, `None` when it
    /// failed.
    fn microframe(&mut self) -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        for _ in 0..3 {
            let mut buffer = [0; 1020];
            match self.guest.packet(VIDEO, Token::In, &mut buffer).unwrap() {
                Reply::Ack(n) => {
                    bytes.extend_from_slice(&buffer[..n]);
                    if n < 1020 {
                        break;
                    }
                }
                Reply::Nak => break,
                Reply::Stall => return None,
            }
        }
        Some(bytes)
    }

    /// `turns` milliseconds of streaming: what the guest saw but for empty
    /// microframes.
    fn watch(&mut self, turns: usize) -> Vec<Option<Vec<u8>>> {
        let mut seen = Vec::new();
        for _ in 0..turns {
            self.turn();
            for _ in 0..8 {
                match self.microframe() {
                    Some(bytes) if bytes.is_empty() => {}
                    packet => seen.push(packet),
                }
            }
        }
        seen
    }
}

/// Payload `n`, `length` bytes long.
fn payload(n: u8, length: usize) -> Vec<u8> {
    let mut bytes = vec![n; length];
    bytes[0] = 2;
    bytes[1] = 0x80;
    bytes
}

#[test]
fn the_guest_enumerates_the_camera_s_own_descriptors() {
    let mut rig = rig();
    let original = Uvc::new().control.descriptors;
    rig.guest.reset().unwrap();
    assert_eq!(
        rig.control(setup(0x80, GET_DESCRIPTOR, 0x100, 0, 18), &[]),
        Ok(original.device.to_vec())
    );
    // SET_ADDRESS is answered at once: the guest's controller retries a NAK
    // only a few times, and the host's address stays the host's.
    let before = rig.film(|film| film.log.len());
    let mut request = setup(0, SET_ADDRESS, 9, 0, 0);
    rig.guest.packet(0, Token::Setup, &mut request).unwrap();
    assert_eq!(rig.guest.packet(0, Token::In, &mut []), Ok(Reply::Ack(0)));
    assert_eq!(
        rig.control(setup(0x80, GET_DESCRIPTOR, 0x200, 0, 1024), &[]),
        Ok(original.configuration)
    );
    assert_eq!(
        rig.control(setup(0x80, GET_DESCRIPTOR, 0x301, 0x409, 255), &[]),
        Ok(crate::usb::control::string("Integrated Camera"))
    );
    assert_eq!(rig.film(|film| film.log.len()), before);
    // Nothing of its functions before it is configured.
    assert_eq!(rig.select(2), Err(Stall));
    rig.control(setup(0, SET_CONFIGURATION, 1, 0, 0), &[])
        .unwrap();
    assert_eq!(
        rig.control(setup(0x80, GET_CONFIGURATION, 0, 0, 1), &[]),
        Ok(vec![1])
    );
    assert!(!rig.film(|film| film.lamp()));
}

#[test]
fn controls_travel_both_ways_and_a_refusal_is_a_stall() {
    let mut rig = rig();
    rig.enumerate();
    let probe: Vec<u8> = (0..70).collect();
    rig.control(setup(0x21, 1, 0x100, 1, 70), &probe).unwrap();
    assert_eq!(rig.film(|film| film.probe.clone()), probe);
    assert_eq!(
        rig.control(setup(0xa1, 0x81, 0x100, 1, 70), &[]),
        Ok(probe)
    );
    // The guest reads why itself: nothing comes between.
    assert_eq!(rig.control(setup(0xa1, 0x81, 0x200, 0x200, 2), &[]), Err(Stall));
    assert_eq!(rig.control(setup(0xa1, 0x81, 0x200, 0, 1), &[]), Ok(vec![6]));
    // A write to an extension unit and to the firmware interface never
    // reaches the camera.
    let before = rig.film(|film| film.log.len());
    assert_eq!(rig.control(setup(0x21, 1, 0x100, 0x400, 1), &[1]), Err(Stall));
    assert_eq!(rig.control(setup(0x21, 0, 1000, 3, 0), &[]), Err(Stall));
    assert_eq!(rig.film(|film| film.log.len()), before);
    assert_eq!(rig.camera.counters().refused, 2);
}

#[test]
fn a_stream_starts_and_stops_with_the_guest_s_setting() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    assert!(rig.film(|film| film.lamp()));
    // A short packet, a whole payload, and lengths that end on a packet
    // boundary, which need a zero-length packet behind them.
    let sent: Vec<Vec<u8>> = [100, PAYLOAD, 1020, 2040, 2041, 12]
        .into_iter()
        .zip(1..)
        .map(|(length, n)| payload(n, length))
        .collect();
    rig.film(|film| film.packets.extend(sent.iter().cloned().map(Ok)));
    let seen: Vec<_> = rig.watch(30).into_iter().flatten().collect();
    assert_eq!(seen, sent);
    assert_eq!(rig.camera.counters().lost, 0);
    rig.select(0).unwrap();
    assert!(!rig.film(|film| film.lamp()));
    assert!(!rig.camera.streaming() && !rig.guest.streaming());
    // And again, at the smaller setting.
    rig.select(1).unwrap();
    rig.film(|film| film.packets.push_back(Ok(payload(9, 50))));
    assert!(rig.film(|film| film.lamp()));
    let seen = rig.watch(30);
    assert_eq!(seen, [Some(payload(9, 50))]);
    rig.select(0).unwrap();
    assert!(!rig.film(|film| film.lamp()));
}

#[test]
fn a_dropped_packet_fails_alone() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    rig.film(|film| {
        film.packets.extend([
            Ok(payload(1, 500)),
            Err(()),
            Ok(payload(2, 500)),
            Ok(payload(3, PAYLOAD)),
        ]);
    });
    assert_eq!(
        rig.watch(30),
        [
            Some(payload(1, 500)),
            None,
            Some(payload(2, 500)),
            Some(payload(3, PAYLOAD))
        ]
    );
    assert_eq!(rig.camera.counters().lost, 1);
    assert!(rig.camera.streaming());
}

#[test]
fn a_guest_that_falls_behind_loses_pictures_not_memory() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    rig.film(|film| {
        film.packets
            .extend((0..1400).map(|n| Ok(payload(n as u8, 300))))
    });
    for _ in 0..250 {
        rig.turn();
        assert!(rig.guest.queues[&VIDEO].packets.len() <= KEPT_PACKETS);
    }
    assert!(rig.guest.overruns() > 0);
    // What is left begins with a failed transfer.
    assert_eq!(rig.microframe(), None);
    assert!(rig.microframe().is_some());
}

#[test]
fn a_reset_while_streaming_puts_the_camera_out() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    rig.film(|film| film.packets.extend((0..50).map(|n| Ok(payload(n, 300)))));
    rig.watch(5);
    rig.guest.reset().unwrap();
    rig.turns(3);
    assert!(!rig.film(|film| film.lamp()));
    assert!(!rig.camera.streaming());
    assert_eq!(rig.guest.packet(VIDEO, Token::In, &mut [0; 1020]), Ok(Reply::Stall));
    // The guest starts over on the same port.
    assert!(rig.guest.attached());
    rig.enumerate();
    rig.select(2).unwrap();
    rig.film(|film| film.packets.push_back(Ok(payload(7, 400))));
    assert_eq!(rig.watch(30), [Some(payload(7, 400))]);
}

#[test]
fn a_reset_does_not_wait_for_a_request_under_way() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    let mut request = setup(0xa1, 0x81, 0x100, 1, 70);
    // The camera answers nothing meanwhile.
    rig.film(|film| film.mute = true);
    rig.guest.packet(0, Token::Setup, &mut request).unwrap();
    rig.turns(5);
    assert_eq!(rig.guest.packet(0, Token::In, &mut [0; 64]), Ok(Reply::Nak));
    rig.guest.reset().unwrap();
    rig.film(|film| film.mute = false);
    rig.turns(3);
    assert!(!rig.film(|film| film.lamp()));
    rig.enumerate();
}

/// A camera that answers nothing any more cannot be asked to stop: its port
/// is turned off, and the controllers' poll finds it there anew.
#[test]
fn a_camera_that_hangs_while_streaming_is_cut_off_its_port() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    rig.watch(5);
    rig.film(|film| film.mute = true);
    rig.guest.reset().unwrap();
    rig.turns(5);
    assert!(rig.enabled());
    assert!(rig.film(|film| film.lamp()));
    rig.now += 500_000;
    rig.turns(2);
    assert!(!rig.enabled() && !rig.guest.attached());
    rig.film(|film| film.mute = false);
    rig.poll_hosts(400);
    rig.turns(700);
    assert!(rig.guest.attached() && !rig.film(|film| film.lamp()));
    rig.enumerate();
    rig.select(2).unwrap();
    rig.film(|film| film.packets.push_back(Ok(payload(6, 400))));
    assert_eq!(rig.watch(30), [Some(payload(6, 400))]);
}

/// The same at the end: a stop asks once, then turns the port off.
#[test]
fn stopping_a_camera_that_hangs_turns_its_port_off() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    rig.watch(5);
    rig.film(|film| film.mute = true);
    assert!(rig.stop());
    assert!(!rig.enabled());
}

#[test]
fn a_hub_port_that_loses_its_enable_resets_a_camera_in_use() {
    let mut rig = rig();
    rig.guest.cut();
    assert!(!rig.guest.due());
    rig.enumerate();
    rig.turn();
    rig.select(2).unwrap();
    rig.guest.cut();
    assert!(rig.guest.due());
    rig.turns(3);
    assert!(!rig.film(|film| film.lamp()) && rig.guest.attached());
}

#[test]
fn a_guest_that_stops_reading_does_not_keep_the_camera_on() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    // One that reads, however rarely it is served, keeps it.
    for _ in 0..20 {
        rig.now += host::UNREAD_US / 10;
        rig.watch(1);
    }
    rig.turn();
    assert!(rig.film(|film| film.lamp()));
    rig.now += host::UNREAD_US;
    rig.turns(2);
    assert!(!rig.film(|film| film.lamp()));
    assert!(!rig.guest.attached());
}

#[test]
fn stopping_puts_the_camera_out_for_good() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    rig.watch(5);
    assert!(rig.stop());
    assert!(!rig.film(|film| film.lamp()));
    rig.turns(5);
    assert!(!rig.guest.attached() && !rig.film(|film| film.lamp()));
    assert!(rig.stop());
}

#[test]
fn a_refused_setting_leaves_the_camera_dark_and_plugs_it_in_again() {
    let mut rig = rig();
    rig.enumerate();
    rig.film(|film| film.refuse_interface = true);
    let mut request = setup(1, SET_INTERFACE, 2, 1, 0);
    rig.guest.packet(0, Token::Setup, &mut request).unwrap();
    rig.turns(3);
    assert!(!rig.guest.attached() && !rig.film(|film| film.lamp()));
    rig.film(|film| film.refuse_interface = false);
    rig.turns(600);
    assert!(rig.guest.attached());
    rig.enumerate();
    rig.select(2).unwrap();
    assert!(rig.film(|film| film.lamp()));
}

#[test]
fn a_camera_that_leaves_empties_its_port_and_comes_back() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    rig.watch(5);
    rig.bench.plug(false);
    rig.poll_hosts(5);
    rig.turns(2);
    assert!(!rig.guest.attached());
    assert_eq!(rig.guest.packet(0, Token::In, &mut [0; 64]), Ok(Reply::Stall));
    rig.film(|film| film.alternate = 0);
    rig.bench.plug(true);
    rig.poll_hosts(400);
    rig.turns(700);
    assert!(rig.guest.attached());
    assert!(!rig.film(|film| film.lamp()));
    rig.enumerate();
    rig.select(2).unwrap();
    rig.film(|film| film.packets.push_back(Ok(payload(4, 400))));
    assert_eq!(rig.watch(30), [Some(payload(4, 400))]);
}

impl Rig {
    /// The turns' look at the controllers, until its work is done.
    fn poll_hosts(&mut self, n: usize) {
        let provider = stela_drivers::firmware::HandoffProvider::new(None);
        for _ in 0..n {
            self.bench.pass(24_000 * 10);
            for host in &mut self.hosts {
                let changes = host.poll_after_boot(self.bench.dma(), &provider);
                assert!(changes.added.inputs.is_empty());
            }
        }
    }
}

#[test]
fn the_status_endpoint_reports_halts_and_recovers() {
    let mut rig = rig();
    rig.enumerate();
    assert_eq!(rig.guest.ready_at(STATUS), None);
    rig.film(|film| film.status = Some(vec![1, 2, 3, 4]));
    rig.turns(40);
    assert_eq!(rig.guest.ready_at(STATUS), Some(0));
    let mut buffer = [0; 16];
    assert_eq!(
        rig.guest.packet(STATUS, Token::In, &mut buffer),
        Ok(Reply::Ack(4))
    );
    assert_eq!(buffer[..4], [1, 2, 3, 4]);
    rig.film(|film| film.status_stalled = true);
    rig.turns(40);
    assert_eq!(rig.guest.packet(STATUS, Token::In, &mut buffer), Ok(Reply::Stall));
    assert_eq!(rig.guest.packet(STATUS, Token::In, &mut buffer), Ok(Reply::Stall));
    rig.control(setup(2, CLEAR_FEATURE, 0, u16::from(STATUS), 0), &[])
        .unwrap();
    rig.film(|film| film.status = Some(vec![5]));
    rig.turns(40);
    assert_eq!(
        rig.guest.packet(STATUS, Token::In, &mut buffer),
        Ok(Reply::Ack(1))
    );
}

/// Both streams at once share the host's eight requests.
#[test]
fn the_infrared_stream_runs_beside_the_picture() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    rig.watch(5);
    rig.control(setup(1, SET_INTERFACE, 1, 2, 0), &[]).unwrap();
    rig.film(|film| film.packets.push_back(Ok(payload(3, 900))));
    assert_eq!(rig.watch(40), [Some(payload(3, 900))]);
    rig.select(0).unwrap();
    assert!(rig.film(|film| film.lamp()));
    rig.control(setup(1, SET_INTERFACE, 0, 2, 0), &[]).unwrap();
    assert!(!rig.film(|film| film.lamp()));
}

/// The guest's controller model with three transactions a microframe: the
/// transfers of one frame run together once it is over, each its own
/// microframe's bytes.
#[test]
fn the_guest_s_controller_puts_each_microframe_in_its_own_transfer() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    let packets = [
        Some(payload(1, PAYLOAD)),
        Some(payload(2, 1020)),
        None,
        Some(payload(3, 2041)),
    ];
    let queue = &mut rig.guest.queues.get_mut(&VIDEO).unwrap().packets;
    queue.clear();
    queue.extend(packets.iter().cloned());
    let done = iso_in(&mut rig.guest, 1020, 2, 8);
    const SUCCESS: u32 = 1;
    const TRANSACTION: u32 = 4;
    const SHORT: u32 = 13;
    assert_eq!(done[0], (SUCCESS, payload(1, PAYLOAD)));
    assert_eq!(done[1], (SHORT, payload(2, 1020)));
    assert_eq!(done[2].0, TRANSACTION);
    assert_eq!(done[3], (SHORT, payload(3, 2041)));
    for empty in &done[4..] {
        assert_eq!(*empty, (SHORT, vec![]));
    }
}

/// On hardware the recovery of endpoint 0 after a STALL, and a halt's, take
/// longer than a turn: the picture goes on and nothing is unplugged.
#[test]
fn a_refusal_whose_recovery_takes_its_time_is_still_only_a_stall() {
    let mut rig = rig();
    rig.enumerate();
    rig.select(2).unwrap();
    rig.watch(5);
    rig.bench.model.borrow_mut().slow_commands = true;
    for _ in 0..12 {
        assert_eq!(rig.control(setup(0xa1, 0x81, 0x200, 0x200, 2), &[]), Err(Stall));
        assert_eq!(rig.control(setup(0xa1, 0x81, 0x200, 0, 1), &[]), Ok(vec![6]));
        rig.watch(1);
    }
    let mut buffer = [0; 16];
    for _ in 0..3 {
        rig.film(|film| film.status_stalled = true);
        rig.turns(40);
        assert_eq!(rig.guest.packet(STATUS, Token::In, &mut buffer), Ok(Reply::Stall));
        rig.control(setup(2, CLEAR_FEATURE, 0, u16::from(STATUS), 0), &[])
            .unwrap();
        rig.watch(20);
        assert_eq!(rig.guest.packet(STATUS, Token::In, &mut buffer), Ok(Reply::Nak));
    }
    rig.control(setup(1, SET_INTERFACE, 1, 2, 0), &[]).unwrap();
    rig.film(|film| film.packets.push_back(Ok(payload(3, 900))));
    assert_eq!(rig.watch(40), [Some(payload(3, 900))]);
    assert_eq!(rig.camera.counters().recoveries, 0);
}
