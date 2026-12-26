//! A live RTL8922AE from its download to its power-off, on a model of the
//! card: its command queue, its receive and transmit rings and the answers
//! of its firmware, each laid out as Linux's headers have them.
extern crate std;
use super::bringup::{published, whole};
use super::*;
use crate::Mac;
use crate::wifi::{
    Band, Channel,
    realtek::{
        ax::{
            Variant,
            bringup::{FirmwareFile, Host},
            live::{self, Live},
            pci::{
                FWCMD_SLOT_BYTES, RX_ENTRIES, TX_ENTRIES,
                tests::{FWCMD, TX_POOL, device_read, device_write, rxq_buffer},
            },
            station::chip::{Association, Chip, Data, HardwareKey, Incoming, Management},
        },
        be::station,
        beacon::tests::{Domain, Model, Source},
        firmware::AxImage,
    },
};
use alloc::{collections::VecDeque, rc::Rc, string::ToString, sync::Arc};
use core::cell::RefCell;
use std::sync::Mutex;

const CH12_IDX: u32 = 0xB130;
const RXQ_IDX: u32 = 0xB160;
const RPQ_IDX: u32 = 0xB164;
/// The data channels and the management channel: ring, IDX.
const TX: [(usize, u32); 5] = [
    (0, 0xB100),
    (1, 0xB104),
    (2, 0xB108),
    (3, 0xB10C),
    (8, 0xB120),
];
const AP: [u8; 6] = [0x02, 0x10, 0x20, 0x30, 0x40, 0x50];
const OWN: [u8; 6] = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];

struct Command {
    cat: u8,
    class: u8,
    func: u8,
    payload: Vec<u8>,
}

impl Command {
    fn word(&self, n: usize) -> u32 {
        u32::from_le_bytes(self.payload[4 * n..4 * n + 4].try_into().unwrap())
    }
}

struct Sent {
    ring: usize,
    head: [u32; 16],
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Card {
    sizes: [usize; 2],
    headers: usize,
    got: usize,
    next: usize,
    commands: Vec<Command>,
    /// What the receive queue has still to be given.
    incoming: VecDeque<Vec<u8>>,
    rx_hw: usize,
    rx_tag: u32,
    list: Vec<(u32, u32)>,
    /// A frame heard on each listed channel.
    beacon: Option<Vec<u8>>,
    tx_hw: [usize; 5],
    sent: Vec<Sent>,
    reports: Vec<u32>,
    rpq_hw: usize,
    rpq_tag: u32,
}

fn w32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// One receive buffer past its first word: a short descriptor of `kind`,
/// a PHY report of `rssi` when there is one, and `payload`.
fn received(kind: u32, words: [u32; 2], rssi: Option<u32>, payload: &[u8]) -> Vec<u8> {
    let report = u32::from(rssi.is_some());
    let d0 = payload.len() as u32 | report << 22 | kind << 24;
    let mut b: Vec<u8> = [d0, 0, 0, words[0], words[1], 7]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    if let Some(rssi) = rssi {
        b.extend(rssi.to_le_bytes());
        b.extend([0; 4]);
    }
    b.extend(payload);
    b
}

fn c2h(cat: u32, class: u32, func: u32, body: &[u32]) -> Vec<u8> {
    let head = [cat | class << 2 | func << 8, 8 + 4 * body.len() as u32];
    let payload: Vec<u8> = head
        .iter()
        .chain(body)
        .flat_map(|w| w.to_le_bytes())
        .collect();
    received(10, [0; 2], None, &payload)
}

/// A frame at OFDM 6M, `d3` its flags: 58 dB over the floor of -110 dBm.
fn frame(d3: u32, bytes: &[u8]) -> Vec<u8> {
    let mut with_fcs = bytes.to_vec();
    with_fcs.extend([0xDE, 0xAD, 0xBE, 0xEF]);
    received(0, [d3, 4 << 20], Some(58 << 2), &with_fcs)
}

impl Card {
    fn command_queue(&mut self, m: &Arc<Mutex<Model>>, io: &mut RegisterModel) -> u32 {
        let host = (io.get32(CH12_IDX) & 0xFFF) as usize;
        while self.next != host {
            let packet = {
                let m = m.lock().unwrap();
                let bd = u64::from(TX_POOL) + ((12 * TX_ENTRIES + self.next) * 8) as u64;
                let len = device_read(&m, bd, 2);
                let at = u64::from(FWCMD) + (self.next * FWCMD_SLOT_BYTES) as u64;
                device_read(&m, at, u16::from_le_bytes([len[0], len[1]]).into())
            };
            self.command(io, &packet);
            self.next = (self.next + 1) % TX_ENTRIES;
        }
        (host | host << 16) as u32
    }

