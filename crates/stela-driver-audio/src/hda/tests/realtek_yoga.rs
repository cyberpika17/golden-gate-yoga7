// SPDX-License-Identifier: GPL-2.0-only
//! The Lenovo Yoga 7 14AKP10's ALC287, its widgets as the laptop's codec
//! dump of 2026-12-12 has them: only that board's subsystem is given the
//! speaker amplifier commands, and the speakers follow the jack.
use super::*;

const YOGA: u32 = 0x17aa_391c;

fn yoga_model(present: bool) -> Rc<RefCell<Model>> {
    let model = Model::new(16);
    {
        let mut m = model.borrow_mut();
        m.constant_reply = None;
        for (node, parameter, value) in [
            (0, 0, 0x10ec_0287),
            (0, 2, 0x0010_0002),
            (0, 4, (1 << 16) | 1),
            (1, 5, 1),
            (1, 0x0f, 0xf),
            (1, 4, (2 << 16) | 36),
            // Two converters: 48 kHz, 16, 20 and 24 bits.
            (2, 9, 0x41d),
            (2, 0x0a, 0x000e_0040),
            (2, 0x0b, 1),
            (2, 0x0f, 0xf),
            (2, 0x12, 0x0002_5757),
            (3, 9, 0x41d),
            (3, 0x0a, 0x000e_0040),
            (3, 0x0b, 1),
            (3, 0x0f, 0xf),
            (3, 0x12, 0x0002_5757),
            // One without an amplifier, and an input, on the bass pin's list.
            (6, 9, 0x411),
            (6, 0x0a, 0x000e_0040),
            (6, 0x0b, 1),
            (6, 0x0f, 0xf),
            (8, 9, 0x0010_0011),
            (8, 0x0a, 0x000e_0560),
            (8, 0x0b, 1),
            (0x14, 9, 0x0040_058d),
            (0x14, 0x0c, 0x0001_0014),
            (0x14, 0x0e, 1),
            (0x14, 0x0f, 0xf),
            (0x14, 0x12, 0x8000_0000),
            (0x17, 9, 0x0040_058d),
            (0x17, 0x0c, 0x1c),
            (0x17, 0x0e, 4),
            (0x17, 0x0f, 0xf),
            (0x17, 0x12, 0x8000_0000),
            (0x20, 9, 0x00f0_0040),
            (0x21, 9, 0x0040_058d),
            (0x21, 0x0c, 0x0001_001c),
            (0x21, 0x0e, 2),
            (0x21, 0x0f, 0xf),
            (0x21, 0x12, 0x8000_0000),
        ] {
            m.parameters.insert((node, parameter), value);
        }
        m.connection_words.insert((0x14, 0), 2);
        m.connection_words.insert((0x17, 0), 0x0806_0302);
        m.connection_words.insert((0x21, 0), 0x0302);
        m.pin_defaults.insert(0x14, 0x9017_0120);
        m.pin_defaults.insert(0x17, 0x9017_0110);
        m.pin_defaults.insert(0x21, 0x0321_1030);
        m.pin_senses.insert(0x21, if present { 1 << 31 } else { 0 });
        for pin in [0x14, 0x21] {
            m.route_controls.insert((pin, 0xf0c), 2);
        }
        m.coefficients.insert((0x20, 0x10), 0xa7ff);
        m.coefficients.insert((0x20, 0x4a), 0x2fff);
        m.coefficients.insert((0x57, 4), 0xab07);
        m.subsystem = YOGA;
    }
    model
}

fn started(model: &Rc<RefCell<Model>>, fixture: &mut Fixture) -> (Host, CodecGraph, StreamId) {
    let mut controller = create(model, fixture, config()).unwrap();
    let graph = controller.enumerate_codec(0).unwrap();
    let setup = controller.initialize_codec(&graph).unwrap();
    assert!(matches!(setup, CodecSetup::Yoga(_)), "{setup}");
    let stream = controller
        .allocate_stream(
            Direction::Playback,
            stereo(),
            128,
            8,
            &mut fixture.allocator,
        )
        .unwrap();
    let route = graph.analog_route(Direction::Playback, 0x14, 2).unwrap();
    let options = PinOptions::Playback {
        headphone: false,
        eapd: Some(true),
    };
    controller
        .configure_analog_route(&graph, &route, stream, 0, options)
        .unwrap();
    controller.enable_codec_outputs(&graph).unwrap();
    controller.start_live_playback(stream).unwrap();
    (controller, graph, stream)
}

fn pin(model: &Rc<RefCell<Model>>, node: u8) -> Option<u8> {
    model.borrow().route_controls.get(&(node, 0xf07)).copied()
}

