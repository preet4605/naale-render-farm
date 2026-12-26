//! Morph targets (shape keys) for per-vertex position offsets and glTF export.

/// A named per-vertex position offset from a basis mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeKey {
    /// Shape key name.
    pub name: String,
    /// Per-vertex `[dx, dy, dz]` position offsets relative to the basis positions.
    pub deltas: Vec<[f32; 3]>,
}

/// Applies shape keys linearly to `basis` using `weights`: `basis + sum(weight_i * delta_i)`.
///
/// Keys whose `deltas.len()` does not match `basis.len()` are skipped.
/// Missing or non-finite weights are treated as `0.0`.
pub fn apply_shape_keys(
    basis: &[[f32; 3]],
    keys: &[ShapeKey],
    weights: &[f32],
) -> Vec<[f32; 3]> {
    let mut out = basis.to_vec();
    for (i, key) in keys.iter().enumerate() {
        if key.deltas.len() != basis.len() {
            continue;
        }
        let w = weights.get(i).copied().unwrap_or(0.0);
        if !w.is_finite() || w == 0.0 {
            continue;
        }
        for (pos, delta) in out.iter_mut().zip(key.deltas.iter()) {
            pos[0] += w * delta[0];
            pos[1] += w * delta[1];
            pos[2] += w * delta[2];
        }
    }
    out
}

/// Builds the glTF primitive `targets` JSON array text (`[{"POSITION":A},...]`)
/// starting at `first_accessor`, along with the little-endian `f32` buffer of
/// all concatenated `vec3` deltas.
pub fn morph_targets_json(keys: &[ShapeKey], first_accessor: usize) -> (String, Vec<u8>) {
    let mut entries = Vec::with_capacity(keys.len());
    let total_floats: usize = keys.iter().map(|k| k.deltas.len() * 3).sum();
    let mut buffer = Vec::with_capacity(total_floats * 4);

    for (i, key) in keys.iter().enumerate() {
        entries.push(format!("{{\"POSITION\":{}}}", first_accessor + i));
        for d in &key.deltas {
            buffer.extend_from_slice(&d[0].to_le_bytes());
            buffer.extend_from_slice(&d[1].to_le_bytes());
            buffer.extend_from_slice(&d[2].to_le_bytes());
        }
    }

    (format!("[{}]", entries.join(",")), buffer)
}