    fn command(&mut self, io: &mut RegisterModel, packet: &[u8]) {
        let control = io.get32(R_BE_WCPU_FW_CTRL);
        if packet[3] == 14 {
            self.got += packet.len() - 24;
            if self.got == self.sizes[self.headers - 1] {
                let next = if self.headers == 1 {
                    control & !B_BE_WLANCPU_FWDL_EN
                } else {
                    control & !B_BE_BBMCU0_FWDL_EN | power::bits(B_BE_WCPU_FWDL_STATUS_MASK, 3)
                };
                io.set32(R_BE_WCPU_FW_CTRL, next);
            }
            return;
        }
        if packet[24..28] == [0x0D, 0, 0, 0] {
            self.headers += 1;
            self.got = 0;
            io.set32(R_BE_WCPU_FW_CTRL, control | B_BE_DLFW_PATH_RDY);
            return;
        }
        let (h0, h1) = (w32(packet, 24), w32(packet, 28));
        assert_eq!((h1 & 0x3FFF) as usize, packet.len() - 24);
        let c = Command {
            cat: (h0 & 3) as u8,
            class: (h0 >> 2 & 0x3F) as u8,
            func: (h0 >> 8) as u8,
            payload: packet[32..].to_vec(),
        };
        let named = 1 | u32::from(c.class) << 2 | u32::from(c.func) << 8;
        if c.cat == 1 && h1 & 1 << 14 != 0 {
            let ack = c2h(1, 0, 0, &[named | h0 >> 24 << 16]);
            self.incoming.push_back(ack);
        }
        if c.cat == 1 && h1 & 1 << 15 != 0 {
            let ack = c2h(1, 0, 1, &[named | h0 >> 24 << 24]);
            self.incoming.push_back(ack);
        }
        match (c.cat, c.class, c.func) {
            // Each calibration asked for reports itself done.
            (2, 0xB, _) => self.incoming.push_back(c2h(2, 9, 0, &[1])),
            (1, 9, 0x16) => {
                assert_eq!(c.payload.len(), 4 + 32 * usize::from(c.payload[0]));
                assert_eq!(c.payload[1], 8);
                self.list = c.payload[4..]
                    .chunks(32)
                    .map(|e| (w32(e, 4) >> 3 & 3, w32(e, 0) >> 24))
                    .collect();
            }
            (1, 9, 0x2C) if c.word(0) & 3 == 1 => {
                let step = |reason: u32, (band, channel): (u32, u32)| {
                    let w2 = channel | reason << 16 | 1 << 20;
                    c2h(1, 1, 9, &[w2, 0, 0, band << 24])
                };
                for &at in &self.list {
                    self.incoming.push_back(step(3, at));
                    self.incoming.extend(self.beacon.clone());
                    self.incoming.push_back(step(4, at));
                }
                self.incoming.push_back(step(5, (0, 0)));
            }
            _ => {}
        }
        self.commands.push(c);
    }

    fn receive_queue(&mut self, m: &Arc<Mutex<Model>>, io: &mut RegisterModel) -> u32 {
        // The index is the last entry given back; every read finds at most
        // one buffer more.
        let last = (io.get32(RXQ_IDX) & 0xFFF) as usize;
        if self.rx_hw != last
            && let Some(buffer) = self.incoming.pop_front()
        {
            self.rx_tag = self.rx_tag % 0x1FFF + 1;
            put(
                &m.lock().unwrap(),
                rxq_buffer(self.rx_hw),
                self.rx_tag,
                &buffer,
            );
            self.rx_hw = (self.rx_hw + 1) % RX_ENTRIES;
        }
        (last | self.rx_hw << 16) as u32
    }

