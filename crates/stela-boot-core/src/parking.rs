//! The processors that run no guest PE. Each is started once into a small
//! idle loop of its own (`native_smp::executor::park`) instead of staying in
//! INIT's wait-for-SIPI state for the whole boot: there CR4.MCE is clear, and
//! a broadcast machine check that finds CR4.MCE clear on any processor shuts
//! the PC down with no record. Linux boots every logical CPU at least once
//! for the same reason (`kernel/cpu.c`). A parked processor keeps the
//! firmware's microcode, runs with interrupts masked and does no host
//! service: it wakes only for NMI, SMI, INIT or a machine check, which stops
//! the boot with the engine's fatal report.

use alloc::vec::Vec;
use core::fmt;

/// How a parked processor waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Idle {
    /// MWAIT with this hint and no interrupt break, so only NMI, SMI, INIT
    /// and machine checks end it.
    Mwait { hint: u32 },
    /// HLT with interrupts masked.
    Halt,
    /// A read of this port with interrupts masked: the deepest state the
    /// firmware's `_CST` declares by System I/O, which idles an AMD core
    /// whose other processor idles as deep.
    IoPort { port: u16 },
}

/// The CPUID values [`idle`] reads, from the parked processor itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IdleCpuid {
    /// "GenuineIntel".
    pub intel: bool,
    pub max_leaf: u32,
    pub leaf1_ecx: u32,
    pub leaf1_edx: u32,
    pub leaf5_ecx: u32,
    pub leaf5_edx: u32,
}

/// CPUID.01H:ECX[3], MONITOR/MWAIT.
const MWAIT: u32 = 1 << 3;
/// CPUID.01H:EDX[19], CLFLUSH.
const CLFLUSH: u32 = 1 << 19;
/// CPUID.05H:ECX[0], the MWAIT extensions that enumerate sub-states.
const EXTENSIONS: u32 = 1;

/// The deepest wait the processor's CPUID offers, as Linux's
/// `mwait_play_dead` chooses it for an offline CPU: on Intel with MONITOR,
/// MWAIT, CLFLUSH and leaf 5, the deepest C-state with a sub-state in leaf
/// 5 EDX and its deepest sub-state; C1 where leaf 5 enumerates none. AMD
/// processors take MWAIT to C1 alone and halt, as Linux's offline AMD CPUs
/// do; so does any processor without MWAIT or without a C1 or deeper
/// sub-state enumerated.
pub fn idle(cpu: IdleCpuid) -> Idle {
    if !cpu.intel || cpu.leaf1_ecx & MWAIT == 0 || cpu.leaf1_edx & CLFLUSH == 0 || cpu.max_leaf < 5
    {
        return Idle::Halt;
    }
    if cpu.leaf5_ecx & EXTENSIONS == 0 {
        return Idle::Mwait { hint: 0 };
    }
    // EDX holds four bits of sub-state count per C-state, C0 first; state
    // `n` here is C(n+1), whose hint is `n << 4`.
    let deepest = (0..7u32)
        .rev()
        .map(|state| (state, (cpu.leaf5_edx >> (4 * (state + 1))) & 0xf))
        .find(|&(_, substates)| substates != 0);
    match deepest {
        Some((state, substates)) => Idle::Mwait {
            hint: state << 4 | (substates - 1),
        },
        None => Idle::Halt,
    }
}

/// [`idle`], but `port` in place of HLT where the firmware declares a
/// System I/O state and the boot admits it. A processor whose CPUID offers
/// an MWAIT keeps that.
pub fn idle_by(cpu: IdleCpuid, port: Option<u16>) -> Idle {
    match (idle(cpu), port) {
        (Idle::Halt, Some(port)) => Idle::IoPort { port },
        (idle, _) => idle,
    }
}

/// Whether a processor that waits in `parked` since before the firmware's
/// AML is started once more to wait at `port`: only one that halts, as its
/// `_CST` was not read then.
pub fn deepens(parked: Idle, port: Option<u16>) -> bool {
    parked == Idle::Halt && port.is_some()
}

/// Stops a parked processor's port reads from becoming a loop at full speed:
/// a read that enters no idle state (a port the processor does not take, or
/// an interrupt held pending while masked) returns at once, each time.
#[derive(Clone, Copy, Debug)]
pub struct SpinGuard {
    /// A read shorter than this many TSC ticks did not idle.
    short: u64,
    in_a_row: u32,
}

/// The shortest wait that counts as idling, and the shorter ones in a row
/// after which a processor halts for good: under a millisecond of reads. An
/// SMI or NMI ends one wait, never this many at such a rate.
const SHORT_WAIT_US: u64 = 50;
const SHORT_WAITS: u32 = 16;

