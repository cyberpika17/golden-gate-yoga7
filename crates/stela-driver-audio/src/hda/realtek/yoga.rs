// SPDX-License-Identifier: GPL-2.0-only
//! The speakers and headphone jack of the Lenovo Yoga 7 2-in-1 14AKP10: an
//! ALC287 whose codec subsystem is 17aa:391c, and no other board.
//!
//! Adapted from Linux sound/hda/codecs/realtek/{alc269,realtek}.c at
//! a804c5742bff224d4cb4d25dd383554d598be32b (GPL-2.0-or-later):
//! `alc269_probe`'s ALC287 (`alc_fill_eapd_coef`, `alc225_init`),
//! `alc_auto_init_amp`, and what `alc269_fixup_tbl` names for this subsystem,
//! `ALC287_FIXUP_YOGA9_14IAP7_BASS_SPK_PIN` with its chained
//! `ALC287_FIXUP_YOGA9_14IAP7_BASS_SPK` verbs, the only amplifier values used
//! here. The PCI subsystem is not the key: 17aa:38b5 is also a Legion's, with
//! other amplifiers, which is why Linux matches the codec's.
//!
//! Both speaker pins (0x14 the speaker bar, 0x17 the bass) play converter 2
//! and the jack (0x21) converter 3, all on the one stream, as Linux's
//! `preferred_pairs` and multi-output PCM do. The speakers' pin controls go
//! to 0 while something is in the jack, as `do_automute` does.
//!
//! The converters are set below Linux's 0 dB, as the guest's own volume
//! starts at full, to the gains in this laptop's codec dump of 2026-12-12
//! under macOS 26 with VoodooHDA. That was heard playing through 0x17
//! (converter 2) and 0x21 (converter 3) only: 0x14 was off there, so the
//! dump is no evidence for its level, which has the bass pin's gain here
//! because the two share converter 2.
//!
//! A step that fails drops the profile for the boot, once: see
//! [`Controller::drop_yoga_profile`].
use super::{CoefficientChange, RealtekCommonReport, headphone::DepopControl};
use crate::{
    Direction, Error, Timer,
    hda::{AnalogRoute, CodecGraph, Controller, PinSense, Registers, StreamId, Verb},
};
use alloc::vec::Vec;

const ALC287: u32 = 0x10ec_0287;
const SUBSYSTEM: u32 = 0x17aa_391c;

const SPEAKER_BAR: u8 = 0x14;
const BASS: u8 = 0x17;
const HEADPHONE: u8 = 0x21;
const SPEAKER_CONVERTER: u8 = 2;
const HEADPHONE_CONVERTER: u8 = 3;
/// Every pin with the converter it plays.
const OUTPUTS: [(u8, u8); 3] = [
    (SPEAKER_BAR, SPEAKER_CONVERTER),
    (BASS, SPEAKER_CONVERTER),
    (HEADPHONE, HEADPHONE_CONVERTER),
];
/// The converters' amplifiers: 0x57 steps of 0.75 dB up to 0 dB.
const CONVERTER_AMPLIFIER: u32 = 0x0002_5757;
/// -15.75 dB and -5.25 dB, as that dump had them for 0x17 and 0x21.
const SPEAKER_GAIN: u8 = 0x42;
const HEADPHONE_GAIN: u8 = 0x50;
/// A pin's output amplifier: a mute and no gain.
const PIN_AMPLIFIER: u32 = 0x8000_0000;

const PIN_OUT: u32 = 1 << 4;
const PIN_HEADPHONE: u32 = 1 << 3;
const PIN_EAPD: u32 = 1 << 16;
const PIN_TRIGGER: u32 = 1 << 1;
const PIN_PRESENCE: u32 = 1 << 2;

/// `PIN_OUT` and `PIN_HP`, as pin widget controls.
const DRIVE: u8 = 0x40;
const DRIVE_HEADPHONE: u8 = 0xc0;

const VENDOR: u8 = 0x20;

/// Time between two looks at the jack while the stream runs, and how many
/// that agree switch the speakers.
const JACK_POLL_US: u64 = 250_000;
const JACK_LOOKS: u8 = 2;

