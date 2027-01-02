//! The names that Windows gives the instances of its GPU counters, such as
//! `pid_4_luid_0x00000000_0x0000D1E2_phys_0_eng_3_engtype_3D`.

use std::collections::HashMap;

/// The adapter an instance belongs to: the two halves of its LUID as one number.
pub fn luid(name: &str) -> Option<u64> {
    let mut parts = name.split_once("luid_")?.1.split('_');
    let mut half = || u32::from_str_radix(parts.next()?.strip_prefix("0x")?, 16).ok();
    let high = half()?;
    Some(u64::from(high) << 32 | u64::from(half()?))
}

/// How busy each adapter is, in percent. Each instance is what one process does
/// with one engine. The processes of an engine add up, and an adapter is as busy
/// as its busiest engine, which is what Task Manager shows.
pub fn busy<'a>(values: impl IntoIterator<Item = (&'a str, f64)>) -> HashMap<u64, f32> {
    let mut engines: HashMap<(u64, &str), f64> = HashMap::new();
    for (name, value) in values {
        if let Some((adapter, at)) = luid(name).zip(name.find("_phys_")) {
            *engines.entry((adapter, &name[at..])).or_default() += value;
        }
    }
    let mut adapters: HashMap<u64, f32> = HashMap::new();
    for ((adapter, _), value) in engines {
        let most = adapters.entry(adapter).or_default();
        *most = most.max(value.clamp(0.0, 100.0) as f32);
    }
    adapters
}
