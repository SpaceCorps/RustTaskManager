//! Runs the backend of this machine against real processes. The same tests run
//! on every operating system.

use rtm_model::{
    Action, ActionError, Backend, Priority, ProcessKey, ProcessState, RawProcess, RawSnapshot,
};
use std::{
    hint::black_box,
    net::{TcpListener, UdpSocket},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

/// Not a test. The tests below start this program again with this name to get a
/// child process that behaves the same on every system.
#[test]
#[ignore = "helper process"]
fn helper_sleeps() {
    sleep(Duration::from_secs(60));
}

struct Helper(Child);

impl Helper {
    fn start() -> Self {
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "helper_sleeps", "--ignored"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        sleep(Duration::from_millis(500));
        Self(child)
    }

    fn read(&self, backend: &mut dyn Backend) -> RawProcess {
        find(backend, self.0.id()).expect("the helper is listed")
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn find(backend: &mut dyn Backend, pid: u32) -> Option<RawProcess> {
    let mut snapshot = RawSnapshot::default();
    backend.sample(&mut snapshot).unwrap();
    snapshot
        .processes
        .into_iter()
        .find(|process| process.key.pid == pid)
}

fn act(process: &RawProcess, action: Action) -> Result<(), ActionError> {
    rtm_platform::act(process.key, &process.text.name, process.kernel, action)
}

#[test]
fn describes_a_process() {
    let mut backend = rtm_platform::backend().unwrap();
    let helper = Helper::start();
    let process = helper.read(&mut *backend);
    assert_eq!(process.parent, std::process::id());
    assert!(process.text.name.starts_with("live-"), "{process:?}");
    assert!(
        process.text.command.contains("helper_sleeps"),
        "{process:?}"
    );
    assert!(!process.text.user.is_empty(), "{process:?}");
    assert!(process.threads >= 1);
    assert!(process.key.start > 0);
    assert!(!process.kernel);
    assert!((64 << 10..1 << 30).contains(&process.memory.unwrap()));
    // The identity stays the same between samples.
    assert_eq!(helper.read(&mut *backend).key, process.key);
}

#[test]
fn counts_cpu_time() {
    let mut backend = rtm_platform::backend().unwrap();
    let me = std::process::id();
    let before = find(&mut *backend, me).unwrap().cpu_ns.unwrap();
    let start = Instant::now();
    let mut value = 0u64;
    while start.elapsed() < Duration::from_secs(1) {
        value = black_box(value.wrapping_mul(31).wrapping_add(7));
    }
    let used = find(&mut *backend, me).unwrap().cpu_ns.unwrap() - before;
    // Other tests run in this process too, so only the lower limit is tight.
    assert!((400_000_000..30_000_000_000).contains(&used), "{used} ns");
}

#[test]
fn reads_the_whole_system() {
    let mut backend = rtm_platform::backend().unwrap();
    let (mut first, mut second) = (RawSnapshot::default(), RawSnapshot::default());
    backend.sample(&mut first).unwrap();
    sleep(Duration::from_millis(500));
    backend.sample(&mut second).unwrap();
    let cores = std::thread::available_parallelism().unwrap().get();
    assert!(first.cores.len() >= cores);
    assert_eq!(first.cores.len(), second.cores.len());
    for (before, after) in first.cores.iter().zip(&second.cores) {
        assert!(after.total > before.total, "{before:?} {after:?}");
        assert!(after.total - before.total >= after.busy - before.busy);
    }
    assert!(second.memory.total > 256 << 20);
    assert!((1..second.memory.total).contains(&second.memory.used));
    assert!(second.memory.swap_used <= second.memory.swap_total);
    for volume in backend.volumes() {
        assert!(
            volume.total > 0 && volume.free <= volume.total,
            "{volume:?}"
        );
    }
}

#[test]
fn suspends_resumes_and_ends() {
    let mut backend = rtm_platform::backend().unwrap();
    let mut helper = Helper::start();
    let process = helper.read(&mut *backend);

    act(&process, Action::Suspend).unwrap();
    sleep(Duration::from_millis(200));
    assert_eq!(helper.read(&mut *backend).state, ProcessState::Stopped);
    act(&process, Action::Resume).unwrap();
    sleep(Duration::from_millis(200));
    assert_ne!(helper.read(&mut *backend).state, ProcessState::Stopped);

    act(&process, Action::SetPriority(Priority::Low)).unwrap();
    assert_eq!(helper.read(&mut *backend).priority, Some(Priority::Low));

    act(&process, Action::End).unwrap();
    assert!(!helper.0.wait().unwrap().success());
    assert!(matches!(
        act(&process, Action::Kill),
        Err(ActionError::Gone)
    ));
}

#[test]
fn never_touches_the_wrong_process() {
    let mut backend = rtm_platform::backend().unwrap();
    let mut helper = Helper::start();
    let mut process = helper.read(&mut *backend);
    // The same ID with another start time is another process.
    process.key.start += 1;
    assert!(matches!(
        act(&process, Action::Kill),
        Err(ActionError::Gone)
    ));
    assert!(helper.0.try_wait().unwrap().is_none(), "still running");

    let me = ProcessKey {
        pid: std::process::id(),
        start: 0,
    };
    assert!(matches!(
        rtm_platform::act(me, "live", false, Action::Kill),
        Err(ActionError::Protected)
    ));
}

#[test]
fn finds_the_owner_of_a_port() {
    let mut backend = rtm_platform::backend().unwrap();
    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    let connections = backend.connections().unwrap();
    for address in [tcp.local_addr().unwrap(), udp.local_addr().unwrap()] {
        let found = connections
            .iter()
            .find(|connection| connection.local == address)
            .unwrap_or_else(|| panic!("{address} is listed"));
        assert_eq!(found.pid, Some(std::process::id()));
        assert_eq!(found.remote, None);
    }
}

#[test]
fn the_computer_and_this_program_have_names() {
    let mut backend = rtm_platform::backend().unwrap();
    let info = backend.info();
    // Arm on Linux tells the maker of the CPU as a number only.
    if !cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        assert!(!info.cpu_name.is_empty());
    }
    assert!(info.cores.is_none_or(|cores| cores > 0));
    assert!(
        info.booted
            .is_some_and(|at| at < std::time::SystemTime::now())
    );
    let this = find(&mut *backend, std::process::id()).unwrap();
    let path = std::path::Path::new(&this.text.path);
    let expected = std::env::current_exe().unwrap();
    assert_eq!(path.file_name(), expected.file_name());
}
