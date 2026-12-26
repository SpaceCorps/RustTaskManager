//! macOS backend: libproc, Mach and IOKit.
#![cfg(any(target_os = "macos", test))]

mod lsof;

#[cfg(target_os = "macos")]
mod control;
#[cfg(target_os = "macos")]
mod disks;
#[cfg(target_os = "macos")]
mod process;
#[cfg(target_os = "macos")]
mod system;

#[cfg(target_os = "macos")]
pub use backend::MacBackend;
#[cfg(target_os = "macos")]
pub use control::act;

#[cfg(target_os = "macos")]
mod backend {
    use crate::{disks, lsof, process, system};
    use rtm_model::{Backend, Connection, RawSnapshot, SystemInfo, Volume};
    use std::io;

    pub struct MacBackend {
        processes: process::Processes,
        system: system::System,
    }

    impl MacBackend {
        pub fn new() -> io::Result<Self> {
            Ok(Self {
                processes: process::Processes::new(),
                system: system::System::new()?,
            })
        }
    }

    impl Backend for MacBackend {
        fn sample(&mut self, out: &mut RawSnapshot) -> io::Result<()> {
            self.system.sample(out)?;
            disks::sample(&mut out.disks);
            self.processes.sample(&mut out.processes)
        }

        fn info(&mut self) -> SystemInfo {
            system::info()
        }

        fn volumes(&mut self) -> Vec<Volume> {
            system::volumes()
        }

        fn connections(&mut self) -> io::Result<Vec<Connection>> {
            lsof::connections()
        }
    }
}
