# Native surface controls

Both lit renderers (raster and path tracer) read these controls from the editable `.sculta` material. They are off unless requested. World grain does not require UVs; normal/roughness images do.

## World-space breakup

```text
wall = box(3, 0.4, 2) | mat("plaster", color=(0.58,0.53,0.47), roughness=0.72, noise_scale=3, noise_seed=17, noise_octaves=4, noise_color=0.48, noise_roughness=-0.14)
```

- `noise_scale`: base lattice cells **per metre**, finite and positive. The renderer converts model units to metres first. Larger values make smaller features.
- `noise_seed`: integer 0–4294967295. Same seed and world position reproduce the same pattern, independent of view or frame.
- `noise_octaves`: 1–8 (default 3). Each successive octave doubles frequency and halves amplitude.
- `noise_repeat`: 0 for untiled, or 1–65535 cells for a seamless tile on all 3 axes. `noise_scale=2, noise_repeat=7` repeats every 3.5 m.
- `noise_color`: 0–1. Scales *linear base color*, not emission, by `1 + noise_color × signed_noise`. Defaults to 0.35 when another noise parameter enables the effect.
- `noise_roughness`: −1 to +1. Adds `noise_roughness × signed_noise` to the **evaluated** roughness, then clamps it. Default 0. A negative value makes bright grain smoother when color breakup is enabled. Set both amplitudes to 0 to disable.
- Results use renderer coordinates (world anchored). Moving an object through the world moves it through the field. This is **not** a texture attached to a deforming character, height displacement, or a simulated material, and it is not baked into GLB. Choose UV textures for object-attached detail. High-frequency detail smaller than a pixel can alias; the procedural field is not footprint-filtered.

## Independent roughness image

```text
cup = sphere(0.4) | unwrap() | tangents(mode="mikk") | mat("glaze",color=(0.65,0.42,0.22),metallic=0.35,roughness=1,normal_tex="normal.png",roughness_tex="rough.png")
```

Use a **grayscale** PNG (or supported JPEG), up to 16,777,216 decoded pixels. RGB channels must agree. Alpha is ignored. Values are **linear data**: 128 means 128/255, not sRGB-converted 0.216. The scalar roughness multiplies this map; set `roughness=1` to use the map directly. White means rough; black means smooth.

With `orm_tex="existing.png", roughness_tex="rough.png"`, the compiler replaces only packed **G**. Packed **R** (occlusion), **B** (metallic), and alpha remain intact; a standalone occlusion texture, if present, remains separate. Matching dimensions are required. The existing packed sampler is retained; an explicitly conflicting sampler is rejected. Without an existing ORM, R/B default to 255 (neutral occlusion and unmodified metallic factor). The ordinary native linear ORM and tangent-normal pipelines do the shading; this does not introduce a duplicate normal-mapping or ambient-occlusion pass.

A GLB export carries standard packed metallic-roughness and occlusion images on UV-enabled geometry; it does not preserve the independent roughness filename as a separate glTF material slot. Keep the editable `.sculta` and source images to reauthor. The path tracer intentionally does not use baked AO for physical light transport.

Reproducible checks: `cargo test -p sculta-cli --test native_surface_controls` from `ext/sculta`, `cargo test -p sculta-render --lib world_noise` from `studio`.