/// Computes per-key `(min, max)` `[x, y, z]` bounds for glTF `POSITION` accessors.
pub fn morph_min_max(keys: &[ShapeKey]) -> Vec<([f32; 3], [f32; 3])> {
    keys.iter()
        .map(|key| {
            if key.deltas.is_empty() {
                return ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
            }
            let mut min = [f32::INFINITY; 3];
            let mut max = [f32::NEG_INFINITY; 3];
            for d in &key.deltas {
                for c in 0..3 {
                    if d[c].is_finite() {
                        if d[c] < min[c] {
                            min[c] = d[c];
                        }
                        if d[c] > max[c] {
                            max[c] = d[c];
                        }
                    }
                }
            }
            for c in 0..3 {
                if !min[c].is_finite() {
                    min[c] = 0.0;
                }
                if !max[c].is_finite() {
                    max[c] = 0.0;
                }
            }
            (min, max)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{apply_shape_keys, morph_min_max, morph_targets_json, ShapeKey};

    fn assert_vec3_near(a: [f32; 3], b: [f32; 3], tol: f32) {
        for i in 0..3 {
            assert!(
                (a[i] - b[i]).abs() <= tol,
                "vec3 mismatch at {}: {:?} vs {:?}",
                i,
                a,
                b
            );
        }
    }

    #[test]
    fn weight_zero_returns_basis() {
        let basis = [[1.0, 2.0, 3.0], [-4.0, 5.5, 0.0]];
        let keys = vec![ShapeKey {
            name: "smile".to_string(),
            deltas: vec![[0.5, -1.0, 2.0], [3.0, 0.0, -0.5]],
        }];
        let out = apply_shape_keys(&basis, &keys, &[0.0]);
        assert_eq!(out, basis);
        // Missing weights also act as 0.
        let out_missing = apply_shape_keys(&basis, &keys, &[]);
        assert_eq!(out_missing, basis);
        // Non-finite weights also act as 0.
        let out_nan = apply_shape_keys(&basis, &keys, &[f32::NAN]);
        assert_eq!(out_nan, basis);
        let out_inf = apply_shape_keys(&basis, &keys, &[f32::INFINITY]);
        assert_eq!(out_inf, basis);
    }

    #[test]
    fn weight_one_equals_basis_plus_delta() {
        let basis = [[1.0, 2.0, 3.0], [-4.0, 5.5, 0.0]];
        let keys = vec![ShapeKey {
            name: "brow".to_string(),
            deltas: vec![[0.5, -1.0, 2.0], [3.0, 0.0, -0.5]],
        }];
        let out = apply_shape_keys(&basis, &keys, &[1.0]);
        assert_vec3_near(out[0], [1.5, 1.0, 5.0], 1e-6);
        assert_vec3_near(out[1], [-1.0, 5.5, -0.5], 1e-6);
    }

    #[test]
    fn two_keys_add_linearly() {
        let basis = [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];
        let keys = vec![
            ShapeKey {
                name: "k1".to_string(),
                deltas: vec![[2.0, 0.0, 0.0], [0.0, 4.0, 0.0]],
            },
            ShapeKey {
                name: "k2".to_string(),
                deltas: vec![[0.0, 3.0, -1.0], [1.0, 1.0, 1.0]],
            },
        ];
        let out = apply_shape_keys(&basis, &keys, &[0.5, 2.0]);
        assert_vec3_near(out[0], [1.0, 6.0, -2.0], 1e-6);
        assert_vec3_near(out[1], [3.0, 5.0, 3.0], 1e-6);
    }

    #[test]
    fn bad_length_key_skipped() {
        let basis = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]];
        let keys = vec![
            ShapeKey {
                name: "bad".to_string(),
                deltas: vec![[100.0, 100.0, 100.0]],
            },
            ShapeKey {
                name: "good".to_string(),
                deltas: vec![[0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            },
        ];
        let out = apply_shape_keys(&basis, &keys, &[1.0, 1.0]);
        assert_vec3_near(out[0], [1.0, 3.0, 3.0], 1e-6);
        assert_vec3_near(out[1], [4.0, 5.0, 7.0], 1e-6);
    }

    #[test]
    fn morph_targets_json_and_buffer() {
        let keys = vec![
            ShapeKey {
                name: "a".to_string(),
                deltas: vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]],
            },
            ShapeKey {
                name: "b".to_string(),
                deltas: vec![[-1.0, 0.0, 0.5]],
            },
        ];
        let (json, buf) = morph_targets_json(&keys, 5);
        assert_eq!(json, r#"[{"POSITION":5},{"POSITION":6}]"#);
        assert_eq!(buf.len(), 12 * (2 + 1));
        assert_eq!(&buf[0..4], &1.0_f32.to_le_bytes());
        assert_eq!(&buf[24..28], &(-1.0_f32).to_le_bytes());
    }

    #[test]
    fn morph_min_max_correct() {
        let keys = vec![
            ShapeKey {
                name: "a".to_string(),
                deltas: vec![[-2.0, 5.0, 1.0], [3.5, -1.5, 4.0], [0.0, 2.0, -3.0]],
            },
            ShapeKey {
                name: "empty".to_string(),
                deltas: Vec::new(),
            },
        ];
        let bounds = morph_min_max(&keys);
        assert_eq!(bounds.len(), 2);
        assert_vec3_near(bounds[0].0, [-2.0, -1.5, -3.0], 1e-6);
        assert_vec3_near(bounds[0].1, [3.5, 5.0, 4.0], 1e-6);
        assert_vec3_near(bounds[1].0, [0.0, 0.0, 0.0], 1e-6);
        assert_vec3_near(bounds[1].1, [0.0, 0.0, 0.0], 1e-6);
    }
}
