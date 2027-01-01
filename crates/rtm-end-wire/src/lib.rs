//! A request to end processes, and what became of them, as JSON.
//!
//! Start times are strings, because some are larger than the numbers that
//! JavaScript can hold exactly.

use rtm_model::{Action, ActionError, Pid, ProcessKey};
use serde::{Deserialize, Serialize};
use std::io;

#[derive(Serialize)]
struct Request {
    id: u32,
    action: &'static str,
    processes: Vec<Key>,
}

#[derive(Serialize)]
struct Key {
    pid: Pid,
    start: String,
}

#[derive(Serialize, Deserialize)]
struct Answer {
    results: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    pid: Pid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start: Option<String>,
    outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    Done,
    Gone,
    Denied,
    Protected,
    Failed,
}

/// `action` is [`Action::Kill`] or else taken as [`Action::End`].
pub fn request(id: u32, action: Action, processes: &[ProcessKey]) -> String {
    let request = Request {
        id,
        action: if action == Action::Kill {
            "kill"
        } else {
            "end"
        },
        processes: processes
            .iter()
            .map(|key| Key {
                pid: key.pid,
                start: key.start.to_string(),
            })
            .collect(),
    };
    serde_json::to_string(&request).expect("plain data")
}

/// What became of one process.
#[derive(Debug)]
pub struct Verdict {
    pub pid: Pid,
    pub start: Option<u64>,
    pub result: Result<(), ActionError>,
}

pub fn answer(results: &[Verdict]) -> String {
    let results = results
        .iter()
        .map(|one| {
            let (outcome, message) = match &one.result {
                Ok(()) => (Outcome::Done, None),
                Err(error) => {
                    let outcome = match error {
                        ActionError::Gone => Outcome::Gone,
                        ActionError::Denied => Outcome::Denied,
                        ActionError::Protected => Outcome::Protected,
                        ActionError::Os(_) | ActionError::Refused(_) => Outcome::Failed,
                    };
                    let message = match error {
                        ActionError::Os(error) => error.to_string(),
                        error => error.to_string(),
                    };
                    (outcome, Some(message))
                }
            };
            Entry {
                pid: one.pid,
                start: one.start.map(|start| start.to_string()),
                outcome,
                message,
            }
        })
        .collect();
    serde_json::to_string(&Answer { results }).expect("plain data")
}

pub fn read_answer(text: &str) -> Result<Vec<Verdict>, String> {
    let answer: Answer = serde_json::from_str(text)
        .map_err(|error| format!("Not an answer to a request to end: {error}"))?;
    let results = answer.results.into_iter().map(|entry| {
        // A reason of the server's own says more than the usual words.
        let told = |usual: ActionError| match &entry.message {
            Some(why) if *why != usual.to_string() => ActionError::Refused(why.clone()),
            _ => usual,
        };
        let result = match entry.outcome {
            Outcome::Done => Ok(()),
            Outcome::Gone => Err(ActionError::Gone),
            Outcome::Denied => Err(told(ActionError::Denied)),
            Outcome::Protected => Err(told(ActionError::Protected)),
            Outcome::Failed => Err(ActionError::Os(io::Error::other(
                entry.message.unwrap_or_default(),
            ))),
        };
        Verdict {
            pid: entry.pid,
            start: entry.start.and_then(|start| start.parse().ok()),
            result,
        }
    });
    Ok(results.collect())
}
