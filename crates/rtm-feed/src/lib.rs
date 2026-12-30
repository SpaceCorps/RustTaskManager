//! A computer that is read somewhere else. The page around the interface hands
//! readings in, and asks what to read next.

use rtm_history::History;
use rtm_model::{Snapshot, SystemInfo, Volume};
use rtm_rates::Rates;
use rtm_source::{Control, Os, Settings, Sockets, Source};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// What the interface wants from whoever fetches the readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub interval: Duration,
    pub paused: bool,
    pub sockets: bool,
    /// Read now, without waiting for the interval.
    pub now: bool,
}

#[derive(Default)]
struct State {
    rates: Rates,
    history: History,
    snapshot: Option<Arc<Snapshot>>,
    info: Arc<SystemInfo>,
    volumes: Arc<[Volume]>,
    sockets: Sockets,
    error: Option<String>,
    os: Os,
    /// The time of the latest reading there, and when it came, by the clock here.
    read: Option<(SystemTime, Duration)>,
}

struct Shared {
    state: RefCell<State>,
    settings: Cell<Settings>,
    refresh: Cell<bool>,
    /// Time since any fixed moment, here.
    clock: Box<dyn Fn() -> Duration>,
}

/// Clones share one computer, so the page keeps one and the interface another.
#[derive(Clone)]
pub struct Feed(Rc<Shared>);

impl Feed {
    pub fn new(clock: impl Fn() -> Duration + 'static) -> Self {
        Self(Rc::new(Shared {
            state: RefCell::default(),
            settings: Cell::default(),
            refresh: Cell::new(false),
            clock: Box::new(clock),
        }))
    }

    /// Sets the interval to start with, which a kept choice then replaces.
    pub fn start_at(&self, interval: Duration) {
        let settings = self.0.settings.get();
        self.0.settings.set(Settings {
            interval,
            ..settings
        });
    }

    /// Takes over a reading in the form of `rtm reading`.
    pub fn reading(&self, text: &str) {
        let contents = match rtm_wire::decode(text) {
            Ok(contents) => contents,
            Err(error) => return self.failed(error),
        };
        let mut state = self.0.state.borrow_mut();
        state.error = None;
        match contents.sockets {
            Some(Ok(list)) => {
                state.sockets = Sockets {
                    list: Some(list.into()),
                    error: None,
                }
            }
            Some(Err(error)) => state.sockets.error = Some(error),
            None => {}
        }
        // The same moment again would give every rate as zero.
        if state.read.is_some_and(|(at, _)| at >= contents.at) {
            return;
        }
        let since_epoch = contents.at.duration_since(UNIX_EPOCH).unwrap_or_default();
        let first = state.snapshot.is_none();
        let snapshot = state.rates.compare(&contents.raw, since_epoch, contents.at);
        // The first sample has no rates, so it would draw a false zero.
        if !first {
            state.history.push(&snapshot);
        }
        state.snapshot = Some(Arc::new(snapshot));
        state.info = Arc::new(contents.info);
        state.volumes = contents.volumes.into();
        state.os = match contents.os.as_str() {
            "windows" => Os::Windows,
            "macos" => Os::MacOs,
            _ => Os::Linux,
        };
        state.read = Some((contents.at, (self.0.clock)()));
    }

    pub fn failed(&self, why: String) {
        self.0.state.borrow_mut().error = Some(why);
    }

    /// Asking takes the wish to read now, so it is answered once.
    pub fn wanted(&self) -> Wanted {
        let settings = self.0.settings.get();
        // Rates need two readings, so the second one comes soon. A computer
        // that does not answer is not asked faster.
        let state = self.0.state.borrow();
        let second =
            state.snapshot.is_some() && state.history.moments.is_empty() && state.error.is_none();
        Wanted {
            interval: if second {
                Duration::from_millis(500)
            } else {
                settings.interval
            },
            paused: settings.paused,
            sockets: settings.sockets,
            now: self.0.refresh.replace(false),
        }
    }
}

impl Source for Feed {
    fn settings(&self) -> Settings {
        self.0.settings.get()
    }

    fn set(&self, settings: Settings) {
        let before = self.0.settings.replace(settings);
        // The ports should not wait for the next interval.
        if settings.sockets && !before.sockets {
            self.refresh();
        }
    }

    fn refresh(&self) {
        self.0.refresh.set(true);
    }

    fn snapshot(&self) -> Option<Arc<Snapshot>> {
        self.0.state.borrow().snapshot.clone()
    }

    fn info(&self) -> Arc<SystemInfo> {
        Arc::clone(&self.0.state.borrow().info)
    }

    fn volumes(&self) -> Arc<[Volume]> {
        Arc::clone(&self.0.state.borrow().volumes)
    }

    fn sockets(&self) -> Sockets {
        self.0.state.borrow().sockets.clone()
    }

    fn error(&self) -> Option<String> {
        self.0.state.borrow().error.clone()
    }

    fn history(&self, read: &mut dyn FnMut(&History)) {
        read(&self.0.state.borrow().history);
    }

    fn os(&self) -> Os {
        self.0.state.borrow().os
    }

    fn now(&self) -> SystemTime {
        // The clocks of the two computers can differ, so count from the reading.
        match self.0.state.borrow().read {
            Some((at, came)) => at + (self.0.clock)().saturating_sub(came),
            None => UNIX_EPOCH,
        }
    }

    fn control(&self) -> Option<&dyn Control> {
        None
    }

    fn instructions(&self) -> Option<&'static str> {
        None
    }
}
