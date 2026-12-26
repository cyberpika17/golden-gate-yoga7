//! The admission of the one laptop's microphones: its function, its board
//! and its ACPI description, each changed in turn.
use super::*;
use crate::{
    bus::pci::ConfigError,
    platform::acpi::{
        Mode,
        test_support::{
            TEST_SERIAL,
            aml::{buffer, device, integer, method, named, package_of, ret, scope, string},
            dsdt_fixture,
        },
    },
};
use alloc::{vec, vec::Vec};
extern crate std;

struct Words([u32; 64]);
impl ConfigSpace for Words {
    fn read32(&self, offset: u16) -> Result<u32, ConfigError> {
        Ok(self.0[usize::from(offset / 4)])
    }
    fn read8(&self, offset: u16) -> Result<u8, ConfigError> {
        Ok((self.read32(offset & !3)? >> (8 * (offset & 3))) as u8)
    }
    fn read16(&self, offset: u16) -> Result<u16, ConfigError> {
        Ok((self.read32(offset & !3)? >> (8 * (offset & 3))) as u16)
    }
    fn write8(&mut self, _: u16, _: u8) -> Result<(), ConfigError> {
        panic!("identifying a function writes nothing");
    }
    fn write16(&mut self, _: u16, _: u16) -> Result<(), ConfigError> {
        panic!("identifying a function writes nothing");
    }
    fn write32(&mut self, _: u16, _: u32) -> Result<(), ConfigError> {
        panic!("identifying a function writes nothing");
    }
}

fn function(change: Option<(usize, u32)>) -> Words {
    let mut words = [0; 64];
    for (offset, word) in FUNCTION {
        words[usize::from(offset / 4)] = word;
    }
    if let Some((index, word)) = change {
        words[index] = word;
    }
    Words(words)
}

#[test]
fn only_this_laptop_s_function_and_board_are_candidates() {
    assert!(known_function(&function(None)));
    for change in [
        (0, 0x15e3_1022),
        (2, 0x0480_0070),
        (2, 0x0480_0063),
        (2, 0x0403_0071),
        (11, 0x38c5_17aa),
        (11, 0x38c4_1043),
    ] {
        assert!(!known_function(&function(Some(change))), "{change:x?}");
    }
    let board = |vendor: &'static [u8], product: &'static [u8]| SystemIdentity {
        system_vendor: Observation::Value(vendor),
        product_name: Observation::Value(product),
        ..SystemIdentity::default()
    };
    assert!(known_board(&board(b"LENOVO", b"83JR")));
    assert!(!known_board(&board(b"LENOVO", b"83W5")));
    assert!(!known_board(&board(b"ASUS", b"83JR")));
    assert!(!known_board(&SystemIdentity::default()));
}

/// A `_DSD` of integer device properties.
fn properties(pairs: &[(&str, u64)]) -> Vec<u8> {
    const DEVICE_PROPERTIES: [u8; 16] = [
        0x14, 0xd8, 0xff, 0xda, 0xba, 0x6e, 0x8c, 0x4d, 0x8a, 0x91, 0xbc, 0x9b, 0xbf, 0x4a, 0xa3,
        0x01,
    ];
    let set: Vec<_> = pairs
        .iter()
        .map(|(name, value)| package_of(&[string(name), integer(*value)]))
        .collect();
    named(
        "_DSD",
        &package_of(&[buffer(&DEVICE_PROPERTIES), package_of(&set)]),
    )
}

/// The laptop's ACP device as its SSDT describes it, with what each case
/// changes.
struct Tables {
    wov: Option<u64>,
    kind: Option<u64>,
    flag: Option<u64>,
    managers: bool,
}

const LAPTOP: Tables = Tables {
    wov: Some(1),
    kind: Some(2),
    flag: None,
    managers: false,
};

fn read(tables: &Tables) -> Config {
    let _serial = TEST_SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut own = vec![("acp-audio-zsc-enable", 1)];
    own.extend(tables.flag.map(|flag| ("acp-audio-config-flag", flag)));
    let mut body = [named("_ADR", &integer(5)), properties(&own)].concat();
    if let Some(wov) = tables.wov {
        body.extend(method("_WOV", 0, &ret(&integer(wov))));
    }
    body.extend(device("HDA0", &named("_ADR", &integer(1))));
    if let Some(kind) = tables.kind {
        let dmic = [
            named("_ADR", &integer(2)),
            properties(&[("acp-audio-device-type", kind)]),
        ];
        body.extend(device("PDMC", &dmic.concat()));
    }
    let mut manager = named("_ADR", &integer(5));
    if tables.managers {
        manager.extend(properties(&[("mipi-sdw-manager-list", 1)]));
    }
    body.extend(device("SDWC", &manager));
    let services = dsdt_fixture(&scope("\\_SB_", &device("ACP_", &body)));
    // SAFETY: the serialized fixture hands its whole provider to this one
    // session, which outlives its handles.
    let session = unsafe { Session::start(services, Mode::InterpreterOnly) }.unwrap();
    let companion = session
        .all_devices()
        .unwrap()
        .into_iter()
        .find(|device| device.path().is_ok_and(|path| path.ends_with("ACP_")))
        .unwrap();
    described(&session, companion).unwrap()
}

#[test]
fn the_laptop_s_tables_describe_microphones() {
    let config = read(&LAPTOP);
    assert_eq!(
        config.child,
        Some(DmicChild {
            address: 2,
            audio_device_type: 2
        })
    );
    assert_eq!(config.wov, WovObservation::Value(1));
    assert_eq!(config.acp_config, Some(LEGACY_ONLY_DMIC));
    assert_eq!(config.soundwire, SoundWireOwnership::EnumeratedAbsent);
    acp70::admits_dmic_only(&config).unwrap();
}

#[test]
fn tables_that_deny_a_microphone_or_name_another_driver_are_refused() {
    for tables in [
        Tables {
            wov: Some(0),
            ..LAPTOP
        },
        Tables {
            kind: None,
            ..LAPTOP
        },
        Tables {
            kind: Some(1),
            ..LAPTOP
        },
        Tables {
            flag: Some(0),
            ..LAPTOP
        },
        Tables {
            flag: Some(2),
            ..LAPTOP
        },
        Tables {
            managers: true,
            ..LAPTOP
        },
    ] {
        assert!(acp70::admits_dmic_only(&read(&tables)).is_err());
    }
    // Without a `_WOV` Linux goes by the child alone.
    let config = read(&Tables {
        wov: None,
        ..LAPTOP
    });
    assert_eq!(config.wov, WovObservation::EvaluatedFailure);
    acp70::admits_dmic_only(&config).unwrap();
}
