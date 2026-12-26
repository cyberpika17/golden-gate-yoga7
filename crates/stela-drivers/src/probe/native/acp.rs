//! The internal microphones of one laptop, the Lenovo 83JR, on its AMD
//! audio coprocessor (1022:15e2 revision 71). The function's ID says
//! nothing about a microphone and its firmware's word is wrong on some
//! boards, so only this board's function, subsystem and SMBIOS names are
//! admitted ([`candidate`]), and then only with what Linux asks of its ACPI
//! companion (`snd_amd_acp_find_config`, sound/soc/amd/acp-config.c;
//! `check_acp_pdm`, sound/soc/amd/acp/acp-pci.c): a child at `_ADR` 2 of
//! `acp-audio-device-type` 2, and a `_WOV` that is not zero.
use super::{Bridge, Error, Failure, NativeServices, ServiceError, companion, integer, keep_error};
use crate::{
    Clock,
    audio::{
        self,
        acp70::{
            self, Config, Controller, DmicChild, LEGACY_ONLY_DMIC, Ownership, SoundWireOwnership,
            WovObservation, feed::Feed, pci::NativeRegisters,
        },
    },
    bus::{
        dma::memory::{CacheAttribute, MemoryError, PageGeometry, PageSource, PinnedPages},
        mmio::owned::Mapping,
        pci::{Address, ConfigSpace, Function, power, regs, requester::preparation::Attachment},
    },
    firmware::smbios::{self, Observation, SystemIdentity},
    platform::acpi::{Handle, Session, Value},
};
use alloc::{boxed::Box, rc::Rc, string::String};

/// Whether the microphones are attached at all (`--microphone`), set before
/// the devices start. Clear, the function is left as any other without a
/// driver.
pub static ENABLED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The PCI words that name the function: ID, class with revision, and
/// subsystem.
const FUNCTION: [(u16, u32); 3] = [
    (0x00, 0x15e2_1022),
    (0x08, 0x0480_0071),
    (0x2c, 0x38c4_17aa),
];

/// The host's internal microphones, recording only while served as open.
pub struct Microphone {
    pub location: String,
    pub feed: Feed<'static, NativeRegisters, audio::Timing<Clock>>,
    /// The function's DMA domain, kept as long as its ring.
    _attachment: Attachment,
}

/// Whether `function` is this driver's one device, in its one laptop.
pub(in crate::probe) fn candidate<C: ConfigSpace>(
    function: &mut Function<C>,
    firmware: &'static dyn crate::firmware::Provider,
) -> bool {
    (function.vendor, function.device) == (0x1022, 0x15e2)
        && known_function(function.config())
        && smbios::load(firmware).is_ok_and(|snapshot| known_board(&snapshot.identity))
}

fn known_function<C: ConfigSpace + ?Sized>(config: &C) -> bool {
    FUNCTION
        .iter()
        .all(|&(offset, word)| config.read32(offset) == Ok(word))
}

fn known_board(board: &SystemIdentity<'_>) -> bool {
    matches!(board.system_vendor, Observation::Value(b"LENOVO"))
        && matches!(board.product_name, Observation::Value(b"83JR"))
}

/// What the function's ACPI companion says, as Linux reads it.
fn described(session: &Session, companion: Handle<'_>) -> Option<Config> {
    let path = companion.path().ok()?;
    let devices = session.all_devices().ok()?;
    let child = |address: u64| {
        devices.iter().copied().find(|device| {
            device
                .path()
                .is_ok_and(|own| own.rsplit_once('.').is_some_and(|(up, _)| up == path))
                && integer(*device, "_ADR") == Some(address)
        })
    };
    let kind = child(2).and_then(|dmic| dmic.property("acp-audio-device-type").ok()?);
    // The generic SoundWire child is listed on every such board; it holds
    // managers only with these properties (drivers/soundwire/amd_init.c).
    let soundwire = child(5).is_none_or(|manager| {
        ["mipi-sdw-manager-list", "mipi-sdw-master-count"]
            .iter()
            .all(|name| matches!(manager.property(name), Ok(None)))
    });
    Some(Config {
        ownership: Ownership::ExclusiveDirect,
        acp_config: match companion.property("acp-audio-config-flag") {
            Ok(Some(Value::Integer(flag))) => u32::try_from(flag).ok(),
            Ok(_) => Some(LEGACY_ONLY_DMIC),
            Err(_) => None,
        },
        child: match kind {
            Some(Value::Integer(audio_device_type)) => Some(DmicChild {
                address: 2,
                audio_device_type,
            }),
            _ => None,
        },
        wov: integer(companion, "_WOV")
            .map_or(WovObservation::EvaluatedFailure, WovObservation::Value),
        soundwire: if soundwire {
            SoundWireOwnership::EnumeratedAbsent
        } else {
            SoundWireOwnership::ActiveOrUnknown
        },
        // Linux sets no wider DMA mask for this driver.
        dma_address_bits: 32,
        // `pdm_gain`'s default.
        gain: 3,
    })
}

