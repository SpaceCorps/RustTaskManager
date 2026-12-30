use rtm_model::{Backend, RawSnapshot, Snapshot, SystemInfo, Volume};
use rtm_rates::Rates;
use std::{
    io,
    time::{Instant, SystemTime},
};

/// Reads the system, and compares each reading with the one before.
pub struct Sampler {
    backend: Box<dyn Backend>,
    raw: RawSnapshot,
    rates: Rates,
    origin: Instant,
}

impl Sampler {
    pub fn new(backend: Box<dyn Backend>) -> Self {
        Self {
            backend,
            raw: RawSnapshot::default(),
            rates: Rates::default(),
            origin: Instant::now(),
        }
    }

    /// All rates are zero in the first snapshot.
    pub fn sample(&mut self) -> io::Result<Snapshot> {
        self.backend.sample(&mut self.raw)?;
        let at = self.origin.elapsed();
        Ok(self.rates.compare(&self.raw, at, SystemTime::now()))
    }

    pub fn info(&mut self) -> SystemInfo {
        self.backend.info()
    }

    pub fn volumes(&mut self) -> Vec<Volume> {
        self.backend.volumes()
    }
}
