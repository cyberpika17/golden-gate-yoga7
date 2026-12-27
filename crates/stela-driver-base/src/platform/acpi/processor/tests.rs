use super::*;
use alloc::vec;

fn madt(entries: &[&[u8]]) -> Vec<u8> {
    let mut table = vec![0; MADT_HEADER];
    for entry in entries {
        table.extend_from_slice(entry);
    }
    let length = table.len() as u32;
    table[4..8].copy_from_slice(&length.to_le_bytes());
    table
}

#[test]
fn the_capabilities_are_linuxs_c_state_bits_and_native_hwp_interrupts() {
    assert_eq!(capabilities(false, false), 0x001a);
    assert_eq!(capabilities(true, false), 0x031a);
    assert_eq!(capabilities(true, true), 0x131a);
    assert_eq!(capabilities(false, true), 0x101a);
}

#[test]
fn madt_maps_processor_ids_and_device_uids_to_enabled_apics() {
    let table = madt(&[
        // Processor Local APIC: ID 1 -> APIC 2, enabled; ID 3 disabled.
        &[0, 8, 1, 2, 1, 0, 0, 0],
        &[0, 8, 3, 6, 0, 0, 0, 0],
        // x2APIC 0x100, enabled, UID 9.
        &[9, 16, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0, 9, 0, 0, 0],
    ]);
    assert_eq!(apic_id(&table, 1, false), Some(2));
    assert_eq!(apic_id(&table, 1, true), Some(2));
    assert_eq!(apic_id(&table, 3, false), None);
    assert_eq!(apic_id(&table, 9, true), Some(0x100));
    // x2APIC entries name device declarations only.
    assert_eq!(apic_id(&table, 9, false), None);
    let truncated = madt(&[&[0, 8, 1, 2, 1, 0, 0, 0], &[0, 9, 4]]);
    assert_eq!(apic_id(&truncated, 4, false), None);
}

fn register(space: u8, class: u8, access: u8, address: u64) -> Value<'static> {
    let mut bytes = vec![0x82, 0x0c, 0, space, 1, class, access];
    bytes.extend_from_slice(&address.to_le_bytes());
    bytes.extend_from_slice(&[0x79, 0]);
    Value::Buffer(bytes)
}

