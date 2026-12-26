//! Measures the parts of the program that repeat all the time.

use crate::table::{Align, Table};
use rtm_engine::Sampler;
use rtm_simd::{Level, Needle, min_max_with};
use rtm_view::{Layout, Query, SortKey, rows};
use rustc_hash::FxHashSet;
use std::{hint::black_box, io, time::Instant};

/// The middle of `runs` measurements, in microseconds.
fn median(runs: usize, mut work: impl FnMut()) -> f64 {
    let mut times: Vec<f64> = (0..runs)
        .map(|_| {
            let start = Instant::now();
            work();
            start.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[runs / 2]
}

pub fn run() -> io::Result<String> {
    let mut sampler = Sampler::new(rtm_platform::backend()?);
    let start = Instant::now();
    sampler.sample()?;
    let first = start.elapsed().as_secs_f64() * 1e6;
    let mut result = Ok(());
    let next = median(100, || {
        if let Err(error) = sampler.sample() {
            result = Err(error);
        }
    });
    result?;
    let snapshot = sampler.sample()?;

    let mut table = Table::new(&[("MEASUREMENT", Align::Left), ("TIME", Align::Right)]);
    let mut add = |name: String, time: f64| table.row([name, format!("{time:.1} µs")]);
    let count = snapshot.processes.len();
    add(format!("First sample of {count} processes"), first);
    add("Each later sample".into(), next);
    for (layout, name) in [
        (Layout::List, "list"),
        (Layout::Apps, "apps"),
        (Layout::Tree, "tree"),
    ] {
        let query = Query::new(layout, SortKey::Cpu);
        let toggled = FxHashSet::default();
        let time = median(100, || {
            black_box(rows(&snapshot, &query, &toggled));
        });
        add(format!("Sort rows as {name}"), time);
    }

    // Fixed input, so results from different computers compare.
    let command = "/opt/Browser/browser --type=renderer --lang=en-US --field-trial-handle=171 \
                   --enable-features=Everything --origin-trial-public-key=dRCs+TocuKkocNKa0AtZ4aw \
                   --renderer-client-id=77 --time-ticks-at-unix-epoch=-1766731024 --seatbelt=9";
    let values: Vec<f32> = (0..3600).map(|index| (index * 37 % 101) as f32).collect();
    for &level in Level::available() {
        let needle = Needle::with_level("not there", level);
        let time = median(500, || {
            for _ in 0..1000 {
                black_box(needle.is_in(black_box(command)));
            }
        });
        add(
            format!("Search 1000 long command lines, {}", level.label()),
            time,
        );
    }
    for &level in Level::available() {
        let time = median(500, || {
            black_box(min_max_with(black_box(&values), level));
        });
        add(format!("Scan a one hour chart, {}", level.label()), time);
    }
    Ok(format!(
        "{table}\nIn use on this CPU: {}\n",
        Level::best().label()
    ))
}
