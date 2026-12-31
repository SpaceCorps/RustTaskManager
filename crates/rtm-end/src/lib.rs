//! Ends processes that a caller names by ID, or by ID and start time. The
//! system reuses IDs, so with a start time a later process is left alone.

use rtm_model::{Action, ActionError, Pid, Process, ProcessKey, Snapshot};
use rtm_view::descendants;
use std::str::FromStr;

/// One process to end, written `PID` or `PID:START`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub pid: Pid,
    /// `None` means whichever process has the ID now.
    pub start: Option<u64>,
}

impl FromStr for Target {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let (pid, start) = match text.split_once(':') {
            Some((pid, start)) => (pid, Some(start)),
            None => (text, None),
        };
        let wrong = || format!("'{text}' is not PID or PID:START");
        Ok(Self {
            pid: pid.parse().map_err(|_| wrong())?,
            start: start.map(str::parse).transpose().map_err(|_| wrong())?,
        })
    }
}

/// What became of one process.
#[derive(Debug)]
pub struct Ended {
    pub pid: Pid,
    /// The start time of the process, or the one asked for when there is none.
    pub start: Option<u64>,
    /// `None` when no such process is there.
    pub name: Option<String>,
    pub result: Result<(), ActionError>,
}

/// Ends each target with `act`, in the order given. With `tree`, everything a
/// target started goes first.
pub fn end(
    snapshot: &Snapshot,
    targets: &[Target],
    action: Action,
    tree: bool,
    mut act: impl FnMut(&Process, Action) -> Result<(), ActionError>,
) -> Vec<Ended> {
    let mut ended = Vec::new();
    for target in targets {
        let found = snapshot.processes.iter().find(|process| {
            process.key.pid == target.pid
                && target.start.is_none_or(|start| process.key.start == start)
        });
        let Some(process) = found else {
            ended.push(Ended {
                pid: target.pid,
                start: target.start,
                name: None,
                result: Err(ActionError::Gone),
            });
            continue;
        };
        let keys: Vec<ProcessKey> = if tree {
            descendants(snapshot, process.key)
        } else {
            vec![process.key]
        };
        for process in keys.iter().filter_map(|&key| snapshot.find(key)) {
            ended.push(Ended {
                pid: process.key.pid,
                start: Some(process.key.start),
                name: Some(process.text.name.to_string()),
                result: act(process, action),
            });
        }
    }
    ended
}
