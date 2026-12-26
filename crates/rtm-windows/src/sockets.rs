//! Open sockets, and the processes that own them.

use rtm_model::{Connection, Protocol};
use std::{
    ffi::c_void,
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
};
use windows_sys::Win32::{
    Foundation::ERROR_INSUFFICIENT_BUFFER,
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
        MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
    },
    Networking::WinSock::{AF_INET, AF_INET6},
};

pub fn connections() -> io::Result<Vec<Connection>> {
    let (v4, v6) = (u32::from(AF_INET), u32::from(AF_INET6));
    let mut all = Vec::new();
    for row in tcp_table::<MIB_TCPROW_OWNER_PID>(v4)? {
        all.push(tcp(
            row.dwState,
            address4(row.dwLocalAddr, row.dwLocalPort),
            address4(row.dwRemoteAddr, row.dwRemotePort),
            row.dwOwningPid,
        ));
    }
    // Both fail when IPv6 is turned off, which is no reason to hide the rest.
    for row in tcp_table::<MIB_TCP6ROW_OWNER_PID>(v6).unwrap_or_default() {
        all.push(tcp(
            row.dwState,
            address6(row.ucLocalAddr, row.dwLocalPort),
            address6(row.ucRemoteAddr, row.dwRemotePort),
            row.dwOwningPid,
        ));
    }
    for row in udp_table::<MIB_UDPROW_OWNER_PID>(v4)? {
        all.push(udp(
            address4(row.dwLocalAddr, row.dwLocalPort),
            row.dwOwningPid,
        ));
    }
    for row in udp_table::<MIB_UDP6ROW_OWNER_PID>(v6).unwrap_or_default() {
        all.push(udp(
            address6(row.ucLocalAddr, row.dwLocalPort),
            row.dwOwningPid,
        ));
    }
    Ok(all)
}

fn tcp(state: u32, local: SocketAddr, remote: SocketAddr, pid: u32) -> Connection {
    let state = match state {
        1 => "Closed",
        2 => "Listening",
        3 => "Connecting",
        4 => "Accepting",
        5 => "Established",
        6..=10 => "Closing",
        11 => "Time wait",
        _ => "",
    };
    Connection {
        protocol: Protocol::Tcp,
        local,
        remote: (remote.port() != 0 && state != "Listening").then_some(remote),
        state,
        // Windows reports 0 for a connection whose owner has exited.
        pid: (pid != 0).then_some(pid),
    }
}

fn udp(local: SocketAddr, pid: u32) -> Connection {
    Connection {
        protocol: Protocol::Udp,
        local,
        remote: None,
        state: "",
        pid: (pid != 0).then_some(pid),
    }
}

/// Addresses and ports come in network byte order.
fn address4(ip: u32, port: u32) -> SocketAddr {
    SocketAddr::new(
        IpAddr::V4(Ipv4Addr::from(ip.to_ne_bytes())),
        u16::from_be(port as u16),
    )
}

fn address6(ip: [u8; 16], port: u32) -> SocketAddr {
    SocketAddr::new(
        IpAddr::V6(Ipv6Addr::from(ip)).to_canonical(),
        u16::from_be(port as u16),
    )
}

fn tcp_table<Row: Copy>(family: u32) -> io::Result<Vec<Row>> {
    table(|data, size| {
        // SAFETY: `data` is valid for `size` bytes.
        unsafe { GetExtendedTcpTable(data, size, 0, family, TCP_TABLE_OWNER_PID_ALL, 0) }
    })
}

fn udp_table<Row: Copy>(family: u32) -> io::Result<Vec<Row>> {
    table(|data, size| {
        // SAFETY: `data` is valid for `size` bytes.
        unsafe { GetExtendedUdpTable(data, size, 0, family, UDP_TABLE_OWNER_PID, 0) }
    })
}

/// Reads a table that is a 32-bit row count and then the rows. Every row type
/// here only holds 32-bit numbers and bytes, so the rows follow without a gap.
fn table<Row: Copy>(mut query: impl FnMut(*mut c_void, &mut u32) -> u32) -> io::Result<Vec<Row>> {
    let mut words = vec![0u32; 4096];
    loop {
        let mut size = (words.len() * 4) as u32;
        match query(words.as_mut_ptr().cast(), &mut size) {
            0 => break,
            // Leave room, because new sockets open between the two calls.
            ERROR_INSUFFICIENT_BUFFER => {
                let wanted = (size as usize / 4).max(words.len());
                words.resize(wanted + wanted / 4, 0);
            }
            code => return Err(io::Error::from_raw_os_error(code as i32)),
        }
    }
    let fits = (words.len() - 1) * 4 / size_of::<Row>();
    let count = (words[0] as usize).min(fits);
    // SAFETY: `count` rows fit in the buffer after the first word, and any bit
    // pattern is a valid row.
    Ok(unsafe { std::slice::from_raw_parts(words.as_ptr().add(1).cast::<Row>(), count) }.to_vec())
}
