//! Fits an hour of samples into the pixels of a chart.

/// The lowest and highest value of each pixel column. The columns end at the
/// newest value. Short peaks stay visible, which an average would hide.
pub fn columns(values: &[f32], width: usize) -> Vec<(f32, f32)> {
    let count = width.min(values.len());
    (0..count)
        .filter_map(|column| {
            let start = column * values.len() / count;
            let end = (column + 1) * values.len() / count;
            rtm_simd::min_max(&values[start..end])
        })
        .collect()
}

/// A round upper limit for an axis of bytes per second, at least `floor`.
pub fn byte_limit(peak: f32, floor: f32) -> f32 {
    let mut limit = floor.max(1.0);
    while limit < peak && limit < f32::MAX / 2.0 {
        limit *= 2.0;
    }
    limit
}

/// The highest value of all tracks.
pub fn peak(tracks: &[&[f32]]) -> f32 {
    tracks
        .iter()
        .filter_map(|values| rtm_simd::min_max(values))
        .fold(0.0, |peak, (_, max)| peak.max(max))
}

/// How many charts to put beside each other, in a grid that is a bit wider than
/// high, and full if possible: 4 by 3 for 12.
pub fn grid_columns(count: usize) -> usize {
    let ideal = (count as f32 * 1.4).sqrt();
    let away = |columns: usize| (columns as f32 - ideal).abs();
    (1..=count)
        .filter(|&columns| count.is_multiple_of(columns))
        .min_by(|&a, &b| away(a).total_cmp(&away(b)))
        .filter(|&columns| away(columns) < ideal * 0.5)
        .unwrap_or(ideal.round() as usize)
        .max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_peak_survives() {
        let mut values = vec![1.0; 3600];
        values[1234] = 90.0;
        let columns = columns(&values, 100);
        assert_eq!(columns.len(), 100);
        assert_eq!(columns.iter().filter(|column| column.1 == 90.0).count(), 1);
        assert_eq!(columns[34], (1.0, 90.0));
    }

    #[test]
    fn few_values_are_kept_as_they_are() {
        assert_eq!(columns(&[1.0, 2.0], 100), [(1.0, 1.0), (2.0, 2.0)]);
        assert_eq!(columns(&[], 100), []);
        assert_eq!(columns(&[1.0], 0), []);
    }

    #[test]
    fn limits_are_powers_of_two() {
        assert_eq!(byte_limit(0.0, 1024.0), 1024.0);
        assert_eq!(byte_limit(3000.0, 1024.0), 4096.0);
        assert_eq!(peak(&[&[1.0, 5.0], &[], &[2.0]]), 5.0);
    }
}