/// `ALC287_FIXUP_YOGA9_14IAP7_BASS_SPK`, in its order: coefficient 0x24
/// names a speaker's amplifier, then each command goes to 0x26 and the
/// three after it, the codec moving its index on after each write.
const AMPLIFIERS: [(u16, [[u16; 4]; 4]); 2] = [
    (
        0x41, // enable left speaker
        [
            [0x0c, 0, 0x1a, 0xb020],
            [0x0f, 0, 0x42, 0xb020],
            [0x10, 0, 0x40, 0xb020],
            [0x02, 0, 0x00, 0xb020],
        ],
    ),
    (
        0x46, // enable right speaker
        [
            [0x0c, 0, 0x2a, 0xb020],
            [0x0f, 0, 0x46, 0xb020],
            [0x10, 0, 0x44, 0xb020],
            [0x02, 0, 0x00, 0xb020],
        ],
    ),
];

/// What the bind-time initialization applied, before any route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RealtekYogaReport {
    pub common: RealtekCommonReport,
    pub headphone_sense: PinSense,
}

impl RealtekYogaReport {
    /// The pin the output is named by; the bass pin and the jack go with it.
    pub const SPEAKER_PIN: u8 = SPEAKER_BAR;
    pub const HEADPHONE_PIN: u8 = HEADPHONE;
    /// The one pin the board plays without the profile.
    pub const BASS_PIN: u8 = BASS;
}

/// The steps of the profile, any of which can fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YogaStep {
    /// The codec's own initialization, as it binds.
    Setup,
    /// The converters, pins and pin amplifiers put on the stream.
    Outputs,
    /// The speaker amplifiers' commands.
    Amplifiers,
}

/// The step that failed, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YogaFailure {
    pub step: YogaStep,
    pub error: Error,
    /// The codec's address.
    pub codec: u8,
}

impl core::fmt::Display for YogaFailure {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "the Yoga 7 14AKP10 sound set-up failed at {} ({:?}); the older path is used, speaker \
             pin 0x17 alone",
            match self.step {
                YogaStep::Setup => "the codec initialization",
                YogaStep::Outputs => "the speaker and headphone routing",
                YogaStep::Amplifiers => "the speaker amplifier commands",
            },
            self.error
        )
    }
}

/// Kept across controller resets, unlike [`State`].
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::hda) struct Fallback {
    /// The first step that failed.
    failed: Option<YogaFailure>,
    /// The profile was given up for it; never cleared.
    dropped: bool,
}

/// The bound codec, for the controller's generation.
#[derive(Clone, Copy, Debug)]
pub(in crate::hda) struct State {
    codec: u8,
    /// The stream playing its outputs, once routed.
    stream: Option<StreamId>,
    /// Whether the speakers are off for the jack.
    plugged: bool,
    /// Looks in a row that found the other state.
    differing: u8,
    looked: u64,
    /// The jack's reads failed: left as it is, the sound going on.
    abandoned: bool,
}

/// The widgets the board's profile was written for, so a codec that
/// describes itself otherwise keeps its standard widgets.
fn topology(graph: &CodecGraph) -> bool {
    let converters = [SPEAKER_CONVERTER, HEADPHONE_CONVERTER]
        .into_iter()
        .all(|node| {
            graph
                .widget(node)
                .is_some_and(|widget| widget.output_amplifier == Some(CONVERTER_AMPLIFIER))
        });
    converters
        && OUTPUTS.into_iter().all(|(pin, converter)| {
            let needed = PIN_OUT
                | match pin {
                    SPEAKER_BAR => PIN_EAPD,
                    HEADPHONE => PIN_EAPD | PIN_HEADPHONE | PIN_PRESENCE,
                    _ => 0,
                };
            graph.widget(pin).is_some_and(|widget| {
                widget.output_amplifier == Some(PIN_AMPLIFIER)
                    && widget.pin_capabilities.is_some_and(|caps| {
                        caps != u32::MAX && caps & needed == needed && caps & PIN_TRIGGER == 0
                    })
                    && widget.connections.contains(&converter)
                    && graph
                        .analog_route(Direction::Playback, pin, converter)
                        .is_ok_and(|route| route.nodes() == [pin, converter])
            })
        })
}

impl<R: Registers, T: Timer> Controller<R, T> {
    /// An ALC287's codec subsystem, as its function group answers it, and
    /// whether that and its widgets are this board's. `None` for any other
    /// codec, which is asked nothing.
    pub(in crate::hda) fn alc287_board(&mut self, graph: &CodecGraph) -> Option<(u32, bool)> {
        if graph.vendor_id != ALC287 {
            return None;
        }
        let verb = Verb::short(graph.address, 1, 0xf20, 0).ok()?;
        let subsystem = self.verb(verb).ok()?;
        Some((subsystem, subsystem == SUBSYSTEM && topology(graph)))
    }

