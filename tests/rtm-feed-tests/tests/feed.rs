use rtm_feed::Feed;
use rtm_model::{CoreTicks, ProcessKey, RawProcess, RawSnapshot, SystemInfo};
use rtm_source::{Os, Settings, Source};
use rtm_wire::{Contents, encode};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, UNIX_EPOCH},
};

fn reading(second: u64, cpu_ms: u64) -> String {
    encode(&Contents {
        at: UNIX_EPOCH + Duration::from_secs(second),
        os: "windows".into(),
        info: SystemInfo::default(),
        raw: RawSnapshot {
            processes: vec![RawProcess {
                key: ProcessKey { pid: 7, start: 1 },
                cpu_ns: Some(cpu_ms * 1_000_000),
                ..RawProcess::default()
            }],
            cores: vec![CoreTicks {
                busy: cpu_ms,
                total: second * 1000,
            }],
            ..RawSnapshot::default()
        },
        volumes: Vec::new(),
        sockets: None,
    })
    .unwrap()
}

#[test]
fn readings_become_rates_and_history() {
    let here = Rc::new(Cell::new(Duration::ZERO));
    let clock = Rc::clone(&here);
    let feed = Feed::new(move || clock.get());
    assert!(feed.snapshot().is_none());
    feed.reading(&reading(100, 0));
    // The first reading has no rates, so it is not part of the history.
    assert_eq!(feed.snapshot().unwrap().cpu, 0.0);
    let mut points = 0;
    feed.history(&mut |history| points = history.cpu.values().len());
    assert_eq!(points, 0);

    feed.reading(&reading(102, 1000));
    // The same moment again changes nothing.
    feed.reading(&reading(102, 1000));
    assert_eq!(feed.snapshot().unwrap().number, 2);
    assert_eq!(feed.snapshot().unwrap().processes[0].cpu, Some(50.0));
    feed.history(&mut |history| points = history.cpu.values().len());
    assert_eq!(points, 1);
    assert_eq!(feed.os(), Os::Windows);
    assert!(feed.control().is_none());

    // The time there, counted on from the reading by the clock here.
    here.set(Duration::from_secs(3));
    assert_eq!(feed.now(), UNIX_EPOCH + Duration::from_secs(105));
}

#[test]
fn a_bad_reading_says_why_and_keeps_the_last_one() {
    let feed = Feed::new(|| Duration::ZERO);
    feed.reading(&reading(1, 0));
    feed.reading("nonsense");
    assert!(feed.error().unwrap().contains("Not a reading"));
    assert!(feed.snapshot().is_some());
    feed.reading(&reading(2, 0));
    assert_eq!(feed.error(), None);
}

#[test]
fn the_page_is_told_what_to_read() {
    let feed = Feed::new(|| Duration::ZERO);
    feed.start_at(Duration::from_secs(2));
    assert_eq!(feed.wanted().interval, Duration::from_secs(2));
    feed.reading(&reading(1, 0));
    // The second reading comes soon, so rates show fast.
    assert_eq!(feed.wanted().interval, Duration::from_millis(500));
    // A computer that stops answering is not asked faster.
    feed.failed("gone".into());
    assert_eq!(feed.wanted().interval, Duration::from_secs(2));
    feed.reading(&reading(2, 0));
    assert_eq!(feed.wanted().interval, Duration::from_secs(2));
    assert!(!feed.wanted().now);
    feed.set(Settings {
        sockets: true,
        ..feed.settings()
    });
    let wanted = feed.wanted();
    assert!(wanted.now && wanted.sockets);
    assert!(!feed.wanted().now);
}
