//! Open sockets, and the processes that own them.

use crate::parse;
use rtm_model::{Connection, Pid, Protocol};
use rustc_hash::FxHashMap;
use std::{fs, io, os::unix::ffi::OsStrExt};

pub fn connections() -> io::Result<Vec<Connection>> {
    let owners = owners()?;
    let mut connections = Vec::new();
    for (file, protocol) in [
        ("tcp", Protocol::Tcp),
        ("tcp6", Protocol::Tcp),
        ("udp", Protocol::Udp),
        ("udp6", Protocol::Udp),
    ] {
        // The IPv6 files are missing when IPv6 is turned off.
        let Ok(text) = fs::read(format!("/proc/net/{file}")) else {
            continue;
        };
        connections.extend(
            parse::lines(&text)
                .skip(1)
                .filter_map(|line| connection(line, protocol, &owners)),
        );
    }
    Ok(connections)
}

fn connection(line: &[u8], protocol: Protocol, owners: &FxHashMap<u64, Pid>) -> Option<Connection> {
    let mut fields = parse::fields(line).skip(1);
    let local = parse::address(fields.next()?)?;
    let remote = parse::address(fields.next()?)?;
    let state = fields.next()?;
    let inode = parse::number(fields.nth(5)?)?;
    Some(Connection {
        protocol,
        local,
        remote: (remote.port() != 0).then_some(remote),
        state: match protocol {
            Protocol::Tcp => tcp_state(state),
            Protocol::Udp => "",
        },
        pid: owners.get(&inode).copied(),
    })
}

fn tcp_state(code: &[u8]) -> &'static str {
    match code {
        b"01" => "Established",
        b"02" => "Connecting",
        b"03" => "Accepting",
        b"04" | b"05" | b"08" | b"09" | b"0B" => "Closing",
        b"06" => "Time wait",
        b"07" => "Closed",
        b"0A" => "Listening",
        _ => "",
    }
}

/// Which process has each socket open. The kernel only names the owner in the
/// file list of every process.
fn owners() -> io::Result<FxHashMap<u64, Pid>> {
    let mut owners = FxHashMap::default();
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        let Some(pid) = parse::number(entry.file_name().as_bytes()) else {
            continue;
        };
        // Fails for the processes of other users.
        let Ok(files) = fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        for file in files.flatten() {
            if let Ok(target) = fs::read_link(file.path())
                && let Some(inode) = target
                    .as_os_str()
                    .as_bytes()
                    .strip_prefix(b"socket:[")
                    .and_then(|rest| rest.strip_suffix(b"]"))
                    .and_then(parse::number)
            {
                owners.entry(inode).or_insert(pid as Pid);
            }
        }
    }
    Ok(owners)
}
