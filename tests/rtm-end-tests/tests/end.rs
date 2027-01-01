use rtm_end::{Target, end};
use rtm_engine::Sampler;
use rtm_model::{Action, ActionError};
use std::{
    process::{Child, Command, Stdio},
    thread::sleep,
    time::Duration,
};

/// A program that waits until it is ended.
fn waiting() -> Child {
    let (program, args): (&str, &[&str]) = if cfg!(windows) {
        ("ping", &["-n", "60", "127.0.0.1"])
    } else {
        ("sleep", &["60"])
    };
    Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn targets_are_a_pid_with_or_without_a_start() {
    let bare: Target = "12".parse().unwrap();
    assert_eq!((bare.pid, bare.start), (12, None));
    let keyed: Target = "12:34".parse().unwrap();
    assert_eq!((keyed.pid, keyed.start), (12, Some(34)));
    for wrong in ["", "x", "12:", ":34", "12:34:5", "-1", "12:-3"] {
        assert!(wrong.parse::<Target>().is_err(), "{wrong}");
    }
}

#[test]
fn another_start_time_is_left_alone() {
    let mut child = waiting();
    let pid = child.id();
    sleep(Duration::from_millis(200));
    let mut sampler = Sampler::new(rtm_platform::backend().unwrap());
    let snapshot = sampler.sample().unwrap();
    let key = snapshot
        .processes
        .iter()
        .find(|process| process.key.pid == pid)
        .unwrap()
        .key;
    let kill = |start| {
        let target = Target {
            pid,
            start: Some(start),
        };
        end(
            &snapshot,
            &[target],
            Action::Kill,
            false,
            |process, action| {
                rtm_platform::act(process.key, &process.text.name, process.kernel, action)
            },
        )
    };

    let refused = kill(key.start + 1);
    assert!(matches!(refused[0].result, Err(ActionError::Gone)));
    assert!(refused[0].name.is_none());
    sleep(Duration::from_millis(200));
    assert!(child.try_wait().unwrap().is_none(), "it was ended");

    assert!(kill(key.start)[0].result.is_ok());
    child.wait().unwrap();
    // The snapshot is old now, and the system refuses on its own.
    assert!(matches!(kill(key.start)[0].result, Err(ActionError::Gone)));
}

#[test]
fn vital_processes_depend_on_the_system() {
    use rtm_vital::is_vital;
    assert!(is_vital("linux", 1, "init", false));
    assert!(is_vital("linux", 50, "kworker", true));
    assert!(!is_vital("linux", 4, "bash", false));
    assert!(is_vital("windows", 4, "System", false));
    assert!(is_vital("windows", 80, "LSASS.EXE", false));
    assert!(!is_vital("linux", 80, "lsass.exe", false));
    assert!(is_vital("macos", 80, "launchd", false));
}