/// Pages the engine's 32-bit addresses reach.
struct Low(&'static dyn PageSource);
impl PageSource for Low {
    fn page_geometry(&self) -> Result<PageGeometry, MemoryError> {
        self.0.page_geometry()
    }
    fn allocate(
        &self,
        bytes: usize,
        alignment: usize,
        attribute: CacheAttribute,
    ) -> Result<PinnedPages, MemoryError> {
        self.0.allocate_below(bytes, alignment, attribute, 1 << 32)
    }
}

/// BAR0 before the driver's own provider can hold it.
struct Cold<'a>(&'a Mapping);
impl acp70::Registers for Cold<'_> {
    fn region_bytes(&self) -> usize {
        self.0.bytes().unwrap_or(0)
    }
    fn identity(&mut self) -> Result<acp70::Identity, acp70::Error> {
        Err(acp70::Error::PciAuthority)
    }
    fn set_bus_master(&mut self, _: bool) -> Result<(), acp70::Error> {
        Err(acp70::Error::PciAuthority)
    }
    fn read32(&mut self, offset: usize) -> u32 {
        self.0.read32(offset).unwrap_or(u32::MAX)
    }
    fn write32(&mut self, offset: usize, value: u32) {
        let _ = self.0.write32(offset, value);
    }
}

/// D0, memory decode on, INTx off: the feed is polled.
#[expect(
    clippy::result_large_err,
    reason = "The probe's shared error keeps the exact PCI cause, as the other attaches' do"
)]
fn enable<C: ConfigSpace>(
    function: &mut Function<C>,
    minimum: &dyn power::Timer,
) -> Result<(), Error> {
    function.power_up(minimum)?;
    let config = function.config();
    let command = config.read16(regs::COMMAND)?;
    if command == u16::MAX {
        return Err(Error::Acp(acp70::Error::PciAuthority));
    }
    config.write16(
        regs::COMMAND,
        command | regs::COMMAND_MEMORY | regs::COMMAND_INTX_DISABLE,
    )?;
    Ok(())
}

/// Attach the microphones at `address`, ready but not recording. The ACPI
/// conditions are asked before the function is touched.
///
/// # Safety
/// [`NativeServices`]' contract holds for `services`, and [`candidate`]
/// admitted the function.
#[expect(
    clippy::result_large_err,
    reason = "A failed attach hands back the owners that must outlive the device"
)]
pub(in crate::probe) unsafe fn attach(
    services: &dyn NativeServices,
    address: Address,
    bridges: &[Bridge],
    clock: Clock,
    minimum: Rc<dyn power::Timer>,
) -> Result<Microphone, Failure> {
    let refused = |error: acp70::Error| (Error::Acp(error), None);
    let config = services
        .acpi()
        .and_then(|session| described(session, companion(session, address, bridges)?))
        .ok_or_else(|| refused(acp70::Error::MicrophoneAbsent))?;
    acp70::admits_dmic_only(&config).map_err(refused)?;
    let mut requester = services
        .prepare_requester(address)
        .map_err(|error| (Error::Native(error), None))?;
    if let Err(error) = enable(requester.function_mut(), minimum.as_ref()) {
        return Err(keep_error(error, requester));
    }
    let bars = match requester.function_mut().bars() {
        Ok(bars) => bars,
        Err(error) => return Err(keep_error(error, requester)),
    };
    let mapping = match super::map(services, address, &bars, 0) {
        Ok(mapping) => mapping,
        Err(error) => return Err(keep_error(Error::Native(error), requester)),
    };
    let timer = audio::Timing::new(clock, minimum);
    // SAFETY: the mount parked the function with Bus Master clear, and the
    // preparation's seal keeps it so; it is in D0 and this BAR0 its own.
    if let Err(error) = unsafe { acp70::stop_inherited(&mut Cold(&mapping), &timer) } {
        return Err(keep_error(Error::Acp(error), (requester, mapping)));
    }
    // SAFETY: the whole block was reset just above with Bus Master clear,
    // and both PDM engines read back off; no Stela DMA, interrupt handler or
    // work exists for the function yet. The mount's cold grant retired its
    // firmware users, and INTx is disabled. The configuration, root and BAR
    // stay kept in the receipt, its failure or the device.
    let bound = match unsafe { requester.acknowledge_quiescence() }.finalize() {
        Ok(bound) => bound,
        Err(failure) => {
            let error = Error::Preparation(failure.error);
            return Err(keep_error(error, (failure, mapping)));
        }
    };
    let attachment = bound.attachment;
    let Some(bar) = bars[0] else {
        let error = Error::Native(ServiceError::Refused("missing memory BAR"));
        return Err(keep_error(error, (bound.requester, mapping, attachment)));
    };
    // SAFETY: `services` reserved and mapped this function's own BAR0; the
    // engines are stopped and no other owner reaches either.
    let registers = match unsafe { NativeRegisters::attach(bound.requester, mapping, bar) } {
        Ok(registers) => registers,
        Err(failure) => {
            let error = Error::Acp(failure.error);
            return Err(keep_error(error, (failure, attachment)));
        }
    };
    // SAFETY: this function's own registers and domain; `described` read its
    // companion, and the board is the one `candidate` names.
    let claimed =
        unsafe { Controller::claim_dmic_only(registers, timer, config, attachment.domain()) };
    let controller = match claimed {
        Ok(controller) => controller,
        Err(error) => return Err(keep_error(Error::Acp(error), attachment)),
    };
    let pages: &'static Low = Box::leak(Box::new(Low(services.pages())));
    match Feed::new(controller, pages) {
        Ok(feed) => Ok(Microphone {
            location: alloc::format!("{address}"),
            feed,
            _attachment: attachment,
        }),
        Err((error, controller)) => Err(keep_error(Error::Acp(error), (controller, attachment))),
    }
}

#[cfg(test)]
mod tests;
