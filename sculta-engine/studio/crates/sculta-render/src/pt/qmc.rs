//! Owen-scrambled Sobol 2D quasi-Monte-Carlo sampler (W1-B).

#[inline]
pub fn reverse_bits32(x: u32) -> u32 {
    x.reverse_bits()
}

/// Murmur3 32-bit finalizer hash.
#[inline]
pub fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 13;
    x = x.wrapping_mul(0xc2b2_ae35);
    x ^= x >> 16;
    x
}

#[inline]
fn laine_karras_permutation(mut x: u32, seed: u32) -> u32 {
    x = x.wrapping_add(seed);
    x ^= x.wrapping_mul(0x6c50_b47c);
    x ^= x.wrapping_mul(0xb82f_1e52);
    x ^= x.wrapping_mul(0xc7af_e638);
    x ^= x.wrapping_mul(0x8d22_f6e6);
    x
}

#[inline]
fn nested_uniform_scramble(x: u32, seed: u32) -> u32 {
    reverse_bits32(laine_karras_permutation(reverse_bits32(x), seed))
}

#[inline]
fn sobol_dim0(i: u32) -> u32 {
    reverse_bits32(i)
}

#[inline]
fn sobol_dim1(mut i: u32) -> u32 {
    let mut r = 0u32;
    let mut v = 1u32 << 31;
    while i != 0 {
        if i & 1 != 0 {
            r ^= v;
        }
        i >>= 1;
        v ^= v >> 1;
    }
    r
}

/// Returns a 2D Owen-scrambled Sobol sample strictly in `[0.0, 1.0)^2`.
pub fn sobol_owen_2d(index: u32, seed: u32) -> [f32; 2] {
    let idx = nested_uniform_scramble(index, hash_u32(seed ^ 0xA511_E9B3));
    let x = nested_uniform_scramble(sobol_dim0(idx), hash_u32(seed));
    let y = nested_uniform_scramble(sobol_dim1(idx), hash_u32(seed ^ 0x63D8_3595));
    [
        (x >> 8) as f32 * (1.0 / 16_777_216.0),
        (y >> 8) as f32 * (1.0 / 16_777_216.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::sobol_owen_2d;

    #[test]
    fn sobol_2d_one_point_per_cell_16() {
        for seed in 0..8_u32 {
            let mut seen = [[false; 4]; 4];
            for i in 0..16_u32 {
                let p = sobol_owen_2d(i, seed);
                let cx = (p[0] * 4.0) as usize;
                let cy = (p[1] * 4.0) as usize;
                assert!(cx < 4 && cy < 4, "out of grid bounds for seed={seed}, i={i}: {p:?}");
                assert!(
                    !seen[cy][cx],
                    "duplicate cell ({cx}, {cy}) for seed={seed}, i={i}: {p:?}"
                );
                seen[cy][cx] = true;
            }
        }
    }

    #[test]
    fn sobol_2d_values_in_unit_interval() {
        for seed in 0..16_u32 {
            for i in 0..256_u32 {
                let p = sobol_owen_2d(i, seed);
                assert!(
                    p[0] >= 0.0 && p[0] < 1.0 && p[1] >= 0.0 && p[1] < 1.0,
                    "sample out of [0, 1): seed={seed}, i={i}, p={p:?}"
                );
            }
        }
    }
}
