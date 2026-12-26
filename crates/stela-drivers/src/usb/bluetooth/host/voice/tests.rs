use super::*;
use crate::{
    bus::dma::TestRegion,
    usb::{bluetooth::Binding, bluetooth::mediatek::media::tests::binding, xhci},
};

const FRAME: usize = 17;

/// Endpoints whose controller the test plays: which slots are queued, each
/// direction in order, and what became of each.
struct Model {
    memory: [Vec<u8>; 2],
    queued: [VecDeque<(usize, usize)>; 2],
    done: [VecDeque<(usize, Result<IsoCompletion, BlockError>)>; 2],
    sent: Vec<u8>,
    cancelled: [u32; 2],
    stuck: bool,
}

impl Model {
    fn new() -> Self {
        Self {
            memory: [vec![0; AREA], vec![0; AREA]],
            queued: Default::default(),
            done: Default::default(),
            sent: Vec::new(),
            cancelled: [0; 2],
            stuck: false,
        }
    }

    /// `count` frame times pass: the headset sends `frame` in each and takes
    /// what is queued. How many found nothing to take.
    fn frames(&mut self, count: usize, frame: &[u8]) -> usize {
        let mut idle = 0;
        for _ in 0..count {
            if let Some((slot, _)) = self.queued[0].pop_front() {
                self.memory[0][slot * SLOT..][..frame.len()].copy_from_slice(frame);
                self.end(0, slot, frame.len(), IsoStatus::Short);
            }
            match self.queued[1].pop_front() {
                Some((slot, length)) => {
                    let bytes = self.memory[1][slot * SLOT..][..length].to_vec();
                    self.sent.extend(bytes);
                    self.end(1, slot, length, IsoStatus::Success);
                }
                None => idle += 1,
            }
        }
        idle
    }

    fn end(&mut self, side: usize, slot: usize, bytes: usize, status: IsoStatus) {
        self.done[side].push_back((slot, Ok(IsoCompletion { bytes, status })));
    }

    fn lose(&mut self, side: usize, status: IsoStatus) {
        let (slot, _) = self.queued[side].pop_front().unwrap();
        self.end(side, slot, 0, status);
    }
}

impl Port for Model {
    fn submit(&mut self, input: bool, slot: usize, length: usize) -> Result<(), BlockError> {
        let side = usize::from(!input);
        assert!(length <= FRAME);
        assert!(self.queued[side].iter().all(|q| q.0 != slot), "in use");
        assert!(self.done[side].iter().all(|q| q.0 != slot), "in use");
        self.queued[side].push_back((slot, length));
        Ok(())
    }
    fn completed(&mut self, input: bool, slot: usize) -> Option<Result<IsoCompletion, BlockError>> {
        let side = usize::from(!input);
        let (_, result) = self.done[side].pop_front_if(|done| done.0 == slot)?;
        Some(result)
    }
    fn cancel(&mut self, input: bool) -> Result<(), BlockError> {
        if self.stuck {
            return Err(BlockError::Timeout);
        }
        let side = usize::from(!input);
        self.cancelled[side] += 1;
        self.queued[side].clear();
        self.done[side].clear();
        Ok(())
    }
    fn bytes(&mut self, input: bool, slot: usize) -> &mut [u8] {
        &mut self.memory[usize::from(!input)][slot * SLOT..(slot + 1) * SLOT]
    }
}

struct Call {
    flow: Flow,
    port: Model,
    spoken: VecDeque<[u8; PACKET_DATA]>,
    heard: Vec<Option<Vec<u8>>>,
}

impl Call {
    fn new() -> Self {
        let mut call = Self {
            flow: Flow::default(),
            port: Model::new(),
            spoken: VecDeque::new(),
            heard: Vec::new(),
        };
        call.turn().unwrap();
        call
    }
    fn turn(&mut self) -> Result<(), BlockError> {
        self.flow.receive(&mut self.port, FRAME, &mut self.heard)?;
        self.flow
            .send(&mut self.port, FRAME, 0x0102, &mut self.spoken)
    }
    fn packets(&self) -> Vec<u8> {
        assert!(self.port.sent.len().is_multiple_of(PACKET_DATA + HEADER));
        self.port
            .sent
            .chunks(PACKET_DATA + HEADER)
            .map(|packet| {
                assert_eq!(packet[..HEADER], [0x02, 0x01, 48]);
                assert!(packet[HEADER..].iter().all(|b| *b == packet[HEADER]));
                packet[HEADER]
            })
            .collect()
    }
}

