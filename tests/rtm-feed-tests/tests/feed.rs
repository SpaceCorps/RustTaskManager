use rtm_feed::Feed;
use rtm_model::{Action, CoreTicks, ProcessKey, RawProcess, RawSnapshot, SystemInfo};
use rtm_source::{Member, Os, Settings, Source, Tally};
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

/// A computer that the page can end processes on.
fn family() -> Feed {
    let feed = Feed::new(|| Duration::ZERO);
    feed.reading(&reading(1, 0));
    feed.allow_ending();
    feed
}

fn member(pid: u32, start: u64) -> Member<'static> {
    Member {
        key: ProcessKey { pid, start },
        name: "app",
        kernel: false,
    }
}

fn report(feed: &Feed) -> Tally {
    let report = feed.control().unwrap().report().unwrap();
    assert_eq!(report.name, "app");
    report.tally
}

#[test]
fn ending_waits_for_the_page() {
    let feed = family();
    let control = feed.control().unwrap();
    assert!(control.only_ends());
    let members = [member(20, 2), member(10, 1)];
    assert_eq!(control.act_all("app", &members, Action::End), None);
    assert!(control.report().is_none());
    assert_eq!(
        feed.ending().unwrap(),
        r#"{"id":1,"action":"end","processes":[{"pid":20,"start":"2"},{"pid":10,"start":"1"}]}"#
    );
    assert!(feed.ending().is_none());
    feed.wanted();
    // The parent left with its child, which is fine.
    feed.ended(
        1,
        r#"{"results":[{"pid":20,"start":"2","outcome":"done"},{"pid":10,"start":"1","outcome":"gone"}]}"#,
    );
    assert!(feed.wanted().now);
    assert_eq!(
        report(&feed),
        Tally {
            done: 1,
            failure: None
        }
    );
    // Answered once.
    feed.ended(1, r#"{"results":[]}"#);
    assert!(feed.control().unwrap().report().is_none());
}

#[test]
fn failures_reach_the_person() {
    let feed = family();
    let ask = || {
        let members = [member(10, 1)];
        let control = feed.control().unwrap();
        assert_eq!(control.act_all("app", &members, Action::Kill), None);
        let request = feed.ending().unwrap();
        assert!(request.contains(r#""action":"kill""#));
    };
    ask();
    feed.ended(1, r#"{"results":[{"pid":10,"outcome":"denied"}]}"#);
    assert!(report(&feed).failure.unwrap().contains("denied access"));
    ask();
    feed.ended(2, r#"{"results":[{"pid":10,"outcome":"gone"}]}"#);
    assert!(report(&feed).failure.unwrap().contains("already exited"));
    ask();
    // An answer about another process with the ID is not this one's.
    feed.ended(
        3,
        r#"{"results":[{"pid":10,"start":"9","outcome":"done"}]}"#,
    );
    assert!(report(&feed).failure.unwrap().contains("No answer"));
    ask();
    feed.ended(4, "nonsense");
    assert!(report(&feed).failure.unwrap().contains("Not an answer"));
    ask();
    feed.end_failed(5, "The machine is offline".into());
    assert_eq!(report(&feed).failure.unwrap(), "The machine is offline");
}

#[test]
fn vital_processes_and_other_actions_are_never_asked() {
    let feed = family();
    let control = feed.control().unwrap();
    // The reading is of a Windows computer.
    assert!(control.is_protected(4, "System", false));
    let tally = control
        .act_all("app", &[member(4, 1)], Action::Kill)
        .unwrap();
    assert!(tally.failure.unwrap().contains("protected"));
    let tally = control
        .act_all("app", &[member(10, 1)], Action::Suspend)
        .unwrap();
    assert!(tally.failure.is_some());
    assert!(feed.ending().is_none());
}

#[test]
fn a_protected_process_among_others_is_still_reported() {
    let feed = family();
    let control = feed.control().unwrap();
    let members = [member(10, 1), member(4, 1)];
    assert_eq!(control.act_all("app", &members, Action::Kill), None);
    assert!(!feed.ending().unwrap().contains(r#""pid":4"#));
    feed.ended(1, r#"{"results":[{"pid":10,"outcome":"done"}]}"#);
    let tally = report(&feed);
    assert_eq!(tally.done, 1);
    assert!(tally.failure.unwrap().contains("protected"));
}
