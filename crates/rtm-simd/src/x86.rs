//! x86-64 versions.
//!
//! The search compares the first and the last byte of the needle against a
//! whole vector of positions at once, and checks the bytes in between only
//! where both match. That skips almost every position of a real command line.

use crate::scalar;
use std::arch::x86_64::*;

/// Checks the candidate positions in `mask`, counted from `offset`.
#[inline(always)]
fn any_match(mut mask: u64, offset: usize, hay: &[u8], needle: &[u8]) -> bool {
    while mask != 0 {
        let start = offset + mask.trailing_zeros() as usize;
        if scalar::matches_at(&hay[start..start + needle.len()], needle) {
            return true;
        }
        mask &= mask - 1;
    }
    false
}

/// Writes a search for vectors of `$width` bytes that hands the end of the text
/// to a narrower version.
macro_rules! contains {
    ($name:ident, $feature:literal, $width:literal, $rest:path, $load:ident, $set:ident,
     $equal:ident, $or:ident, $and:ident, $mask:ident) => {
        /// # Safety
        /// The CPU must support the instruction set, and `needle` must be
        /// neither empty nor longer than `hay`.
        #[target_feature(enable = $feature)]
        pub unsafe fn $name(hay: &[u8], needle: &[u8]) -> bool {
            let last = needle.len() - 1;
            let positions = hay.len() - last;
            // Setting bit 5 makes ASCII letters lower case. It also maps a few
            // other bytes together, which the full check rules out.
            let case = $set(0x20);
            let first_byte = $set((needle[0] | 0x20) as i8);
            let last_byte = $set((needle[last] | 0x20) as i8);
            let mut offset = 0;
            while offset + $width <= positions {
                // SAFETY: both loads end at or before `positions + last`, which
                // is the length of `hay`.
                let (first, end) = unsafe {
                    (
                        $load(hay.as_ptr().add(offset).cast()),
                        $load(hay.as_ptr().add(offset + last).cast()),
                    )
                };
                let both = $and(
                    $equal($or(first, case), first_byte),
                    $equal($or(end, case), last_byte),
                );
                if any_match($mask(both) as u32 as u64, offset, hay, needle) {
                    return true;
                }
                offset += $width;
            }
            // SAFETY: a CPU with this instruction set has the narrower one too.
            // The rest is checked to be long enough for the needle.
            #[allow(unused_unsafe)]
            let rest = |hay: &[u8]| unsafe { $rest(hay, needle) };
            offset < positions && rest(&hay[offset..])
        }
    };
}

contains!(
    contains_sse2,
    "sse2",
    16,
    scalar::contains,
    _mm_loadu_si128,
    _mm_set1_epi8,
    _mm_cmpeq_epi8,
    _mm_or_si128,
    _mm_and_si128,
    _mm_movemask_epi8
);
contains!(
    contains_avx2,
    "avx2",
    32,
    contains_sse2,
    _mm256_loadu_si256,
    _mm256_set1_epi8,
    _mm256_cmpeq_epi8,
    _mm256_or_si256,
    _mm256_and_si256,
    _mm256_movemask_epi8
);

/// # Safety
/// The CPU must support AVX-512 F and BW, and `needle` must be neither empty
/// nor longer than `hay`.
#[target_feature(enable = "avx512f,avx512bw")]
pub unsafe fn contains_avx512(hay: &[u8], needle: &[u8]) -> bool {
    let last = needle.len() - 1;
    let positions = hay.len() - last;
    let case = _mm512_set1_epi8(0x20);
    let first_byte = _mm512_set1_epi8((needle[0] | 0x20) as i8);
    let last_byte = _mm512_set1_epi8((needle[last] | 0x20) as i8);
    let mut offset = 0;
    while offset < positions {
        // Masked loads read only the positions that are left, so the end of the
        // text needs no separate loop.
        let left = positions - offset;
        let keep = if left >= 64 {
            u64::MAX
        } else {
            (1u64 << left) - 1
        };
        // SAFETY: the mask keeps both loads inside `hay`. A masked load does not
        // touch the bytes that it leaves out.
        let (first, end) = unsafe {
            (
                _mm512_maskz_loadu_epi8(keep, hay.as_ptr().add(offset).cast()),
                _mm512_maskz_loadu_epi8(keep, hay.as_ptr().add(offset + last).cast()),
            )
        };
        let starts = _mm512_mask_cmpeq_epi8_mask(keep, _mm512_or_si512(first, case), first_byte);
        let both = _mm512_mask_cmpeq_epi8_mask(starts, _mm512_or_si512(end, case), last_byte);
        if any_match(both, offset, hay, needle) {
            return true;
        }
        offset += 64;
    }
    false
}

/// Writes a minimum and maximum over vectors of `$width` numbers.
macro_rules! min_max {
    ($name:ident, $feature:literal, $width:literal, $load:ident, $store:ident, $set:ident,
     $min:ident, $max:ident) => {
        /// # Safety
        /// The CPU must support the instruction set.
        #[target_feature(enable = $feature)]
        pub unsafe fn $name(values: &[f32]) -> (f32, f32) {
            let (chunks, rest) = values.as_chunks::<$width>();
            let mut low = $set(f32::INFINITY);
            let mut high = $set(f32::NEG_INFINITY);
            for chunk in chunks {
                // SAFETY: the chunk holds exactly one vector.
                let vector = unsafe { $load(chunk.as_ptr()) };
                low = $min(low, vector);
                high = $max(high, vector);
            }
            let (mut lows, mut highs) = ([0.0; $width], [0.0; $width]);
            // SAFETY: each array holds exactly one vector.
            unsafe {
                $store(lows.as_mut_ptr(), low);
                $store(highs.as_mut_ptr(), high);
            }
            let (rest_low, rest_high) = scalar::min_max(rest);
            (
                scalar::min_max(&lows).0.min(rest_low),
                scalar::min_max(&highs).1.max(rest_high),
            )
        }
    };
}

min_max!(
    min_max_sse2,
    "sse2",
    4,
    _mm_loadu_ps,
    _mm_storeu_ps,
    _mm_set1_ps,
    _mm_min_ps,
    _mm_max_ps
);
min_max!(
    min_max_avx2,
    "avx2",
    8,
    _mm256_loadu_ps,
    _mm256_storeu_ps,
    _mm256_set1_ps,
    _mm256_min_ps,
    _mm256_max_ps
);
min_max!(
    min_max_avx512,
    "avx512f",
    16,
    _mm512_loadu_ps,
    _mm512_storeu_ps,
    _mm512_set1_ps,
    _mm512_min_ps,
    _mm512_max_ps
);
