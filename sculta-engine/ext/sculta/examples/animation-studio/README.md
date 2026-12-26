# Animation Studio: retake a key handoff

Two people pass a brass key. The first take cuts from a wide view to a close view. In the second, the giver holds on eight frames longer; the camera, cut and ending stay put. Both takes are eight seconds at 24 fps. Frames are zero-based: the wide shot is 0–89, the close shot 90–191.

## Build and make the two takes

Start in the extracted source root, the directory containing both `ext/` and `studio/`. Keep them together: Cargo uses local crates from both. In a POSIX shell with Rust and Cargo installed, run:

```sh
cd ext/sculta
cargo build --locked --release -p sculta-cli
SCULTA="$PWD/target/release/sculta"   # adjust if you set CARGO_TARGET_DIR
mkdir -p keyroom-run && cd keyroom-run

"$SCULTA" animation schema
"$SCULTA" animation init --builder director-01 --out base.json
"$SCULTA" animation inspect base.json
"$SCULTA" animation retake base.json --expect 1 --delay-release 8 --out draft.json
"$SCULTA" animation compare base.json draft.json --delay-release 8
"$SCULTA" animation scene draft.json --frame 110 --out held-key.sculta
```

`schema` shows supported operations and a complete example; `inspect` validates a saved take. The comparison should show revision 1 → 2 and release 106 → 114 in exactly two timing fields. Both hands share the key for 31 frames in the base, 39 in the draft. `held-key.sculta` is editable native Sculta scene source for **one frame**, not the timeline. At frame 110 the draft still has a shared grip; the base does not.

## Render, resume and check

```sh
# Cheap first check: --through is inclusive, so this renders frames 0 and 1.
"$SCULTA" animation render base.json --out base-media --through 1
# Same take, build, size and directory; omitting --through finishes the sequence.
"$SCULTA" animation render base.json --out base-media
"$SCULTA" animation render draft.json --out draft-media
"$SCULTA" animation audit base.json draft.json --delay-release 8 \
  --base-media base-media --draft-media draft-media
```

Defaults are 480 × 270 and two requested workers. Set `--width W --height H --jobs N` on `render` (64–960 per dimension, 1–8 workers). Keep both takes the same size for `audit`.

| In each media directory | What to open or keep |
| --- | --- |
| `request.json` | Take, render settings and pipeline identity for resuming. |
| `frames/f00000.png` … `f00191.png` and matching `.json` | Rendered pictures and per-frame shot, camera, pose and cache records. A partial run has only the frames reached. |
| `audio.wav`, `cues.json` | Complete 48 kHz stereo PCM and each sound's frame and sample timing. |
| `render.json`, `review.html` | Full-render manifest and local player. Keep the player beside `frames/` and `audio.wav`; open it and press Play. |

A partial run does not finalize the sound or manifest. A matching rerun checks and reuses existing frames; it does not silently overwrite conflicting files. If you change the project, resolution or pipeline, use a fresh output directory. Preserve disputed output on a cache error.

## Optional phone copies

The Rust CLI produces PNGs and a WAV, **not** an MP4. If system FFmpeg is installed with H.264 (`libx264`) and AAC encoders, the following makes two MP4s and separately decodes both picture and sound to check for errors. This step is outside Sculta. The `24` matches this fixture; use the project's `fps` for another timing.

```sh
for take in base draft; do
  ffmpeg -n -v error -framerate 24 -start_number 0 -i "${take}-media/frames/f%05d.png" \
    -i "${take}-media/audio.wav" -map 0:v:0 -map 1:a:0 \
    -c:v libx264 -pix_fmt yuv420p -crf 18 -c:a aac -b:a 160k \
    -movflags +faststart "${take}-phone.mp4" && \
  ffmpeg -v error -xerror -i "${take}-phone.mp4" -map 0:v:0 -map 0:a:0 -f null -
done
```

## Agent handoff and limits

- `schema`, `inspect`, `compare` and `audit` are read-only and return JSON. `init`, `retake` and `scene` write to their `--out` file. `render` writes its packet under its `--out` directory. Use a separate output for each take. An existing identical output is reusable; a conflicting output is refused (`E_OUTPUT_EXISTS`).
- A hesitation retake may change only `/revision` (+1), `/beats/release` (+N) and `/audio/<index of release cue>/frame` (+N; index 2 here). `--expect` must match the input revision (`E_STALE_REVISION`). N must be positive and the new release must precede frame 143 in this fixture (`E_RETAKE_WINDOW` if it reaches or crosses that frame). A valid project can still be an invalid retake: changing a camera field, for example, fails `compare` with `E_SCOPE_LOCK`.
- **Do not approve your own build.** `audit` checks the two packets, including identical locked pictures and PCM; it never promotes a take. Hand both takes to a different reviewer. Watch them at speed with sound, step through 106–114 for the grip and release cue, and check that the action rejoins at 143 and the ending from 156 is unchanged. A clean decode or audit is not an artistic verdict.
- This is one authored two-shot stage, not a screenplay-to-film tool. It uses a stylized procedural character rig, CPU-rendered geometry and deterministic synthesized room tone and Foley. There is no native studio GUI, GPU renderer for this command, recorded dialogue, speech generator or arbitrary character/rig importer.

A pause retake uses available idle hold, not time-stretching of the moving recovery. Too little hold returns E_RETAKE_WINDOW before publishing a draft.