/// The vendor node's writes from `start` on: (verb, value).
fn vendor(model: &Rc<RefCell<Model>>, start: usize) -> Vec<(u32, u32)> {
    model.borrow().commands[start..]
        .iter()
        .filter(|command| (*command >> 20) & 127 == 0x20 && matches!((*command >> 16) & 15, 4 | 5))
        .map(|command| ((command >> 16) & 15, command & 0xffff))
        .collect()
}

#[test]
fn both_speaker_pairs_and_the_jack_play_the_one_stream() {
    let mut fixture = Fixture::new();
    let model = yoga_model(false);
    let (_controller, _, _) = started(&model, &mut fixture);
    let m = model.borrow();
    // alc_fill_eapd_coef.
    assert_eq!(m.coefficients[&(0x20, 0x10)], 0xa5ff);
    assert_eq!(m.coefficients[&(0x20, 0x08)], 0x4ab7);
    // An empty jack has no depop power-up.
    assert_eq!(m.coefficients[&(0x57, 4)], 0xab07);
    assert_eq!(m.route_controls[&(0x14, 0xf07)], 0x40);
    assert_eq!(m.route_controls[&(0x17, 0xf07)], 0x40);
    assert_eq!(m.route_controls[&(0x21, 0xf07)], 0xc0);
    // The bass from converter 2, the jack from 3.
    assert_eq!(m.route_controls[&(0x17, 0xf01)], 0);
    assert_eq!(m.route_controls[&(0x21, 0xf01)], 1);
    let stream = m.route_controls.get(&(2, 0xf06)).copied();
    assert_eq!(stream, m.route_controls.get(&(3, 0xf06)).copied());
    for (node, gain) in [(2, 0x42), (3, 0x50), (0x14, 0), (0x17, 0), (0x21, 0)] {
        for channel in [0, 1] {
            assert_eq!(m.amplifiers[&(node, true, 0, channel)], gain, "{node:#x}");
        }
    }
}

/// Every vendor command after the coefficients of the bind is Linux's
/// `ALC287_FIXUP_YOGA9_14IAP7_BASS_SPK`, in its order and no other, and
/// comes once the pins are driven and before the stream runs.
#[test]
fn the_amplifiers_are_given_linuxs_commands_alone() {
    let mut fixture = Fixture::new();
    let model = yoga_model(false);
    let (_controller, _, _) = started(&model, &mut fixture);
    let first = {
        let m = model.borrow();
        let first = m.commands.iter().position(|c| *c == 0x0205_0024).unwrap();
        let driven = m.commands.iter().rposition(|c| *c == 0x0177_0740).unwrap();
        assert!(driven < first);
        first
    };
    let mut expected = Vec::new();
    for (speaker, words) in [
        (0x41, [[0xc, 0x1a], [0xf, 0x42], [0x10, 0x40], [2, 0]]),
        (0x46, [[0xc, 0x2a], [0xf, 0x46], [0x10, 0x44], [2, 0]]),
    ] {
        expected.extend([(5, 0x24), (4, speaker)]);
        for [register, value] in words {
            expected.extend([(5, 0x26), (4, register), (4, 0), (4, value), (4, 0xb020)]);
        }
    }
    assert_eq!(vendor(&model, first), expected);
}

#[test]
fn the_speakers_go_off_with_a_plug_in_and_back_on_without_it() {
    let mut fixture = Fixture::new();
    let model = yoga_model(false);
    let (mut controller, _, stream) = started(&model, &mut fixture);
    let look = |controller: &mut Host, present: bool| {
        model
            .borrow_mut()
            .pin_senses
            .insert(0x21, if present { 1 << 31 } else { 0 });
        advance(&model, 250_000);
        controller.follow_headphone_jack(stream);
    };
    // One look is not enough: a plug going in bounces.
    look(&mut controller, true);
    assert_eq!(pin(&model, 0x14), Some(0x40));
    look(&mut controller, false);
    look(&mut controller, true);
    assert_eq!(pin(&model, 0x14), Some(0x40));
    look(&mut controller, true);
    assert_eq!((pin(&model, 0x14), pin(&model, 0x17)), (Some(0), Some(0)));
    assert_eq!(pin(&model, 0x21), Some(0xc0));
    look(&mut controller, false);
    look(&mut controller, false);
    assert_eq!(
        (pin(&model, 0x14), pin(&model, 0x17)),
        (Some(0x40), Some(0x40))
    );
    // Between looks nothing is asked, nor for another stream's.
    let commands = model.borrow().commands.len();
    controller.follow_headphone_jack(stream);
    assert_eq!(model.borrow().commands.len(), commands);
}

