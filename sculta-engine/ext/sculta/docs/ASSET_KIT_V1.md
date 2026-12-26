# Sculta Asset Kit v1

Build a neutral plaza and arched gate, widen the opening in a second kit, and compare what changed. This uses the native Rust CLI and the optional local viewport; no external exporter is required.

## Build and revise

Run from the checkout root, the directory containing both `ext/sculta` and `studio`. Keep both in place for Cargo's local path dependencies. These commands use a POSIX shell.

```sh
cargo build --locked --manifest-path ext/sculta/Cargo.toml \
  --target-dir ext/sculta/target -p sculta-cli -p sculta-server
export PATH="$PWD/ext/sculta/target/debug:$PATH"

OUT=ext/sculta/target/kit-run/plaza-v1
NEXT=ext/sculta/target/kit-run/plaza-v2
sculta kit build ext/sculta/examples/asset-kit/plaza.json "$OUT"
sculta kit revise "$OUT" ext/sculta/examples/asset-kit/plaza-revised.json "$NEXT"
sculta kit verify "$OUT"
sculta kit verify "$NEXT"
sculta kit compare "$OUT" "$NEXT"
```

`verify` regenerates the kit and checks its files byte for byte. `compare` checks the predecessor recipe and reports modified parts. The example grows the opening from 2.40 m to 2.88 m and shifts the crest while keeping its local design and socket unchanged. The plaza floor, approach, and neighboring wall parts stay unchanged. Only `gate.opening_width` and `crest_shift` can change in `revise`; use `build` with a new directory for broader recipe changes.

**Recovery:** Use one local writer with control of the output path on a filesystem that supports hard links. Kit publishing never replaces an artifact and writes `checkpoint.json` last. If interrupted before the checkpoint, rerun the same command with the same inputs and directory. It fills only missing files after confirming that existing artifacts match; leftover `.sculta-kit-*.tmp` files are ignored. If bytes conflict or a committed kit is incomplete, leave that directory untouched and build or revise into a fresh one.

## Review the result

```sh
sculta render --scene --strict --no-fs --lit --out "$OUT.png" "$OUT/scene.sculta"
sculta render --scene --strict --no-fs --lit --out "$NEXT.png" "$NEXT/scene.sculta"
sculta render --scene --strict --no-fs --lit \
  --out "$OUT-control.png" ext/sculta/crates/sculta-cli/tests/fixtures/asset_kit_control.sculta
sculta-server --session --bind 127.0.0.1:9876
```

The [hand-authored control](../crates/sculta-cli/tests/fixtures/asset_kit_control.sculta) bypasses the kit compiler and uses the original opening dimensions and the same camera and light rig. It is a visual comparison, not a pixel-match target.

In a browser on the same machine, open [the local viewport](http://127.0.0.1:9876/viewport). Choose **Script**, paste `scene.sculta` from either kit, select **Run**, then turn on **CLI Reference**. Reset the session before switching scenes. Reference mode uses the CLI's default 512 × 512 lit raster render and scene camera at time zero. Keep the server on loopback and leave filesystem imports disabled.

## What the kit proves

`scene.glb` exports named meshes with UV0 and PBR material factors. The separate `collision.json` records an analytic check against the extruded gate wall only: a centered capsule route clears the opening; an offset route intersects the left jamb. This does not check other scene collision, a game controller or runtime, AAA visual quality, collaboration, or multiple authored worlds. Optional external exporters are unchanged.

Original import: Sculta `0.4.8-dev` and the companion Studio workspace, pinned at `5e539cf000c66b53127f25fdcd47290a925fed85` (`imported-sculta`).

## Optional original masonry finish

For a real PBR sample on the revised dimensions, use the included
plaza-masonry.json, or set the optional surface property to "masonry" in a new
recipe. Omit surface (or use "plain") for the original neutral preset.
A surface replacement is a new build, not a supported late edit.

From the same root used above:

~~~sh
sculta kit build ext/sculta/examples/asset-kit/plaza-masonry.json ./out/plaza-masonry
sculta kit verify ./out/plaza-masonry
~~~

This opt-in generates two seeded stone sets in Rust using original procedural
inputs. Base color, tangent-space normals and packed ORM are in-memory PNGs and
embedded in the GLB. The dressed trim and road reuse one set. This is a small
controlled material sample, not photogrammetry, an external asset pack, or a
quality rating. Plain builds have no texture bake overhead.
