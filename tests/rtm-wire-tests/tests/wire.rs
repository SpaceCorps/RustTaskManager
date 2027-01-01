use rtm_model::{
    Connection, CoreTicks, Gpu, Memory, Priority, ProcessKey, ProcessState, ProcessText, Protocol,
    RawDevice, RawProcess, RawSnapshot, SystemInfo, Volume,
};
use rtm_wire::{COMMAND_LIMIT, Contents, decode, encode};
use std::{
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

fn contents(command: String) -> Contents {
    Contents {
        at: UNIX_EPOCH + Duration::from_millis(1_234_567),
        os: "linux".into(),
        info: SystemInfo {
            cpu_name: "A CPU".into(),
            cores: Some(4),
            base_mhz: None,
            booted: Some(UNIX_EPOCH + Duration::from_secs(5)),
        },
        raw: RawSnapshot {
            processes: vec![RawProcess {
                key: ProcessKey {
                    pid: 7,
                    start: u64::MAX,
                },
                parent: 1,
                text: Arc::new(ProcessText {
                    name: "a".into(),
                    command,
                    ..ProcessText::default()
                }),
                state: ProcessState::Stopped,
                threads: 3,
                cpu_ns: Some(u64::MAX - 1),
                memory: None,
                io: Some((1, 2)),
                priority: Some(Priority::Highest),
                kernel: true,
            }],
            cores: vec![CoreTicks { busy: 1, total: 2 }],
            memory: Memory {
                total: 10,
                used: 5,
                ..Memory::default()
            },
            disks: vec![RawDevice {
                name: "sda".into(),
                input: 1,
                output: 2,
                busy_ns: Some(3),
            }],
            networks: Vec::new(),
            gpus: vec![Gpu {
                id: "0000:01:00.0".into(),
                name: "A GPU".into(),
                driver: Some("amdgpu".into()),
                busy: Some(12.0),
                vram_total: Some(8),
                temperature: Some(75.5),
                link_width: Some(16),
                ..Gpu::default()
            }],
        },
        volumes: vec![Volume {
            mount: "/".into(),
            total: 9,
            free: 4,
        }],
        sockets: Some(Ok(vec![Connection {
            protocol: Protocol::Tcp,
            local: "127.0.0.1:80".parse().unwrap(),
            remote: None,
            state: "Listening",
            pid: None,
        }])),
    }
}

#[test]
fn a_reading_comes_back_as_it_was() {
    let sent = contents("a --b".into());
    let text = encode(&sent).unwrap();
    assert!(!text.contains('\n'));
    let got = decode(&text).unwrap();
    assert_eq!(got.at, sent.at);
    assert_eq!(got.os, "linux");
    assert_eq!(got.info, sent.info);
    assert_eq!(got.volumes, sent.volumes);
    assert_eq!(got.sockets, sent.sockets);
    assert_eq!(got.raw.memory, sent.raw.memory);
    let (was, is) = (&sent.raw.processes[0], &got.raw.processes[0]);
    assert_eq!(is.key, was.key);
    assert_eq!(is.text, was.text);
    assert_eq!(is.state, was.state);
    assert_eq!(is.cpu_ns, was.cpu_ns);
    assert_eq!(is.memory, None);
    assert_eq!(is.priority, was.priority);
    assert!(is.kernel);
    assert_eq!(got.raw.disks[0].busy_ns, Some(3));
}

#[test]
fn gpus_come_back_and_older_readings_have_none() {
    let sent = contents(String::new());
    let text = encode(&sent).unwrap();
    assert_eq!(decode(&text).unwrap().raw.gpus, sent.raw.gpus);
    // What an rtm from before GPUs wrote has no such field at all.
    let from = text.find("\"gpus\":").unwrap();
    let to = text.find("\"volumes\":").unwrap();
    let older = format!("{}{}", &text[..from], &text[to..]);
    assert!(decode(&older).unwrap().raw.gpus.is_empty());
}

#[test]
fn long_command_lines_are_cut() {
    let sent = contents("é".repeat(COMMAND_LIMIT + 5));
    let got = decode(&encode(&sent).unwrap()).unwrap();
    let command = &got.raw.processes[0].text.command;
    assert_eq!(command.chars().count(), COMMAND_LIMIT);
}

#[test]
fn other_versions_and_other_text_are_refused() {
    let text = encode(&contents(String::new())).unwrap();
    let newer = text.replacen("\"version\":1", "\"version\":2", 1);
    assert!(decode(&newer).err().unwrap().contains("version 2"));
    assert!(decode("{}").is_err());
}
