use rtm_end_wire::{Verdict, answer, read_answer, request};
use rtm_model::{Action, ActionError, ProcessKey};

#[test]
fn a_request_keeps_large_start_times_exact() {
    let key = ProcessKey {
        pid: 7,
        start: 133_800_000_000_000_001,
    };
    assert_eq!(
        request(3, Action::Kill, &[key]),
        r#"{"id":3,"action":"kill","processes":[{"pid":7,"start":"133800000000000001"}]}"#
    );
    assert!(request(4, Action::End, &[]).contains(r#""action":"end""#));
}

#[test]
fn answers_go_there_and_back() {
    let one = |pid, result| Verdict {
        pid,
        start: Some(9),
        result,
    };
    let text = answer(&[
        one(1, Ok(())),
        one(2, Err(ActionError::Gone)),
        one(3, Err(ActionError::Denied)),
        one(4, Err(ActionError::Protected)),
        one(5, Err(ActionError::Os(std::io::Error::other("odd")))),
    ]);
    assert!(text.starts_with(r#"{"results":[{"pid":1,"start":"9","outcome":"done"},"#));
    let back = read_answer(&text).unwrap();
    assert!(back[0].result.is_ok());
    assert!(matches!(back[1].result, Err(ActionError::Gone)));
    assert!(matches!(back[2].result, Err(ActionError::Denied)));
    assert!(matches!(back[3].result, Err(ActionError::Protected)));
    let odd = back[4].result.as_ref().unwrap_err().to_string();
    assert_eq!(odd, "The system reported an error: odd");
    assert!(read_answer("nonsense").is_err());
}

#[test]
fn a_reason_of_the_server_is_kept() {
    let text = r#"{"results":[
        {"pid":1,"outcome":"denied","message":"Not permitted: it is not a process of a job"},
        {"pid":2,"outcome":"protected","message":"This process is never ended from here"},
        {"pid":3,"outcome":"gone","message":"The process has already exited"}]}"#;
    let back = read_answer(text).unwrap();
    let why = |at: usize| back[at].result.as_ref().unwrap_err().to_string();
    assert_eq!(why(0), "Not permitted: it is not a process of a job");
    assert_eq!(why(1), "This process is never ended from here");
    assert!(matches!(back[2].result, Err(ActionError::Gone)));
}