#[test]
fn a_boot_with_headphones_in_starts_with_the_speakers_off() {
    let mut fixture = Fixture::new();
    let model = yoga_model(true);
    let (_controller, _, _) = started(&model, &mut fixture);
    assert_eq!((pin(&model, 0x14), pin(&model, 0x17)), (Some(0), Some(0)));
    assert_eq!(pin(&model, 0x21), Some(0xc0));
    // alc225_init's jack power-up.
    let m = model.borrow();
    assert_eq!(m.coefficients[&(0x57, 4)], 0xab04);
    assert_eq!(m.coefficients[&(0x20, 0x4a)], 0x23ff);
}

/// Another ALC287, this laptop's PCI subsystem's Legion among them, or this
/// subsystem with other widgets, is written nothing and keeps its standard
/// widgets.
#[test]
fn another_board_is_written_nothing() {
    for (subsystem, bass) in [(0x17aa_38b5, 0x1c), (0x17aa_391a, 0x1c), (YOGA, 0x20)] {
        let mut fixture = Fixture::new();
        let model = yoga_model(false);
        model.borrow_mut().subsystem = subsystem;
        model.borrow_mut().parameters.insert((0x17, 0x0c), bass);
        let mut controller = create(&model, &mut fixture, config()).unwrap();
        let graph = controller.enumerate_codec(0).unwrap();
        let start = model.borrow().commands.len();
        assert_eq!(
            controller.initialize_codec(&graph),
            Ok(CodecSetup::Alc287(subsystem))
        );
        assert_eq!(model.borrow().commands[start..], [0x001f_2000]);
        assert!(!controller.manages_yoga_codec(0));
        assert!(controller.enable_codec_outputs(&graph).is_ok());
        assert_eq!(model.borrow().commands.len(), start + 1);
    }
}

/// What the driver's owner does with a boot: set up, start an output, and
/// where a step failed give the profile up and start anew. The failure and
/// the codec setup of the second start with it.
fn boot(
    model: &Rc<RefCell<Model>>,
    fixture: &mut Fixture,
) -> (Host, Result<Option<YogaFailure>, Error>) {
    // As an AMD controller has it: a stream needs a discovery first.
    let mut controller = create(model, fixture, retry_config(60)).unwrap();
    let graph = controller.discover_codecs().unwrap().codecs.remove(0);
    let first = play(&mut controller, fixture, &graph);
    if first.is_ok() {
        return (controller, Ok(None));
    }
    let result = controller.drop_yoga_profile().and_then(|dropped| {
        let (failure, graphs) = dropped.expect("a step failed");
        assert_silent(model);
        play(&mut controller, fixture, &graphs[0]).map(|()| Some(failure))
    });
    (controller, result)
}

fn play(controller: &mut Host, fixture: &mut Fixture, graph: &CodecGraph) -> Result<(), Error> {
    let pin = match controller.initialize_codec(graph)? {
        CodecSetup::Yoga(_) => 0x14,
        CodecSetup::YogaFallback(_) => 0x17,
        other => panic!("{other}"),
    };
    let stream = controller.allocate_stream(
        Direction::Playback,
        stereo(),
        128,
        8,
        &mut fixture.allocator,
    )?;
    let route = graph.analog_route(Direction::Playback, pin, 2)?;
    let options = PinOptions::Playback {
        headphone: false,
        eapd: (pin == 0x14).then_some(true),
    };
    controller.configure_analog_route(graph, &route, stream, 0, options)?;
    controller.enable_codec_outputs(graph)?;
    controller.start_live_playback(stream)
}

fn assert_silent(model: &Rc<RefCell<Model>>) {
    let m = model.borrow();
    for node in [0x14, 0x17, 0x21] {
        assert_eq!(m.route_controls[&(node, 0xf07)], 0, "{node:#x}");
        for channel in [0, 1] {
            assert_eq!(m.amplifiers[&(node, true, 0, channel)], 0x80, "{node:#x}");
        }
    }
}