    fn send(&mut self, m: &Arc<Mutex<Model>>, io: &RegisterModel) {
        for (n, (ring, idx)) in TX.into_iter().enumerate() {
            let host = (io.get32(idx) & 0xFFF) as usize;
            while self.tx_hw[n] != host {
                let m = m.lock().unwrap();
                let bd = u64::from(TX_POOL) + ((ring * TX_ENTRIES + self.tx_hw[n]) * 8) as u64;
                let bd = device_read(&m, bd, 8);
                // Body, information, wp_info and one address.
                assert_eq!(bd[..2], [78, 0]);
                let wd = device_read(&m, w32(&bd, 4).into(), 78);
                let head: [u32; 16] = core::array::from_fn(|i| w32(&wd, 4 * i));
                let page = u16::from_le_bytes([wd[64], wd[65]]);
                assert_ne!(page & 0x8000, 0);
                let len = u16::from_le_bytes([wd[72], wd[73]]);
                assert_ne!(len & 0x8000, 0);
                let at = u64::from(w32(&wd, 74));
                self.reports
                    .push(u32::from(page & 0x7FFF) << 16 | (head[2] >> 17 & 0x1F) << 8);
                self.sent.push(Sent {
                    ring,
                    head,
                    bytes: device_read(&m, at, usize::from(len & 0x7FF)),
                });
                self.tx_hw[n] = (self.tx_hw[n] + 1) % TX_ENTRIES;
            }
        }
    }

    fn release_queue(&mut self, m: &Arc<Mutex<Model>>, io: &RegisterModel) -> u32 {
        self.send(m, io);
        let last = (io.get32(RPQ_IDX) & 0xFFF) as usize;
        if !self.reports.is_empty() {
            let words: Vec<u8> = self.reports.drain(..).flat_map(u32::to_le_bytes).collect();
            self.rpq_tag += 1;
            let at = rxq_buffer(RX_ENTRIES - 1) + 0x10000 * (self.rpq_hw as u64 + 1);
            let buffer = received(3, [0; 2], None, &words);
            put(&m.lock().unwrap(), at, self.rpq_tag, &buffer);
            self.rpq_hw = (self.rpq_hw + 1) % RX_ENTRIES;
        }
        (last | self.rpq_hw << 16) as u32
    }

