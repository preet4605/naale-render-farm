# Sculta Pro: native three-shot production pilot

**The Closing Key** is an editable, 21.5-second scene. It is a purpose-built production profile, not a general script-to-film generator. Use a compiled `sculta` CLI from this source tree; `animation production` adds to the existing V1 `animation` commands. Rendering, gait, visemes and mixing are native Rust. The offline review panel is HTML with local JavaScript and no service dependency. FFmpeg is optional for phone encoding only, not a Sculta runtime dependency.

## Make and review a scoped retake

```sh
sculta animation production schema
sculta animation production init --author director --out Original.json
sculta animation production inspect Original.json
sculta animation production render Original.json --width 640 --height 360 --jobs 4 --through 11 --out Original
sculta animation production render Original.json --width 640 --height 360 --jobs 4 --out Original
sculta animation production retake Original.json --expect 1 --delay-release 8 --out Retake.json
sculta animation production render Retake.json --width 640 --height 360 --jobs 4 --reuse Original --out Retake
sculta animation production audit Original.json Retake.json --delay-release 8 --base-media Original --draft-media Retake
```

Open `Original/review.html` from the produced folder alongside `audio.wav` and `frames/`. The panel exposes the actual audio clock, frame/shot stepping, lens path and cues. Its protected retake action generates a versioned **draft** JSON request. A second panel creates an authoring copy with editable walk length, light balance, dust, current-shot focal angle/aperture and dialogue timing/gain. Those edits start a fresh review; they do not modify existing shots. The native CLI accepts or rejects any copy's typed JSON with `production inspect` and produces native `.sculta` scenes via `production scene ... --frame N --out ...`. Render a separately named output directory for a changed plan. The sample WAV files and phoneme ranges are bundled; arbitrary utterances, artist rig editing, generic animation timeline editing and speech synthesis are not included.

If the system suspends a raster render, run the same command with the exact plan and settings in the **same intended output folder**. The renderer checks each completed checkpoint. Corrupted, stale or conflicting files are rejected rather than rewritten. Preserve an old V1 rendered folder and choose a fresh output directory for a changed V1 fingerprint. `--reuse` borrows only verified, unchanged frames from the sealed original of the specific release retake. A technical `audit` does not write a review approval. Play and inspect the actual renders separately before publishing.

Close-up and alternate-shot tests may use `production scene` plus `sculta render --strict --no-fs --scene --lit`, or opt-in `--path-trace-samples` for sequence testing; input raster and path-traced depth-of-field results are not interchangeable. The `approach → handoff → departure` fixture demonstrates Follow, Dolly and Crane; Locked, Truck, Orbit, Dolly Zoom and Rack Focus are additional typed path choices, not techniques used gratuitously in this short. Stage-world controls are in meters, Y-up; native camera metadata is Z-up. Native dark/light styling reflects the authored stage, not a photorealism claim.
