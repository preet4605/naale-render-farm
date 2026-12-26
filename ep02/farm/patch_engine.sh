#!/usr/bin/env bash
# Episode 2 scenes hold up to seven characters. Raise two guard numbers in a
# COPY of the Sculta source. Usage: patch_engine.sh SCULTA_SOURCE_DIR
set -euo pipefail
cd "$1"
sed -i 's/^const MAX_BONES: usize = 128;/const MAX_BONES: usize = 1024;/' crates/sculta-core/src/rig.rs
sed -i 's/max_statements: 4_096,/max_statements: 32_768,/' crates/sculta-core/src/scene.rs
grep -q '^const MAX_BONES: usize = 1024;' crates/sculta-core/src/rig.rs
grep -q 'max_statements: 32_768,' crates/sculta-core/src/scene.rs
echo "engine limits raised"
