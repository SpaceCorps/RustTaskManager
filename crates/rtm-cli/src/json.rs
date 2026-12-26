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