    /// Keep the first step of the profile that failed.
    pub(in crate::hda) fn note_yoga<V>(
        &mut self,
        codec: u8,
        step: YogaStep,
        result: Result<V, Error>,
    ) -> Result<V, Error> {
        if let Err(error) = result {
            self.yoga_fallback
                .failed
                .get_or_insert(YogaFailure { step, error, codec });
        }
        result
    }

    /// Why this codec, a Yoga's, is on its standard widgets.
    pub(in crate::hda) fn dropped_yoga(&self, graph: &CodecGraph) -> Option<YogaFailure> {
        self.yoga_fallback.failed.filter(|failure| {
            self.yoga_fallback.dropped
                && graph.vendor_id == ALC287
                && failure.codec == graph.address
        })
    }

    /// The most a converter of that codec is given by a standard route.
    pub(in crate::hda) fn dropped_yoga_gain(&self, codec: u8, node: u8) -> Option<u8> {
        self.yoga_fallback
            .failed
            .filter(|failure| self.yoga_fallback.dropped && failure.codec == codec)?;
        match node {
            SPEAKER_CONVERTER => Some(SPEAKER_GAIN),
            HEADPHONE_CONVERTER => Some(HEADPHONE_GAIN),
            _ => None,
        }
    }

    /// Mute every output pin and turn its driver off, each as far as the
    /// codec takes it: whether every pin is silent by one or the other.
    fn silence_yoga(&mut self, codec: u8) -> bool {
        let mut silent = true;
        for (pin, _) in OUTPUTS {
            let muted = self.yoga_amplifier(codec, pin, 0x80).is_ok();
            let off = self.route_control(codec, pin, 0x707, 0xf07, 0).is_ok();
            silent &= muted || off;
        }
        silent
    }

    /// After a step of the Yoga's profile failed, give the profile up for the
    /// boot: silence its outputs, reset the controller and its codecs
    /// ([`Self::reinitialize`]), silence them again before anything is routed
    /// and return the codecs, enumerated once anew. The caller sets those up
    /// and starts an output as for any codec; this one now has its standard
    /// widgets ([`super::super::CodecSetup::YogaFallback`]) with its gains
    /// still limited.
    ///
    /// `Ok(None)`, with nothing touched, unless a step failed, and on every
    /// call after the first. An error where the codec no longer answers or
    /// cannot be silenced: there is no output then and no other attempt.
    pub fn drop_yoga_profile(&mut self) -> Result<Option<(YogaFailure, Vec<CodecGraph>)>, Error> {
        let Some(failure) = self.yoga_fallback.failed else {
            return Ok(None);
        };
        if self.yoga_fallback.dropped {
            return Ok(None);
        }
        self.yoga_fallback.dropped = true;
        self.minimum_guard()?;
        // With the command transport itself lost only the reset is left.
        if !self.command_poisoned {
            // Twice: a first lost answer can also be the rings' (the next is
            // asked without them).
            let vendor = Verb::short(failure.codec, 0, 0xf00, 0)?;
            if !(0..2).any(|_| self.verb(vendor) == Ok(ALC287)) {
                return Err(failure.error);
            }
            self.silence_yoga(failure.codec);
        }
        self.reinitialize()?;
        let mut graphs = Vec::new();
        for address in 0..15 {
            if self.codec_mask & (1 << address) == 0 {
                continue;
            }
            match self.enumerate_codec(address) {
                Ok(graph) => graphs.push(graph),
                Err(error) if address == failure.codec || self.command_poisoned => {
                    return Err(error);
                }
                Err(_) => {}
            }
        }
        if !graphs
            .iter()
            .any(|graph| graph.address == failure.codec && graph.vendor_id == ALC287)
        {
            return Err(Error::CodecAbsent);
        }
        // The link reset need not have reset the codec's own controls.
        if !self.silence_yoga(failure.codec) {
            self.routing_failed = true;
            return Err(Error::RouteRejected);
        }
        self.discovery_ready = true;
        Ok(Some((failure, graphs)))
    }

    pub(in crate::hda) fn manages_yoga_codec(&self, codec: u8) -> bool {
        self.yoga.is_some_and(|state| state.codec == codec)
    }

