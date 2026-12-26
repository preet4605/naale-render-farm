//! Optional static vertex/corner normal transfer to a fresh output directory.
use sculta_core::roundtrip::{transfer_normals, BrushMask, Document, Selection, TransferSettings};
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::Read, path::Path};
pub const USAGE:&str="transfer-normals --proxy CLEAN.glb --target DETAILED.glb --out NEW_DIR --max-distance METRES [--max-turn DEGREES] [--strength 0..1] [--brush X,Y,Z,R] [--proxy-mesh N] [--proxy-primitive N] [--target-mesh N] [--target-primitive N]";
fn document(path: &str) -> Result<Document, String> {
    let f = fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let m = f.metadata().map_err(|e| e.to_string())?;
    if !m.is_file() || m.len() > 32 << 20 {
        return Err("expected a regular self-contained GLB <=32 MiB".into());
    }
    let mut v = Vec::with_capacity(m.len() as usize);
    f.take((32 << 20) + 1)
        .read_to_end(&mut v)
        .map_err(|e| e.to_string())?;
    if v.len() > 32 << 20 {
        return Err("input grew past 32 MiB".into());
    }
    Document::import(&v)
}
pub fn run(args: &[String]) -> Result<Value, String> {
    let mut p = BTreeMap::new();
    for pair in args.chunks(2) {
        if pair.len() != 2
            || pair[1].starts_with("--")
            || !matches!(
                pair[0].as_str(),
                "--proxy"
                    | "--target"
                    | "--out"
                    | "--max-distance"
                    | "--max-turn"
                    | "--strength"
                    | "--brush"
                    | "--proxy-mesh"
                    | "--proxy-primitive"
                    | "--target-mesh"
                    | "--target-primitive"
            )
        {
            return Err(format!("usage: sculta {USAGE}"));
        }
        if p.insert(pair[0].as_str(), pair[1].as_str()).is_some() {
            return Err(format!("duplicate {}", pair[0]));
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
    let num = |s: &str| s.parse::<f64>().map_err(|_| format!("invalid number: {s}"));
    let dst = Path::new(req("--out")?);
    if dst.exists() {
        return Err("destination already exists; choose a new directory".into());
    }
    let brush = if let Some(s) = p.get("--brush") {
        let vals = s.split(',').map(num).collect::<Result<Vec<_>, _>>()?;
        let [x, y, z, r] = vals.as_slice() else {
            return Err("brush must be X,Y,Z,R in common glTF metres".into());
        };
        Some(BrushMask {
            center: [*x, *y, *z],
            radius: *r,
        })
    } else {
        None
    };
    let o = TransferSettings {
        max_distance: num(req("--max-distance")?)?,
        max_turn: num(p.get("--max-turn").copied().unwrap_or("75"))?,
        strength: num(p.get("--strength").copied().unwrap_or("1"))?,
        brush,
    };
    let proxy = document(req("--proxy")?)?;
    let target = document(req("--target")?)?;
    let mut r = transfer_normals(
        &proxy,
        target,
        Selection {
            mesh: idx("--proxy-mesh")?,
            primitive: idx("--proxy-primitive")?,
        },
        Selection {
            mesh: idx("--target-mesh")?,
            primitive: idx("--target-primitive")?,
        },
        o,
    )?;
    if r.glb.len() > 32 << 20 {
        return Err("result would exceed the 32 MiB transfer/reopen budget; isolate the part".into());
    }
    if Document::import(&r.glb)?.export()? != r.glb {
        return Err("transfer output failed native stable reopen".into());
    }
    r.report["exact_native_reopen"] = true.into();
    fs::create_dir(dst).map_err(|e| e.to_string())?;
    fs::write(dst.join("transferred.glb"), r.glb).map_err(|e| e.to_string())?;
    fs::write(
        dst.join("receipt.json"),
        serde_json::to_vec_pretty(&r.report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(r.report)
}
