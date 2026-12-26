# Sculta Pro: named mesh sculpting

This first native sculpt authoring route adds actual vertices and indexed triangles to the existing Rust CLI. It is distinct from asset kits and textures. The supplied owl and foliate coupon are editable examples, not built-in shapes. The mesh evaluator accepts any documented loft, solid ribbon or pierced ring recipe within this scoped schema. It does not interpret prose by itself. An agent turns the art brief into named sections and control profiles, inspects what renders, and issues a precise typed retake. No Blender, Python, browser, GPU or external mesh service is required by this entry point.

## Commands

From the source archive's ext/sculta directory, build the existing CLI with Cargo locked (Rust at least the workspace's stated and dependencies' effective minimum; release verified with pinned 1.92.0).

~~~sh
cargo build --locked --release --bin sculta
S=./target/release/sculta
F=crates/sculta-cli/tests/fixtures/sculpt
"$S" sculpt build "$F/owl.json" /tmp/owl-original
"$S" sculpt inspect /tmp/owl-original
"$S" sculpt render /tmp/owl-original /tmp/owl-original-clay 768 clay
"$S" sculpt plan-retake /tmp/owl-original "$F/owl_retake.json" /tmp/owl-bound-request.json
"$S" sculpt revise /tmp/owl-original /tmp/owl-bound-request.json /tmp/owl-retake
"$S" sculpt render /tmp/owl-retake /tmp/owl-retake-clay 768 clay
"$S" sculpt verify /tmp/owl-original
"$S" sculpt verify /tmp/owl-retake
"$S" sculpt undo /tmp/owl-retake /tmp/owl-undo
cmp /tmp/owl-original/mesh.json /tmp/owl-undo/mesh.json
~~~

Native scene coordinates are millimetres with Z up. The GLB exporter rejects coordinates and faces that would silently collapse at standard float32 metre precision. Registered camera rays can be queried with the named part and triangle hit via world-mm OX OY OZ DX DY DZ. Use section to report actual full-depth sample vertices, outward normals and measurements. Plan-retake binds the art intent to the verified local checkpoint, so a request cannot silently target a different sibling with the same revision number. Use compare to prove exact native coordinates beyond the authorized stencil and that all native triangle indices, part naming and all registered cameras are preserved. The default gallery is eight cameras, computed only at the initial build and persisted in project.json. A registered custom macro camera JSON contains id, eye_mm, target_mm and fov_deg. Pass precisely the same file to both runs. Depth PNG is a normalized visualization, not metric export. Geometry measurement comes from mesh or the section command.

## Editable source and limits

The published directory contains project.json (recipe, eight cameras, revision and reversible edit log), mesh.json (actual native points, topology and local feature targets), sculpt.glb (native metres/Y-up interchange), change.json and checkpoint.json (completion marker and matching checksums). A failed candidate does not alter its input. The local checkpoint/version tag detects mistakes and corruption; it is not an authenticity signature. Existing outputs are never overwritten, and the CLI rejects new output inside the source checkpoint. A crash might leave an unsealed output folder; the approved input still works, and that new folder is never mistaken for a completed edit.

Shapes use a tagged shape kind. A loft specifies two oriented plane bases and ordered radii/centres. A closed ribbon specifies its width axis, named guide sections, radial and longitudinal resolution, plus optional curve-following groove profiles. The two radii in each ribbon station are half-width and half-thickness. Its groove has an ID, inclusive range endpoints whose weights are exactly zero, centre column, column radius and signed-inward depth in mm (zero or positive). Writable polygon connectivity is fixed for this revision operation. An optional crown_flat_deg physically flattens the top cross-section before a groove is cut, leaving fixed side shoulders so a triangle-section measurement agrees with the intended depth. Missing or zero crown_flat_deg preserves the original round profile. The ring specifies oriented plane axes and two radii and creates a real aperture. Read the two fixtures and the schema for validation and bounds.

The scope is connected to the named profile and actual vertex IDs; a depth retake cannot select a hidden wall just because it lies nearby. The profile and stencil remain editable. Locality proves exact unaffected native positions and unchanged topology, not that computed smooth normals and cast shadows cannot change along a legal dependency. No authored UV maps, linked collision asset, rig or texture package exists on these raw clay sculpts. Individual authored sculpt shells are validated; adjacent ornament shells can overlap deliberately and are not one fused mesh. This is a bounded static sculpt workflow, not automatic remeshing/retopology, guaranteed print/game-ready topology or AAA art certification.

