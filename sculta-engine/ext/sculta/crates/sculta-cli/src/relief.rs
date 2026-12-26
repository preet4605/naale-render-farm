//! Native CLI: bake into a new directory; reapply the saved, editable scalar field without donor.
use sculta_core::roundtrip::{apply_relief, bake_relief, Document, Selection};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, io::Read, path::Path};
pub const BAKE:&str="bake-relief --high DONOR.glb --low BASE.glb --out NEW_DIR --levels 0..5 --envelope METRES [--strength 0..1] [--boundary pin|free] [--high-mesh N] [--high-primitive N] [--low-mesh N] [--low-primitive N]";
pub const APPLY:&str="apply-relief --low BASE.glb --field relief.srel --out NEW_DIR [--strength 0..1] [--boundary pin|free]";
fn bytes(path: &str, max: u64) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > max {
        return Err(format!(
            "input must be a regular file of at most {max} bytes"
        ));
    }
    let mut v = Vec::with_capacity(meta.len() as usize);
    file.take(max + 1)
        .read_to_end(&mut v)
        .map_err(|e| e.to_string())?;
    if v.len() as u64 > max {
        return Err("input grew past maximum size".into());
    }
    Ok(v)
}
pub fn run(bake: bool, args: &[String]) -> Result<Value, String> {
    let mut p = BTreeMap::new();
    for a in args.chunks(2) {
        if a.len() != 2
            || a[1].starts_with("--")
            || !(matches!(&a[0][..], "--low" | "--out" | "--strength" | "--boundary")
                || if bake {
                    matches!(
                        &a[0][..],
                        "--high"
                            | "--envelope"
                            | "--levels"
                            | "--high-mesh"
                            | "--high-primitive"
                            | "--low-mesh"
                            | "--low-primitive"
                    )
                } else {
                    a[0] == "--field"
                })
        {
            return Err(format!("usage: {}", if bake { BAKE } else { APPLY }));
        }
        if p.insert(a[0].as_str(), a[1].as_str()).is_some() {
            return Err(format!("duplicate {}", a[0]));
        }
    }
    let req = |key| p.get(key).copied().ok_or_else(|| format!("missing {key}"));
    let idx = |key| {
        p.get(key)
            .copied()
            .unwrap_or("0")
            .parse::<usize>()
            .map_err(|_| format!("invalid {key}"))
    };
    let out = Path::new(req("--out")?);
    if out.exists() {
        return Err("destination exists; choose a new directory".into());
    }
    let strength = p
        .get("--strength")
        .copied()
        .unwrap_or("1")
        .parse::<f64>()
        .map_err(|_| "invalid strength")?;
    if !(0.0..=1.).contains(&strength) {
        return Err("strength must be in [0,1]".into());
    }
    let pin = match p.get("--boundary").copied().unwrap_or("pin") {
        "pin" => true,
        "free" => false,
        _ => return Err("boundary must be pin or free".into()),
    };
    let low = Document::import(&bytes(req("--low")?, 32 << 20)?)?;
    let (field, provenance) = if bake {
        let high = Document::import(&bytes(req("--high")?, 32 << 20)?)?;
        bake_relief(
            &high,
            &low,
            Selection {
                mesh: idx("--high-mesh")?,
                primitive: idx("--high-primitive")?,
            },
            Selection {
                mesh: idx("--low-mesh")?,
                primitive: idx("--low-primitive")?,
            },
            req("--levels")?.parse().map_err(|_| "invalid levels")?,
            req("--envelope")?.parse().map_err(|_| "invalid envelope")?,
        )?
    } else {
        (bytes(req("--field")?, 24 << 20)?, json!(null))
    };
    let result = apply_relief(low, &field, strength, pin)?;
    if Document::import(&result.glb)?.export()? != result.glb {
        return Err("edited GLB is not stable after native reopen/repack".into());
    }
    let r = json!({"operation":if bake{"bake-relief"}else{"apply-relief"},"bake":provenance,"applied":result.report,"exact_native_reopen":true,"mesh":"displaced.glb","field":if bake{Some("relief.srel")}else{None}});
    fs::create_dir(out).map_err(|e| e.to_string())?;
    if bake {
        fs::write(out.join("relief.srel"), &field).map_err(|e| e.to_string())?
    }
    fs::write(out.join("displaced.glb"), result.glb).map_err(|e| e.to_string())?;
    fs::write(
        out.join("receipt.json"),
        serde_json::to_vec_pretty(&r).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(r)
}
