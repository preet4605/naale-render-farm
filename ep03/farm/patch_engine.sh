#!/usr/bin/env bash
# Patch the farm build copy only. Usage: patch_engine.sh sculta-engine/ext/sculta
set -euo pipefail
cd "$1"
python3 - <<'PY'
from pathlib import Path

core = Path("crates/sculta-core/src")
render = Path("../../studio/crates/sculta-render/src")
edits = {
    core / "rig.rs": [
        ("const MAX_BONES: usize = 128;", "const MAX_BONES: usize = 1024;"),
    ],
    core / "scene.rs": [
        ("max_statements: 4_096,", "max_statements: 32_768,"),
    ],
    render / "raster.rs": [
        ("is_none_or(|n|n>4_194_304)", "is_none_or(|n|n>8_388_608)"),
        ("E_OPTICS_CAPACITY: at most 4,194,304 supersamples",
         "E_OPTICS_CAPACITY: at most 8,388,608 supersamples"),
    ],
    render / "optics_lens.rs": [
        ("(0.0..=24.).contains(&self.max_radius_px)", "(0.0..=28.).contains(&self.max_radius_px)"),
        ("max_radius_px 0..24;", "max_radius_px 0..28;"),
        ("n.saturating_mul(rows)>64_000_000", "n.saturating_mul(rows)>120_000_000"),
        ("64M pixel x aperture rows", "120M pixel x aperture rows"),
        ("bounds kernel count at 49,", "bounds kernel count at 57,"),
        ("assert!(DofOpts{max_radius_px:24.,..o}.validate_budget(1920,1080).is_err());",
         "assert!(DofOpts{max_radius_px:28.,..o}.validate_budget(1080,1920).is_ok());"),
    ],
}
pending = {}
for path, pairs in edits.items():
    original = source = path.read_text()
    for old, new in pairs:
        if source.count(old) + source.count(new) != 1:
            raise SystemExit(f"{path}: expected exactly one original or patched match for {old!r}")
        source = source.replace(old, new, 1)
    if source != original:
        pending[path] = source
for path, source in pending.items():
    path.write_text(source)
PY
echo "engine limits raised"