/// Ten seconds of a call with turns 1 to 9 ms apart: every packet arrives
/// whole, in order, with no gap once the sound flows.
#[test]
fn a_call_flows_both_ways_over_uneven_turns() {
    let mut call = Call::new();
    let (mut ms, mut packet, mut idle, mut turns) = (0usize, 0usize, 0, 0usize);
    while ms < 10_000 {
        let gap = 1 + turns * 5 % 9;
        turns += 1;
        let late = call.port.frames(gap, &[7; FRAME]);
        ms += gap;
        while packet * 3 <= ms {
            call.spoken.push_back([packet as u8; PACKET_DATA]);
            packet += 1;
        }
        call.turn().unwrap();
        if ms > 60 {
            idle += late;
        }
        assert!(call.port.queued[1].len() <= AHEAD * 3);
        assert_eq!(call.port.queued[0].len(), DEPTH);
        assert!(call.spoken.len() <= CUSHION);
    }
    assert_eq!(idle, 0);
    assert_eq!(call.heard.len(), ms);
    assert!(call.heard.iter().all(|f| f.as_deref() == Some(&[7; FRAME])));
    let whole = call.port.sent.len() / (PACKET_DATA + HEADER) * (PACKET_DATA + HEADER);
    call.port.sent.truncate(whole);
    let packets = call.packets();
    assert!(packets.len() > 3300);
    assert!(packets.iter().enumerate().all(|(n, p)| *p == n as u8));
}

#[test]
fn output_waits_for_its_cushion_at_first_and_after_it_ran_dry() {
    let mut call = Call::new();
    for start in [1, 11] {
        for n in 0..CUSHION as u8 - 1 {
            call.spoken.push_back([start + n; PACKET_DATA]);
            call.turn().unwrap();
            assert!(call.port.queued[1].is_empty());
        }
        call.spoken.push_back([start + 3; PACKET_DATA]);
        call.turn().unwrap();
        assert_eq!(call.port.queued[1].len(), 12);
        call.port.frames(20, &[]);
        call.turn().unwrap();
    }
    assert_eq!(call.packets(), [1, 2, 3, 4, 11, 12, 13, 14]);
    // Empty frames are no loss, and nothing was heard.
    assert!(call.heard.is_empty());
}

/// Frames lost to the bus are losses, not failures; a stream behind its
/// schedule starts again; one that never runs, or cannot be ended, fails.
#[test]
fn lost_frames_and_stopped_streams_do_not_end_the_call() {
    let mut call = Call::new();
    for n in 0..8 {
        call.spoken.push_back([n; PACKET_DATA]);
    }
    call.turn().unwrap();
    for status in [
        IsoStatus::Transaction,
        IsoStatus::Babble,
        IsoStatus::Bandwidth,
    ] {
        call.port.lose(0, status);
        call.port.lose(1, status);
        call.turn().unwrap();
        assert_eq!(call.heard.pop(), Some(None));
        assert_eq!(call.port.cancelled, [0, 0]);
    }
    call.port.lose(0, IsoStatus::MissedService);
    call.port.lose(1, IsoStatus::MissedService);
    call.turn().unwrap();
    assert_eq!(call.port.cancelled, [1, 1]);
    assert_eq!(call.heard.pop(), Some(None));
    assert_eq!(call.port.queued[0].len(), DEPTH);
    assert!(call.port.queued[1].is_empty());
    // An event that did not add up is the same.
    let (slot, _) = call.port.queued[0].pop_front().unwrap();
    call.port.done[0].push_back((slot, Err(BlockError::Protocol("test"))));
    call.turn().unwrap();
    assert_eq!(call.port.cancelled, [2, 1]);
    // Sound that flows forgets the restarts.
    call.port.frames(1, &[1; FRAME]);
    call.turn().unwrap();
    for _ in 0..RESTARTS {
        call.port.lose(0, IsoStatus::MissedService);
        call.turn().unwrap();
    }
    call.port.lose(0, IsoStatus::MissedService);
    assert!(call.turn().is_err());
    let mut call = Call::new();
    call.port.stuck = true;
    call.port.lose(0, IsoStatus::MissedService);
    assert_eq!(call.turn(), Err(BlockError::Timeout));
}

