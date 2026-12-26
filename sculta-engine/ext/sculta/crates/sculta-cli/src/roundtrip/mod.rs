//! Persistent imported scene projects with source-free export and exact checkpoint undo.
#[path = "../sculpt/storage.rs"]
mod storage;

use sculta_core::roundtrip::{Document, Edit, NodeId, PrimitiveId};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) const USAGE: &str = "roundtrip import INPUT.glb NEW_DIR\n  sculta roundtrip inspect DIR\n  sculta roundtrip triangles DIR NODE PRIMITIVE START COUNT\n  sculta roundtrip plan DIR INTENT.json NEW_PLAN.json\n  sculta roundtrip apply DIR PLAN.json NEW_DIR\n  sculta roundtrip export DIR NEW.glb\n  sculta roundtrip verify DIR\n  sculta roundtrip undo DIR CURRENT_CHECKPOINT NEW_DIR";
const SCHEMA: u32 = 1;
const MAX_HISTORY: usize = 8;
const FILES: &[&str] = &[
    "arena.bin",
    "graph.json",
    "history.bin",
    "project.json",
    "receipt.json",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    schema: u32,
    revision: u64,
    undo_steps: usize,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    schema: u32,
    expected_revision: u64,
    edit: Edit,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema: u32,
    expected_revision: u64,
    expected_checkpoint: String,
    edit: Edit,
    declared: Value,
}
struct Package {
    doc: Document,
    state: Project,
    graph: Vec<u8>,
    arena: Vec<u8>,
    history: Vec<u8>,
    receipt: Value,
    checkpoint: String,
}
#[derive(Debug)]
struct Undo<'a> {
    start: usize,
    witness: u64,
    graph: &'a [u8],
    arena: &'a [u8],
}

