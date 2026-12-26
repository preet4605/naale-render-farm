//! Fresh output directory only; receipt.json written last as completion marker.
use sculta_core::roundtrip::{bake_surface, BakeSettings, Document, OcclusionSettings, Selection};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

pub const USAGE:&str="bake-normal --high SOURCE.glb --low TARGET.glb --out NEW_DIR --envelope METRES [--size 16..1024] [--padding 1..12] [--high-mesh N] [--high-primitive N] [--low-mesh N] [--low-primitive N] [--ao-radius METRES [--ao-samples 16|32|64|128] [--ao-blocker-mesh N [--ao-blocker-primitive N]]]";
fn read(p: &str) -> Result<(Document, usize), String> {
    const LIM: u64 = 32 * 1024 * 1024;
    let f = fs::File::open(p).map_err(|e| format!("{p}: {e}"))?;
    let meta = f.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > LIM {
        return Err(format!(
            "{p}: expected a regular self-contained GLB up to 32 MiB"
        ));
    }
    let mut b = Vec::with_capacity(meta.len() as usize);
    f.take(LIM + 1)
        .read_to_end(&mut b)
        .map_err(|e| e.to_string())?;
    if b.len() as u64 > LIM {
        return Err(format!("{p}: file exceeds 32 MiB"));
    }
    Ok((
        Document::import(&b).map_err(|e| format!("{p}: {e}"))?,
        b.len(),
    ))
}
pub fn run(args: &[String]) -> Result<Value, String> {
    let mut params = BTreeMap::new();
    for p in args.chunks(2) {
        if p.len() != 2
            || !matches!(
                p[0].as_str(),
                "--high"
                    | "--low"
                    | "--out"
                    | "--envelope"
                    | "--size"
                    | "--padding"
                    | "--high-mesh"
                    | "--high-primitive"
                    | "--low-mesh"
                    | "--low-primitive"
                    | "--ao-radius"
                    | "--ao-samples"
                    | "--ao-blocker-mesh"
                    | "--ao-blocker-primitive"
            )
            || p[1].starts_with("--")
        {
            return Err(format!("usage: sculta {USAGE}"));
        }
        if params.insert(p[0].as_str(), p[1].as_str()).is_some() {
            return Err(format!("duplicate option {}", p[0]));
        }
    }
    let req = |k| params.get(k).copied().ok_or_else(|| format!("missing {k}"));
    let num = |k, default| {
        params.get(k).map_or(Ok(default), |s| {
            s.parse::<usize>().map_err(|_| format!("invalid {k}"))
        })
    };
    let high = req("--high")?;
    let low = req("--low")?;
    let dst = Path::new(req("--out")?);
    if dst.exists() {
        return Err("destination exists; choose a new output directory".into());
    }
    let h = Selection {
        mesh: num("--high-mesh", 0)?,
        primitive: num("--high-primitive", 0)?,
    };
    let l = Selection {
        mesh: num("--low-mesh", 0)?,
        primitive: num("--low-primitive", 0)?,
    };
    let opt = BakeSettings {
        side: num("--size", 256)?,
        padding: num("--padding", 3)?,
        envelope: req("--envelope")?
            .parse()
            .map_err(|_| "invalid --envelope")?,
    };
    let ao = if let Some(r) = params.get("--ao-radius") {
        Some(OcclusionSettings {
            radius: r.parse().map_err(|_| "invalid --ao-radius")?,
            samples: num("--ao-samples", 64)?,
        })
    } else if params.contains_key("--ao-samples") {
        return Err("--ao-samples needs --ao-radius".into());
    } else {
        None
    };
    let blocker = if params.contains_key("--ao-blocker-mesh") {
        if ao.is_none() {
            return Err("--ao-blocker-mesh needs --ao-radius".into());
        }
        Some(Selection {
            mesh: num("--ao-blocker-mesh", 0)?,
            primitive: num("--ao-blocker-primitive", 0)?,
        })
    } else if params.contains_key("--ao-blocker-primitive") {
        return Err("--ao-blocker-primitive needs --ao-blocker-mesh".into());
    } else {
        None
    };
    let (hi, hs) = read(high)?;
    let (lo, ls) = read(low)?;
    let result = bake_surface(&hi, lo, h, l, opt, ao, blocker)?;
    // Reject before publishing if the actual emitted GLB cannot reopen as a validated document.
    let reopened = Document::import(&result.glb)?;
    if reopened.export()? != result.glb {
        return Err("non-deterministic baked GLB after reopen".into());
    }
    let mut report = result.report;
    report["inputs"] = json!({"high":high,"high_bytes":hs,"low":low,"low_bytes":ls});
    report["outputs"] =
        json!({"mesh":"baked.glb","linear_normal_map":"normal.png","reopen_repack_exact":true});
    if result.ao_png.is_some() {
        report["outputs"]["linear_occlusion_map"] = json!("occlusion.png");
    }
    let receipt = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
    fs::create_dir(dst).map_err(|e| format!("new output directory: {e}"))?;
    if let Some(ref data) = result.ao_png {
        fs::write(dst.join("occlusion.png"), data)
            .map_err(|e| format!("incomplete output (occlusion.png): {e}"))?;
    }
    // receipt.json is the completion marker and is written last.
    for (name, data) in [
        ("normal.png", &result.png),
        ("baked.glb", &result.glb),
        ("receipt.json", &receipt),
    ] {
        fs::write(dst.join(name), data).map_err(|e| format!("incomplete output ({name}): {e}"))?;
    }
    Ok(report)
}
