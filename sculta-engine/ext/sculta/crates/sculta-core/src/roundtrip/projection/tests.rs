use super::*;
fn plane(a: f64, b: f64, c: f64, mirror: bool) -> Mesh {
    let corners = [[0., 0.], [1., 0.], [0., 1.], [1., 1.]];
    let n = V::new(-a, -b, 1.).normalized();
    Mesh {
        p: corners
            .iter()
            .map(|[x, y]| V::new(*x, *y, a * x + b * y + c))
            .collect(),
        n: vec![n; 4],
        uv: corners
            .iter()
            .map(|[x, y]| [if mirror { 1. - x } else { *x }, *y])
            .collect(),
        t: vec![],
        tri: vec![[0, 1, 2], [2, 1, 3]],
    }
}
fn opts() -> BakeSettings {
    BakeSettings {
        side: 32,
        envelope: 0.08,
        padding: 2,
    }
}
fn fail(h: &Mesh, l: &mut Mesh, s: &str) {
    let err = atlas::project(h, l, opts())
        .err()
        .expect("fixture must fail");
    assert!(err.contains(s), "{err}");
}
#[test]
fn ray_hits_tilted_triangles_and_decodes_against_independent_world_normal() {
    let h = plane(0.055, -0.034, 0.01, false);
    let n = V::new(-0.055, 0.034, 1.).normalized();
    let mut l = plane(0., 0., 0., false);
    let (rgba, r) = atlas::project(&h, &mut l, opts()).unwrap();
    assert_eq!(r["hit_texels"], 1024);
    let expected = n.to_array().map(|a| ((a + 1.) * 127.5).round() as u8);
    assert!(rgba
        .chunks_exact(4)
        .all(|p| p[..3] == expected && p[3] == 255));
    assert_eq!(r["mirrored_interior_texels"], 0);
    assert!(r["max_raster_decoded_to_high_deg"].as_f64().unwrap() < 0.4);
}
#[test]
fn mirror_reverses_x_with_correct_bitangent_and_reruns_exactly() {
    let h = plane(0.055, -0.034, 0.01, false);
    let norm = V::new(0.055, 0.034, 1.).normalized();
    let mut l = plane(0., 0., 0., true);
    let (a, r) = atlas::project(&h, &mut l, opts()).unwrap();
    let expected = norm.to_array().map(|v| ((v + 1.) * 127.5).round() as u8);
    assert_eq!(r["mirrored_interior_texels"], 1024);
    assert!(a.chunks_exact(4).all(|p| p[..3] == expected));
    assert!(l.t.iter().all(|t| t[3] == -1.));
    assert_eq!(a, atlas::project(&h, &mut l, opts()).unwrap().0);
}
#[test]
fn smooth_duplicate_split_accepts_but_hard_uv_coincident_edge_rejects() {
    let h = plane(0., 0., 0., false);
    let mut l = plane(0., 0., 0., false);
    for v in [2usize, 1] {
        l.p.push(l.p[v]);
        l.n.push(l.n[v]);
        l.uv.push(l.uv[v])
    }
    l.tri[1] = [4, 5, 3];
    assert_eq!(
        atlas::project(&h, &mut l, opts()).unwrap().1["hit_texels"],
        1024
    );
    l.t.clear();
    l.n[4] = V::new(0.1, 0., 1.).normalized();
    fail(&h, &mut l, "hard normal/tangent");
}
#[test]
fn off_envelope_and_two_valid_layers_are_both_rejected() {
    let h = plane(0., 0., 0.09, false);
    let mut l = plane(0., 0., 0., false);
    fail(&h, &mut l, "missed");
    let mut h = plane(0., 0., -0.01, false);
    let other = plane(0., 0., 0.03, false);
    h.p.extend(other.p);
    h.n.extend(other.n);
    h.tri.extend([[4, 5, 6], [6, 5, 7]]);
    fail(&h, &mut l, "ambiguous high");
}
#[test]
fn coincident_high_duplicate_interior_is_not_a_shared_edge() {
    let mut h = plane(0., 0., 0., false);
    h.tri.push([0, 1, 2]);
    fail(&h, &mut plane(0., 0., 0., false), "ambiguous high");
}
#[test]
fn reversed_high_surface_fails_even_when_signed_distance_is_in_bounds() {
    let mut h = plane(0., 0., 0.025, false);
    for tri in &mut h.tri {
        tri.swap(0, 2)
    }
    fail(&h, &mut plane(0., 0., 0., false), "back-facing");
}
#[test]
fn uv_positive_area_overlap_and_degenerate_basis_fail_before_projection() {
    let h = plane(0., 0., 0., false);
    let mut l = plane(0., 0., 0., false);
    l.tri[1] = l.tri[0];
    fail(&h, &mut l, "overlapping UV");
    l = plane(0., 0., 0., false);
    l.uv[1] = l.uv[0];
    fail(&h, &mut l, "degenerate UV");
}
#[test]
fn incompatible_authored_tangent_or_handedness_rejected() {
    let h = plane(0., 0., 0., false);
    let mut l = plane(0., 0., 0., false);
    l.t = vec![[1., 0., 0., -1.]; 4];
    fail(&h, &mut l, "handedness");
    l.t = vec![[0., 1., 0., 1.]; 4];
    fail(&h, &mut l, "basis");
}
#[test]
fn thin_overlaps_with_no_common_pixel_are_still_rejected() {
    let h = plane(0., 0., 0., false);
    let mut l = plane(0., 0., 0., false);
    // First interior x+y<1. Second starts just inside its diagonal; no intersecting sample center required.
    for q in [[0.12471, 0.87471], [0.12511, 0.87531], [0.12471, 0.87531]] {
        l.p.push(V::new(q[0], q[1], 0.));
        l.n.push(V::Z);
        l.uv.push(q)
    }
    l.tri = vec![[0, 1, 2], [4, 5, 6]];
    fail(&h, &mut l, "overlapping UV");
}
#[test]
fn narrow_gutter_between_disjoint_charts_fails() {
    let h = plane(0., 0., 0., false);
    let mut l = plane(0., 0., 0., false);
    l.tri = vec![[0, 1, 2]];
    for q in [[0.51, 0.], [0.99, 0.], [0.51, 0.95]] {
        l.p.push(V::new(q[0], q[1], 0.));
        l.n.push(V::Z);
        l.uv.push(q)
    }
    l.uv[1][0] = 0.49;
    l.tri.push([4, 5, 6]);
    fail(&h, &mut l, "gutter");
}
#[test]
fn target_uv_must_be_resolved_at_chosen_resolution() {
    let h = plane(0., 0., 0., false);
    let mut l = plane(0., 0., 0., false);
    l.tri.truncate(1);
    l.uv[1] = [0.001, 0.];
    l.uv[2] = [0., 0.001];
    fail(&h, &mut l, "no interior texel");
}

