//! Isolated generation of one asset from a typed recipe. The existing Chart
//! baker transfers actual high-resolution triangle normals into the explicit
//! image-up tangent frame already used by Sculta's static GLB packer.
use super::super::{bake, native};
use super::{Model, Recipe};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const HIGH_N: usize = 24;
const LODS: [(usize, u32, Option<f64>); 3] =
    [(4, 1024, Some(8.0)), (2, 512, Some(20.0)), (1, 256, None)];
const STAIR_RISE_LIMIT_M: f64 = 0.18;

pub(super) struct Compiled {
    pub files: BTreeMap<String, Vec<u8>>,
    /// A real asset can be retained as a rejected draft for inspection and QA.
    pub rejection: Option<Value>,
}

fn encoded<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    let mut out = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    out.push(b'\n');
    Ok(out)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|x| x.is_ascii_alphanumeric() || b"-_".contains(&x))
}

fn collision_and_ports(m: &Model) -> Result<(), String> {
    let mut ids = BTreeSet::new();
    if !(1..=32).contains(&m.hulls.len()) {
        return Err("missing or excessive collision parts".into());
    }
    for h in &m.hulls {
        if !valid_id(&h.id)
            || !ids.insert(&h.id)
            || h.points
                .iter()
                .flatten()
                .any(|x| !x.is_finite() || x.abs() >= 12.0)
        {
            return Err("duplicate, non-finite or invalid collision part".into());
        }
        let top = h.points[4][1];
        let floor = h.points[0][1];
        if top - floor <= 1e-6 {
            return Err(format!("degenerate collision height: {}", h.id));
        }
        let mut orientation: f64 = 0.0;
        for i in 0..4 {
            let [a, b, c] = [i, (i + 1) % 4, (i + 2) % 4].map(|p| h.points[p]);
            let top_pt = h.points[i + 4];
            if (a[1] - floor).abs() > 1e-8
                || (top_pt[1] - top).abs() > 1e-8
                || (a[0] - top_pt[0]).abs() > 1e-8
                || (a[2] - top_pt[2]).abs() > 1e-8
            {
                return Err(format!(
                    "nonvertical or nonplanar collision prism: {}",
                    h.id
                ));
            }
            let turn = (b[0] - a[0]) * (c[2] - b[2]) - (b[2] - a[2]) * (c[0] - b[0]);
            if turn.abs() <= 1e-10 || (orientation != 0.0 && orientation.signum() != turn.signum())
            {
                return Err(format!(
                    "nonconvex or collapsed collision footprint: {}",
                    h.id
                ));
            }
            orientation = turn;
        }
    }
    ids.clear();
    for p in &m.ports {
        if !valid_id(&p.id)
            || !ids.insert(&p.id)
            || p.origin.iter().any(|x| !x.is_finite() || x.abs() >= 12.0)
            || p.normal.iter().filter(|x| x.abs() == 1.0).count() != 1
            || p.normal.iter().any(|x| ![0.0, -1.0, 1.0].contains(x))
            || !(0.03..=5.0).contains(&p.width_m)
        {
            return Err(format!("invalid modular port: {}", p.id));
        }
    }
    Ok(())
}

fn physical_rejection(r: &Recipe, m: &Model) -> Result<Option<Value>, String> {
    let Recipe::CurvedStair(stair) = r else {
        return Ok(None);
    };
    if m.hulls.len() != stair.rises_m.len() {
        return Err("missing stair collision wedge(s)".into());
    }
    let mut previous = 0.0;
    let mut first = None;
    for (i, h) in m.hulls.iter().enumerate() {
        let name = format!("tread-{:02}", i + 1);
        if h.id != name {
            return Err(format!("out-of-order or missing collision wedge {name}"));
        }
        let y = h
            .points
            .iter()
            .map(|p| p[1])
            .fold(f64::NEG_INFINITY, f64::max);
        let rise = y - previous;
        if (rise - stair.rises_m[i]).abs() > 1e-8 {
            return Err(format!(
                "{name}: authored rise and measured solver prism differ"
            ));
        }
        if rise > STAIR_RISE_LIMIT_M + 1e-8 && first.is_none() {
            first = Some(json!({
                "code":"step_too_high","asset_id":r.id(),"feature":h.id,
                "measured_m":rise,"limit_m":STAIR_RISE_LIMIT_M,
                "landing_y_m":stair.rises_m.iter().sum::<f64>(),
                "repair":"revise the rejected curved-stair rises and keep the landing height when the kit must still mate",
            }));
        }
        previous = y;
    }
    Ok(first)
}

