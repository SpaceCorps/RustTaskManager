//! Open sockets, and the processes that own them. macOS ships `lsof`, and the
//! structures it reads are private, so this uses its output made for programs.

use rtm_model::{Connection, Pid, Protocol};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

#[cfg(target_os = "macos")]
pub fn connections() -> std::io::Result<Vec<Connection>> {
    let output = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-iTCP", "-iUDP", "-FptPnT"])
        .stdin(std::process::Stdio::null())
        .output()?;
    // The exit code is also 1 when a process could not be read, so it says
    // nothing about the output.
    Ok(parse(&String::from_utf8_lossy(&output.stdout)))
}

#[derive(Default)]
struct File<'a> {
    v6: bool,
    protocol: Option<Protocol>,
    name: &'a str,
    state: &'a str,
}

/// Every line is one field: a letter, then its value. `p` starts a process and
/// `f` starts a file.
fn parse(text: &str) -> Vec<Connection> {
    let mut connections = Vec::new();
    let mut pid = None;
    let mut file = File::default();
    for line in text.lines() {
        let Some((field, value)) = line.split_at_checked(1) else {
            continue;
        };
        match field {
            "p" | "f" => {
                connections.extend(connection(&std::mem::take(&mut file), pid));
                if field == "p" {
                    pid = value.parse().ok();
                }
            }
            "t" => file.v6 = value == "IPv6",
            "P" => {
                file.protocol = match value {
                    "TCP" => Some(Protocol::Tcp),
                    "UDP" => Some(Protocol::Udp),
                    _ => None,
                }
            }
            "n" => file.name = value,
            "T" => {
                if let Some(state) = value.strip_prefix("ST=") {
                    file.state = state;
                }
            }
            _ => {}
        }
    }
    connections.extend(connection(&file, pid));
    connections
}

fn connection(file: &File<'_>, pid: Option<Pid>) -> Option<Connection> {
    let (local, remote) = match file.name.split_once("->") {
        Some((local, remote)) => (local, Some(remote)),
        None => (file.name, None),
    };
    Some(Connection {
        protocol: file.protocol?,
        local: address(local, file.v6)?,
        remote: remote.and_then(|remote| address(remote, file.v6)),
        state: match file.state {
            "ESTABLISHED" => "Established",
            "LISTEN" => "Listening",
            "SYN_SENT" => "Connecting",
            "SYN_RCVD" | "SYN_RECEIVED" => "Accepting",
            "TIME_WAIT" => "Time wait",
            "CLOSED" => "Closed",
            "CLOSE_WAIT" | "FIN_WAIT_1" | "FIN_WAIT_2" | "CLOSING" | "LAST_ACK" => "Closing",
            _ => "",
        },
        pid,
    })
}

/// An address such as `*:22`, `127.0.0.1:80` or `[::1]:631`.
fn address(text: &str, v6: bool) -> Option<SocketAddr> {
    let (host, port) = text.rsplit_once(':')?;
    // `*:*` is a socket that is not bound to a port yet.
    let port = port.parse().ok()?;
    let ip = match host {
        "*" if v6 => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        "*" => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        _ => {
            let host = host.trim_start_matches('[').trim_end_matches(']');
            // A link-local address can name its adapter, as in `fe80::1%en0`.
            let host = host.split('%').next()?;
            host.parse::<IpAddr>().ok()?.to_canonical()
        }
    };
    Some(SocketAddr::new(ip, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_output_of_lsof() {
        let text = "p501\nf9\ntIPv4\nPTCP\nn127.0.0.1:8080->127.0.0.1:50123\nTST=ESTABLISHED\nTQR=0\n\
                    f10\ntIPv6\nPTCP\nn*:22\nTST=LISTEN\n\
                    p77\nf3\ntIPv4\nPUDP\nn*:*\nf4\ntIPv6\nPUDP\nn[fe80::1%en0]:5353\n";
        let connections = parse(text);
        let shown: Vec<String> = connections
            .iter()
            .map(|connection| {
                format!(
                    "{:?} {} {} {:?} {}",
                    connection.pid,
                    connection.protocol.label(),
                    connection.local,
                    connection.remote.map(|remote| remote.port()),
                    connection.state
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                "Some(501) TCP 127.0.0.1:8080 Some(50123) Established",
                "Some(501) TCP [::]:22 None Listening",
                "Some(77) UDP [fe80::1]:5353 None ",
            ]
        );
    }
}