fn with_disk(mut h: Mesh, center: V, rad: f64, seg: usize) -> Mesh {
    let start = h.p.len() as u32;
    h.p.push(center);
    h.n.push(V::new(0., 0., 1.));
    for j in 0..seg {
        let a = j as f64 * std::f64::consts::TAU / seg as f64;
        h.p.push(center + V::new(rad * a.cos(), rad * a.sin(), 0.));
        h.n.push(V::new(0., 0., 1.));
    }
    for j in 0..seg as u32 {
        h.tri
            .push([start, start + 1 + j, start + 1 + (j + 1) % seg as u32]);
    }
    h
}
fn channel(h: &Mesh, mirror: bool, r: f64, s: usize) -> (Vec<u8>, Vec<u8>, Value) {
    let (n, a, v) = atlas::project_channels(
        h,
        &mut plane(0., 0., 0., mirror),
        BakeSettings {
            side: 33,
            envelope: 0.07,
            padding: 2,
        },
        Some(OcclusionSettings {
            radius: r,
            samples: s,
        }),
    )
    .unwrap();
    (n, a.unwrap(), v)
}
#[test]
fn ao_open_plane_and_separate_geometry_radius_exclusion_are_white() {
    let h = plane(0., 0., 0.03, false);
    let (n, a, v) = channel(&h, false, 0.75, 32);
    assert!(a.chunks_exact(4).all(|v| v == [255, 255, 255, 255]));
    assert_eq!(v["occlusion"]["blocked_rays"], 0);
    let h = with_disk(h, V::new(0.5, 0.5, 0.18), 0.21, 96);
    let (n2, a2, _) = channel(&h, false, 0.13, 32);
    assert_eq!(n, n2);
    assert_eq!(a, a2);
}
#[test]
fn ao_finite_cosine_disk_matches_closed_form_from_projected_donor_not_receiver() {
    // Analytic visibility under a circular ceiling: 1-r^2/(r^2+h^2). Displacing the
    // donor 6cm above low changes h from 0.18 to 0.12; a low-origin implementation fails.
    let h = with_disk(
        plane(0., 0., 0.06, false),
        V::new(0.5, 0.5, 0.18),
        0.20,
        128,
    );
    let (n, a, v) = channel(&h, false, 0.80, 128);
    assert_eq!(v["occlusion"]["rays"], 33 * 33 * 128);
    let got = a[(16 * 33 + 16) * 4] as f64 / 255.;
    let expected = 0.12f64.powi(2) / (0.12f64.powi(2) + 0.2f64.powi(2));
    assert!(
        (got - expected).abs() < 0.014,
        "disk measured {got}, expected {expected}"
    );
    assert!(a[0] > 240);
    assert_eq!(n, channel(&plane(0., 0., 0.06, false), false, 0.80, 128).0);
    let (_, m, _) = channel(&h, true, 0.80, 128);
    for y in 0..33 {
        for x in 0..33 {
            assert_eq!(a[(y * 33 + x) * 4], m[(y * 33 + 32 - x) * 4]);
        }
    }
    assert_eq!(a, channel(&h, false, 0.80, 128).1);
}
#[test]
fn ao_inherits_uv_failures_and_bounds_work() {
    let h = plane(0., 0., 0., false);
    let mut l = plane(0., 0., 0., false);
    l.tri[1] = l.tri[0];
    assert!(atlas::project_channels(
        &h,
        &mut l,
        opts(),
        Some(OcclusionSettings {
            radius: 0.1,
            samples: 64
        })
    )
    .err()
    .unwrap()
    .contains("overlapping UV"));
    for (r, s, n) in [
        (f64::NAN, 64, 16),
        (-1., 64, 16),
        (0.1, 1, 16),
        (0.1, 128, 1024),
    ] {
        assert!(OcclusionSettings {
            radius: r,
            samples: s
        }
        .validate(n)
        .is_err())
    }
}

