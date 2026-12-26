//! Tangent-space normal transfer between corresponding regular surface charts.
//!
//! The source signal is interpolated from the actual high-mesh triangle's
//! vertex normals, not from a noise texture or a procedural surface gradient.
//! This scoped chart baker is not an arbitrary mesh projector or unwrapper.

use std::collections::BTreeSet;

use super::{Chart, Stone};

const PAD: usize = 3;
const INSET: usize = PAD + 1; // Keep one unused texel outside each replicated rim.
const FLAT_UNUSED: [u8; 4] = [128, 128, 255, 0];
const MIN_TARGET_Z: f64 = 1.0 / 255.0;
const MAX_QUANTIZATION_DEG: f64 = 0.45;
const ANCHOR_TOLERANCE_M: f64 = 1e-6;

type V3 = [f64; 3];

/// Inner rectangle; the inclusive UV endpoints are its first/last texel centers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rect {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    side: usize,
}

impl Rect {
    pub(super) fn uv(&self, s: f64, t: f64) -> [f64; 2] {
        [
            (self.x as f64 + 0.5 + s * (self.width - 1) as f64) / self.side as f64,
            (self.y as f64 + 0.5 + t * (self.height - 1) as f64) / self.side as f64,
        ]
    }
}

pub(super) struct Bake {
    pub png: Vec<u8>,
    /// Rectangles in stone order, then chart order within each stone.
    pub rects: Vec<Rect>,
    pub interior_texels: u64,
    pub pad_texels: u64,
    /// Interior texels whose decoded normal is over 1 degree from flat.
    pub nonflat_texels: u64,
    /// RGB8 quantization round-trip error at interior sample centers, not an
    /// independent measurement of geometric/renderer accuracy.
    pub max_transfer_deg: f64,
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn unit(a: V3) -> Option<V3> {
    let len_sq = dot(a, a);
    (len_sq.is_finite() && len_sq > 1e-24).then(|| scale(a, len_sq.sqrt().recip()))
}

fn orthogonal_tangent(n: V3, t: V3) -> Option<V3> {
    unit(sub(t, scale(n, dot(n, t))))
}

fn stride(chart: &Chart) -> Result<usize, &'static str> {
    if chart.n == 0 {
        return Err("chart grid has no intervals");
    }
    let row = chart.n.checked_add(1).ok_or("chart grid overflows")?;
    let len = row.checked_mul(row).ok_or("chart grid overflows")?;
    if chart.positions.len() != len || chart.normals.len() != len {
        return Err("chart vertex arrays do not match the interval grid");
    }
    Ok(row)
}

fn tangent_at(chart: &Chart, row: usize, i: usize, j: usize) -> Result<[f64; 4], &'static str> {
    let p = &chart.positions;
    let n = unit(chart.normals[j * row + i]).ok_or("invalid tangent vertex normal")?;
    let ds = unit(sub(
        p[j * row + (i + 1).min(chart.n)],
        p[j * row + i.saturating_sub(1)],
    ))
    .ok_or("degenerate tangent derivative in s")?;
    let dt = unit(sub(
        p[(j + 1).min(chart.n) * row + i],
        p[j.saturating_sub(1) * row + i],
    ))
    .ok_or("degenerate tangent derivative in t")?;
    let t = orthogonal_tangent(n, ds).ok_or("tangent derivative parallel to normal")?;
    // Chart t follows image rows downward, but texture-space +Y is up.
    // Pair that direction with the exported w and with the bake below.
    let orientation = dot(cross(n, t), scale(dt, -1.0));
    if !orientation.is_finite() || orientation.abs() <= 1e-8 {
        return Err("degenerate chart tangent handedness");
    }
    Ok([t[0], t[1], t[2], orientation.signum()])
}

/// Tangent in chart/world axes; w orients N × T toward image-up (-dt). This
/// is the finite difference chart basis exported with the mesh, not a
/// MikkTSpace claim.
pub(super) fn tangent(chart: &Chart, i: usize, j: usize) -> Result<[f64; 4], String> {
    let row = stride(chart)?;
    if i > chart.n || j > chart.n {
        return Err("tangent vertex outside the chart grid".to_owned());
    }
    tangent_at(chart, row, i, j).map_err(str::to_owned)
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    vertices: [usize; 3],
    weights: [f64; 3],
}