fn realtek(controller: &xhci::Shared) -> (xhci::Device, Binding) {
    let mut device = binding().device().clone();
    device.descriptor[8..12].copy_from_slice(&[0xda, 0x0b, 0x71, 0x87]);
    device.id = controller.borrow().test_device_id(device.slot).unwrap();
    let interface = crate::usb::descriptor::interfaces(&device.configuration)[0].clone();
    let binding = Binding::new(&device, &interface).unwrap();
    (device, binding)
}

/// The real endpoint code on the modelled xHCI: preparation takes all the
/// memory, a call then runs on alternate 2's endpoints with none, and its
/// end retires them.
#[test]
fn a_call_runs_on_the_xhci_with_the_memory_taken_before() {
    let mut dma = TestRegion::new(256 * 1024 * 8);
    let fixture = xhci::model::iso_class_fixture(&mut dma, xhci::HIGH_SPEED);
    let controller = fixture.controller();
    let (device, binding) = realtek(&controller);
    let mut hci = Hci::attach(controller, &device, binding, &mut dma).unwrap();
    assert!(!hci.voice_ready());
    hci.prepare_voice(&mut dma).unwrap();
    assert!(hci.voice_ready());
    assert!(hci.prepare_voice(&mut dma).is_err());
    let mut voice = hci.io.voice.take().unwrap();
    assert_eq!(voice.pair.alternate, 2);
    assert!(!voice.configured);
    for call in 1..=3u8 {
        voice.configure(&mut hci.io, &mut NoMemory).unwrap();
        let (input, output) = (voice.pair.input.dci(), voice.pair.output.dci());
        let mut flow = Flow::default();
        let mut heard = Vec::new();
        let mut spoken: VecDeque<_> = [[call; PACKET_DATA]; CUSHION].into();
        let frame = service_bytes(voice.pair.output);
        // The fixture's alternates are 17 bytes times their number.
        let frames = (PACKET_DATA + HEADER).div_ceil(frame) * CUSHION;
        for _ in 0..2 {
            let mut port = Endpoints {
                host: &hci.io,
                pair: voice.pair,
                input: &mut voice.input,
                output: &mut voice.output,
            };
            flow.receive(&mut port, frame, &mut heard).unwrap();
            flow.send(&mut port, frame, 0x0102, &mut spoken).unwrap();
            if !flow.writing.is_empty() {
                assert_eq!(flow.writing.len(), frames);
                assert_eq!(port.bytes(false, 0)[..4], [0x02, 0x01, 48, call]);
                for _ in 0..frames {
                    fixture.complete(output, 1, 0);
                }
                fixture.complete(input, 1, 0);
            }
        }
        assert!(flow.writing.is_empty());
        assert_eq!(heard.len(), 1);
        assert_eq!(flow.reading.len(), DEPTH);
        voice.deconfigure(&mut hci.io).unwrap();
        assert!(voice.input.queued.iter().all(Option::is_none));
    }
    hci.io.voice = Some(voice);
    assert_eq!(hci.state(), State::Open);
}

#[test]
fn only_a_realtek_controller_carries_voice() {
    let mut dma = TestRegion::new(256 * 1024 * 8);
    let fixture = xhci::model::iso_class_fixture(&mut dma, xhci::HIGH_SPEED);
    let controller = fixture.controller();
    let mut device = binding().device().clone();
    device.id = controller.borrow().test_device_id(device.slot).unwrap();
    let interface = crate::usb::descriptor::interfaces(&device.configuration)[0].clone();
    let binding = Binding::new(&device, &interface).unwrap();
    let mut hci = Hci::attach(controller, &device, binding, &mut dma).unwrap();
    assert!(hci.prepare_voice(&mut dma).is_err());
    assert!(!hci.voice_ready());
    let mut heard = Vec::new();
    let mut spoken: VecDeque<_> = [[1; PACKET_DATA]].into();
    assert!(hci.exchange_voice(None, &mut spoken, &mut heard).is_ok());
    assert!(spoken.is_empty());
    assert!(
        hci.exchange_voice(Some((1, 1)), &mut spoken, &mut heard)
            .is_err()
    );
    assert_eq!(hci.state(), State::Open);
}
