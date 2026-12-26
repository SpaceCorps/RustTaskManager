//! 64-bit Arm versions. See `x86.rs` for how the search works.

use crate::scalar;
use std::arch::aarch64::*;

/// # Safety
/// The CPU must support NEON, and `needle` must be neither empty nor longer
/// than `hay`.
#[target_feature(enable = "neon")]
pub unsafe fn contains(hay: &[u8], needle: &[u8]) -> bool {
    let last = needle.len() - 1;
    let positions = hay.len() - last;
    let case = vdupq_n_u8(0x20);
    let first_byte = vdupq_n_u8(needle[0] | 0x20);
    let last_byte = vdupq_n_u8(needle[last] | 0x20);
    let mut offset = 0;
    while offset + 16 <= positions {
        // SAFETY: both loads end at or before `positions + last`, which is the
        // length of `hay`.
        let (first, end) = unsafe {
            (
                vld1q_u8(hay.as_ptr().add(offset)),
                vld1q_u8(hay.as_ptr().add(offset + last)),
            )
        };
        let both = vandq_u8(
            vceqq_u8(vorrq_u8(first, case), first_byte),
            vceqq_u8(vorrq_u8(end, case), last_byte),
        );
        // NEON has no "one bit per byte" instruction. This narrows the result to
        // four bits per byte, which fits in one 64-bit number.
        let narrow = vshrn_n_u16::<4>(vreinterpretq_u16_u8(both));
        let mut mask = vget_lane_u64::<0>(vreinterpret_u64_u8(narrow));
        while mask != 0 {
            let index = mask.trailing_zeros() as usize / 4;
            let start = offset + index;
            if scalar::matches_at(&hay[start..start + needle.len()], needle) {
                return true;
            }
            mask &= !(0xf << (index * 4));
        }
        offset += 16;
    }
    offset < positions && scalar::contains(&hay[offset..], needle)
}

/// # Safety
/// The CPU must support NEON.
#[target_feature(enable = "neon")]
pub unsafe fn min_max(values: &[f32]) -> (f32, f32) {
    let (chunks, rest) = values.as_chunks::<4>();
    let mut low = vdupq_n_f32(f32::INFINITY);
    let mut high = vdupq_n_f32(f32::NEG_INFINITY);
    for chunk in chunks {
        // SAFETY: the chunk holds exactly one vector.
        let vector = unsafe { vld1q_f32(chunk.as_ptr()) };
        low = vminq_f32(low, vector);
        high = vmaxq_f32(high, vector);
    }
    let (rest_low, rest_high) = scalar::min_max(rest);
    (
        vminvq_f32(low).min(rest_low),
        vmaxvq_f32(high).max(rest_high),
    )
}