impl Hit {
    fn blend(self, v: impl Fn(usize) -> V3) -> V3 {
        let [a, b, c] = self.vertices.map(v);
        let [x, y, z] = self.weights;
        [
            x * a[0] + y * b[0] + z * c[0],
            x * a[1] + y * b[1] + z * c[1],
            x * a[2] + y * b[2] + z * c[2],
        ]
    }
}

fn cell_hit(row: usize, i: usize, j: usize, f: f64, g: f64) -> Hit {
    let a = j * row + i;
    let c = a + row + 1;
    if f >= g {
        Hit {
            vertices: [a, a + 1, c],
            weights: [1.0 - f, f - g, g],
        }
    } else {
        Hit {
            vertices: [a, c, a + row],
            weights: [1.0 - g, f, g - f],
        }
    }
}

fn grid_axis(n: usize, uv: f64) -> (usize, f64) {
    let at = uv.clamp(0.0, 1.0) * n as f64;
    let i = (at as usize).min(n - 1);
    (i, at - i as f64)
}

fn grid_hit(n: usize, s: f64, t: f64) -> Hit {
    let (i, f) = grid_axis(n, s);
    let (j, g) = grid_axis(n, t);
    cell_hit(n + 1, i, j, f, g)
}

fn validate_grid(chart: &Chart) -> Result<(), String> {
    let row = stride(chart)?;
    if chart.positions.iter().flatten().any(|v| !v.is_finite()) {
        return Err("non-finite chart position".to_owned());
    }
    if chart.normals.iter().any(|&v| {
        let len_sq = dot(v, v);
        !len_sq.is_finite() || (len_sq - 1.0).abs() > 1e-4
    }) {
        return Err("chart contains non-finite or non-unit vertex normals".to_owned());
    }
    for j in 0..chart.n {
        for i in 0..chart.n {
            for hit in [cell_hit(row, i, j, 1.0, 0.0), cell_hit(row, i, j, 0.0, 1.0)] {
                let [a, b, c] = hit.vertices;
                let p = &chart.positions;
                let d1 = unit(sub(p[b], p[a]));
                let d2 = unit(sub(p[c], p[a]));
                let area = d1.zip(d2).map(|(d1, d2)| cross(d1, d2));
                let Some(face) = area.filter(|&v| dot(v, v) > 1e-16).and_then(unit) else {
                    return Err(format!("degenerate chart triangle at ({i}, {j})"));
                };
                if hit
                    .vertices
                    .iter()
                    .any(|&v| dot(face, chart.normals[v]) <= 1e-6)
                {
                    return Err(format!(
                        "normal opposes the actual chart triangle at ({i}, {j})"
                    ));
                }
            }
        }
    }
    Ok(())
}

fn validate_correspondence(high: &Chart, low: &Chart) -> Result<(), String> {
    validate_grid(high).map_err(|e| format!("high: {e}"))?;
    validate_grid(low).map_err(|e| format!("low: {e}"))?;
    if high.n < low.n {
        return Err("high grid is coarser than its low counterpart".to_owned());
    }
    for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let a = high.positions[high.n * (j * (high.n + 1) + i)];
        let b = low.positions[low.n * (j * (low.n + 1) + i)];
        let d = sub(a, b);
        if dot(d, d) > ANCHOR_TOLERANCE_M.powi(2) {
            return Err(format!("chart corner ({i}, {j}) lost its source anchor"));
        }
    }
    Ok(())
}

fn atlas_rects(count: usize, side: usize) -> Result<Vec<Rect>, String> {
    let mut cols = 1;
    // Limit the grid before multiplying, then use power-of-two rows and columns.
    while cols < count.div_ceil(cols) && cols < side {
        cols *= 2;
    }
    let rows_needed = count.div_ceil(cols);
    if count == 0 || rows_needed > side {
        return Err("normal atlas has no room for the chart layout".to_owned());
    }
    let rows = rows_needed.next_power_of_two();
    let (w, h) = (side / cols, side / rows);
    if w < 2 * INSET + 2 || h < 2 * INSET + 2 {
        return Err("normal atlas has no room for a 3-texel gutter and chart interior".to_owned());
    }
    Ok((0..count)
        .map(|i| Rect {
            x: i % cols * w + INSET,
            y: i / cols * h + INSET,
            width: w - 2 * INSET,
            height: h - 2 * INSET,
            side,
        })
        .collect())
}

#[derive(Clone, Copy)]
struct VertexFrame {
    n: V3,
    t: V3,
}