    fn named(&self, class: u8, func: u8) -> &Command {
        let found = self.commands.iter().rev();
        let mut found = found.filter(|c| (c.cat, c.class, c.func) == (1, class, func));
        found.next().unwrap()
    }
}

/// `buffer` whole at `at`, after its first word.
fn put(m: &Model, at: u64, tag: u32, buffer: &[u8]) {
    let info = tag << 16 | 1 << 14 | (4 + buffer.len()) as u32;
    let mut bytes = info.to_le_bytes().to_vec();
    bytes.extend(buffer);
    device_write(m, at, &bytes);
}

type Held = Rc<RefCell<Card>>;

fn insert(io: &mut RegisterModel, m: &Arc<Mutex<Model>>, sizes: [usize; 2]) -> Held {
    let card: Held = Rc::new(RefCell::new(Card {
        sizes,
        ..Card::default()
    }));
    let hold = || (card.clone(), m.clone());
    let (c, d) = hold();
    io.on_read(
        CH12_IDX,
        Box::new(move |io| c.borrow_mut().command_queue(&d, io)),
    );
    let (c, d) = hold();
    io.on_read(
        RXQ_IDX,
        Box::new(move |io| c.borrow_mut().receive_queue(&d, io)),
    );
    let (c, d) = hold();
    io.on_read(
        RPQ_IDX,
        Box::new(move |io| c.borrow_mut().release_queue(&d, io)),
    );
    for (n, (_, idx)) in TX.into_iter().enumerate() {
        let (c, d) = hold();
        io.on_read(
            idx,
            Box::new(move |io| {
                let mut card = c.borrow_mut();
                card.send(&d, io);
                io.get32(idx) & 0xFFF | (card.tx_hw[n] as u32) << 16
            }),
        );
    }
    io.on_read(0xB000, Box::new(|io| io.get32(0xB000) & !(1 << 16)));
    card
}

fn started() -> (Live<RegisterModel>, Held) {
    let (file, sizes) = published();
    let m = Arc::new(Mutex::new(Model::default()));
    let mut io = whole();
    let card = insert(&mut io, &m, sizes);
    // SAFETY: the model domain isolates only the modeled requester behind
    // this test's `RegisterModel`; its pages are plain kept test RAM that no
    // real device can reach, and this test is the only worker.
    let started = unsafe {
        live::start_variant(
            io,
            &Source,
            Arc::new(Domain(m.clone())),
            1,
            FirmwareFile {
                image: &AxImage::NONE,
                file: &file,
            },
            Host { ltr: false },
            None,
            Variant::Rtl8922A,
        )
    };
    (started.unwrap_or_else(|e| panic!("{}", e.error)), card)
}

fn channel(number: u16) -> Channel {
    let (band, frequency_mhz) = if number > 14 {
        (Band::Ghz5, 5000 + 5 * number)
    } else {
        (Band::Ghz2, 2407 + 5 * number)
    };
    Channel {
        band,
        number,
        frequency_mhz: frequency_mhz.into(),
    }
}

/// Everything that arrives until the card has nothing left to give.
fn poll(live: &mut Live<RegisterModel>, card: &Held) -> Vec<Incoming> {
    let mut seen = Vec::new();
    for _ in 0..200 {
        Chip::poll(live, &mut |event| seen.push(event)).unwrap();
        let card = card.borrow();
        if card.incoming.is_empty() && card.reports.is_empty() {
            break;
        }
    }
    Chip::poll(live, &mut |event| seen.push(event)).unwrap();
    seen
}

/// A frame from the access point: `control`, addressed to `to`.
fn from_ap(control: [u8; 2], to: [u8; 6], body: &[u8]) -> Vec<u8> {
    let mut f = [&control[..], &[0, 0], &to, &AP, &AP, &[0x10, 0]].concat();
    f.extend(body);
    f
}

fn to_ap(control: [u8; 2], sequence: u16, body: &[u8]) -> Vec<u8> {
    let sequence = (sequence << 4).to_le_bytes();
    let mut f = [&control[..], &[0, 0], &AP, &OWN, &AP, &sequence].concat();
    f.extend(body);
    f
}

fn beacon() -> Vec<u8> {
    let body = [&[0; 8][..], &[100, 0, 1, 0, 0, 2, b'h', b'i']].concat();
    from_ap([0x80, 0], [0xFF; 6], &body)
}

#[test]
#[ignore = "oracle: STELA_RTL8922A_FIRMWARE"]
fn the_card_starts_and_is_ready_to_listen() {
    let (live, card) = started();
    let running = live.running();
    assert_eq!(running.firmware, (0, 35, 80, 3));
    assert_eq!((running.mac, running.cut), (OWN, 1));
    assert_eq!(live.regds().1, *b"US");
    // The port as a station's with no network, and both bands' receivers no
    // longer taking every frame.
    assert_ne!(live.io().get32(station::PORT.cfg) & 1 << 2, 0);
    for band in [0, 0x4000] {
        let filter = live.io().get32(station::RX_FILTER_REG + band);
        assert_eq!(filter & !0x003F_0000, station::RX_FILTER);
    }
    let card = card.borrow();
    let last = card.commands.iter().rev().take(6).rev();
    let last: Vec<_> = last.map(|c| (c.cat, c.class, c.func)).collect();
    // Sleep pause, role, join, address, then the two tables.
    assert_eq!(
        last,
        [
            (1, 9, 0x28),
            (1, 8, 4),
            (1, 8, 0),
            (1, 6, 0),
            (1, 5, 0x11),
            (1, 5, 0xC)
        ]
    );
    let line = live.diagnostic();
    // Two PHYs' three each at start-up, then one each on the first channel.
    assert!(line.contains("rfk done 8 failed 0 silent 0"), "{line}");
}

#[test]
#[ignore = "oracle: STELA_RTL8922A_FIRMWARE"]
fn a_scan_hears_a_network_on_each_channel_and_ends() {
    let (mut live, card) = started();
    card.borrow_mut().beacon = Some(frame(0, &beacon()));
    let channels = [1, 6, 36].map(channel);
    let filter =
        |live: &Live<RegisterModel>| live.io().get32(station::RX_FILTER_REG) & !0x003F_0000;
    Chip::begin_scan(&mut live, &channels).unwrap();
    // Beacons of every network, while it lasts.
    assert_eq!(filter(&live), 0x0F00_4438);
    let seen = poll(&mut live, &card);
    let heard: Vec<_> = seen
        .iter()
        .filter_map(|event| match event {
            Incoming::Frame(f) => Some((f.channel.number, f.signal_dbm, f.bytes.clone())),
            _ => None,
        })
        .collect();
    let each = |number| (number, Some(-52), beacon());
    assert_eq!(heard, [each(1), each(6), each(36)]);
    assert_eq!(seen.last(), Some(&Incoming::ScanEnded { completed: true }));
    Chip::end_scan(&mut live).unwrap();
    assert_eq!(filter(&live), station::RX_FILTER);
}

#[test]
#[ignore = "oracle: STELA_RTL8922A_FIRMWARE"]
fn a_network_is_joined_and_frames_go_both_ways_under_a_key() {
    let (mut live, card) = started();
    Chip::tune(&mut live, channel(36)).unwrap();
    let asked = |card: &Held| {
        let card = card.borrow();
        let of = card
            .commands
            .iter()
            .filter(|c| (c.cat, c.class) == (2, 0xB));
        of.map(|c| c.func).collect::<Vec<_>>()
    };
    let before = asked(&card).len();
    Chip::set_bssid(&mut live, Mac(AP)).unwrap();
    // Told the channel, then the gap, IQK, tracking, DPK and DC steps.
    assert_eq!(asked(&card)[before..], [8, 4, 1, 0, 3, 6]);

    let auth = to_ap([0xB0, 0], 5, &[0, 0, 1, 0, 0, 0]);
    let sent = Chip::transmit_management(
        &mut live,
        &Management {
            bytes: &auth,
            basic_rates: 0,
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        poll(&mut live, &card),
        [Incoming::Transmitted {
            token: sent,
            acknowledged: true
        }]
    );
    {
        let card = card.borrow();
        let [frame] = &card.sent[..] else {
            panic!("not one frame");
        };
        assert_eq!((frame.ring, &frame.bytes), (8, &auth));
        let h = frame.head;
        // CH8, page and information; one address; size, queue 0x12, macid 0;
        // the frame's own number; 6 Mb/s as asked; RTS by the hardware.
        assert_eq!(h[0], 1 << 7 | 8 << 16 | 1 << 22);
        assert_eq!(h[1], 1 << 26);
        assert_eq!(h[2], auth.len() as u32 | 0x12 << 17);
        assert_eq!(h[3], 5 | 1 << 13);
        assert_eq!(h[4..7], [0; 3]);
        assert_eq!(h[7], 4 << 16 | 1 << 31);
        assert_eq!(h[8..], [1 << 10, 0, 0, 0, 1 << 27 | 1 << 31, 0, 0, 0]);
    }

    Chip::authenticated(&mut live).unwrap();
    let association = Association {
        bssid: Mac(AP),
        aid: 0x123,
        channel: channel(36),
        beacon_interval: 100,
        dtim_period: 1,
        legacy: 0xFF0,
        ht: None,
        edca: None,
        short_slot: true,
    };
    if !Chip::associate(&mut live, &association).unwrap() {
        let due = live.association_due_us().unwrap();
        live.io_mut().now = due;
        assert!(Chip::associate(&mut live, &association).unwrap());
    }
    {
        let card = card.borrow();
        // The table with the AID, and its mask beside it.
        let table = card.named(5, 0x11);
        assert_eq!(table.payload.len(), 33 * 4);
        assert_eq!(table.word(0), 1 << 7);
        assert_eq!(table.word(7), 0x123 | 1 << 31);
        assert_eq!(table.word(17 + 6), 0xFFF | 1 << 31);
        // Joined at 5 GHz, which band the rate control is told.
        let ra = card
            .commands
            .iter()
            .rev()
            .find(|c| (c.cat, c.class) == (2, 1));
        assert_eq!(ra.unwrap().word(3) >> 29 & 3, 1);
    }
    // A station's port on a network: function on, type infrastructure.
    let port = live.io().get32(station::PORT.cfg);
    assert_ne!(port & 1 << 2, 0);

    let material: [u8; 16] = core::array::from_fn(|i| i as u8);
    let key = HardwareKey {
        pairwise: true,
        index: 0,
        material: &material,
    };
    assert_eq!(Chip::add_key(&mut live, &key), Ok(0));
    let plain = to_ap([0x08, 0x41], 6, b"\xAA\xAA\x03\0\0\0\x08\0hello");
    let data = Data {
        bytes: &plain,
        tid: 0,
        eapol: false,
        supported_rates: 0xFF0,
        key: Some((0, 0, 0x0605_0403_0201)),
    };
    assert!(Chip::transmit_data(&mut live, &data).unwrap().is_some());
    poll(&mut live, &card);
    {
        let card = card.borrow();
        let frame = card.sent.last().unwrap();
        assert_eq!((frame.ring, &frame.bytes), (0, &plain));
        let h = frame.head;
        // The IV's place, CCMP under entry 0, the packet number.
        assert_eq!(h[0] >> 24 & 0xF, 1);
        assert_eq!(h[1] >> 12 & 0xF, 6);
        assert_eq!(h[4], 0x0201 << 16);
        assert_eq!(h[5], 0x0605_0403);
        assert_eq!(h[3], 6);
        assert_eq!(h[10] & 0x1FF, 1 << 8);
    }

    // Decrypted by the card (its flags, and the type a CCMP-128 key has).
    let header = [
        &[0x10, 0, 0, 0x20, 0, 0, 0, 0][..],
        b"\xAA\xAA\x03\0\0\0\x08\0reply",
    ]
    .concat();
    let secret = from_ap([0x08, 0x42], OWN, &[&header[..], &[0; 8]].concat());
    let answer = frame(BE_RXD_A1_MATCH | BE_RXD_HW_DEC | 4, &secret);
    card.borrow_mut().incoming.push_back(answer);
    let seen = poll(&mut live, &card);
    let [Incoming::Frame(got)] = &seen[..] else {
        panic!("{seen:?}");
    };
    assert!(got.decrypted && !got.icv_error && !got.fcs_error);
    assert_eq!((got.channel.number, got.signal_dbm), (36, Some(-52)));

    // Block Ack in the first entry past the fixed ones.
    Chip::start_rx_block_ack(&mut live, 3, 0x123, 64).unwrap();
    {
        let card = card.borrow();
        let ba = card.named(0xC, 1);
        assert_eq!(ba.word(0), 1 | 1 << 1 | 3 << 4 | 0x123 << 20);
        assert_eq!(ba.word(1), 8 << 24 | 1 << 8);
    }
    Chip::flush(&mut live, true).unwrap();
    Chip::disassociate(&mut live).unwrap();
    assert_eq!(live.bssid(), None);
    let line = live.diagnostic();
    assert!(line.contains("failed 0 silent 0"), "{line}");
    assert!(!line.contains("powered off"), "{line}");

    // SAFETY: as in `started`.
    let (io, _, _) = unsafe { live.stop() };
    assert_eq!(io.get32(R_BE_SCOREBOARD) >> 24, MAC_AX_NOTIFY_PWR_MAJOR);
}

#[test]
#[ignore = "oracle: STELA_RTL8922A_FIRMWARE"]
fn a_file_of_another_chip_leaves_the_card_off() {
    let mut io = whole();
    let m = Arc::new(Mutex::new(Model::default()));
    let card = insert(&mut io, &m, [0; 2]);
    // SAFETY: as in `started`.
    let refused = unsafe {
        live::start_variant(
            io,
            &Source,
            Arc::new(Domain(m.clone())),
            1,
            FirmwareFile {
                image: &AxImage::NONE,
                file: &[0; 64],
            },
            Host { ltr: false },
            None,
            Variant::Rtl8922A,
        )
    };
    let Err(failed) = refused else {
        panic!("started");
    };
    let words = failed.error.named(Variant::Rtl8922A).to_string();
    assert!(
        words.starts_with("RTL8922AE bring-up: firmware file: "),
        "{words}"
    );
    assert!(failed.rings.is_some() && card.borrow().commands.is_empty());
}