fn le<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], String> {
    let end = offset.checked_add(N).ok_or("undo length overflow")?;
    bytes
        .get(offset..end)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| "incomplete undo frame".into())
}
fn frames(bytes: &[u8], expected: usize) -> Result<Vec<Undo<'_>>, String> {
    let mut frames = Vec::with_capacity(expected);
    let mut i = 0usize;
    while i < bytes.len() {
        if frames.len() == MAX_HISTORY {
            return Err("undo journal exceeds native retention budget".into());
        }
        let ng = u32::from_le_bytes(le::<4>(bytes, i)?) as usize;
        let nb = u32::from_le_bytes(le::<4>(bytes, i + 4)?) as usize;
        let witness = u64::from_le_bytes(le::<8>(bytes, i + 8)?);
        if ng == 0 || ng as u64 > storage::LARGE || nb as u64 > storage::LARGE {
            return Err("undo frame exceeds graph or arena bounds".into());
        }
        let start = i;
        let a = i.checked_add(16).ok_or("history overflow")?;
        let b = a.checked_add(ng).ok_or("history overflow")?;
        let end = b.checked_add(nb).ok_or("history overflow")?;
        let graph = bytes.get(a..b).ok_or("truncated undo graph")?;
        let arena = bytes.get(b..end).ok_or("truncated undo arena")?;
        frames.push(Undo {
            start,
            witness,
            graph,
            arena,
        });
        i = end;
    }
    if frames.len() != expected {
        return Err("undo frame count does not match project".into());
    }
    Ok(frames)
}
fn append_history(h: &mut Vec<u8>, graph: &[u8], arena: &[u8], witness: u64) -> Result<(), String> {
    let total = h
        .len()
        .checked_add(16)
        .and_then(|x| x.checked_add(graph.len()))
        .and_then(|x| x.checked_add(arena.len()))
        .ok_or("undo journal overflow")?;
    if total as u64 > storage::LARGE {
        return Err("undo arena budget exhausted; start a new imported baseline".into());
    }
    let g = u32::try_from(graph.len()).map_err(|_| "undo graph too large")?;
    let a = u32::try_from(arena.len()).map_err(|_| "undo arena too large")?;
    h.extend_from_slice(&g.to_le_bytes());
    h.extend_from_slice(&a.to_le_bytes());
    h.extend_from_slice(&witness.to_le_bytes());
    h.extend_from_slice(graph);
    h.extend_from_slice(arena);
    Ok(())
}
fn token(marker: &[u8]) -> String {
    format!("roundtrip-{:016x}", crate::fnv1a64(marker))
}
fn take(files: &mut BTreeMap<String, Vec<u8>>, name: &str) -> Result<Vec<u8>, String> {
    files
        .remove(name)
        .ok_or_else(|| format!("round-trip checkpoint missing {name}"))
}
fn load(dir: &Path) -> Result<Package, String> {
    let (mut blobs, base) =
        storage::verified(dir, FILES).map_err(|e| format!("round-trip package: {e}"))?;
    let checkpoint = format!(
        "roundtrip-{}",
        base.strip_prefix("sculpt-")
            .ok_or("invalid round-trip seal identity")?
    );
    let state: Project = storage::decode(&take(&mut blobs, "project.json")?, "round-trip project")?;
    if state.schema != SCHEMA
        || state.undo_steps > MAX_HISTORY
        || state.revision < state.undo_steps as u64
        || (state.revision - state.undo_steps as u64) % 2 != 0
    {
        return Err("unsupported or inconsistent round-trip project revision".into());
    }
    let graph = take(&mut blobs, "graph.json")?;
    let arena = take(&mut blobs, "arena.bin")?;
    let history = take(&mut blobs, "history.bin")?;
    frames(&history, state.undo_steps)?;
    let receipt = storage::decode(
        &take(&mut blobs, "receipt.json")?,
        "round-trip audit receipt",
    )?;
    let doc = Document::reopen(&graph, &arena)?;
    Ok(Package {
        doc,
        state,
        graph,
        arena,
        history,
        receipt,
        checkpoint,
    })
}
fn seal(
    dir: &Path,
    state: &Project,
    graph: Vec<u8>,
    arena: Vec<u8>,
    history: Vec<u8>,
    receipt: Value,
) -> Result<Value, String> {
    for file in [&graph, &arena, &history] {
        if file.len() as u64 > storage::LARGE {
            return Err("native checkpoint file exceeds the local size budget".into());
        }
    }
    let response = receipt.clone();
    storage::publish(
        dir,
        BTreeMap::from([
            ("project.json".into(), storage::json(state)?),
            ("graph.json".into(), graph),
            ("arena.bin".into(), arena),
            ("history.bin".into(), history),
            ("receipt.json".into(), storage::json(&receipt)?),
        ]),
    )?;
    let marker = storage::read(&dir.join("checkpoint.json"), storage::SMALL)?;
    Ok(
        json!({"ok":true,"revision":state.revision,"checkpoint":token(&marker),"receipt":response,
        "sealed_native_project":true}),
    )
}
fn import(input: &Path, output: &Path) -> Result<Value, String> {
    let source = storage::read(input, storage::LARGE)?;
    let doc = Document::import(&source)?;
    let rebuilt = doc.export()?;
    let (graph, arena) = doc.snapshot()?;
    // A cold reopen of native parts must already be a valid deterministic authority.
    if Document::reopen(&graph, &arena)?.export()? != rebuilt {
        return Err("native import snapshot does not reproduce its rebuilt export".into());
    }
    let receipt = json!({"operation":"import","original_byte_count":source.len(),"native_rebuilt_byte_count":rebuilt.len(),
        "input_container_matches_repacked_bytes":source==rebuilt,
        "original_container_stored":false,"inventory":doc.inventory()});
    seal(
        output,
        &Project {
            schema: SCHEMA,
            revision: 0,
            undo_steps: 0,
        },
        graph,
        arena,
        vec![],
        receipt,
    )
}
fn inspect(dir: &Path) -> Result<Value, String> {
    let p = load(dir)?;
    Ok(
        json!({"ok":true,"revision":p.state.revision,"checkpoint":p.checkpoint,
        "undo_steps":p.state.undo_steps,"inventory":p.doc.inventory(),"receipt":p.receipt}),
    )
}
fn plan(dir: &Path, intent: &Path, out: &Path) -> Result<Value, String> {
    storage::separate_output(dir, out)?;
    let pkg = load(dir)?;
    let i: Intent = storage::decode(
        &storage::read(intent, storage::SMALL)?,
        "round-trip edit intent",
    )?;
    if i.schema != SCHEMA || i.expected_revision != pkg.state.revision {
        return Err("stale or unsupported round-trip edit intent".into());
    }
    let (_, declared) = pkg.doc.edited(&i.edit)?;
    let p = Plan {
        schema: SCHEMA,
        expected_revision: i.expected_revision,
        expected_checkpoint: pkg.checkpoint,
        edit: i.edit,
        declared,
    };
    storage::fresh_file(out, &storage::json(&p)?)?;
    serde_json::to_value(p).map_err(|e| e.to_string())
}
fn apply(dir: &Path, plan: &Path, out: &Path) -> Result<Value, String> {
    storage::separate_output(dir, out)?;
    let mut pkg = load(dir)?;
    let p: Plan = storage::decode(
        &storage::read(plan, storage::SMALL)?,
        "round-trip edit plan",
    )?;
    if p.schema != SCHEMA
        || p.expected_revision != pkg.state.revision
        || p.expected_checkpoint != pkg.checkpoint
    {
        return Err(
            "stale or foreign round-trip checkpoint; plan on the exact current scene".into(),
        );
    }
    if pkg.state.undo_steps >= MAX_HISTORY {
        return Err("maximum editable checkpoint history reached".into());
    }
    let (candidate, declared) = pkg.doc.edited(&p.edit)?;
    if declared != p.declared {
        return Err("plan declared write-set no longer matches recomputed native edit".into());
    }
    let (g, a) = candidate.snapshot()?;
    let rebuilt = candidate.export()?;
    if Document::reopen(&g, &a)?.export()? != rebuilt {
        return Err("edited native snapshot is not a deterministic export source".into());
    }
    let old_witness = crate::fnv1a64(&pkg.doc.export()?);
    append_history(&mut pkg.history, &pkg.graph, &pkg.arena, old_witness)?;
    pkg.state.revision = pkg
        .state
        .revision
        .checked_add(1)
        .ok_or("revision overflow")?;
    pkg.state.undo_steps += 1;
    seal(
        out,
        &pkg.state,
        g,
        a,
        pkg.history,
        json!({"operation":"apply","base_checkpoint":pkg.checkpoint,"edit":p.edit,"write_set":declared}),
    )
}
fn undo(dir: &Path, expected: &str, out: &Path) -> Result<Value, String> {
    storage::separate_output(dir, out)?;
    let mut pkg = load(dir)?;
    if pkg.checkpoint != expected {
        return Err("undo requires the exact current round-trip checkpoint".into());
    }
    let history = frames(&pkg.history, pkg.state.undo_steps)?;
    let last = history.last().ok_or("no edit checkpoint to undo")?;
    let restore = Document::reopen(last.graph, last.arena)?;
    if crate::fnv1a64(&restore.export()?) != last.witness {
        return Err(
            "restored project does not reproduce its canonical prior export witness".into(),
        );
    }
    let g = last.graph.to_vec();
    let a = last.arena.to_vec();
    let start = last.start;
    pkg.history.truncate(start);
    pkg.state.revision = pkg
        .state
        .revision
        .checked_add(1)
        .ok_or("revision overflow")?;
    pkg.state.undo_steps -= 1;
    seal(
        out,
        &pkg.state,
        g,
        a,
        pkg.history,
        json!({"operation":"undo","base_checkpoint":pkg.checkpoint,"replayed_canonical_export":true,
        "exact_prior_native_graph_and_arena":true}),
    )
}
fn export(dir: &Path, out: &Path) -> Result<Value, String> {
    storage::separate_output(dir, out)?;
    let pkg = load(dir)?;
    let b = pkg.doc.export()?;
    storage::fresh_file(out, &b)?;
    Ok(
        json!({"ok":true,"revision":pkg.state.revision,"checkpoint":pkg.checkpoint,
        "byte_count":b.len(),"fresh_native_export":true}),
    )
}
fn verify(dir: &Path) -> Result<Value, String> {
    let p = load(dir)?;
    let first = p.doc.export()?;
    let second = Document::import(&first)?.export()?;
    if first != second {
        return Err("fresh export differs from its native re-imported canonical rebuild".into());
    }
    let all = frames(&p.history, p.state.undo_steps)?;
    for entry in &all {
        if crate::fnv1a64(&Document::reopen(entry.graph, entry.arena)?.export()?) != entry.witness {
            return Err("an indexed undo state no longer reproduces its canonical export".into());
        }
    }
    Ok(
        json!({"ok":true,"revision":p.state.revision,"checkpoint":p.checkpoint,
        "detached_reimport_rebuild_exact":true,"verified_undo_states":all.len(),"inventory":p.doc.inventory()}),
    )
}

