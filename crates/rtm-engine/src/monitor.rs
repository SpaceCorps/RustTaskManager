use crate::{History, Sampler};
use rtm_model::{Connection, Snapshot, SystemInfo, Volume};
use std::{
    io,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

/// How often to look at the size of each volume, which changes slowly.
const VOLUME_INTERVAL: Duration = Duration::from_secs(10);
const SOCKET_INTERVAL: Duration = Duration::from_secs(2);
/// Rates need two samples, so take the second one soon after the start.
const FIRST_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub interval: Duration,
    pub paused: bool,
    /// Whether somebody looks at the sockets. Listing them is slow.
    pub sockets: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(1),
            paused: false,
            sockets: false,
        }
    }
}

/// The answer to the latest socket listing.
#[derive(Clone, Debug, Default)]
pub struct Sockets {
    /// `None` until the first listing is done.
    pub list: Option<Arc<[Connection]>>,
    pub error: Option<String>,
}

#[derive(Default)]
struct State {
    settings: Settings,
    refresh: bool,
    stop: bool,
    snapshot: Option<Arc<Snapshot>>,
    history: History,
    info: Arc<SystemInfo>,
    volumes: Arc<[Volume]>,
    sockets: Sockets,
    error: Option<String>,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    notify: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits up to `limit`, or until the state changes.
    fn wait<'a>(&self, state: MutexGuard<'a, State>, limit: Duration) -> MutexGuard<'a, State> {
        self.changed
            .wait_timeout(state, limit)
            .unwrap_or_else(PoisonError::into_inner)
            .0
    }
}

/// Samples the system on its own threads, so a slow system call never blocks
/// the window.
pub struct Monitor {
    shared: Arc<Shared>,
}

impl Monitor {
    /// Calls `notify` from another thread whenever there is something new.
    pub fn start(notify: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let sampler = Sampler::new(rtm_platform::backend()?);
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            changed: Condvar::new(),
            notify: Box::new(notify),
        });
        let for_samples = Arc::clone(&shared);
        thread::Builder::new()
            .name("sampler".into())
            .spawn(move || run_sampler(&for_samples, sampler))?;
        let for_sockets = Arc::clone(&shared);
        thread::Builder::new()
            .name("sockets".into())
            .spawn(move || run_sockets(&for_sockets))?;
        Ok(Self { shared })
    }

    pub fn settings(&self) -> Settings {
        self.shared.lock().settings
    }

    pub fn set(&self, settings: Settings) {
        let mut state = self.shared.lock();
        if state.settings != settings {
            state.settings = settings;
            self.shared.changed.notify_all();
        }
    }

    /// Samples now instead of at the next interval, for example after an action.
    pub fn refresh(&self) {
        self.shared.lock().refresh = true;
        self.shared.changed.notify_all();
    }

    pub fn snapshot(&self) -> Option<Arc<Snapshot>> {
        self.shared.lock().snapshot.clone()
    }

    pub fn info(&self) -> Arc<SystemInfo> {
        Arc::clone(&self.shared.lock().info)
    }

    pub fn volumes(&self) -> Arc<[Volume]> {
        Arc::clone(&self.shared.lock().volumes)
    }

    pub fn sockets(&self) -> Sockets {
        self.shared.lock().sockets.clone()
    }

    /// Why the latest sample failed, if it did.
    pub fn error(&self) -> Option<String> {
        self.shared.lock().error.clone()
    }

    /// Runs `read` on the history. Sampling waits meanwhile, so be quick.
    pub fn with_history<T>(&self, read: impl FnOnce(&History) -> T) -> T {
        read(&self.shared.lock().history)
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.changed.notify_all();
    }
}

fn run_sampler(shared: &Shared, mut sampler: Sampler) {
    let info = Arc::new(sampler.info());
    shared.lock().info = info;
    let mut next = Instant::now();
    let mut next_volumes = Instant::now();
    loop {
        // System calls run without the lock.
        let started = Instant::now();
        let volumes = (started >= next_volumes).then(|| {
            next_volumes = started + VOLUME_INTERVAL;
            sampler.volumes()
        });
        let result = sampler.sample();
        let mut state = shared.lock();
        if let Some(volumes) = volumes {
            state.volumes = volumes.into();
        }
        let first = state.snapshot.is_none();
        match result {
            Ok(snapshot) => {
                // The first sample has no rates, so it would draw a false zero.
                if !first {
                    state.history.push(&snapshot);
                }
                state.snapshot = Some(Arc::new(snapshot));
                state.error = None;
            }
            Err(error) => state.error = Some(error.to_string()),
        }
        drop(state);
        (shared.notify)();

        // A fixed beat, so the time of a sample doesn't add to the interval.
        // After a pause or a suspend, start a new beat instead of catching up.
        let mut state = shared.lock();
        let interval = |state: &State| {
            if first {
                FIRST_INTERVAL
            } else {
                state.settings.interval
            }
        };
        next = (next + interval(&state)).max(started + interval(&state) / 2);
        loop {
            if state.stop {
                return;
            }
            let now = Instant::now();
            let due = now >= next && !state.settings.paused;
            if state.refresh || due {
                state.refresh = false;
                break;
            }
            // A shorter interval takes effect at once.
            next = next.min(now + interval(&state));
            let limit = if state.settings.paused {
                Duration::from_secs(3600)
            } else {
                next - now
            };
            state = shared.wait(state, limit);
        }
    }
}

fn run_sockets(shared: &Shared) {
    // A separate backend, so the two threads never wait for each other.
    let mut backend = rtm_platform::backend();
    loop {
        let mut state = shared.lock();
        while !state.settings.sockets && !state.stop {
            state = shared.wait(state, Duration::from_secs(3600));
        }
        if state.stop {
            return;
        }
        drop(state);
        let result = match &mut backend {
            Ok(backend) => backend.connections(),
            Err(error) => Err(io::Error::other(error.to_string())),
        };
        let mut state = shared.lock();
        match result {
            Ok(list) => {
                state.sockets = Sockets {
                    list: Some(list.into()),
                    error: None,
                }
            }
            Err(error) => state.sockets.error = Some(error.to_string()),
        }
        drop(state);
        (shared.notify)();
        let until = Instant::now() + SOCKET_INTERVAL;
        let mut state = shared.lock();
        while let Some(left) = until.checked_duration_since(Instant::now())
            && !left.is_zero()
            && !state.stop
        {
            state = shared.wait(state, left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn samples_until_paused() {
        let (sender, receiver) = mpsc::channel();
        let monitor = Monitor::start(move || {
            let _ = sender.send(());
        })
        .unwrap();
        monitor.set(Settings {
            interval: Duration::from_millis(50),
            ..Settings::default()
        });
        for _ in 0..4 {
            receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        let snapshot = monitor.snapshot().unwrap();
        assert!(snapshot.find(own_key(&snapshot)).is_some());
        assert!(monitor.with_history(|history| history.cpu.values().len()) >= 3);

        monitor.set(Settings {
            paused: true,
            ..monitor.settings()
        });
        thread::sleep(Duration::from_millis(200));
        while receiver.try_recv().is_ok() {}
        let number = monitor.snapshot().unwrap().number;
        thread::sleep(Duration::from_millis(200));
        assert_eq!(monitor.snapshot().unwrap().number, number);
        // A refresh works while paused.
        monitor.refresh();
        receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(monitor.snapshot().unwrap().number, number + 1);
    }

    fn own_key(snapshot: &Snapshot) -> rtm_model::ProcessKey {
        let me = std::process::id();
        let found = snapshot
            .processes
            .iter()
            .find(|process| process.key.pid == me);
        found.unwrap().key
    }
}
