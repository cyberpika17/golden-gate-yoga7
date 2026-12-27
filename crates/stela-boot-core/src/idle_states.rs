//! Whether idle processors enter the System I/O C2 and C3 states the
//! firmware's `_CST` declares, and the heartbeat's count of what they asked
//! for (`PES CSTATES`).
//!
//! AMD firmware declares its deep core states as I/O ports, not MWAIT hints,
//! and Linux enters them by default. Here they stay out unless asked for
//! (`--io-cstates`), as each firmware's are tested alone, but on the laptops
//! [`crate::cpu_balance::named_amd_laptop_of`] names. On the owner's Yoga 7
//! 83JR, where no processor went below C1, twelve heartbeats of macOS at rest
//! fit 12.3 W for the package plus 0.44 W per percent the PEs were busy: with
//! no guest work at all it would still have drawn about 12 W. What the deep
//! states take off that was not measured yet.
//!
//! A core idles only as deep as the shallower of its two processors, so the
//! ones that run no PE take the port as well ([`crate::parking::idle_by`]).
use crate::options::{Laptop, System};
use alloc::{format, string::String};

/// Whether the processors enter System I/O idle states, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// `--io-cstates` asks for them.
    Given,
    /// This PC takes them by name.
    Named(&'static str),
    /// They stay out, for this reason.
    Off(&'static str),
}

/// The off switch first, then the option, then the PC's name (`pc`,
/// [`crate::cpu_balance::named_amd_laptop_of`]). What the cores ask of their
/// clocks (`--no-cpu-balanced`) does not bear on it.
pub fn decide(options: &System, pc: Option<&'static str>) -> Decision {
    if options.no_io_cstates {
        return Decision::Off("--no-io-cstates");
    }
    if options.io_cstates {
        return Decision::Given;
    }
    if options.laptop() == Laptop::Off {
        return Decision::Off("--laptop off");
    }
    match pc {
        Some(pc) => Decision::Named(pc),
        None => Decision::Off("not a PC that takes them by name; --io-cstates turns them on"),
    }
}

impl Decision {
    pub fn on(self) -> bool {
        !matches!(self, Self::Off(_))
    }

    /// The boot's FEATURES line for it.
    pub fn line(self) -> String {
        match self {
            Self::Given => String::from("FEATURES System I/O idle states on: --io-cstates\n"),
            Self::Named(pc) => format!(
                "FEATURES System I/O idle states on: this PC is a {pc}; --no-io-cstates turns \
                 them off\n"
            ),
            Self::Off(reason) => format!("FEATURES System I/O idle states off: {reason}\n"),
        }
    }
}

/// What one processor asked for in its waits since the boot, by its APIC ID:
/// the waits it entered in C1, C2 and C3 and the TSC ticks until each ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub apic: u32,
    pub entries: [u64; 3],
    pub ticks: [u64; 3],
}

/// `PES CSTATES requested apic:c1/c2/c3%[entries] 0x0:12/60/5[900/2100/30]
/// … parked_io=8/8`: per processor that waited, the share of the `interval`
/// of TSC ticks it spent in waits for each state and how many it began,
/// from its counts at the last beat (`before`) and `now`; then, of the
/// processors that run no PE and took the port, those that still wait at it
/// and did not fall back to HLT ([`crate::parking::SpinGuard`]). It is what
/// was asked for: the hardware may have idled the core less deep. None
/// without a count.
pub fn pes_cstates(
    interval: u64,
    before: &[Usage],
    now: &[Usage],
    parked: (u32, u32),
) -> Option<String> {
    if now.is_empty() {
        return None;
    }
    let mut line = String::from("PES CSTATES requested apic:c1/c2/c3%[entries]");
    for now in now {
        // One that had not waited by the last beat counts from zero.
        let before = before
            .iter()
            .find(|before| before.apic == now.apic)
            .copied()
            .unwrap_or_default();
        // A wait counts in the beat it ends in, so one may outlast a beat.
        let share = core::array::from_fn::<_, 3, _>(|kind| {
            let ticks = now.ticks[kind].wrapping_sub(before.ticks[kind]);
            (u128::from(ticks) * 100 / u128::from(interval.max(1))).min(100)
        });
        let entries = core::array::from_fn::<_, 3, _>(|kind| {
            now.entries[kind].saturating_sub(before.entries[kind])
        });
        line.push_str(&format!(
            " {:#x}:{}/{}/{}[{}/{}/{}]",
            now.apic, share[0], share[1], share[2], entries[0], entries[1], entries[2]
        ));
    }
    line.push_str(&format!(" parked_io={}/{}\n", parked.0, parked.1));
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    const YOGA: Option<&str> = Some("Lenovo Yoga 7 2-in-1 14AKP10");

    fn with(line: &str, pc: Option<&'static str>) -> Decision {
        decide(&System::parse(line).unwrap(), pc)
    }

    #[test]
    fn the_named_laptop_takes_them_and_no_other_pc_does_unasked() {
        let decision = with("--system", YOGA);
        assert!(decision.on());
        assert_eq!(
            decision.line(),
            "FEATURES System I/O idle states on: this PC is a Lenovo Yoga 7 2-in-1 14AKP10; \
             --no-io-cstates turns them off\n"
        );
        assert!(!with("--system", None).on());
        assert_eq!(with("--system --io-cstates", None), Decision::Given);
    }

    #[test]
    fn the_off_switch_wins_and_the_clocks_option_does_not_bear_on_it() {
        for line in [
            "--system --no-io-cstates",
            "--system --io-cstates --no-io-cstates",
            "--system --no-io-cstates --io-cstates",
            "--system --laptop off",
        ] {
            assert!(!with(line, YOGA).on(), "{line}");
        }
        for line in [
            "--system --no-cpu-balanced",
            "--system --laptop off --io-cstates",
        ] {
            assert!(with(line, YOGA).on(), "{line}");
        }
    }

    #[test]
    fn a_beat_shows_what_each_processor_asked_for_since_the_last() {
        let before = [Usage {
            apic: 0,
            entries: [100, 10, 1],
            ticks: [1_000, 500, 200],
        }];
        let now = [
            Usage {
                apic: 0,
                entries: [150, 70, 1],
                ticks: [1_100, 1_100, 200],
            },
            // Its first beat, with a wait begun before the beat did.
            Usage {
                apic: 0x10,
                entries: [0, 0, 2],
                ticks: [0, 0, 1_500],
            },
        ];
        assert_eq!(
            pes_cstates(1_000, &before, &now, (7, 8)).unwrap(),
            "PES CSTATES requested apic:c1/c2/c3%[entries] 0x0:10/60/0[50/60/0] \
             0x10:0/0/100[0/0/2] parked_io=7/8\n"
        );
        assert_eq!(pes_cstates(1_000, &before, &[], (0, 0)), None);
    }
}