fn state(register: Value<'static>, kind: u64, latency: u64) -> Value<'static> {
    Value::Package(vec![
        register,
        Value::Integer(kind),
        Value::Integer(latency),
        Value::Integer(1000),
    ])
}

fn declared(kind: u64, latency: u64, class: u8, access: u8, hint: u64) -> CState {
    CState {
        kind,
        latency_us: latency,
        power_mw: 0,
        entry: Entry::FixedHardware {
            address: hint,
            vendor: 1,
            class,
            access_size: access,
        },
    }
}

const SKYLAKE: Cpu = Cpu {
    mwait_vendor: true,
    intel: true,
    amd: false,
    // Extensions and interrupt break; C0..C4 substates.
    mwait: Some((3, 0x0011_1120)),
    always_running_timer: true,
    nonstop_tsc: true,
    allow_io: false,
};

const ZEN5: Cpu = Cpu {
    mwait_vendor: true,
    intel: false,
    amd: true,
    mwait: Some((3, 0x0000_0011)),
    always_running_timer: true,
    nonstop_tsc: true,
    allow_io: true,
};

#[test]
fn admission_probes_hints_and_verifies_states_as_linux_does() {
    let cst = [
        declared(1, 1, 2, 1, 0x00),
        declared(2, 80, 2, 3, 0x10),
        // C3 whose GAS access size asks for the bus-master check.
        declared(3, 150, 2, 3, 0x20),
        // C3 that skips it; a substate the CPU lacks.
        declared(3, 150, 2, 1, 0x20),
        declared(3, 200, 2, 1, 0x60),
    ];
    let (admitted, refused) = admit(&cst, &SKYLAKE);
    let entered: Vec<_> = admitted
        .iter()
        .map(|state| (state.kind, state.enter, state.residency_us))
        .collect();
    assert_eq!(
        entered,
        [
            (1, Enter::Mwait(0x00), 2),
            (2, Enter::Mwait(0x10), 160),
            (3, Enter::Mwait(0x20), 300),
        ]
    );
    let reasons: Vec<_> = refused.iter().map(|(_, refusal)| *refusal).collect();
    assert_eq!(reasons, [Refusal::BusMasterCheck, Refusal::UnsupportedHint]);
    assert_eq!(select(&admitted, Some(200)).unwrap().kind, 2);
    assert_eq!(select(&admitted, Some(1)).unwrap().kind, 1);
    assert_eq!(select(&admitted, None).unwrap().kind, 3);
}

#[test]
fn without_mwait_c1_halts_and_deeper_states_stay_out() {
    let cpu = Cpu {
        mwait: None,
        ..SKYLAKE
    };
    let cst = [declared(1, 1, 2, 1, 0), declared(2, 80, 2, 3, 0x10)];
    let (admitted, refused) = admit(&cst, &cpu);
    assert_eq!(admitted[0].enter, Enter::Halt);
    assert_eq!(admitted.len(), 1);
    assert_eq!(refused[0].1, Refusal::UnsupportedHint);
    // A timer that stops, or a TSC that may, keeps C2 out.
    for (cpu, refusal) in [
        (
            Cpu {
                always_running_timer: false,
                ..SKYLAKE
            },
            Refusal::TimerStops,
        ),
        (
            Cpu {
                nonstop_tsc: false,
                ..SKYLAKE
            },
            Refusal::TscStops,
        ),
    ] {
        assert_eq!(admit(&cst, &cpu).1[0].1, refusal);
    }
    // No C1 declared: HLT stands in; an invalid zero I/O port is refused.
    let (admitted, refused) = admit(
        &[CState {
            kind: 2,
            latency_us: 50,
            power_mw: 0,
            entry: Entry::SystemIo(0),
        }],
        &SKYLAKE,
    );
    assert_eq!(admitted[0].enter, Enter::Halt);
    assert_eq!(refused[0].1, Refusal::IoPort);
    // AMD Zen 5 System I/O C2/C3 (0x414/0x415) are admitted and do not wait on MWAIT.
    let amd_cst = [
        declared(1, 1, 2, 1, 0),
        CState {
            kind: 2,
            latency_us: 18,
            power_mw: 0,
            entry: Entry::SystemIo(0x414),
        },
        CState {
            kind: 3,
            latency_us: 300,
            power_mw: 0,
            entry: Entry::SystemIo(0x415),
        },
    ];
    // Without opt-in (`allow_io: false`), System I/O C2/C3 are refused.
    let (default_admitted, default_refused) = admit(
        &amd_cst,
        &Cpu {
            allow_io: false,
            ..ZEN5
        },
    );
    assert_eq!(default_admitted.len(), 1);
    assert_eq!(
        default_refused.iter().map(|(_, r)| *r).collect::<Vec<_>>(),
        [Refusal::IoPort, Refusal::IoPort]
    );
    // With opt-in (`allow_io: true`), AMD Zen 5 System I/O C2/C3 (0x414/0x415) are admitted.
    let (amd_admitted, amd_refused) = admit(&amd_cst, &ZEN5);
    assert!(amd_refused.is_empty(), "{amd_refused:?}");
    let amd_entered: Vec<_> = amd_admitted
        .iter()
        .map(|s| (s.kind, s.enter, s.residency_us))
        .collect();
    assert_eq!(
        amd_entered,
        [
            (1, Enter::Mwait(0), 2),
            (2, Enter::IoPort(0x414), 36),
            (3, Enter::IoPort(0x415), 600),
        ]
    );
    assert!(!waits_with_mwait(&amd_admitted));
    assert_eq!(select(&amd_admitted, Some(100)).unwrap().kind, 2);
    assert_eq!(select(&amd_admitted, Some(1000)).unwrap().kind, 3);
    assert_eq!(
        admit(&[declared(2, 101, 2, 3, 0x10)], &SKYLAKE).1[0].1,
        Refusal::Latency
    );
}

#[test]
fn cst_keeps_well_formed_entries_as_linux_does() {
    let cst = Value::Package(vec![
        Value::Integer(4),
        state(register(FIXED_HARDWARE, 1, 1, 0), 1, 1),
        state(register(FIXED_HARDWARE, 2, 3, 0x21), 2, 70),
        // An address space neither fixed hardware nor system I/O is skipped.
        state(register(2, 0, 0, 0), 3, 100),
        state(register(SYSTEM_IO, 0, 0, 0x414), 3, 200),
    ]);
    assert_eq!(
        parse_cst(cst),
        Ok(vec![
            CState {
                kind: 1,
                latency_us: 1,
                power_mw: 1000,
                entry: Entry::FixedHardware {
                    address: 0,
                    vendor: 1,
                    class: 1,
                    access_size: 1
                }
            },
            CState {
                kind: 2,
                latency_us: 70,
                power_mw: 1000,
                entry: Entry::FixedHardware {
                    address: 0x21,
                    vendor: 1,
                    class: 2,
                    access_size: 3
                }
            },
            CState {
                kind: 3,
                latency_us: 200,
                power_mw: 1000,
                entry: Entry::SystemIo(0x414)
            },
        ])
    );
    let short = Value::Package(vec![
        Value::Integer(1),
        Value::Package(vec![Value::Integer(1)]),
    ]);
    assert_eq!(parse_cst(short), Ok(vec![]));
    assert_eq!(
        parse_cst(Value::Package(vec![
            Value::Integer(2),
            state(register(SYSTEM_IO, 0, 0, 1), 2, 1)
        ])),
        Err(CstError::Inconsistent)
    );
    assert_eq!(parse_cst(Value::Integer(1)), Err(CstError::Invalid));
}

/// Short wakes that come before the timer make a short typical interval;
/// one long outlier is dropped; scattered intervals have none.
#[test]
fn idle_history_finds_the_typical_interval_as_the_menu_governor_does() {
    let mut history = IdleHistory::default();
    for _ in 0..7 {
        history.record(50);
    }
    assert_eq!(history.typical_us(), None, "a history that is not full");
    history.record(50);
    assert_eq!(history.typical_us(), Some(50));
    // One long sleep among short ones is an outlier.
    history.record(20_000);
    assert_eq!(history.typical_us(), Some(50));
    // Intervals all over the place: no typical value.
    for us in [10, 5_000, 100, 9_000, 300, 15_000, 40, 7_000] {
        history.record(us);
    }
    assert_eq!(history.typical_us(), None);
    // Close together: their mean, though above 20 us of spread.
    for us in [1_000, 1_100, 900, 1_000, 1_050, 950, 1_000, 1_000] {
        history.record(us);
    }
    assert_eq!(history.typical_us(), Some(1_000));
    // A short typical interval picks the shallow state the timer would not.
    let admitted = [
        Admitted {
            kind: 1,
            latency_us: 1,
            residency_us: 1,
            enter: Enter::Halt,
        },
        Admitted {
            kind: 3,
            latency_us: 100,
            residency_us: 300,
            enter: Enter::Mwait(0x20),
        },
    ];
    let budget = |timer: Option<u64>, typical: Option<u64>| match (timer, typical) {
        (Some(timer), Some(typical)) => Some(timer.min(typical)),
        (timer, typical) => timer.or(typical),
    };
    let mut short = IdleHistory::default();
    for _ in 0..IDLE_INTERVALS {
        short.record(40);
    }
    assert_eq!(
        select(&admitted, budget(Some(10_000), short.typical_us()))
            .unwrap()
            .kind,
        1
    );
    assert_eq!(
        select(&admitted, budget(Some(10_000), None)).unwrap().kind,
        3
    );
}

#[test]
fn only_mwait_states_wait_with_mwait() {
    let state = |enter| Admitted {
        kind: 1,
        latency_us: 1,
        residency_us: 2,
        enter,
    };
    assert!(!waits_with_mwait(&[]), "no state to choose halts");
    assert!(waits_with_mwait(&[
        state(Enter::Mwait(0)),
        state(Enter::Mwait(0x20))
    ]));
    assert!(!waits_with_mwait(&[
        state(Enter::Halt),
        state(Enter::Mwait(0x20))
    ]));
}

/// The Yoga 7 83JR's `_CST` (Ryzen AI 7 350): C1 by MWAIT in 1 us, and C2
/// and C3 by System I/O in 18 and 350 us.
fn yoga(allow_io: bool) -> Vec<Admitted> {
    let io = |kind, latency_us, port| CState {
        kind,
        latency_us,
        power_mw: 0,
        entry: Entry::SystemIo(port),
    };
    let cst = [declared(1, 1, 2, 1, 0), io(2, 18, 0x414), io(3, 350, 0x415)];
    admit(&cst, &Cpu { allow_io, ..ZEN5 }).0
}

#[test]
fn a_cpu_whose_short_waits_are_mwaits_never_polls_first() {
    // Its short waits end by a store, its long ones by an interrupt.
    assert!(needs_no_poll(&yoga(true)));
    assert!(needs_no_poll(&yoga(false)));
    let mut halts_first = yoga(true);
    halts_first[0].enter = Enter::Halt;
    assert!(!needs_no_poll(&halts_first));
    let mut halts_deeper = yoga(true);
    halts_deeper[1].enter = Enter::Halt;
    assert!(!needs_no_poll(&halts_deeper));
    assert!(!needs_no_poll(&yoga(true)[1..]), "no MWAIT for short waits");
    assert!(!needs_no_poll(&[]), "no state to choose halts");
}

#[test]
fn the_yoga_takes_a_deep_state_only_for_a_wait_that_pays_for_it() {
    let states = yoga(true);
    for (budget_us, kind) in [
        (Some(20), 1),
        (Some(35), 1),
        (Some(36), 2),
        (Some(280), 2),
        (Some(699), 2),
        (Some(700), 3),
        (Some(5_000), 3),
        (None, 3),
    ] {
        assert_eq!(select(&states, budget_us).unwrap().kind, kind);
    }
}

/// The share of irregular waits, in percent, that the Yoga's chooser spends in
/// C3: random waits of about `mean_us` on average (exponential, as independent
/// wakes make them), each ended by a timer `period_us` apart at the latest, and
/// measured with the state's declared exit in them.
fn c3_percent(mean_us: u64, period_us: u64) -> u64 {
    // -ln((i + 0.5) / 16) in thousandths.
    const QUANTILES: [u64; 16] = [
        3466, 2367, 1856, 1520, 1269, 1068, 901, 758, 633, 521, 421, 330, 247, 170, 98, 32,
    ];
    const WAITS: u64 = 50_000;
    let states = yoga(true);
    let mut history = IdleHistory::default();
    let (mut random, mut now, mut deep) = (0x9e37_79b9_7f4a_7c15u64, 0, 0);
    for _ in 0..WAITS {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let timer = period_us - now % period_us;
        let idle = (QUANTILES[(random >> 60) as usize] * mean_us / 1000).min(timer);
        let state = choose(&states, Some(timer), &history).unwrap();
        deep += u64::from(state.kind == 3);
        let measured = idle + state.latency_us;
        history.record(idled_us(state, measured));
        now += measured + 50;
    }
    deep * 100 / WAITS
}

#[test]
fn irregular_waits_take_c3_only_when_most_of_them_are_long() {
    // The averages the laptop's log shows idle processors: the boot one, which
    // a 1 ms tick also wakes, one that others wake often, and a quiet one.
    let boot = c3_percent(282, 1_000);
    assert!(boot <= 2, "boot processor {boot}%");
    let distant_timer = c3_percent(282, 10_000);
    assert!(
        distant_timer <= 2,
        "short waits, distant timer {distant_timer}%"
    );
    let woken_often = c3_percent(750, 10_000);
    assert!(woken_often <= 30, "woken often {woken_often}%");
    let quiet = c3_percent(2_660, 10_000);
    assert!(quiet >= 70, "most of the saving is kept: quiet {quiet}%");
}

#[test]
fn an_io_state_needs_a_history_that_reaches_it() {
    let states = yoga(true);
    let mut history = IdleHistory::default();
    let kind = |timer, history: &IdleHistory| choose(&states, timer, history).unwrap().kind;
    // Nothing known yet: neither a distant timer nor none is enough.
    assert_eq!(kind(Some(10_000), &history), 1);
    assert_eq!(kind(None, &history), 1);
    // Three of eight waits long enough for C3, then five.
    for us in [10, 5_000, 100, 9_000, 300, 15_000, 40, 200] {
        history.record(us);
    }
    assert_eq!(history.typical_us(), None);
    assert_eq!(kind(Some(10_000), &history), 2);
    assert_eq!(kind(None, &history), 2);
    for us in [6_000, 5_000, 800] {
        history.record(us);
    }
    assert_eq!(history.typical_us(), None);
    assert_eq!(kind(Some(10_000), &history), 3);
    assert_eq!(kind(None, &history), 3);
    assert_eq!(kind(Some(500), &history), 2, "the timer ends it first");
}

#[test]
fn an_io_states_own_exit_does_not_keep_it_chosen() {
    let states = yoga(true);
    let (c1, c2, c3) = (&states[0], &states[1], &states[2]);
    assert_eq!(idled_us(c3, 5_350), 5_000);
    assert_eq!(idled_us(c3, 400), 200, "at least half");
    assert_eq!(idled_us(c2, 48), 30);
    assert_eq!(idled_us(c1, 48), 48, "an MWAIT state's is left in");
    // Regular waits that pay for the state above but not the one they start in.
    for (idle, before, after) in [(400, 3, 2), (25, 2, 1)] {
        let mut history = IdleHistory::default();
        for _ in 0..IDLE_INTERVALS {
            history.record(states[before - 1].residency_us);
        }
        let pick = |history: &IdleHistory| choose(&states, Some(10_000), history).unwrap();
        assert_eq!(pick(&history).kind, before as u64);
        for _ in 0..2 * IDLE_INTERVALS {
            let state = pick(&history);
            history.record(idled_us(state, idle + state.latency_us));
        }
        assert_eq!(pick(&history).kind, after);
    }
}

#[test]
fn mwait_states_are_chosen_by_the_timer_and_typical_interval_alone() {
    let mut states = yoga(true);
    for state in &mut states {
        state.enter = Enter::Mwait(0);
        assert_eq!(idled_us(state, 400), 400);
    }
    // No typical value, so the timer decides, whatever the intervals were.
    let mut history = IdleHistory::default();
    for us in [10, 5_000, 100, 9_000, 300, 15_000, 40, 200] {
        assert_eq!(choose(&states, Some(10_000), &history).unwrap().kind, 3);
        history.record(us);
    }
    assert_eq!(history.typical_us(), None);
    assert_eq!(choose(&states, Some(10_000), &history).unwrap().kind, 3);
    assert_eq!(choose(&states, Some(500), &history).unwrap().kind, 2);
    assert_eq!(choose(&states, None, &history).unwrap().kind, 3);
    for _ in 0..IDLE_INTERVALS {
        history.record(50);
    }
    assert_eq!(choose(&states, Some(10_000), &history).unwrap().kind, 2);
    assert_eq!(choose(&states, Some(20), &history).unwrap().kind, 1);
}

#[test]
fn a_processor_that_runs_nothing_takes_the_deepest_io_state() {
    assert_eq!(deepest_io_port(&yoga(true)), Some(0x415));
    assert_eq!(deepest_io_port(&yoga(true)[..2]), Some(0x414));
    assert_eq!(deepest_io_port(&yoga(false)), None);
    assert_eq!(deepest_io_port(&[]), None);
}