    /// Linux's probe and init of this codec before its paths are set up:
    /// `alc_fill_eapd_coef`, then `alc225_init`. Its second jack pin, 0x16,
    /// is no pin on this silicon and is not sensed.
    pub(in crate::hda) fn initialize_yoga_codec(
        &mut self,
        graph: &CodecGraph,
    ) -> Result<RealtekYogaReport, Error> {
        self.minimum_guard()?;
        self.realtek_common_guard(graph)?;
        if self.yoga.is_some() || !topology(graph) {
            return Err(Error::UnsupportedTopology);
        }
        let (codec_id, revision_id, subsystem_id, vendor_power) =
            self.realtek_common_identity(graph)?;
        // alc269_probe's ALC5505 DSP hook replaces alc225_init.
        if (codec_id, subsystem_id) != (ALC287, SUBSYSTEM)
            || self.realtek_parameter(graph.address, 0x51, 0)? != 0
        {
            return Err(Error::UnsupportedTopology);
        }
        let result = (|| {
            self.power_d0(graph.address, 1)?;
            if vendor_power {
                self.power_d0(graph.address, VENDOR)?;
            }
            for node in [
                SPEAKER_CONVERTER,
                HEADPHONE_CONVERTER,
                SPEAKER_BAR,
                BASS,
                HEADPHONE,
            ] {
                if graph
                    .widget(node)
                    .is_some_and(|widget| widget.power_states.is_some())
                {
                    self.power_d0(graph.address, node)?;
                }
            }
            let mut coefficients: Vec<CoefficientChange> = Vec::new();
            coefficients.push(self.clear_coefficient_bits(graph.address, 0x10, 1 << 9)?);
            let previous = self.read_coefficient(graph.address, 0x08)?;
            coefficients.push(self.write_coefficient_observed(
                graph.address,
                0x08,
                previous,
                0x4ab7,
            )?);
            self.delay(30_000)?;
            let headphone_sense = self.poll_pin_sense_policy(graph, HEADPHONE, false)?;
            if headphone_sense.present {
                self.delay(2_000)?;
                self.depop_control(graph.address, DepopControl::HeadphonePower, 1)?;
                self.route_control(graph.address, HEADPHONE, 0x707, 0xf07, DRIVE)?;
                self.delay(75_000)?;
                self.headphone_unmute_zero(graph.address, HEADPHONE)?;
                self.delay(75_000)?;
                coefficients.push(self.clear_coefficient_bits(graph.address, 0x4a, 3 << 10)?);
                self.depop_control(graph.address, DepopControl::HeadphonePower, 4)?;
            }
            Ok(RealtekYogaReport {
                common: RealtekCommonReport {
                    codec_id,
                    revision_id,
                    subsystem_id,
                    coefficients,
                },
                headphone_sense,
            })
        })();
        match &result {
            Ok(report) => {
                self.yoga = Some(State {
                    codec: graph.address,
                    stream: None,
                    plugged: report.headphone_sense.present,
                    differing: 0,
                    looked: self.timer.now_us(),
                    abandoned: false,
                });
            }
            Err(_) => self.routing_failed = true,
        }
        result
    }

    fn yoga_amplifier(&mut self, codec: u8, node: u8, value: u8) -> Result<(), Error> {
        self.verb(Verb::long(codec, node, 3, 0xb000 | u16::from(value))?)?;
        for channel in [0xa000, 0x8000] {
            if self.verb(Verb::long(codec, node, 11, channel)?)? != u32::from(value) {
                return Err(Error::RouteRejected);
            }
        }
        Ok(())
    }

    fn yoga_speakers(&mut self, codec: u8, on: bool) -> Result<(), Error> {
        for pin in [SPEAKER_BAR, BASS] {
            self.route_control(codec, pin, 0x707, 0xf07, if on { DRIVE } else { 0 })?;
        }
        Ok(())
    }

