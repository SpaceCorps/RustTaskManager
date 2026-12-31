//! JSON output. Sizes are in bytes, rates in bytes per second, and an unknown
//! value is `null`.

use rtm_model::{Connection, Device, Pid, Snapshot, Volume};
use rtm_view::{Query, rows};
use rustc_hash::FxHashSet;
use serde_json::{Result, Value, json};

fn finish(value: &Value) -> Result<String> {
    Ok(serde_json::to_string_pretty(value)? + "\n")
}

pub fn processes(snapshot: &Snapshot, query: &Query, limit: Option<usize>) -> Result<String> {
    let rows = rows(snapshot, query, &FxHashSet::default());
    let list: Vec<Value> = rows
        .iter()
        .take(limit.unwrap_or(usize::MAX))
        .map(|row| {
            let process = &snapshot.processes[row.index];
            json!({
                "pid": process.key.pid,
                // Text, as some are too large for the numbers of JavaScript.
                "start": process.key.start.to_string(),
                "parent": process.parent,
                "name": process.text.name,
                "command": process.text.command,
                "user": process.text.user,
                "state": process.state.label(),
                "processes": row.count,
                "threads": row.totals.threads,
                "cpu_percent": row.totals.cpu,
                "memory": row.totals.memory,
                "read_rate": row.totals.io.map(|io| io.0),
                "write_rate": row.totals.io.map(|io| io.1),
            })
        })
        .collect();
    finish(&list.into())
}

pub fn status(snapshot: &Snapshot, volumes: &[Volume]) -> Result<String> {
    let devices = |devices: &[Device], input: &str, output: &str| -> Value {
        devices
            .iter()
            .map(
                |device| json!({"name": &*device.name, input: device.input, output: device.output}),
            )
            .collect()
    };
    finish(&json!({
        "cpu_percent": snapshot.cpu,
        "cores_percent": snapshot.cores,
        "memory": {
            "total": snapshot.memory.total,
            "used": snapshot.memory.used,
            "swap_total": snapshot.memory.swap_total,
            "swap_used": snapshot.memory.swap_used,
        },
        "disks": devices(&snapshot.disks, "read_rate", "write_rate"),
        "networks": devices(&snapshot.networks, "receive_rate", "send_rate"),
        "gpus": snapshot.gpus.iter().map(|gpu| json!({
            "name": &*gpu.name,
            "driver": gpu.driver,
            "driver_version": gpu.driver_version,
            "busy_percent": gpu.busy,
            "memory_used": gpu.vram_used,
            "memory_total": gpu.vram_total,
            "shared_memory_used": gpu.shared_used,
            "shared_memory_total": gpu.shared_total,
            "temperature_celsius": gpu.temperature,
            "power_watts": gpu.power,
            "clock_mhz": gpu.clock_mhz,
            "pcie_link_speed": gpu.link_speed,
            "pcie_link_width": gpu.link_width,
            "vbios": gpu.vbios,
            "bus": gpu.bus,
        })).collect::<Value>(),
        "volumes": volumes.iter().map(|volume| json!({
            "mount": volume.mount,
            "total": volume.total,
            "free": volume.free,
        })).collect::<Value>(),
        "processes": snapshot.processes.len(),
    }))
}

pub fn connections<'a>(
    connections: &[Connection],
    name: impl Fn(Option<Pid>) -> &'a str,
) -> Result<String> {
    let list: Vec<Value> = connections
        .iter()
        .map(|connection| {
            json!({
                "protocol": connection.protocol.label(),
                "local": connection.local.to_string(),
                "remote": connection.remote.map(|remote| remote.to_string()),
                "state": connection.state,
                "pid": connection.pid,
                "name": name(connection.pid),
            })
        })
        .collect();
    finish(&list.into())
}
