# Agent-first authoring capability ledger

The sealed production release stays independent. These additive controls are drafts until the exact rendered output and a separate review are attached. Protected release retakes still cannot change other picture or audio work.

| Capability | Native path | Scope and acceptance |
| --- | --- | --- |
| Flexible editorial timeline | `animation production author ...` | Two to twelve contiguous shots on the 24 fps key-room timeline, with independent performance phase anchors. The actual five-shot Spare Key fixture changes both types of cut. A status of `authoring_draft_not_approved` only authorizes a new review. |
| Physical and optical camera control | `animation production inspect/scene/render` | Follow, dolly, truck, crane, orbit, dolly zoom, rack focus, locked, pivot pan, tilt, time-bounded whip pan, optical roll and editable interior camera poses. The verifier checks real native cameras and rejects pivot claims with a translating eye. Camera choice/subject visibility still require viewing. |
| Protected short retake | `animation production retake/apply/compare/audit` | Release and its linked sound can shift while all other state stays locked. It is separate from broad authored edits, preserves unrelated native PCM and can restart from identical audited cache records. |
| Layered blocking and performance | `replace_acting` on the neutral production; `animation rig` for reusable rigs | Free-hand and eyeline lanes preserve the working hand, key and floor contacts; independent rig files retarget native skinned layers to a genuinely different bind hierarchy. Unknown actors/required joints or duplicate local ownership are rejected rather than guessed. |
| Reusable rig import and masks | `animation rig inspect/sample/retarget/render` | Explicit typed metrically scaled scene-rig packages, bind-relative quaternion clips, semantic joint mapping and per-part skin weights. Manual rig construction and arbitrary third-party GLB skeleton import are not certified. |
| Native set and prop design | `animation set inspect/revise/scene/render` | Independent PBR primitive sets, child props, composition-proof coordinates, directed lighting and timed effects. The source-native Signal Desk scene has an editable before/after furniture and material revision. Not a promise of general photogrammetry, fine mesh sculpture or physically validated game assets. |
| Editable FX and audio tracks | `replace_design`, `replace_audio_tracks`, `prepare-sound` | Light/dust cue windows, room/steps/key gain curves, and bounded source-derived PCM placement, trim, pan and fades. Sound carries an author-attested provenance label, not automated copyright verification. |
| Prepared dialogue and 3D lips | `prepare-voice` and named dialogue replacement | Original supplied 48 kHz mono speech with explicit, contiguous supported sample-level phonemes; actual alternate spoken source changes only the selected line and mouth. No speech generation, automatic alignment or unspecified arbitrary language/phoneme inference. |
| Independent QA | Actual decoded pictures/PCM plus separate reviewer | Builder cannot approve. Formal geometry/codec/signal checks do not certify audience reaction, subjective sound, AAA look or a universal graphical editor. |

## Work with the authored plans

Get exact command signatures from `sculta animation production schema`, `sculta animation rig help` and `sculta animation set help`. Author operations are intentionally typed JSON. A `replace_timeline` occurs first in a request, camera updates address stable shot IDs, and one action list cannot edit the same scope twice. A revision mismatch or invalid result writes no new take. The `production apply` command is reserved for the narrow release-only request, not edits to a new authoring copy.

For the standalone set fixture, `sculta animation set inspect sets/signal-desk.json` audits the authored layout. Use `set revise ... sets/signal-desk-retouch.json --out My-Set.json` and compare identical frame numbers via `set render`. In the revision the lamp's parts follow their parent while the camera and effects stay fixed. Edit a copy of either JSON to author new parts and light cues.

## Compose a set with a native retargeted actor

`sets/signal-desk-cast.json` is deliberately different from the key-room production. It embeds a validated retargeted take from the rig examples, prepared authorized original PCM, two editorial camera paths and animated light/mote cues. The stage samples native skinned parts at its 24 fps clock, namespaces the actor and places those baked samples in the same Scene as the independent set. Original rig and masked layers remain editable through their typed documents. This does not claim a single retained merged skeleton in an exported frame.

```sh
sculta animation set inspect sets/signal-desk-cast.json
sculta animation set sequence sets/signal-desk-cast.json --start 0 --end 64 --width 480 --height 270 --out Signal-Frames
sculta animation set revise sets/signal-desk-cast.json sets/signal-desk-cast-reposition.json --out Signal-Repositioned.json
sculta animation set render Signal-Repositioned.json --frame 22 --width 640 --height 360 --out Signal-Repositioned.png
```

The optional flat-floor stage control constrains the measured lowest vertex of explicitly named skinned boot/sole meshes to a specified horizontal plane, within a bounded vertical correction. It is not a general terrain or no-slip walking solver. Camera and set/FX state are independent of actor placement. `set scene` refuses an actor-bearing packet instead of silently exporting an empty set. Keep the native JSON stage, camera, rig, and editable audio data as the source of truth; the sequence is the rendered view.

## Scope boundaries

These are agent-oriented production controls, not a turnkey replacement for every DCC tool. Imported rigs and retargeted targets use the specific typed bind-relative format. General set/prop shapes are native primitives with composed hierarchy, not arbitrary mesh surgery or retained-skin GLB import. The key-room profile's 3D lip shapes use explicit supported phonemes, and automatic alignment/voice acting generation is not included. Frames and objective mix levels can be independently checked, but they do not establish subjective audio quality, full-speed human experience, photorealism or audience appeal. Parts, light and acoustic choices are meant to be revised and reviewed, not automatically published.
