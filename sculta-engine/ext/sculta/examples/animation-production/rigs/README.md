# Editable native rig retarget fixture

The two original calibration actors have 15 named joints each. The copper actor is shorter. The cyan actor has longer bones and an independently oriented right arm. A source step-and-travel clip is retargeted; an additive, time-faded three-joint arm signal overlays it. No image layers, external models, or animation-runtime dependencies are required.

From the Sculta root:

```sh
P=examples/animation-production/rigs/calibration-actors.rig.json
sculta animation rig inspect "$P"
sculta animation rig sample "$P" --take layered --frame 22
sculta animation rig retarget "$P" --out Target.rig.json
sculta animation rig sample Target.rig.json --frame 22
sculta animation rig render "$P" --out RigReview --width 400 --height 440 --frames 0,12,22,32,48
```

Use `--frames all` for every frame of a take small enough to fit the preview budget (up to 120 frames and 128M total pixels across all panels). The review directory contains native lit PNGs for authored source with gesture, target locomotion without gesture, and target with gesture. `rig-preview.json` records native joint head/tail positions, transformed vertex counts and displacement, and whether selected boot, torso and opposite sleeve skin patches match base vertex-for-vertex. Those probes lock against the **layer**, not against the character's world travel. Geometries are checked by the native strict solid validator at each exported pose. `target-editable.rig.json` also reimports without the source.

## Format boundary

- Metres, Z up. Heads and tails are in world bind space; the nonparallel roll vector defines the rest frame. Each rig has one root; named parents form a tree.
- Rotation keys are unit `[x,y,z,w]` deltas in Sculta's flat native bind-parent axes. The semantic map is one-to-one and parent-preserving. Target axes and lengths are its own; the conversion applies the target/source rest-basis change to each rotation. Root displacement alone is transformed and scaled by `root_motion_scale`.
- Base tracks may move the root and rotate joints. Masked layers are rotation-only, with inclusive frame intervals, weighted fade envelopes, and declared order. Each named semantic mask must exactly match that layer's authored rotation tracks. An affected parent can still move descendants in world space without changing their local tracks.
- Shapes are strict native ellipsoids, boxes, or continuous joint-chain tube meshes, with one to four nearest-bone linear skin influences drawn from each part’s explicit allowed joint list. This version does not ingest arbitrary GLB/BVH files, import custom skinned meshes, use scale or shear keys, or solve inverse kinematics, contacts, or human motion capture. The renderer produces review evidence, not approval.
