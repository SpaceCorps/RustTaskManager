use rtm_history::{History, Track};
use rtm_model::{Memory, Process, ProcessKey, ProcessState, Snapshot};
use std::{sync::Arc, time::SystemTime};

#[test]
fn a_track_keeps_the_latest_values() {
    let mut track = Track::new(3);
    for value in 0..20 {
        track.push(value as f32);
        let newest = value as f32;
        assert_eq!(track.values().last(), Some(&newest));
        assert_eq!(track.values().len(), (value + 1).min(3));
    }
    assert_eq!(track.values(), [17.0, 18.0, 19.0]);
}

#[test]
fn a_moment_holds_the_busiest_and_the_largest() {
    let processes = (0..100u32)
        .map(|pid| Process {
            key: ProcessKey { pid, start: 1 },
            parent: 0,
            text: Arc::default(),
            state: ProcessState::Sleeping,
            threads: 1,
            cpu: Some(pid as f32 / 10.0),
            // The largest processes are the idle ones.
            memory: Some(u64::from(1000 - pid)),
            io: None,
            priority: None,
            kernel: false,
        })
        .collect();
    let mut history = History::default();
    history.push(&Snapshot {
        at: SystemTime::now(),
        number: 1,
        processes,
        cpu: 50.0,
        cores: vec![50.0],
        memory: Memory::default(),
        disks: Vec::new(),
        networks: Vec::new(),
        gpus: Vec::new(),
    });
    let pids: Vec<u32> = history.moments[0]
        .top
        .iter()
        .map(|top| top.key.pid)
        .collect();
    assert_eq!(pids, [99, 98, 97, 96, 95, 94, 93, 92, 3, 2, 1, 0]);
}