pub(super) fn build(r: &Recipe) -> Result<Compiled, String> {
    r.validate()?;
    let high = r.model(HIGH_N, true)?;
    let base = r.model(LODS[0].0, false)?;
    collision_and_ports(&base)?;
    if encoded(&high.hulls)? != encoded(&base.hulls)?
        || encoded(&high.ports)? != encoded(&base.ports)?
    {
        return Err("collision or port contract changed with detail".into());
    }
    let rejection = physical_rejection(r, &base)?;
    let mut files = BTreeMap::new();
    let mut levels = vec![];
    let mut atlas = vec![];
    let mut normal_stats = vec![];
    let mut high_tris = 0;
    let mut prev_lod = usize::MAX;
    for (i, (n, size, exit)) in LODS.into_iter().enumerate() {
        let file = format!("lod{i}.glb");
        let png_file = format!("lod{i}-normal.png");
        let other;
        let low = if i == 0 {
            &base
        } else {
            other = r.model(n, false)?;
            &other
        };
        if encoded(&low.hulls)? != encoded(&base.hulls)?
            || encoded(&low.ports)? != encoded(&base.ports)?
        {
            return Err("collision or modular port changed across LODs".into());
        }
        let b = bake::bake(&high.stones, &low.stones, size)
            .map_err(|e| format!("{} LOD{i}: {e}", r.id()))?;
        if i == 0 {
            let reference = native::glb(&high.stones, &b.rects, None)?;
            high_tris = reference.triangles;
            files.insert("high.glb".into(), reference.bytes);
            files.insert(
                "flat-lod0.glb".into(),
                native::glb(&low.stones, &b.rects, None)?.bytes,
            );
        }
        let result = native::glb(&low.stones, &b.rects, Some(&b.png))?;
        if result.triangles >= prev_lod || result.triangles >= high_tris {
            return Err("native packed triangle counts are not strictly decreasing".into());
        }
        prev_lod = result.triangles;
        let mut charts = Vec::with_capacity(b.rects.len());
        for (s, rects) in low.stones.iter().zip(b.rects.chunks_exact(6)) {
            for (c, rect) in rects.iter().enumerate() {
                charts.push(json!({"stone":s.id,"chart":c,"uv_min":rect.uv(0.0,0.0),"uv_max":rect.uv(1.0,1.0)}));
            }
        }
        levels.push(json!({"file":file,"triangles":result.triangles,"exit_distance_m":exit}));
        atlas.push(json!({"file":file,"normal_file":png_file,"size":size,"grid_subdivisions":n,"charts":charts}));
        normal_stats.push(json!({
            "file":file,"non_flat_texels":b.nonflat_texels,"covered_texels":b.interior_texels,
            "gutter_texels":b.pad_texels,"max_codec_error_deg_at_texel_centers":b.max_transfer_deg,
        }));
        files.insert(file, result.bytes);
        files.insert(png_file, b.png);
    }
    for (name, data) in [
        (
            "manifest.json",
            json!({
                "schema":1,"asset_id":r.id(),"profile":"charted_modular_masonry","units":"m","up":"+Y",
                "lods":levels,"hysteresis_m":0.5,"colliders":base.hulls,"ports":base.ports,
                "selection_rule":"euclidean camera distance from asset origin; outward >= boundary+0.5 m, inward <= boundary-0.5 m",
            }),
        ),
        (
            "bake-layout.json",
            json!({
                "schema":1,"glTF_uv_origin":"top_left","normal_texture":"linear RGB signed tangent +Y image-up with explicit tangent.w; PNG rows and glTF V increase down; linear sampler, clamp, no mip filtering",
                "high":{"file":"high.glb","grid_subdivisions":HIGH_N,"uv_reference":"lod0.glb"},
                "levels":atlas,
            }),
        ),
        (
            "report.json",
            json!({
                "schema":1,"asset_id":r.id(),"high_triangles":high_tris,"stones":base.stones.len(),
                "runtime_triangles":levels.iter().map(|a|&a["triangles"]).collect::<Vec<_>>(),
                "collider_count":base.hulls.len(),"normal_stats":normal_stats,"rejection":rejection,
                "bake_process":"actual corresponding high triangle shading normals, tangent space; no texture-generated geometry",
            }),
        ),
    ] {
        files.insert(name.into(), encoded(&data)?);
    }
    Ok(Compiled { files, rejection })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stair_gate_measures_fixture_collision_and_rejects_actual_tall_rise() {
        let recipes = super::super::demo(true);
        let r = &recipes[2];
        let actual = r.model(1, false).unwrap();
        collision_and_ports(&actual).unwrap();
        let failed = physical_rejection(r, &actual).unwrap().unwrap();
        assert_eq!(failed["code"], "step_too_high");
        assert_eq!(failed["feature"], "tread-04");
        assert!((failed["measured_m"].as_f64().unwrap() - 0.24).abs() < 1e-8);
    }
}
