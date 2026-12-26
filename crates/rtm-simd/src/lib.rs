//! The loops of the task manager that run over long, plain arrays: text search
//! and chart scaling. Each has one version per instruction set. The best one
//! the CPU supports is picked at run time, so one download is fast on a new
//! CPU and still starts on an old one.

#[cfg(target_arch = "aarch64")]
mod neon;
mod scalar;
#[cfg(target_arch = "x86_64")]
mod x86;

use std::sync::OnceLock;

/// An instruction set that has its own version of every function here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Scalar,
    #[cfg(target_arch = "x86_64")]
    Sse2,
    #[cfg(target_arch = "x86_64")]
    Avx2,
    /// AVX-512 F and BW.
    #[cfg(target_arch = "x86_64")]
    Avx512,
    #[cfg(target_arch = "aarch64")]
    Neon,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            #[cfg(target_arch = "x86_64")]
            Self::Sse2 => "SSE2",
            #[cfg(target_arch = "x86_64")]
            Self::Avx2 => "AVX2",
            #[cfg(target_arch = "x86_64")]
            Self::Avx512 => "AVX-512",
            #[cfg(target_arch = "aarch64")]
            Self::Neon => "NEON",
        }
    }

    /// Every level this CPU can run, slowest first.
    pub fn available() -> &'static [Self] {
        static LEVELS: OnceLock<Vec<Level>> = OnceLock::new();
        LEVELS.get_or_init(|| {
            #[allow(unused_mut)]
            let mut levels = vec![Self::Scalar];
            #[cfg(target_arch = "x86_64")]
            {
                // SSE2 is part of x86-64 itself.
                levels.push(Self::Sse2);
                if is_x86_feature_detected!("avx2") {
                    levels.push(Self::Avx2);
                }
                if is_x86_feature_detected!("avx512f") && is_x86_feature_detected!("avx512bw") {
                    levels.push(Self::Avx512);
                }
            }
            #[cfg(target_arch = "aarch64")]
            if std::arch::is_aarch64_feature_detected!("neon") {
                levels.push(Self::Neon);
            }
            levels
        })
    }

    pub fn best() -> Self {
        *Self::available().last().unwrap_or(&Self::Scalar)
    }
}

/// A search text prepared for [`Needle::is_in`]. ASCII letters match in either
/// case. Other characters must match exactly.
#[derive(Clone, Debug)]
pub struct Needle {
    lower: Vec<u8>,
    level: Level,
}

impl Needle {
    pub fn new(text: &str) -> Self {
        Self::with_level(text, Level::best())
    }

    /// Panics when this CPU can't run `level`.
    pub fn with_level(text: &str, level: Level) -> Self {
        assert!(Level::available().contains(&level));
        Self {
            lower: text.to_ascii_lowercase().into_bytes(),
            level,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lower.is_empty()
    }

    pub fn is_in(&self, text: &str) -> bool {
        let (hay, needle) = (text.as_bytes(), self.lower.as_slice());
        if needle.is_empty() {
            return true;
        }
        if needle.len() > hay.len() {
            return false;
        }
        match self.level {
            Level::Scalar => scalar::contains(hay, needle),
            // SAFETY: `with_level` checked that the CPU supports the level, and
            // the needle is neither empty nor longer than the text.
            #[cfg(target_arch = "x86_64")]
            Level::Sse2 => unsafe { x86::contains_sse2(hay, needle) },
            // SAFETY: as above.
            #[cfg(target_arch = "x86_64")]
            Level::Avx2 => unsafe { x86::contains_avx2(hay, needle) },
            // SAFETY: as above.
            #[cfg(target_arch = "x86_64")]
            Level::Avx512 => unsafe { x86::contains_avx512(hay, needle) },
            // SAFETY: as above.
            #[cfg(target_arch = "aarch64")]
            Level::Neon => unsafe { neon::contains(hay, needle) },
        }
    }
}

/// The smallest and largest value, or `None` for an empty slice.
/// The values must not be NaN.
pub fn min_max(values: &[f32]) -> Option<(f32, f32)> {
    min_max_with(values, Level::best())
}

/// [`min_max`] with a chosen level. Panics when this CPU can't run it.
pub fn min_max_with(values: &[f32], level: Level) -> Option<(f32, f32)> {
    assert!(Level::available().contains(&level));
    if values.is_empty() {
        return None;
    }
    Some(match level {
        Level::Scalar => scalar::min_max(values),
        // SAFETY: the level was checked against this CPU above.
        #[cfg(target_arch = "x86_64")]
        Level::Sse2 => unsafe { x86::min_max_sse2(values) },
        // SAFETY: as above.
        #[cfg(target_arch = "x86_64")]
        Level::Avx2 => unsafe { x86::min_max_avx2(values) },
        // SAFETY: as above.
        #[cfg(target_arch = "x86_64")]
        Level::Avx512 => unsafe { x86::min_max_avx512(values) },
        // SAFETY: as above.
        #[cfg(target_arch = "aarch64")]
        Level::Neon => unsafe { neon::min_max(values) },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic generator, so a failure can be repeated.
    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % limit as u64) as usize
        }
    }

    #[test]
    fn every_level_finds_the_same_text() {
        // Few letters, so that partial matches are common. The rest sit next to
        // the ASCII letters or above 127, where case folding goes wrong first.
        let alphabet = ['a', 'A', 'b', 'B', 'z', 'Z', '@', '[', '`', '{', 'é', 'É'];
        let mut random = Random(0x5eed);
        let mut text = |max: usize| -> String {
            let length = random.below(max);
            (0..length)
                .map(|_| alphabet[random.below(alphabet.len())])
                .collect()
        };
        let mut found = 0;
        for _ in 0..40_000 {
            let (hay, needle) = (text(200), text(5));
            let expected = hay
                .to_ascii_lowercase()
                .contains(&needle.to_ascii_lowercase());
            found += usize::from(expected);
            for &level in Level::available() {
                assert_eq!(
                    Needle::with_level(&needle, level).is_in(&hay),
                    expected,
                    "{level:?}: {needle:?} in {hay:?}"
                );
            }
        }
        assert!((4_000..36_000).contains(&found), "{found} matches");
    }

    #[test]
    fn a_match_is_found_at_every_offset() {
        for length in 1..=140 {
            for needle in ["x", "xy", "Xyz", "xyzxyzxyzxyzxyzxyzxyzxyzxyzxyzxyzxyz"] {
                for start in 0..(length + 1usize).saturating_sub(needle.len()) {
                    let mut hay = "-".repeat(length);
                    hay.replace_range(start..start + needle.len(), &needle.to_uppercase());
                    for &level in Level::available() {
                        assert!(Needle::with_level(needle, level).is_in(&hay), "{level:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_level_finds_the_same_range() {
        let mut random = Random(0xcafe);
        for length in 1..300 {
            let values: Vec<f32> = (0..length)
                .map(|_| random.below(2_000_000) as f32 - 1e6)
                .collect();
            let min = values.iter().copied().fold(f32::INFINITY, f32::min);
            let max = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            for &level in Level::available() {
                assert_eq!(min_max_with(&values, level), Some((min, max)), "{level:?}");
            }
        }
        assert_eq!(min_max(&[]), None);
    }
}
