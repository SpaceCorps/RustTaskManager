//! This computer, read by the engine in the background.

use rtm_engine::Monitor;
use rtm_history::History;
use rtm_model::{Action, ActionError, Pid, ProcessKey, Snapshot, SystemInfo, Volume};
use rtm_source::{Control, Os, Settings, Sockets, Source};
use std::{io, sync::Arc, time::SystemTime};

pub struct Local(pub Monitor);

impl Source for Local {
    fn settings(&self) -> Settings {
        self.0.settings()
    }

    fn set(&self, settings: Settings) {
        self.0.set(settings);
    }

    fn refresh(&self) {
        self.0.refresh();
    }

    fn snapshot(&self) -> Option<Arc<Snapshot>> {
        self.0.snapshot()
    }

    fn info(&self) -> Arc<SystemInfo> {
        self.0.info()
    }

    fn volumes(&self) -> Arc<[Volume]> {
        self.0.volumes()
    }

    fn sockets(&self) -> Sockets {
        self.0.sockets()
    }

    fn error(&self) -> Option<String> {
        self.0.error()
    }

    fn history(&self, read: &mut dyn FnMut(&History)) {
        self.0.with_history(read);
    }

    fn os(&self) -> Os {
        Os::current()
    }

    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn control(&self) -> Option<&dyn Control> {
        Some(self)
    }

    fn instructions(&self) -> Option<&'static str> {
        Some(rtm_simd::Level::best().label())
    }
}

impl Control for Local {
    fn is_protected(&self, pid: Pid, name: &str, kernel: bool) -> bool {
        rtm_platform::is_protected(pid, name, kernel)
    }

    fn act(
        &self,
        key: ProcessKey,
        name: &str,
        kernel: bool,
        action: Action,
    ) -> Result<(), ActionError> {
        rtm_platform::act(key, name, kernel, action)
    }

    fn start(&self, command: &str, elevated: bool) -> io::Result<()> {
        rtm_platform::start(command, elevated)
    }
}
