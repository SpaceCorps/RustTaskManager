//! A computer that is read somewhere else. The page around the interface hands
//! readings in, and asks what to read next. Where the page says it can end
//! processes there, it also takes the requests and hands the answers back.

use rtm_history::History;
use rtm_model::{Action, ActionError, Pid, ProcessKey, Snapshot, SystemInfo, Volume};
use rtm_rates::Rates;
use rtm_source::{Control, Member, Os, Report, Settings, Sockets, Source, Tally};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io,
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

/// A request to end that has no answer yet.
struct Asked {
    id: u32,
    name: String,
    action: Action,
    processes: Vec<ProcessKey>,
    /// Why some of the processes were left out, if any were.
    refused: Option<String>,
}

#[derive(Default)]
struct Ends {
    last: u32,
    /// Ids of the requests that the page has not taken.
    queued: VecDeque<u32>,
    open: Vec<Asked>,
    reports: VecDeque<Report>,
}

struct Shared {
    ends: RefCell<Ends>,
    can_end: Cell<bool>,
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
            ends: RefCell::default(),
            can_end: Cell::new(false),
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

    /// The page can end processes there. Until it says so, the computer can
    /// only be looked at.
    pub fn allow_ending(&self) {
        self.0.can_end.set(true);
    }

    /// The next request to end, as JSON. Each one is handed out once.
    pub fn ending(&self) -> Option<String> {
        let mut ends = self.0.ends.borrow_mut();
        let id = ends.queued.pop_front()?;
        let asked = ends.open.iter().find(|asked| asked.id == id)?;
        Some(rtm_end_wire::request(id, asked.action, &asked.processes))
    }

    /// Takes over the answer to a request, in the form of `rtm kill --json`.
    pub fn ended(&self, id: u32, text: &str) {
        match rtm_end_wire::read_answer(text) {
            Ok(results) => self.close(id, |processes| {
                let mut results: Vec<_> = results.into_iter().map(Some).collect();
                let mut tally = Tally::default();
                // In the order asked, which decides what a gone process means.
                for key in processes {
                    let answer = results.iter_mut().find(|result| {
                        result.as_ref().is_some_and(|result| {
                            result.pid == key.pid
                                && result.start.is_none_or(|start| start == key.start)
                        })
                    });
                    match answer.and_then(Option::take) {
                        Some(answer) => tally.add(answer.result),
                        None => tally.failure = Some("No answer for this process.".into()),
                    }
                }
                tally
            }),
            Err(error) => self.end_failed(id, error),
        }
    }

    /// Says why a request has no answer.
    pub fn end_failed(&self, id: u32, why: String) {
        self.close(id, |_| Tally {
            done: 0,
            failure: Some(why),
        });
    }

    fn close(&self, id: u32, tally: impl FnOnce(&[ProcessKey]) -> Tally) {
        let mut ends = self.0.ends.borrow_mut();
        let Some(at) = ends.open.iter().position(|asked| asked.id == id) else {
            return;
        };
        let asked = ends.open.remove(at);
        ends.queued.retain(|&queued| queued != id);
        let mut tally = tally(&asked.processes);
        tally.failure = tally.failure.or(asked.refused);
        ends.reports.push_back(Report {
            name: asked.name,
            action: asked.action,
            tally,
        });
        // The list should show what is left without waiting.
        self.0.refresh.set(true);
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
        self.0.can_end.get().then_some(self as &dyn Control)
    }

    fn instructions(&self) -> Option<&'static str> {
        None
    }
}

/// Every answer comes later, so only [`Control::act_all`] does anything.
impl Control for Feed {
    fn is_protected(&self, pid: Pid, name: &str, kernel: bool) -> bool {
        let os = match self.os() {
            Os::Windows => "windows",
            Os::MacOs => "macos",
            Os::Linux => "linux",
        };
        rtm_vital::is_vital(os, pid, name, kernel)
    }

    fn act(&self, _: ProcessKey, _: &str, _: bool, _: Action) -> Result<(), ActionError> {
        Err(ActionError::Os(io::ErrorKind::Unsupported.into()))
    }

    fn start(&self, _: &str, _: bool) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn only_ends(&self) -> bool {
        true
    }

    fn act_all(&self, name: &str, members: &[Member<'_>], action: Action) -> Option<Tally> {
        if !matches!(action, Action::End | Action::Kill) {
            return Some(Tally {
                done: 0,
                failure: Some("Processes can only be ended from here.".into()),
            });
        }
        let mut tally = Tally::default();
        let mut processes = Vec::new();
        for member in members {
            if self.is_protected(member.key.pid, member.name, member.kernel) {
                tally.add(Err(ActionError::Protected));
            } else {
                processes.push(member.key);
            }
        }
        if processes.is_empty() {
            return Some(tally);
        }
        let mut ends = self.0.ends.borrow_mut();
        ends.last = ends.last.wrapping_add(1);
        let id = ends.last;
        ends.queued.push_back(id);
        ends.open.push(Asked {
            id,
            name: name.to_owned(),
            action,
            processes,
            refused: tally.failure,
        });
        None
    }

    fn report(&self) -> Option<Report> {
        self.0.ends.borrow_mut().reports.pop_front()
    }
}