/// Each step failing, before and after it switched something on, leaves the
/// one older path playing within the same gain, and is not tried again.
#[test]
fn a_failed_step_falls_back_once_and_plays() {
    type Fault = fn(&mut Model);
    let faults: [(YogaStep, Fault); 4] = [
        // The jack pin's power-up is never answered.
        (YogaStep::Setup, |m| {
            m.drop_reply_command = Some(0x0217_0500)
        }),
        // The jack's converter cannot be selected.
        (YogaStep::Outputs, |m| {
            m.reject_route_control = Some(0xf01);
            m.reject_route_node = Some(0x21);
        }),
        // The last unmute is lost, the speakers' already done.
        (YogaStep::Outputs, |m| {
            m.drop_reply_command = Some(0x0213_b000);
        }),
        // The second amplifier's name is lost, the first already on.
        (YogaStep::Amplifiers, |m| {
            m.drop_reply_command = Some(0x0204_0046);
        }),
    ];
    for (step, fault) in faults {
        let mut fixture = Fixture::new();
        let model = yoga_model(false);
        fault(&mut model.borrow_mut());
        let (mut controller, result) = boot(&model, &mut fixture);
        let failure = result.unwrap().unwrap();
        assert_eq!(failure.step, step);
        assert_eq!(model.borrow().link_initializations, 2, "{step:?}");
        {
            let m = model.borrow();
            assert_eq!(m.route_controls[&(0x17, 0xf07)], 0x40);
            assert_eq!(m.route_controls[&(0x17, 0xf01)], 0);
            for (node, gain) in [(2, 0x42), (0x17, 0), (0x14, 0x80), (0x21, 0x80)] {
                for channel in [0, 1] {
                    assert_eq!(m.amplifiers[&(node, true, 0, channel)], gain, "{node:#x}");
                }
            }
            assert_eq!(m.route_controls[&(0x14, 0xf07)], 0);
            assert_eq!(m.route_controls[&(0x21, 0xf07)], 0);
            // Converter 2 was at no time above its limit.
            assert!(
                m.commands
                    .iter()
                    .filter(|c| (*c >> 16) & 0xfff == 0x023)
                    .all(|c| c & 0x7f <= 0x42)
            );
        }
        let commands = model.borrow().commands.len();
        assert!(matches!(controller.drop_yoga_profile(), Ok(None)));
        assert_eq!(model.borrow().commands.len(), commands);
    }
}

/// A codec that stops answering is asked twice more and then left, without
/// a reset; one that is gone after the reset is not looked for again.
#[test]
fn a_dead_codec_does_not_loop() {
    let mut fixture = Fixture::new();
    let model = yoga_model(false);
    let mut controller = create(&model, &mut fixture, retry_config(60)).unwrap();
    let graph = controller.discover_codecs().unwrap().codecs.remove(0);
    controller.initialize_codec(&graph).unwrap();
    model.borrow_mut().drop_reply = true;
    let stream = controller
        .allocate_stream(
            Direction::Playback,
            stereo(),
            128,
            8,
            &mut fixture.allocator,
        )
        .unwrap();
    let route = graph.analog_route(Direction::Playback, 0x14, 2).unwrap();
    let options = PinOptions::Playback {
        headphone: false,
        eapd: Some(true),
    };
    let lost = Error::Timeout(Phase::Verb);
    assert_eq!(
        controller.configure_analog_route(&graph, &route, stream, 0, options),
        Err(lost)
    );
    let commands = model.borrow().commands.len();
    assert!(matches!(controller.drop_yoga_profile(), Err(error) if error == lost));
    assert_eq!(model.borrow().commands.len(), commands + 2);
    assert!(matches!(controller.drop_yoga_profile(), Ok(None)));
    assert_eq!(model.borrow().commands.len(), commands + 2);
    assert_eq!(model.borrow().link_initializations, 1);

    // Gone from the link once it is reset.
    let mut fixture = Fixture::new();
    let model = yoga_model(false);
    model.borrow_mut().drop_reply_command = Some(0x0217_0500);
    let mut controller = create(&model, &mut fixture, retry_config(60)).unwrap();
    let graph = controller.discover_codecs().unwrap().codecs.remove(0);
    assert!(controller.initialize_codec(&graph).is_err());
    model.borrow_mut().advertised_codecs = 0;
    assert!(matches!(
        controller.drop_yoga_profile(),
        Err(Error::CodecAbsent)
    ));
    assert!(matches!(controller.drop_yoga_profile(), Ok(None)));
    assert_eq!(model.borrow().link_initializations, 2);
}

/// The limit is the dropped profile's alone: another board's ALC287 has its
/// converter at 0 dB as before.
#[test]
fn another_boards_gain_is_not_limited() {
    let mut fixture = Fixture::new();
    let model = yoga_model(false);
    model.borrow_mut().subsystem = 0x17aa_38b5;
    let mut controller = create(&model, &mut fixture, config()).unwrap();
    let graph = controller.enumerate_codec(0).unwrap();
    controller.initialize_codec(&graph).unwrap();
    let stream = controller
        .allocate_stream(
            Direction::Playback,
            stereo(),
            128,
            8,
            &mut fixture.allocator,
        )
        .unwrap();
    let route = graph.analog_route(Direction::Playback, 0x17, 2).unwrap();
    let options = PinOptions::Playback {
        headphone: false,
        eapd: None,
    };
    controller
        .configure_analog_route(&graph, &route, stream, 0, options)
        .unwrap();
    assert_eq!(model.borrow().amplifiers[&(2, true, 0, 0)], 0x57);
    assert!(matches!(controller.drop_yoga_profile(), Ok(None)));
}