#[test]
fn ao_fixed_world_quadrature_has_no_normal_threshold_or_south_pole_seam() {
    // A vertical half-space-like panel (positive X edge partially cuts the hemisphere).
    let mut rear = plane(0., 0., 0., false);
    // x extends over the receiver. Opaque two-sided panel at +0.51m in world Y.
    rear.p = vec![
        V::new(-2., 0.51, -2.),
        V::new(2., 0.51, -2.),
        V::new(-2., 0.51, 2.),
        V::new(2., 0.51, 2.),
    ];
    let blocker = bvh::Tree::new(&rear);
    let floor = plane(0., 0., 0., false);
    let tree = bvh::Tree::new(&floor);
    let vis = |n: V, samples| {
        let mut ao = occlusion::Ao::new(
            OcclusionSettings {
                radius: 1.,
                samples,
            },
            1,
        );
        ao.texel(
            &tree,
            Some(&blocker),
            V::new(0., 0., 0.),
            0,
            n.normalized(),
            0,
        )
        .unwrap();
        ao.pixels[0]
    };
    for s in [16, 64, 128] {
        let n = |z: f64| V::new((1. - z * z).sqrt(), 0., z);
        assert_eq!(vis(n(0.9 - 1e-8), s), vis(n(0.9 + 1e-8), s));
        assert_eq!(
            vis(V::new(1e-7, 0., -1.), s),
            vis(V::new(0., -1e-7, -1.), s)
        );
        assert!((128..255).contains(&vis(V::new(0., 0., -1.), s)));
        assert!((128..255).contains(&vis(V::new(0., 0., 1.), s)));
    }
}