impl SpinGuard {
    pub fn new(tsc_hz: u64) -> Self {
        Self {
            short: (tsc_hz / 1_000_000 * SHORT_WAIT_US).max(1),
            in_a_row: 0,
        }
    }

    /// Count a read that took `ticks`: whether the processor halts from now
    /// on.
    pub fn returned(&mut self, ticks: u64) -> bool {
        self.in_a_row = match ticks < self.short {
            true => self.in_a_row + 1,
            false => 0,
        };
        self.in_a_row >= SHORT_WAITS
    }
}

impl Idle {
    /// The word a parked processor publishes its wait in ([`Self::decode`]).
    pub fn encode(self) -> u32 {
        match self {
            Self::Mwait { hint } => hint & 0xff,
            Self::Halt => HALT,
            Self::IoPort { port } => IO_PORT | u32::from(port),
        }
    }

    /// The wait [`Self::encode`] published; `None` before one was.
    pub fn decode(word: u32) -> Option<Self> {
        match word {
            HALT => Some(Self::Halt),
            UNPUBLISHED => None,
            word if word & IO_PORT != 0 => Some(Self::IoPort { port: word as u16 }),
            hint => Some(Self::Mwait { hint: hint & 0xff }),
        }
    }
}

const HALT: u32 = 0x100;
/// Above any port and any other word but [`UNPUBLISHED`].
const IO_PORT: u32 = 1 << 16;
/// The word before a processor publishes its wait.
pub const UNPUBLISHED: u32 = u32::MAX;

/// Why processors that run no PE stay in wait-for-SIPI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// The boot runs on one core and took no startup page below 1 MiB.
    NoStartupPage,
    /// A PE's processor did not start: the startup page may still be read
    /// by it, so no other processor starts from it.
    StartupFailed,
    /// A parked processor did not reach its idle loop in time, or faulted
    /// on the way: the processors after it stay in wait-for-SIPI.
    ParkFailed { apic: u64 },
}

/// What the parking did, for its log line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Census {
    /// Enabled processors that run no PE, the boot processor excepted.
    pub unused: usize,
    pub mwait: usize,
    pub halted: usize,
    /// Those that wait in a System I/O state.
    pub io: usize,
    /// The deepest MWAIT hint a parked processor took.
    pub deepest: Option<u32>,
    /// Processors whose APIC ID the boot processor cannot address.
    pub unreachable: usize,
    pub left: Option<Left>,
}

impl Census {
    /// Count a processor that reached its idle loop with `idle`.
    pub fn parked(&mut self, idle: Idle) {
        match idle {
            Idle::Mwait { hint } => {
                self.mwait += 1;
                self.deepest = Some(self.deepest.map_or(hint, |deepest| deepest.max(hint)));
            }
            Idle::Halt => self.halted += 1,
            Idle::IoPort { .. } => self.io += 1,
        }
    }

    /// The processors that reached their idle loop.
    pub fn idling(&self) -> usize {
        self.mwait + self.halted + self.io
    }

    /// The processors that stay in wait-for-SIPI.
    pub fn waiting(&self) -> usize {
        self.unused - self.idling()
    }
}

impl fmt::Display for Census {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "NATIVE PARKED {} of {} unused processors with CR4.MCE set: mwait={}",
            self.idling(),
            self.unused,
            self.mwait,
        )?;
        if let Some(hint) = self.deepest {
            write!(f, " deepest_hint={hint:#x}")?;
        }
        if self.io != 0 {
            write!(f, " io={}", self.io)?;
        }
        write!(f, " hlt={} wait_for_sipi={}", self.halted, self.waiting())?;
        if self.unreachable != 0 {
            write!(f, " unreachable={}", self.unreachable)?;
        }
        match self.left {
            None => Ok(()),
            Some(Left::NoStartupPage) => f.write_str(" (no startup page: one-core boot)"),
            Some(Left::StartupFailed) => f.write_str(" (a PE's processor did not start)"),
            Some(Left::ParkFailed { apic }) => {
                write!(f, " (processor {apic:#x} did not reach its idle loop)")
            }
        }
    }
}

/// What the processors parked before the firmware's AML run on (a stack and
/// descriptor tables each), by their index in the processor capture: kept
/// while each may still run there, given back once it runs on its own.
pub struct Early<T> {
    kept: Vec<Option<T>>,
}

impl<T> Early<T> {
    pub fn new(processors: usize) -> Self {
        Self {
            kept: (0..processors).map(|_| None).collect(),
        }
    }

    /// Processor `index` reached its idle loop on `resources`.
    pub fn parked(&mut self, index: usize, resources: T) {
        if let Some(slot) = self.kept.get_mut(index) {
            *slot = Some(resources);
        }
    }