struct LowFrames {
    vertices: Vec<VertexFrame>,
    sign: f64,
}

struct Frame {
    n: V3,
    t: V3,
    b: V3,
}

impl LowFrames {
    fn new(chart: &Chart) -> Result<Self, String> {
        let row = stride(chart)?;
        let mut sign = 0.0;
        let mut vertices = Vec::with_capacity(chart.positions.len());
        for j in 0..row {
            for i in 0..row {
                let [x, y, z, w] = tangent_at(chart, row, i, j)
                    .map_err(|e| format!("tangent vertex ({i}, {j}): {e}"))?;
                if sign != 0.0 && sign != w {
                    return Err("tangent handedness changes within a continuous chart".to_owned());
                }
                sign = w;
                // Match the writer's float vertex attributes before interpolation.
                // Its rigid axis conversion preserves handedness. The shader basis
                // below is reconstructed from the interpolated N and T (+ sign).
                let q = |v: f64| f64::from(v as f32);
                let n = unit(chart.normals[j * row + i].map(q))
                    .ok_or("low normal collapsed at float32 precision")?
                    .map(q);
                let t = [x as f32, y as f32, z as f32];
                let len = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
                let t = t.map(|v| f64::from(v / len));
                vertices.push(VertexFrame { n, t });
            }
        }
        Ok(Self { vertices, sign })
    }

    fn normal(&self, hit: Hit) -> Option<V3> {
        unit(hit.blend(|v| self.vertices[v].n))
    }

    fn frame(&self, hit: Hit) -> Option<Frame> {
        let n = self.normal(hit)?;
        let t = orthogonal_tangent(n, hit.blend(|v| self.vertices[v].t))?;
        let b = scale(cross(n, t), self.sign);
        Some(Frame { n, t, b })
    }
}

fn emitted_uv(rect: Rect, n: usize, axis: usize) -> Result<Vec<f64>, String> {
    let values: Vec<_> = (0..=n)
        .map(|i| {
            let p = i as f64 / n as f64;
            if axis == 0 {
                f64::from(rect.uv(p, 0.0)[0] as f32)
            } else {
                let v = rect.uv(0.0, p)[1];
                // Sculta stores native V-up; the writer supplies 1-v there and
                // its glTF encoder flips it once back. Reflect the two f32 steps
                // in the triangle lookup, not in the PNG rows or the green channel.
                f64::from(1.0_f32 - ((1.0 - v) as f32))
            }
        })
        .collect();
    if values.windows(2).any(|w| w[0] >= w[1]) {
        return Err("low chart UVs collapsed at glTF float32 precision".to_owned());
    }
    Ok(values)
}

fn at_texel_centers(axis: &[f64], first: usize, len: usize, side: usize) -> Vec<(usize, f64)> {
    (first..first + len)
        .map(|x| {
            let uv = (x as f64 + 0.5) / side as f64;
            let i = axis
                .partition_point(|&v| v <= uv)
                .saturating_sub(1)
                .min(axis.len() - 2);
            let f = ((uv - axis[i]) / (axis[i + 1] - axis[i])).clamp(0.0, 1.0);
            (i, f)
        })
        .collect()
}

fn ensure_representable(z: f64) -> Result<(), &'static str> {
    if !z.is_finite() || z <= MIN_TARGET_Z {
        return Err("source normal is behind or too grazing for the low tangent frame");
    }
    Ok(())
}

fn verify_high_grid_samples(high: &Chart, low: &Chart, frames: &LowFrames) -> Result<(), String> {
    // Do not silently miss unrepresentable high detail that falls between
    // atlas texels, especially on the smaller LOD textures.
    for j in 0..=high.n {
        for i in 0..=high.n {
            let hit = grid_hit(low.n, i as f64 / high.n as f64, j as f64 / high.n as f64);
            let n = frames
                .normal(hit)
                .ok_or("interpolated low normal collapsed")?;
            let hn = high.normals[j * (high.n + 1) + i];
            ensure_representable(dot(n, hn)).map_err(|e| format!("high vertex ({i}, {j}): {e}"))?;
        }
    }
    Ok(())
}

