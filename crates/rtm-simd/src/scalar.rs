//! Plain versions, for CPUs without a faster one and for the ends of a text.

pub fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len())
        .any(|window| matches_at(window, needle))
}

/// Whether `window` equals the lower case `needle`, ignoring ASCII case.
#[inline]
pub fn matches_at(window: &[u8], needle: &[u8]) -> bool {
    window.eq_ignore_ascii_case(needle)
}

pub fn min_max(values: &[f32]) -> (f32, f32) {
    values
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), &value| {
            (min.min(value), max.max(value))
        })
}
