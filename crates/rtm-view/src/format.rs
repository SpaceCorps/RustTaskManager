//! Numbers as text.

use std::time::Duration;

const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];

/// Three digits at most, so columns stay narrow: `9.8 MiB`, `120 MiB`.
pub fn bytes(value: u64) -> String {
    let mut scaled = value as f64;
    let mut unit = 0;
    // 999.5 rounds up to four digits.
    while scaled >= 999.5 && unit + 1 < UNITS.len() {
        scaled /= 1024.0;
        unit += 1;
    }
    let digits = usize::from(unit > 0 && scaled < 99.95);
    format!("{scaled:.digits$} {}", UNITS[unit])
}

pub fn rate(per_second: u64) -> String {
    format!("{}/s", bytes(per_second))
}

pub fn percent(value: f32) -> String {
    // Rounds before choosing, so 9.96 does not become "10.0%" next to "10%".
    if value < 99.95 {
        format!("{value:.1}%")
    } else {
        format!("{value:.0}%")
    }
}

/// How long ago something was: `45 s`, `3 min 20 s`.
pub fn ago(age: Duration) -> String {
    let seconds = age.as_secs();
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min {} s", seconds / 60, seconds % 60),
        _ => format!("{} h {} min", seconds / 3600, seconds / 60 % 60),
    }
}

/// Days, hours, minutes and seconds, like "1:02:03:04".
pub fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    format!(
        "{}:{:02}:{:02}:{:02}",
        seconds / 86_400,
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub fn celsius(degrees: f32) -> String {
    format!("{degrees:.0} \u{b0}C")
}

pub fn watts(watts: f32) -> String {
    format!("{watts:.1} W")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_have_at_most_three_digits() {
        let cases = [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "1.0 KiB"),
            (1536, "1.5 KiB"),
            (120 << 20, "120 MiB"),
            (1000 << 20, "1.0 GiB"),
            (32 << 30, "32.0 GiB"),
            (u64::MAX, "16384 PiB"),
        ];
        for (value, text) in cases {
            assert_eq!(bytes(value), text);
        }
    }

    #[test]
    fn percent_and_time() {
        assert_eq!(percent(0.04), "0.0%");
        assert_eq!(percent(99.94), "99.9%");
        assert_eq!(percent(100.0), "100%");
        assert_eq!(ago(Duration::from_secs(200)), "3 min 20 s");
        assert_eq!(ago(Duration::from_secs(3700)), "1 h 1 min");
        assert_eq!(clock(Duration::from_secs(93_784)), "1:02:03:04");
    }
}
