# Agent GLB round-trip, V1

This command is separate from the legacy CAD importer that places named meshes in world space or the older rig import that selects one playback clip. The round-trip importer keeps a bounded model-local scene graph and each logical buffer-view payload, preserving references, native data and clip semantics. The product is Rust only. External proof uses the Khronos validator and an independent consumer; they are not needed to edit or export.

## Supported result

Self-contained, uncompressed core GLB 2.0, core material/image/sampler records, rigid scene hierarchy and supported existing skinned TRS animation data can be read, inspected and exported without the original container. Imported clip records and skin streams are protected, not reconstructed or edited. Re-export allocates fresh aligned offsets from the stored logical view payloads. Supported non-interlaced PNG and baseline/sequential JPEG images are bounded, decoded for validation, and kept exactly encoded. The editable profile rejects external or data URIs, sparse/implicit-zero accessors and extensions rather than dropping them. This is not a general glTF exporter for all extensions, all external layouts, morph authoring, arbitrary topology or DCC scene recovery.

Static opaque indexed triangles with FLOAT POSITION, NORMAL and TEXCOORD_0 can recess a properly paired convex planar quad with a shared oriented diagonal. Choose exact local triangle ordinals on a node instance. The recess adds cap and wall faces while locking the rim and the original attribute records. Only the selected instance points to the new mesh. The target caller may then tint the new cap primitive using core linear RGB and optional roughness. Its copied material retains the old images/UV bindings. V1 refuses unsupported lanes, ambiguous regions and target skin/morph dependencies instead of silently deleting data. Geometry edits are in glTF mesh-local metres; world displacement can differ with imported scale.

## Source-detached workflow

    sculta roundtrip import source.glb scene-a
    # The input GLB can be removed after sealing. The edit commands reopen from scene-a.
    sculta roundtrip inspect scene-a
    sculta roundtrip triangles scene-a 27 0 16 2
    sculta roundtrip export scene-a canonical-base.glb
    sculta roundtrip plan scene-a geometry-intent.json geometry-plan.json
    sculta roundtrip apply scene-a geometry-plan.json scene-b
    sculta roundtrip export scene-b edited-geometry.glb
    sculta roundtrip verify scene-b
    sculta roundtrip undo scene-b EXACT_CURRENT_CHECKPOINT scene-undo
    sculta roundtrip export scene-undo canonical-restored.glb

Example geometry intent (indices depend on the source node and primitive):

    {"schema":1,"expected_revision":0,"edit":{"kind":"recess_panel","node":27,"primitive":0,"triangles":[16,17],"inset_ratio":0.27,"depth_m":0.03}}

Example tint intent after the verified first retake, using its returned cap primitive ID:

    {"schema":1,"expected_revision":1,"edit":{"kind":"tint_primitive","node":27,"primitive":1,"linear_rgb":[0.62,0.31,0.11],"roughness":0.46}}

An apply plan is bound to the exact project head, not just the revision integer. It includes the observed triangle IDs and candidate write set and is recomputed before sealing. New outputs never overwrite existing files or write inside their input checkpoint. The checkpoint includes a graph, protected payload arena and bounded exact native before-images; it does not include the source GLB. The local checksum detects stale plans and accidental corruption, not authenticity. Undo recovers the exact prior native graph/arena and deterministic canonical export; it does not promise the original producer's binary layout. Keep the original GLB separately if you need that archival file.

See the standalone evaluation pack for the original asset provenance, positive and negative checks, and precisely verified import/animation/appearance slices. This feature does not promise general game-ready collision, LOD, bake, retargeting, shading transfer or a background job system.
