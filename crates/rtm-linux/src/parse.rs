//! Parsers for the text that the kernel writes. They work on bytes and never
//! allocate.

use rtm_model::{Pid, Priority, ProcessState};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

pub fn number(text: &[u8]) -> Option<u64> {
    if text.is_empty() {
        return None;
    }
    text.iter().try_fold(0u64, |value, &byte| {
        byte.is_ascii_digit()
            .then(|| value.wrapping_mul(10).wrapping_add(u64::from(byte - b'0')))
    })
}

pub fn fields(line: &[u8]) -> impl Iterator<Item = &[u8]> {
    line.split(u8::is_ascii_whitespace)
        .filter(|field| !field.is_empty())
}

pub fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    text.split(|&byte| byte == b'\n')
}

/// The parts of `/proc/<pid>/stat` that the task manager shows.
#[derive(Debug, PartialEq)]
pub struct Stat<'a> {
    pub name: &'a [u8],
    pub state: ProcessState,
    pub parent: Pid,
    pub cpu_ticks: u64,
    pub priority: Priority,
    pub threads: u32,
    pub start: u64,
    pub memory_pages: u64,
}

pub fn stat(text: &[u8]) -> Option<Stat<'_>> {
    // A name can hold spaces and brackets, so the last bracket ends it.
    let open = text.iter().position(|&byte| byte == b'(')?;
    let close = text.iter().rposition(|&byte| byte == b')')?;
    let mut rest = fields(text.get(close + 1..)?);
    let state = match rest.next()?.first()? {
        b'R' => ProcessState::Running,
        b'D' => ProcessState::Blocked,
        b'T' | b't' => ProcessState::Stopped,
        b'Z' | b'X' => ProcessState::Zombie,
        _ => ProcessState::Sleeping,
    };
    let parent = number(rest.next()?)? as Pid;
    let user_ticks = number(rest.nth(9)?)?;
    let system_ticks = number(rest.next()?)?;
    let nice: i32 = std::str::from_utf8(rest.nth(3)?).ok()?.parse().ok()?;
    let threads = number(rest.next()?)? as u32;
    let start = number(rest.nth(1)?)?;
    let memory_pages = number(rest.nth(1)?)?;
    Some(Stat {
        name: text.get(open + 1..close)?,
        state,
        parent,
        cpu_ticks: user_ticks + system_ticks,
        priority: Priority::from_nice(nice),
        threads,
        start,
        memory_pages,
    })
}

/// `read_bytes` and `write_bytes` of `/proc/<pid>/io`: what reached a disk.
pub fn io(text: &[u8]) -> Option<(u64, u64)> {
    let value = |key: &[u8]| {
        lines(text)
            .find_map(|line| line.strip_prefix(key))
            .and_then(|rest| number(rest.trim_ascii()))
    };
    Some((value(b"read_bytes:")?, value(b"write_bytes:")?))
}

/// An address such as `0100007F:1F90` from `/proc/net/tcp`.
pub fn address(text: &[u8]) -> Option<SocketAddr> {
    let text = std::str::from_utf8(text).ok()?;
    let (host, port) = text.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    // The kernel prints each 32-bit word of the address in native byte order.
    let word = |index: usize| -> Option<[u8; 4]> {
        let digits = host.get(index * 8..index * 8 + 8)?;
        Some(u32::from_str_radix(digits, 16).ok()?.to_ne_bytes())
    };
    let ip = match host.len() {
        8 => IpAddr::V4(Ipv4Addr::from(word(0)?)),
        32 => {
            let mut bytes = [0; 16];
            for (index, chunk) in bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                chunk.copy_from_slice(&word(index)?);
            }
            // A mapped address is an IPv4 connection on an IPv6 socket.
            IpAddr::V6(Ipv6Addr::from(bytes)).to_canonical()
        }
        _ => return None,
    };
    Some(SocketAddr::new(ip, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_survives_brackets_in_the_name() {
        let line = b"4242 (a) R (b) S 17 1 1 0 -1 4194560 9 8 7 6 120 30 5 4 20 -5 12 0 98765 1000000 256 18446744073709551615 1\n";
        assert_eq!(
            stat(line),
            Some(Stat {
                name: b"a) R (b",
                state: ProcessState::Sleeping,
                parent: 17,
                cpu_ticks: 150,
                priority: Priority::High,
                threads: 12,
                start: 98765,
                memory_pages: 256,
            })
        );
        assert_eq!(stat(b"4242 (cut off) S 17 1"), None);
        assert_eq!(stat(b""), None);
        assert_eq!(stat(b")("), None);
    }

    #[test]
    fn io_reads_disk_bytes_only() {
        let text = b"rchar: 10\nwchar: 20\nread_bytes: 4096\nwrite_bytes: 8192\ncancelled_write_bytes: 1\n";
        assert_eq!(io(text), Some((4096, 8192)));
        assert_eq!(io(b"rchar: 10\n"), None);
    }

    #[test]
    #[cfg(target_endian = "little")]
    fn addresses() {
        let parsed = |text: &str| address(text.as_bytes()).map(|address| address.to_string());
        assert_eq!(parsed("0100007F:1F90").as_deref(), Some("127.0.0.1:8080"));
        assert_eq!(
            parsed("00000000000000000000000001000000:0016").as_deref(),
            Some("[::1]:22")
        );
        assert_eq!(
            parsed("0000000000000000FFFF00000100007F:0050").as_deref(),
            Some("127.0.0.1:80")
        );
        assert_eq!(parsed("nonsense"), None);
    }
}