fn triangles(dir: &Path, args: [&str; 4]) -> Result<Value, String> {
    let p = load(dir)?;
    let parse = |item: &str| {
        item.parse::<usize>()
            .map_err(|_| "triangle selectors must be nonnegative integers")
    };
    let [node, primitive, first, count] = [
        parse(args[0])?,
        parse(args[1])?,
        parse(args[2])?,
        parse(args[3])?,
    ];
    let page = p
        .doc
        .inspect_triangles(NodeId(node), PrimitiveId(primitive), first, count)?;
    Ok(json!({"ok":true,"revision":p.state.revision,"checkpoint":p.checkpoint,"surface":page}))
}

pub(crate) fn run(args: &[String]) -> Result<Value, String> {
    let v = args.iter().map(String::as_str).collect::<Vec<_>>();
    let p = Path::new;
    match v.as_slice() {
        ["import", src, out] => import(p(src), p(out)),
        ["inspect", dir] => inspect(p(dir)),
        ["triangles", dir, node, prim, start, count] => {
            triangles(p(dir), [node, prim, start, count])
        }
        ["plan", dir, intent, out] => plan(p(dir), p(intent), p(out)),
        ["apply", dir, req, out] => apply(p(dir), p(req), p(out)),
        ["undo", dir, id, out] => undo(p(dir), id, p(out)),
        ["export", dir, out] => export(p(dir), p(out)),
        ["verify", dir] => verify(p(dir)),
        _ => Err(format!("usage: sculta {USAGE}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_frames_keep_exact_segments_and_reject_cut_and_miscount() {
        let mut d = Vec::new();
        append_history(&mut d, b"graph-01", b"\0\0arena", 77).expect("append");
        append_history(&mut d, b"graph-02", b"\0more bytes", 88).expect("append");
        let f = frames(&d, 2).expect("typed frames");
        assert_eq!(f[0].graph, b"graph-01");
        assert_eq!(f[0].witness, 77);
        assert_eq!(f[1].arena, b"\0more bytes");
        assert_eq!(f[1].witness, 88);
        assert!(frames(&d, 1).is_err());
        assert!(frames(&d[..d.len() - 1], 2).is_err());
        assert!(frames(&d[..f[1].start], 1).is_ok());
    }
}
