# Agent-driven physical surface textures, v1

Sculta's existing Rust CLI authors a versioned PBR surface recipe in millimetres, not a beauty screenshot. An agent can write/edit JSON directly, compile, inspect physical effects under fixed and opposing lights, plan a scoped feature edit, apply it against that exact sealed checkpoint, and undo. PNG/GLB consumers need no Sculta-specific shader. No Blender, Python, GPU, downloaded art pixels, or hosted authoring API is required. Rust tools may call the same texture baker in the sculta-tex surface module.

## Editable inputs

- One physical ground and uniquely named layers. Cloth: plain/twill construction, yarn crown and crimp, measured weave pitch, intentional dye regions, and editable named warp crossing runs. Ceramic: fired/dimple ground, rounded ink deposits, and clear glaze that changes normal/roughness without changing dye.
- Base color RGB is sRGB; tangent normal RGB is linear; ORM red/green/blue is linear authored AO/perceptual roughness/metalness. Core GLB embeds the PNGs with standard material bindings. Height defines the normal field, not displacement. Glaze is a normal/roughness approximation, not measured coating optics.
- Two fixture adapters: a closed thin sleeve (192 radial divisions) and solid beveled tile. The two locked UV charts share physical coordinates; the second chart reverses V and tangent handedness. Each includes eight level-zero pixels of padding. Horizontal gutters use the actual neighbouring field in the receiving chart’s tangent basis. The sleeve wraps at its real closure; the tile’s outer X edges and both materials’ true height edges clamp. The v1 CLI pairs a weave ground with the sleeve and a glaze ground with the flat tile. The flat tile rejects named ink/glaze overlays whose support wraps its disconnected outer X edges. Coarse mips can mix wider content; no universal seam guarantee at arbitrary minification. V1 does not include an arbitrary imported-mesh UV/projection editor, manual paint GUI, material ingestion pipeline or multiresolution sculpting.
- Inspect a real exported material under independent views and fixed gray and flat controls. Revisions record physical bounds, derivative/filter halos and conservative coarser mip ancestry. A full deterministic CPU rebake verifies protected base-level texels bit-for-bit; no tile-limited execution is claimed. The registered macro targets the first named warp repair on a sleeve and the rim stamp (or first ink deposit) on a tile, otherwise the appropriate surface midpoint. It does not provide arbitrary camera or feature selection.

## Native CLI

Create the target parent directory first and choose fresh filenames. Build from the workspace root using:

    cargo build --locked --manifest-path ext/sculta/Cargo.toml -p sculta-cli

Then run:

    sculta texture example cloth cloth.json
    sculta texture build cloth.json stage-a
    sculta texture inspect stage-a
    sculta texture render stage-a macro raster beauty before.png 480 1 full
    sculta texture render stage-a counter pt beauty before-opp-pt.png 256 16 gray
    sculta texture render stage-a macro raster authored-ao ao.png 256 1 full
    sculta texture plan-retake stage-a intent.json retake.json
    sculta texture revise stage-a retake.json stage-b
    sculta texture verify stage-b
    sculta texture undo stage-b COPY_CHECKPOINT_FROM_STAGE_B_INSPECT stage-restored
    sculta texture verify stage-restored

The thread repair intent:

    {"schema":1,"expected_revision":0,"edit":{"kind":"set_warp_float","layer_id":"repair-r3","pattern":"split_three_two_three"}}

For the alternate stamp path, start with "sculta texture example ink ink.json" and use:

    {"schema":1,"expected_revision":0,"edit":{"kind":"set_ink_deposit_width","layer_id":"rim-stamp","width_mm":3.8}}

The output includes the frozen editable mesh, the editable recipe in project.json, three maps, surface.glb, result.json, and the last-written checkpoint.json. Local checksums detect stale edits and accidental corruption, not authenticity of third-party content.
