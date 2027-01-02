use crate::{
    adapters::{self, Adapter},
    counters::Counters,
    instance,
};
use rtm_model::Gpu;
use std::{collections::HashMap, sync::Arc};

/// How many samples pass before looking for adapters again. A new driver or a
/// docking station changes them.
const SCAN: u32 = 30;

/// The GPUs of this computer.
#[derive(Default)]
pub struct Gpus {
    known: Vec<(Adapter, Gpu)>,
    counters: Option<Counters>,
    round: u32,
}

impl Gpus {
    /// Refills `out` with every GPU, in the order of their places on the bus.
    pub fn sample(&mut self, out: &mut Vec<Gpu>) {
        out.clear();
        if self.round.is_multiple_of(SCAN) {
            self.scan();
        }
        self.round = self.round.wrapping_add(1);
        if self.known.is_empty() {
            return;
        }
        let [engines, dedicated, shared] = self
            .counters
            .as_mut()
            .map(Counters::collect)
            .unwrap_or_default();
        let busy = instance::busy(engines.iter());
        let bytes = |values: &crate::counters::Values| {
            let mut sums: HashMap<u64, u64> = HashMap::new();
            for (name, value) in values.iter() {
                if let Some(luid) = instance::luid(name) {
                    *sums.entry(luid).or_default() += value.max(0.0) as u64;
                }
            }
            sums
        };
        let (dedicated, shared) = (bytes(&dedicated), bytes(&shared));
        out.extend(self.known.iter().map(|(adapter, known)| {
            let mut gpu = known.clone();
            gpu.busy = busy.get(&adapter.luid).copied();
            gpu.vram_used = gpu.vram_total.and(dedicated.get(&adapter.luid).copied());
            gpu.shared_used = shared.get(&adapter.luid).copied();
            gpu.temperature = adapter.temperature();
            gpu
        }));
    }

    fn scan(&mut self) {
        self.known = adapters::all()
            .into_iter()
            .filter_map(|adapter| {
                let facts = adapter.facts()?;
                let bus = facts
                    .address
                    .map(|(bus, device, function)| format!("{bus:02x}:{device:02x}.{function}"));
                let total = |bytes: u64| (bytes > 0).then_some(bytes);
                let gpu = Gpu {
                    id: bus
                        .clone()
                        .map_or_else(|| format!("luid {:x}", adapter.luid).into(), Arc::from),
                    name: facts.name.into(),
                    driver_version: facts.driver_version,
                    vram_total: total(facts.dedicated),
                    shared_total: total(facts.shared),
                    bus,
                    ..Gpu::default()
                };
                Some((adapter, gpu))
            })
            .collect();
        self.known.sort_by(|(_, a), (_, b)| a.id.cmp(&b.id));
        if self.counters.is_none() && !self.known.is_empty() {
            self.counters = Counters::open();
        }
    }
}