fn encode(v: V3) -> [u8; 4] {
    let q = |x: f64| ((x.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u8;
    [q(v[0]), q(v[1]), q(v[2]), 255]
}

fn decode(rgb: &[u8]) -> Option<V3> {
    let d = |channel: usize| f64::from(rgb[channel]) * (2.0 / 255.0) - 1.0;
    unit([d(0), d(1), d(2)])
}

struct Stats {
    interior_texels: u64,
    pad_texels: u64,
    nonflat_texels: u64,
    roundtrip_cos_min: f64,
}

fn bake_chart(
    rect: Rect,
    high: &Chart,
    low: &Chart,
    rgba: &mut [u8],
    stats: &mut Stats,
) -> Result<(), String> {
    validate_correspondence(high, low)?;
    let frames = LowFrames::new(low)?;
    verify_high_grid_samples(high, low, &frames)?;

    let xs = at_texel_centers(&emitted_uv(rect, low.n, 0)?, rect.x, rect.width, rect.side);
    let ys = at_texel_centers(&emitted_uv(rect, low.n, 1)?, rect.y, rect.height, rect.side);
    let pixel = |x: usize, y: usize| 4 * (y * rect.side + x);
    let nonflat_cos = 1_f64.to_radians().cos();

    // Chart t and glTF V both increase down the PNG. Texel lookup stays in
    // that order; the frame's signed bitangent points up the image, making
    // green the texture-space +Y component without any channel flip.
    for (dy, &(j, g)) in ys.iter().enumerate() {
        let t = (j as f64 + g) / low.n as f64;
        for (dx, &(i, f)) in xs.iter().enumerate() {
            let s = (i as f64 + f) / low.n as f64;
            let hi = grid_hit(high.n, s, t);
            let lo = cell_hit(low.n + 1, i, j, f, g);
            let Frame { n, t, b } = frames
                .frame(lo)
                .ok_or("interpolated tangent frame collapsed")?;
            let hn =
                unit(hi.blend(|v| high.normals[v])).ok_or("interpolated high normal collapsed")?;
            let v = [dot(hn, t), dot(hn, b), dot(hn, n)];
            ensure_representable(v[2]).map_err(|e| format!("texel ({dx}, {dy}): {e}"))?;
            let rgb = encode(v);
            let decoded = decode(&rgb).ok_or("normal collapsed after RGB8 quantization")?;
            stats.interior_texels += 1;
            stats.nonflat_texels += u64::from(decoded[2] < nonflat_cos);
            stats.roundtrip_cos_min = stats.roundtrip_cos_min.min(dot(v, decoded));
            let p = pixel(rect.x + dx, rect.y + dy);
            rgba[p..p + 4].copy_from_slice(&rgb);
        }
    }

    let x_end = rect.x + rect.width;
    let y_end = rect.y + rect.height;
    // Scoped to linear level-zero texture filtering. Larger footprints/mipmap
    // chains would need separate dilation and coverage at every level.
    for y in rect.y - PAD..y_end + PAD {
        for x in rect.x - PAD..x_end + PAD {
            if (rect.x..x_end).contains(&x) && (rect.y..y_end).contains(&y) {
                continue;
            }
            let from = pixel(x.clamp(rect.x, x_end - 1), y.clamp(rect.y, y_end - 1));
            rgba.copy_within(from..from + 4, pixel(x, y));
            stats.pad_texels += 1;
        }
    }
    Ok(())
}

pub(super) fn bake(high: &[Stone], low: &[Stone], size: u32) -> Result<Bake, String> {
    if !(32..=2048).contains(&size) || !size.is_power_of_two() {
        return Err("normal atlas size must be a power of two from 32 to 2048".to_owned());
    }
    if high.is_empty() || high.len() != low.len() {
        return Err("high and low stone layouts do not match".to_owned());
    }
    let mut ids = BTreeSet::new();
    let mut count = 0usize;
    for (a, b) in high.iter().zip(low) {
        if a.id != b.id || a.id.trim().is_empty() || !ids.insert(a.id.as_str()) {
            return Err("stone IDs are empty, duplicated, or not in the same order".to_owned());
        }
        if a.charts.is_empty() || a.charts.len() != b.charts.len() {
            return Err(format!("stone {} high/low chart counts do not match", a.id));
        }
        count = count
            .checked_add(a.charts.len())
            .ok_or("chart count overflow")?;
    }

    let side = size as usize;
    let rects = atlas_rects(count, side)?;
    let mut rgba = FLAT_UNUSED.repeat(side * side);
    let mut stats = Stats {
        interior_texels: 0,
        pad_texels: 0,
        nonflat_texels: 0,
        roundtrip_cos_min: 1.0,
    };
    let mut rect_index = 0;
    for (a, b) in high.iter().zip(low) {
        for (k, (high_chart, low_chart)) in a.charts.iter().zip(&b.charts).enumerate() {
            bake_chart(
                rects[rect_index],
                high_chart,
                low_chart,
                &mut rgba,
                &mut stats,
            )
            .map_err(|e| format!("stone {} chart {k}: {e}", a.id))?;
            rect_index += 1;
        }
    }
    let max_transfer_deg = stats.roundtrip_cos_min.clamp(-1.0, 1.0).acos().to_degrees();
    if max_transfer_deg > MAX_QUANTIZATION_DEG {
        return Err(format!(
            "unexpected normal RGB8 round-trip angular error ({max_transfer_deg:.3} degrees)"
        ));
    }
    let png = sculta_tex::png_encode::encode_png_rgba8(side, side, &rgba)?;
    Ok(Bake {
        png,
        rects,
        interior_texels: stats.interior_texels,
        pad_texels: stats.pad_texels,
        nonflat_texels: stats.nonflat_texels,
        max_transfer_deg,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        atlas_rects, bake, cross, decode, dot, grid_hit, scale, sub, tangent, unit, Chart, Stone,
        FLAT_UNUSED,
    };

    // Normals from triangle areas, independent of the analytic surface used to
    // place the vertices. This makes a normal-map signal with a known direction.
    fn mesh(n: usize, point: impl Fn(f64, f64) -> [f64; 3]) -> Chart {
        let row = n + 1;
        let mut positions = Vec::new();
        for j in 0..row {
            for i in 0..row {
                positions.push(point(i as f64 / n as f64, j as f64 / n as f64));
            }
        }
        let mut normals = vec![[0.0; 3]; positions.len()];
        for j in 0..n {
            for i in 0..n {
                let a = j * row + i;
                for tri in [[a, a + 1, a + row + 1], [a, a + row + 1, a + row]] {
                    let [a, b, c] = tri.map(|v| positions[v]);
                    let normal = cross(sub(b, a), sub(c, a));
                    for v in tri {
                        normals[v] = sub(normals[v], scale(normal, -1.0));
                    }
                }
            }
        }
        for n in &mut normals {
            *n = unit(*n).expect("test fixture normal");
        }
        Chart {
            n,
            positions,
            normals,
        }
    }

    fn stone(id: &str, charts: Vec<Chart>) -> Stone {
        Stone {
            id: id.to_owned(),
            color_srgb: [0.5; 3],
            charts,
        }
    }

    fn plane(n: usize) -> Chart {
        mesh(n, |s, t| [s, t, 0.0])
    }

    #[test]
    fn mesh_hit_uses_the_real_diagonal_and_inclusive_edges() {
        let a = grid_hit(2, 0.375, 0.125);
        assert_eq!(a.vertices, [0, 1, 4]);
        assert_eq!(a.weights, [0.25, 0.5, 0.25]);
        let b = grid_hit(2, 0.125, 0.375);
        assert_eq!(b.vertices, [0, 4, 3]);
        assert_eq!(b.weights, [0.25, 0.25, 0.5]);
        let c = grid_hit(2, 1.0, 1.0);
        assert_eq!(c.vertices[2], 8);
        assert_eq!(c.weights, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn atlas_stays_guarded_and_uv_endpoints_land_on_texel_centers() {
        let src = [stone("block", vec![plane(2), plane(2), plane(2)])];
        let dst = [stone("block", vec![plane(1), plane(1), plane(1)])];
        let b = bake(&src, &dst, 64).expect("bake flat fixture");
        assert_eq!(b.rects, atlas_rects(3, 64).expect("test layout"));
        let image = sculta_tex::png::decode_png(&b.png, 4096).expect("valid PNG");
        assert_eq!((image.width, image.height), (64, 64));
        let rgba = |x: usize, y: usize| &image.data[4 * (y * 64 + x)..4 * (y * 64 + x) + 4];
        let r = b.rects[0];
        assert_eq!(r.uv(0.0, 0.0), [4.5 / 64.0; 2]);
        assert_eq!(r.uv(1.0, 1.0), [27.5 / 64.0; 2]);
        assert_eq!(rgba(4, 4), [128, 128, 255, 255]);
        assert_eq!(rgba(1, 1), rgba(4, 4));
        assert_eq!(rgba(0, 1), FLAT_UNUSED);
        assert_eq!(rgba(31, 20), FLAT_UNUSED);
        assert_eq!(rgba(32, 20), FLAT_UNUSED);
        assert_eq!(rgba(45, 45), FLAT_UNUSED);
        assert_eq!(b.interior_texels, 3 * 24 * 24);
        assert_eq!(b.pad_texels, 3 * (30 * 30 - 24 * 24));
        assert_eq!(b.nonflat_texels, 0);
        assert!(b.max_transfer_deg < 0.34);
    }

    #[test]
    fn actual_mesh_relief_has_signed_green_and_round_trips() {
        let high = [stone(
            "relief",
            vec![mesh(12, |s, t| {
                [
                    s,
                    t,
                    0.16 * (std::f64::consts::PI * s).sin() * (std::f64::consts::PI * t).sin(),
                ]
            })],
        )];
        let low = [stone("relief", vec![plane(1)])];
        let b = bake(&high, &low, 64).expect("bake physical relief");
        let second = bake(&high, &low, 64).expect("rebake physical relief");
        assert_eq!(b.png, second.png);
        assert!(b.nonflat_texels > b.interior_texels * 9 / 10);
        assert!(b.max_transfer_deg < 0.45);
        // Geometry uses +world Y along increasing t, so image-up green
        // is -world Y. Verify the emitted w as well as the signed PNG.
        let [tx, ty, tz, w] = tangent(&low[0].charts[0], 0, 0).expect("plane tangent");
        assert_eq!([tx, ty, tz, w], [1.0, 0.0, 0.0, -1.0]);
        let t_axis = [tx, ty, tz];
        let n_axis = low[0].charts[0].normals[0];
        let b_axis = scale(cross(n_axis, t_axis), w);
        assert_eq!(b_axis, [0.0, -1.0, 0.0]);
        let png = sculta_tex::png::decode_png(&b.png, 4096).expect("decoded relief map");
        let r = b.rects[0];
        for (y, direction) in [(r.y + r.height / 4, 1.0), (r.y + 3 * r.height / 4, -1.0)] {
            let x = r.x + r.width / 2;
            let pixel = 4 * (y * r.side + x);
            let n = decode(&png.data[pixel..pixel + 4]).expect("decoded direction");
            assert!(
                n[1] * direction > 0.25,
                "wrong signed image-up green: {n:?}"
            );
            let world =
                std::array::from_fn(|i| n[0] * t_axis[i] + n[1] * b_axis[i] + n[2] * n_axis[i]);
            let ref_hit = grid_hit(
                12,
                (x - r.x) as f64 / (r.width - 1) as f64,
                (y - r.y) as f64 / (r.height - 1) as f64,
            );
            let reference = unit(ref_hit.blend(|i| high[0].charts[0].normals[i]))
                .expect("reference triangle vertex-normal interpolation");
            assert!(
                dot(world, reference) > 0.999_96,
                "{world:?} vs {reference:?}"
            );
            assert!(dot(world, reference) > dot(n, reference) + 0.10);
        }
    }

    fn failure(high: &[Stone], low: &[Stone]) -> String {
        bake(high, low, 64)
            .err()
            .expect("fixture should be rejected")
    }

    #[test]
    fn duplicate_mismatched_and_displaced_charts_are_rejected() {
        let duplicate = [stone("a", vec![plane(2)]), stone("a", vec![plane(2)])];
        assert!(failure(&duplicate, &duplicate).contains("duplicated"));
        assert!(failure(&duplicate[..1], &[stone("b", vec![plane(1)])]).contains("IDs"));
        assert!(failure(&duplicate[..1], &[stone("a", vec![])]).contains("counts"));
        let moved = [stone("a", vec![mesh(1, |s, t| [s, t, 0.01])])];
        assert!(failure(&duplicate[..1], &moved).contains("source anchor"));
    }

    #[test]
    fn degenerate_and_back_facing_transfers_fail_closed() {
        let good = [stone("block", vec![plane(2)])];
        let mut degenerate = [stone("block", vec![plane(1)])];
        degenerate[0].charts[0].positions[3] = [0.0, 0.0, 0.0];
        assert!(failure(&good, &degenerate).contains("degenerate chart triangle"));
        let folded = [stone(
            "block",
            vec![mesh(16, |s, t| {
                let angle = std::f64::consts::PI * s;
                [s - 0.2 * (angle * 2.0).sin(), t, 0.30 * angle.sin()]
            })],
        )];
        assert!(failure(&folded, &good).contains("behind or too grazing"));
    }
}