    /// Put stopped stream `id` on both speakers and the jack. A failure
    /// after the first write refuses routes until the controller is reset.
    pub(in crate::hda) fn configure_yoga_outputs(
        &mut self,
        graph: &CodecGraph,
        id: StreamId,
    ) -> Result<(), Error> {
        self.vendor_codec_guard(graph)?;
        self.require_routing_stopped()?;
        let codec = graph.address;
        let state = self
            .yoga
            .filter(|state| state.codec == codec && state.stream.is_none())
            .ok_or(Error::RouteInUse)?;
        if !topology(graph) {
            return Err(Error::UnsupportedTopology);
        }
        // Two channels from the first: both pairs play the same stereo.
        if self.stream_format(id)?.channels != 2 {
            return Err(Error::InvalidFormat);
        }
        let routes = OUTPUTS
            .into_iter()
            .map(|(pin, converter)| graph.analog_route(Direction::Playback, pin, converter))
            .collect::<Result<Vec<AnalogRoute>, Error>>()?;
        for converter in [SPEAKER_CONVERTER, HEADPHONE_CONVERTER] {
            self.validate_converter(graph, converter, id, 0)?;
        }
        if self
            .routes
            .iter()
            .any(|(owner, route)| *owner == id || route.codec_address() == codec)
            || self
                .converter_bindings
                .iter()
                .any(|binding| binding.stream == id || binding.codec == codec)
            || self
                .codec_controls
                .iter()
                .any(|(_, used, _)| *used == codec)
        {
            return Err(Error::RouteInUse);
        }
        let result = (|| {
            // Silent before anything is switched.
            for (pin, _) in OUTPUTS {
                self.yoga_amplifier(codec, pin, 0x80)?;
            }
            for (converter, gain) in [
                (SPEAKER_CONVERTER, SPEAKER_GAIN),
                (HEADPHONE_CONVERTER, HEADPHONE_GAIN),
            ] {
                self.yoga_amplifier(codec, converter, gain)?;
            }
            for (pin, converter) in OUTPUTS {
                let connections = &graph
                    .widget(pin)
                    .ok_or(Error::InvalidCodecGraph)?
                    .connections;
                if connections.len() > 1 {
                    let index = connections
                        .iter()
                        .position(|node| *node == converter)
                        .and_then(|index| u8::try_from(index).ok())
                        .ok_or(Error::InvalidCodecGraph)?;
                    self.route_control(codec, pin, 0x701, 0xf01, index)?;
                }
            }
            for converter in [SPEAKER_CONVERTER, HEADPHONE_CONVERTER] {
                self.bind_converter(graph, converter, id, 0)?;
            }
            self.route_control(codec, HEADPHONE, 0x707, 0xf07, DRIVE_HEADPHONE)?;
            self.yoga_speakers(codec, !state.plugged)?;
            // alc_auto_setup_eapd's one pin here that has EAPD; the jack's
            // is on as the codec powers up and was so on this laptop.
            for pin in [SPEAKER_BAR, HEADPHONE] {
                self.route_control(codec, pin, 0x70c, 0xf0c, 2)?;
            }
            for (pin, _) in OUTPUTS {
                self.yoga_amplifier(codec, pin, 0)?;
            }
            Ok(())
        })();
        if result.is_err() {
            self.routing_failed = true;
            return result;
        }
        for route in routes {
            self.routes.push((id, route));
        }
        if let Some(state) = &mut self.yoga {
            state.stream = Some(id);
        }
        Ok(())
    }

    /// The board's amplifier commands, after its paths and EAPD as
    /// `alc_init` applies them (`snd_hda_apply_verbs`) and, like there, not
    /// read back: the values go to the amplifiers, not to coefficients.
    pub(in crate::hda) fn enable_yoga_amplifiers(&mut self, codec: u8) -> Result<(), Error> {
        self.minimum_guard()?;
        if self.routing_failed || self.yoga.is_none_or(|state| state.stream.is_none()) {
            return Err(Error::NeedsReset);
        }
        let result = (|| {
            for (speaker, commands) in AMPLIFIERS {
                self.verb(Verb::long(codec, VENDOR, 5, 0x24)?)?;
                self.verb(Verb::long(codec, VENDOR, 4, speaker)?)?;
                for command in commands {
                    self.verb(Verb::long(codec, VENDOR, 5, 0x26)?)?;
                    for value in command {
                        self.verb(Verb::long(codec, VENDOR, 4, value)?)?;
                    }
                }
            }
            Ok(())
        })();
        if result.is_err() {
            self.routing_failed = true;
        }
        result
    }

    /// While the board's stream `id` runs, look at its jack now and then and
    /// turn the speakers off or on with it. Nothing on any other codec. A
    /// jack that stops answering is left as it is: the sound goes on.
    pub fn follow_headphone_jack(&mut self, id: StreamId) {
        let now = self.timer.now_us();
        let Some(mut state) = self.yoga else {
            return;
        };
        if state.stream != Some(id)
            || state.abandoned
            || now.wrapping_sub(state.looked) < JACK_POLL_US
        {
            return;
        }
        state.looked = now;
        let result = (|| {
            let raw = self.verb(Verb::short(state.codec, HEADPHONE, 0xf09, 0)?)?;
            if raw == u32::MAX {
                return Err(Error::RouteRejected);
            }
            let plugged = raw & (1 << 31) != 0;
            if plugged == state.plugged {
                state.differing = 0;
                return Ok(());
            }
            state.differing += 1;
            if state.differing >= JACK_LOOKS {
                self.yoga_speakers(state.codec, !plugged)?;
                state.plugged = plugged;
                state.differing = 0;
            }
            Ok(())
        })();
        state.abandoned = result.is_err();
        self.yoga = Some(state);
    }
}