    /// Processor `index` took INIT and SIPI since and reported ready on a
    /// stack and descriptors of its own: what it parked on, now unused.
    pub fn started(&mut self, index: usize) -> Option<T> {
        self.kept.get_mut(index)?.take()
    }
}

/// A processor that neither parked before the firmware's AML nor took INIT
/// then: it may still read the startup page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holder {
    pub apic: u32,
    pub firmware_cpu: u32,
}

/// The startup page when the PEs' processors start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// No processor may still read it.
    Free,
    /// Its holder took INIT at the second try, and reads nothing.
    Released(Holder),
    /// Its holder did not take INIT twice: no processor starts from the page,
    /// and the boot goes on with the boot processor alone.
    Held(Holder),
}

/// The startup's answer to a held page: INIT its holder once more (`init`,
/// true when delivered). The boot never stops for it.
pub fn release(holder: Option<Holder>, init: impl FnOnce(u32) -> bool) -> Page {
    match holder {
        None => Page::Free,
        Some(holder) if init(holder.apic) => Page::Released(holder),
        Some(holder) => Page::Held(holder),
    }
}

impl Page {
    /// Whether processors may start from the page.
    pub fn usable(self) -> bool {
        !matches!(self, Self::Held(_))
    }
}

impl fmt::Display for Page {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Free => f.write_str("NATIVE STARTUP PAGE free"),
            Self::Released(Holder { apic, firmware_cpu }) => write!(
                f,
                "NATIVE STARTUP PAGE free: processor apic={apic:#x} firmware_cpu={firmware_cpu}, \
                 which neither parked before the firmware's AML nor took INIT then, took INIT \
                 now"
            ),
            Self::Held(Holder { apic, firmware_cpu }) => write!(
                f,
                "NATIVE STARTUP PAGE held: processor apic={apic:#x} firmware_cpu={firmware_cpu} \
                 neither parked before the firmware's AML nor took INIT, twice, and may still \
                 read the page: no other processor starts from it, and macOS runs on the boot \
                 processor alone"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;

    #[test]
    fn a_processor_parked_early_gives_its_resources_back_once_it_runs_a_pe() {
        let mut early = Early::new(4);
        early.parked(1, "stack 1");
        early.parked(3, "stack 3");
        // Processor 1 runs a PE now; 2 never parked early (it stays on what
        // it holds); 3 stays parked and keeps its stack.
        assert_eq!(early.started(1), Some("stack 1"));
        assert_eq!(early.started(1), None, "given back once");
        assert_eq!(early.started(2), None);
        assert_eq!(early.started(9), None);
        assert_eq!(early.kept[3], Some("stack 3"));
    }

    #[test]
    fn a_held_startup_page_leaves_the_boot_processor_alone_and_never_stops_the_boot() {
        let holder = Holder {
            apic: 0x0c,
            firmware_cpu: 6,
        };
        let mut sent = None;
        let page = release(Some(holder), |apic| {
            sent = Some(apic);
            false
        });
        assert_eq!((page, sent), (Page::Held(holder), Some(0x0c)));
        assert!(!page.usable());
        assert_eq!(
            format!("{page}"),
            "NATIVE STARTUP PAGE held: processor apic=0xc firmware_cpu=6 neither parked before \
             the firmware's AML nor took INIT, twice, and may still read the page: no other \
             processor starts from it, and macOS runs on the boot processor alone"
        );
        // INIT delivered at the second try: the page is the startup's again.
        let page = release(Some(holder), |_| true);
        assert_eq!(page, Page::Released(holder));
        assert!(page.usable());
        assert!(format!("{page}").contains("apic=0xc firmware_cpu=6"));
        // No holder: no INIT.
        assert_eq!(release(None, |_| unreachable!()), Page::Free);
    }

    fn intel(leaf5_ecx: u32, leaf5_edx: u32) -> IdleCpuid {
        IdleCpuid {
            intel: true,
            max_leaf: 0x20,
            leaf1_ecx: MWAIT,
            leaf1_edx: CLFLUSH,
            leaf5_ecx,
            leaf5_edx,
        }
    }

    #[test]
    fn intel_waits_in_its_deepest_enumerated_substate() {
        // C1 and C3 with two sub-states each: C3's second.
        assert_eq!(idle(intel(3, 0x0000_2020)), Idle::Mwait { hint: 0x21 });
        // C1 to C7 enumerated: the C7 entry (index 6) wins.
        assert_eq!(idle(intel(3, 0x1111_1110)), Idle::Mwait { hint: 0x60 });
        // Only C1, one sub-state.
        assert_eq!(idle(intel(3, 0x10)), Idle::Mwait { hint: 0 });
    }

    #[test]
    fn intel_without_substates_waits_in_c1_or_halts() {
        assert_eq!(idle(intel(0, 0)), Idle::Mwait { hint: 0 }, "no extensions");
        assert_eq!(idle(intel(3, 0x1)), Idle::Halt, "C0 alone");
    }

    #[test]
    fn other_processors_halt() {
        let amd = IdleCpuid {
            intel: false,
            ..intel(3, 0x11)
        };
        assert_eq!(idle(amd), Idle::Halt);
        let no_mwait = IdleCpuid {
            leaf1_ecx: 0,
            ..intel(3, 0x11)
        };
        assert_eq!(idle(no_mwait), Idle::Halt);
        let no_clflush = IdleCpuid {
            leaf1_edx: 0,
            ..intel(3, 0x11)
        };
        assert_eq!(idle(no_clflush), Idle::Halt);
        let no_leaf5 = IdleCpuid {
            max_leaf: 4,
            ..intel(3, 0x11)
        };
        assert_eq!(idle(no_leaf5), Idle::Halt);
    }

    #[test]
    fn idle_round_trips_through_its_word() {
        for idle in [
            Idle::Halt,
            Idle::Mwait { hint: 0 },
            Idle::Mwait { hint: 0x60 },
            Idle::IoPort { port: 0x415 },
            Idle::IoPort { port: 0x100 },
            Idle::IoPort { port: u16::MAX },
        ] {
            assert_eq!(Idle::decode(idle.encode()), Some(idle));
        }
        assert_eq!(Idle::decode(UNPUBLISHED), None);
    }

    #[test]
    fn a_processor_that_would_halt_waits_at_the_port_it_is_given() {
        let zen5 = IdleCpuid {
            intel: false,
            ..intel(3, 0x11)
        };
        let port = Idle::IoPort { port: 0x415 };
        assert_eq!(idle(zen5), Idle::Halt);
        assert_eq!(idle_by(zen5, None), Idle::Halt);
        assert_eq!(idle_by(zen5, Some(0x415)), port);
        // An Intel processor keeps its own deepest MWAIT.
        assert_eq!(idle_by(intel(3, 0x11), Some(0x415)), idle(intel(3, 0x11)));
        assert!(deepens(Idle::Halt, Some(0x415)));
        assert!(!deepens(Idle::Halt, None));
        assert!(!deepens(Idle::Mwait { hint: 0x60 }, Some(0x415)));
        assert!(!deepens(port, Some(0x415)));
    }

    #[test]
    fn port_reads_that_never_idle_end_in_a_halt() {
        const HZ: u64 = 2_000_000_000;
        let us = |us: u64| us * HZ / 1_000_000;
        let mut guard = SpinGuard::new(HZ);
        assert!((1..SHORT_WAITS).all(|_| !guard.returned(us(1))));
        assert!(guard.returned(us(1)));
        // One real wait starts the count again.
        let mut guard = SpinGuard::new(HZ);
        for _ in 0..100 {
            assert!((1..SHORT_WAITS).all(|_| !guard.returned(us(SHORT_WAIT_US) - 1)));
            assert!(!guard.returned(us(SHORT_WAIT_US)));
        }
        // An unknown rate still ends reads that take no time at all.
        let mut guard = SpinGuard::new(0);
        assert!((0..SHORT_WAITS).any(|_| guard.returned(0)));
    }

    #[test]
    fn the_census_counts_the_processors_in_an_io_state() {
        let mut census = Census {
            unused: 8,
            ..Census::default()
        };
        for _ in 0..7 {
            census.parked(Idle::IoPort { port: 0x415 });
        }
        census.parked(Idle::Halt);
        assert_eq!((census.idling(), census.waiting()), (8, 0));
        assert_eq!(
            format!("{census}"),
            "NATIVE PARKED 8 of 8 unused processors with CR4.MCE set: mwait=0 io=7 hlt=1 \
             wait_for_sipi=0"
        );
    }

    #[test]
    fn census_names_the_waits_and_what_stayed_in_wait_for_sipi() {
        let mut census = Census {
            unused: 8,
            ..Census::default()
        };
        census.parked(Idle::Mwait { hint: 0x21 });
        census.parked(Idle::Mwait { hint: 0x60 });
        census.parked(Idle::Halt);
        census.left = Some(Left::ParkFailed { apic: 0x0c });
        assert_eq!(census.waiting(), 5);
        assert_eq!(
            format!("{census}"),
            "NATIVE PARKED 3 of 8 unused processors with CR4.MCE set: mwait=2 \
             deepest_hint=0x60 hlt=1 wait_for_sipi=5 (processor 0xc did not reach its idle loop)"
        );
        let none = Census {
            unused: 0,
            ..Census::default()
        };
        assert_eq!(
            format!("{none}"),
            "NATIVE PARKED 0 of 0 unused processors with CR4.MCE set: mwait=0 hlt=0 wait_for_sipi=0"
        );
    }
}
