use rtm_model::{CoreTicks, Memory, ProcessKey, RawDevice, RawProcess, RawSnapshot};
use rtm_rates::Rates;
use std::time::{Duration, SystemTime};

fn process(pid: u32, start: u64, cpu_ms: u64, read: u64) -> RawProcess {
    RawProcess {
        key: ProcessKey { pid, start },
        cpu_ns: Some(cpu_ms * 1_000_000),
        io: Some((read, 0)),
        ..RawProcess::default()
    }
}

fn reading(processes: Vec<RawProcess>, busy: u64, total: u64, received: u64) -> RawSnapshot {
    RawSnapshot {
        processes,
        cores: vec![CoreTicks { busy, total }, CoreTicks { busy: 0, total }],
        memory: Memory::default(),
        disks: Vec::new(),
        gpus: Vec::new(),
        networks: vec![RawDevice {
            name: "en0".into(),
            input: received,
            output: 0,
            busy_ns: Some(received * 100_000),
        }],
    }
}

fn compare(rates: &mut Rates, raw: &RawSnapshot, second: u64) -> rtm_model::Snapshot {
    rates.compare(raw, Duration::from_secs(second), SystemTime::UNIX_EPOCH)
}

#[test]
fn rates_are_changes_over_time() {
    let mut rates = Rates::default();
    let raw = reading(
        vec![process(1, 10, 5000, 100), process(2, 10, 900, 0)],
        500,
        1000,
        4000,
    );
    let first = compare(&mut rates, &raw, 10);
    assert_eq!(first.cpu, 0.0);
    assert_eq!(first.processes[0].cpu, Some(0.0));

    // Two seconds later. Process 2 exited, and a new one got its ID.
    let mut raw = reading(
        vec![process(1, 10, 6000, 1100), process(2, 99, 400, 0)],
        600,
        1200,
        1000,
    );
    let second = compare(&mut rates, &raw, 12);
    // One second of CPU time, out of two seconds on two cores.
    assert_eq!(second.processes[0].cpu, Some(25.0));
    assert_eq!(second.processes[0].io, Some((500, 0)));
    assert_eq!(second.processes[1].cpu, Some(10.0));
    assert_eq!(second.cores, [50.0, 0.0]);
    assert_eq!(second.cpu, 25.0);
    // The network counter was reset.
    assert_eq!(second.networks[0].input, 0);
    assert_eq!(second.networks[0].active, Some(0.0));
    raw.networks[0].busy_ns = Some(600_000_000);
    let third = compare(&mut rates, &raw, 13);
    assert_eq!(third.networks[0].active, Some(50.0));
}

#[test]
fn denied_values_stay_unknown() {
    let mut rates = Rates::default();
    let mut hidden = process(1, 1, 0, 0);
    (hidden.cpu_ns, hidden.io) = (None, None);
    let raw = reading(vec![hidden], 0, 1, 0);
    compare(&mut rates, &raw, 1);
    let snapshot = compare(&mut rates, &raw, 2);
    assert_eq!(snapshot.processes[0].cpu, None);
    assert_eq!(snapshot.processes[0].io, None);
}
