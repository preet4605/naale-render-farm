//! Rule-based box facade generator. Pure Rust, zero dependencies, deterministic.
//!
//! Z is up. A building sits on the XY plane with its front face on `y = 0`.

/// Roof slab thickness in metres; the building's top is `floors * floor_height + ROOF_T`.
pub const ROOF_T: f32 = 0.3;

const MIN_SIZE: f32 = 0.05;
const SLAB_T: f32 = 0.2;
const FRONT_T: f32 = 0.05;

/// Tiny xorshift32 RNG, local to this module so the crate stays dependency-free.
struct Rng32 {
    state: u32,
}

impl Rng32 {
    fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { 0x9E37_79B9 } else { seed },
        }
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// Uniform in `[0, 1)`.
    fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
}

/// Semantic kind of a generated box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxKind {
    Wall,
    Window,
    Door,
    Roof,
    Floor,
}

/// An axis-aligned box with a semantic kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxOut {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub kind: BoxKind,
}

/// Parameters for one generated building.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuildingSpec {
    pub width: f32,
    pub depth: f32,
    pub floors: u32,
    pub floor_height: f32,
    pub window_cols: u32,
    pub window_w: f32,
    pub window_h: f32,
    pub wall_t: f32,
    pub door: bool,
    pub seed: u32,
}

fn size_or(v: f32, default: f32) -> f32 {
    if v.is_finite() {
        v.max(MIN_SIZE)
    } else {
        default
    }
}

/// Generate box geometry for one building.
///
/// Inputs are clamped: floors to `1..=60`, columns to `1..=40`, sizes to at
/// least 0.05 (non-finite sizes fall back to sensible defaults). Wall thickness
/// is further capped to 40% of the smaller footprint side, and window sizes to
/// fit their bays, so every box is non-degenerate and stays under the roof.
pub fn generate_building(s: &BuildingSpec) -> Vec<BoxOut> {
    let floors = s.floors.clamp(1, 60);
    let cols = s.window_cols.clamp(1, 40);
    let width = size_or(s.width, 10.0);
    let depth = size_or(s.depth, 10.0);
    let floor_height = size_or(s.floor_height, 3.0);
    let window_w = size_or(s.window_w, 1.2);
    let window_h = size_or(s.window_h, 1.5);
    let wall_t = size_or(s.wall_t, 0.2)
        .min(width * 0.4)
        .min(depth * 0.4);
    let slab_t = SLAB_T.min(floor_height * 0.25);
    let front_t = FRONT_T.min(wall_t);

    let cell_w = width / cols as f32;
    let ww = window_w.min(cell_w * 0.9);
    let wh = window_h.min(floor_height * 0.9);

    let floors_usize = floors as usize;
    let cols_usize = cols as usize;
    let mut out = Vec::with_capacity(floors_usize * 5 + 1 + floors_usize * cols_usize + 1);

    for f in 0..floors {
        let z0 = f as f32 * floor_height;
        let z1 = z0 + floor_height;
        // Front wall (y from 0 to wall_t).
        out.push(BoxOut {
            min: [0.0, 0.0, z0],
            max: [width, wall_t, z1],
            kind: BoxKind::Wall,
        });
        // Back wall.
        out.push(BoxOut {
            min: [0.0, depth - wall_t, z0],
            max: [width, depth, z1],
            kind: BoxKind::Wall,
        });
        // Left wall.
        out.push(BoxOut {
            min: [0.0, wall_t, z0],
            max: [wall_t, depth - wall_t, z1],
            kind: BoxKind::Wall,
        });
        // Right wall.
        out.push(BoxOut {
            min: [width - wall_t, wall_t, z0],
            max: [width, depth - wall_t, z1],
            kind: BoxKind::Wall,
        });
        // Floor slab.
        out.push(BoxOut {
            min: [0.0, 0.0, z0],
            max: [width, depth, z0 + slab_t],
            kind: BoxKind::Floor,
        });
    }

    let roof_z = floors as f32 * floor_height;
    out.push(BoxOut {
        min: [0.0, 0.0, roof_z],
        max: [width, depth, roof_z + ROOF_T],
        kind: BoxKind::Roof,
    });

    // Ground-floor door, centred on the front face.
    let door_w = 1.0_f32.min(width);
    let door_h = (floor_height * 0.8).min(2.1);
    let door_x0 = (width - door_w) * 0.5;
    let door_x1 = door_x0 + door_w;

    for f in 0..floors {
        let z_center = (f as f32 + 0.5) * floor_height;
        let wz0 = z_center - wh * 0.5;
        let wz1 = z_center + wh * 0.5;
        for c in 0..cols {
            let cx = (c as f32 + 0.5) * cell_w;
            let wx0 = cx - ww * 0.5;
            let wx1 = cx + ww * 0.5;
            let hits_door = s.door
                && f == 0
                && wx1 > door_x0
                && wx0 < door_x1
                && wz1 > 0.0
                && wz0 < door_h;
            if hits_door {
                continue;
            }
            out.push(BoxOut {
                min: [wx0, 0.0, wz0],
                max: [wx1, front_t, wz1],
                kind: BoxKind::Window,
            });
        }
    }

    if s.door {
        out.push(BoxOut {
            min: [door_x0, 0.0, 0.0],
            max: [door_x1, front_t, door_h],
            kind: BoxKind::Door,
        });
    }

    out
}

/// Lay out a `blocks_x * blocks_y` grid of seeded buildings.
///
/// Floors are random in `2..=12`, widths and depths in `8..=14`, and each
/// building is separated from its neighbour by `street`. The position is the
/// building origin `[x, y, 0]`.
pub fn generate_city(
    blocks_x: u32,
    blocks_y: u32,
    street: f32,
    seed: u32,
) -> Vec<(BuildingSpec, [f32; 3])> {
    if blocks_x == 0 || blocks_y == 0 {
        return Vec::new();
    }
    let street = if street.is_finite() {
        street.max(0.0)
    } else {
        0.0
    };
    let mut rng = Rng32::new(seed);
    let mut out = Vec::new();
    let mut y = 0.0f32;
    for _by in 0..blocks_y {
        let mut x = 0.0f32;
        let mut row_depth = 0.0f32;
        for _bx in 0..blocks_x {
            let width = 8.0 + rng.next_f32() * 6.0;
            let depth = 8.0 + rng.next_f32() * 6.0;
            let floors = 2 + rng.next_u32() % 11;
            let seed_i = rng.next_u32();
            let cols = ((width / 2.5).floor() as u32).clamp(2, 5);
            let spec = BuildingSpec {
                width,
                depth,
                floors,
                floor_height: 3.0,
                window_cols: cols,
                window_w: 1.2,
                window_h: 1.5,
                wall_t: 0.2,
                door: true,
                seed: seed_i,
            };
            out.push((spec, [x, y, 0.0]));
            x += width + street;
            row_depth = row_depth.max(depth);
        }
        y += row_depth + street;
    }
    out
}

/// Indexed triangle mesh bucket with world-space UVs and semantic tag.
#[derive(Clone, Debug)]
pub struct EnvMesh {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub tag: &'static str,
}

impl EnvMesh {
    fn new(tag: &'static str) -> Self {
        Self {
            positions: Vec::new(),
            uvs: Vec::new(),
            indices: Vec::new(),
            tag,
        }
    }

    fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// Append a watertight CCW-outward 24-vertex, 12-triangle axis-aligned box with
/// right-handed world-space metre UVs to `out`. Skips degenerate or non-finite boxes.
pub fn push_box_uv(out: &mut EnvMesh, min: [f32; 3], max: [f32; 3]) {
    if min[0] >= max[0]
        || min[1] >= max[1]
        || min[2] >= max[2]
        || !min.iter().all(|v| v.is_finite())
        || !max.iter().all(|v| v.is_finite())
    {
        return;
    }

    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;

    let faces: [([[f32; 3]; 4], [[f32; 2]; 4]); 6] = [
        // +X: (y, z)
        (
            [
                [x1, y0, z0],
                [x1, y1, z0],
                [x1, y1, z1],
                [x1, y0, z1],
            ],
            [[y0, z0], [y1, z0], [y1, z1], [y0, z1]],
        ),
        // -X: (-y, z)
        (
            [
                [x0, y1, z0],
                [x0, y0, z0],
                [x0, y0, z1],
                [x0, y1, z1],
            ],
            [[-y1, z0], [-y0, z0], [-y0, z1], [-y1, z1]],
        ),
        // +Y: (-x, z)
        (
            [
                [x1, y1, z0],
                [x0, y1, z0],
                [x0, y1, z1],
                [x1, y1, z1],
            ],
            [[-x1, z0], [-x0, z0], [-x0, z1], [-x1, z1]],
        ),
        // -Y: (x, z)
        (
            [
                [x0, y0, z0],
                [x1, y0, z0],
                [x1, y0, z1],
                [x0, y0, z1],
            ],
            [[x0, z0], [x1, z0], [x1, z1], [x0, z1]],
        ),
        // +Z: (x, y)
        (
            [
                [x0, y0, z1],
                [x1, y0, z1],
                [x1, y1, z1],
                [x0, y1, z1],
            ],
            [[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
        ),
        // -Z: (x, -y)
        (
            [
                [x0, y1, z0],
                [x1, y1, z0],
                [x1, y0, z0],
                [x0, y0, z0],
            ],
            [[x0, -y1], [x1, -y1], [x1, -y0], [x0, -y0]],
        ),
    ];

    for (pos, uv) in faces {
        let base = out.positions.len() as u32;
        out.positions.extend_from_slice(&pos);
        out.uvs.extend_from_slice(&uv);
        out.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

struct WallStrip {
    u_min: f32,
    u_max: f32,
    z0: f32,
    z1: f32,
    t0: f32,
    t1: f32,
    u_axis_is_x: bool,
}

/// Emit a single wall strip with rectangular openings cut out (sorted non-overlapping in `u`).
/// `u_axis_is_x` maps `(u, v_z)` onto `(x, y)` with fixed thickness `[t0, t1]` on the normal axis.
fn push_wall_with_openings(
    wall: &mut EnvMesh,
    s: WallStrip,
    openings: &[(f32, f32, f32, f32)],
) {
    let push_seg = |dst: &mut EnvMesh, ua: f32, ub: f32, za: f32, zb: f32| {
        if ub <= ua || zb <= za {
            return;
        }
        if s.u_axis_is_x {
            push_box_uv(dst, [ua, s.t0, za], [ub, s.t1, zb]);
        } else {
            push_box_uv(dst, [s.t0, ua, za], [s.t1, ub, zb]);
        }
    };

    if openings.is_empty() {
        push_seg(wall, s.u_min, s.u_max, s.z0, s.z1);
        return;
    }

    let mut cursor = s.u_min;
    for &(ou0, ou1, oz0, oz1) in openings {
        let a = ou0.clamp(cursor, s.u_max);
        let b = ou1.clamp(a, s.u_max);
        // Solid pier to the left of the opening.
        if a > cursor {
            push_seg(wall, cursor, a, s.z0, s.z1);
        }
        // Spandrel below and header above the opening.
        if oz0 > s.z0 {
            push_seg(wall, a, b, s.z0, oz0.min(s.z1));
        }
        if oz1 < s.z1 {
            push_seg(wall, a, b, oz1.max(s.z0), s.z1);
        }
        cursor = b;
    }
    // Trailing solid pier to the right of the last opening.
    if cursor < s.u_max {
        push_seg(wall, cursor, s.u_max, s.z0, s.z1);
    }
}

/// Generate detailed UV-mapped building meshes with recessed window bays,
/// protruding sills/lintels/mullions, roofline cornice, parapet roof, and door.
///
/// Returns non-empty [`EnvMesh`] buckets tagged `"wall"`, `"trim"`, `"window"`,
/// `"roof"`, and `"door"`.
pub fn generate_building_detailed(s: &BuildingSpec) -> Vec<EnvMesh> {
    let floors = s.floors.clamp(1, 60);
    let cols = s.window_cols.clamp(1, 40);
    let width = size_or(s.width, 10.0);
    let depth = size_or(s.depth, 10.0);
    let floor_height = size_or(s.floor_height, 3.0);
    let window_w = size_or(s.window_w, 1.2);
    let window_h = size_or(s.window_h, 1.5);
    let wall_t = size_or(s.wall_t, 0.2)
        .min(width * 0.4)
        .min(depth * 0.4);

    let recess = 0.12_f32.min(wall_t * 0.5);
    let pane_t = 0.04_f32.min((wall_t - recess).max(0.01));

    let cell_w = width / cols as f32;
    let ww = window_w.min(cell_w * 0.85);
    let wh = window_h.min(floor_height * 0.82);

    let door_w = 1.0_f32.min(width * 0.8);
    let door_h = (floor_height * 0.8).min(2.1);
    let door_x0 = (width - door_w) * 0.5;
    let door_x1 = door_x0 + door_w;

    let inner_depth = (depth - 2.0 * wall_t).max(0.0);
    let has_side_windows = depth >= 2.0 * window_w + 1.0 && inner_depth > window_w * 0.5;
    let side_cols = if has_side_windows {
        ((inner_depth / (window_w + 1.0)).floor() as u32).clamp(1, 40)
    } else {
        0
    };
    let side_cell_w = if side_cols > 0 {
        inner_depth / side_cols as f32
    } else {
        0.0
    };
    let side_ww = if side_cols > 0 {
        window_w.min(side_cell_w * 0.85)
    } else {
        0.0
    };

    let mut wall = EnvMesh::new("wall");
    let mut trim = EnvMesh::new("trim");
    let mut window = EnvMesh::new("window");
    let mut roof = EnvMesh::new("roof");
    let mut door = EnvMesh::new("door");

    let sill_d = 0.08_f32;
    let sill_h = 0.06_f32;
    let lintel_d = 0.06_f32;
    let lintel_h = 0.08_f32;
    let trim_pad = 0.07_f32; // total extra width = 0.14
    let jamb_w = 0.05_f32;
    let jamb_d = 0.05_f32;
    let mullion_w = 0.04_f32;

    let mut front_ops: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(cols as usize + 1);
    let mut back_ops: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(cols as usize);
    let mut side_ops: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(side_cols as usize);

    for f in 0..floors {
        let z0 = f as f32 * floor_height;
        let z1 = z0 + floor_height;
        let z_center = (f as f32 + 0.5) * floor_height;
        let wz0 = z_center - wh * 0.5;
        let wz1 = z_center + wh * 0.5;

        front_ops.clear();
        back_ops.clear();

        if s.door && f == 0 {
            front_ops.push((door_x0, door_x1, z0, door_h));
            // Recessed door panel on front face (-Y).
            push_box_uv(
                &mut door,
                [door_x0, recess, z0],
                [door_x1, recess + pane_t, door_h],
            );
            // Door frame surround (left/right jambs + top lintel).
            push_box_uv(
                &mut trim,
                [door_x0 - jamb_w, -jamb_d, z0],
                [door_x0, recess, door_h + lintel_h],
            );
            push_box_uv(
                &mut trim,
                [door_x1, -jamb_d, z0],
                [door_x1 + jamb_w, recess, door_h + lintel_h],
            );
            push_box_uv(
                &mut trim,
                [door_x0 - jamb_w, -lintel_d, door_h],
                [door_x1 + jamb_w, recess, door_h + lintel_h],
            );
        }

        for c in 0..cols {
            let cx = (c as f32 + 0.5) * cell_w;
            let wx0 = (cx - ww * 0.5).max(wall_t);
            let wx1 = (cx + ww * 0.5).min(width - wall_t);
            if wx1 <= wx0 {
                continue;
            }

            // Back (+Y) window bay.
            back_ops.push((wx0, wx1, wz0, wz1));
            push_box_uv(
                &mut window,
                [wx0, depth - recess - pane_t, wz0],
                [wx1, depth - recess, wz1],
            );
            // Back sill & lintel & jambs & center mullion.
            push_box_uv(
                &mut trim,
                [wx0 - trim_pad, depth - recess, wz0 - sill_h],
                [wx1 + trim_pad, depth + sill_d, wz0],
            );
            push_box_uv(
                &mut trim,
                [wx0 - trim_pad, depth - recess, wz1],
                [wx1 + trim_pad, depth + lintel_d, wz1 + lintel_h],
            );
            push_box_uv(
                &mut trim,
                [wx0 - jamb_w, depth - recess, wz0],
                [wx0, depth + jamb_d, wz1],
            );
            push_box_uv(
                &mut trim,
                [wx1, depth - recess, wz0],
                [wx1 + jamb_w, depth + jamb_d, wz1],
            );
            let mx = (wx0 + wx1) * 0.5;
            push_box_uv(
                &mut trim,
                [mx - mullion_w * 0.5, depth - recess - pane_t - 0.01, wz0],
                [mx + mullion_w * 0.5, depth - recess + 0.02, wz1],
            );

            // Front (-Y) window bay (skip if overlapping ground-floor door).
            let hits_door = s.door
                && f == 0
                && wx1 > door_x0 - jamb_w
                && wx0 < door_x1 + jamb_w
                && wz1 > z0
                && wz0 < door_h + lintel_h;
            if !hits_door {
                front_ops.push((wx0, wx1, wz0, wz1));
                push_box_uv(
                    &mut window,
                    [wx0, recess, wz0],
                    [wx1, recess + pane_t, wz1],
                );
                // Front sill & lintel & jambs & center mullion.
                push_box_uv(
                    &mut trim,
                    [wx0 - trim_pad, -sill_d, wz0 - sill_h],
                    [wx1 + trim_pad, recess, wz0],
                );
                push_box_uv(
                    &mut trim,
                    [wx0 - trim_pad, -lintel_d, wz1],
                    [wx1 + trim_pad, recess, wz1 + lintel_h],
                );
                push_box_uv(
                    &mut trim,
                    [wx0 - jamb_w, -jamb_d, wz0],
                    [wx0, recess, wz1],
                );
                push_box_uv(
                    &mut trim,
                    [wx1, -jamb_d, wz0],
                    [wx1 + jamb_w, recess, wz1],
                );
                push_box_uv(
                    &mut trim,
                    [mx - mullion_w * 0.5, recess - 0.02, wz0],
                    [mx + mullion_w * 0.5, recess + pane_t + 0.01, wz1],
                );
            }
        }

        front_ops.sort_by(|a, b| a.0.total_cmp(&b.0));
        push_wall_with_openings(
            &mut wall,
            WallStrip {
                u_min: 0.0,
                u_max: width,
                z0,
                z1,
                t0: 0.0,
                t1: wall_t,
                u_axis_is_x: true,
            },
            &front_ops,
        );
        push_wall_with_openings(
            &mut wall,
            WallStrip {
                u_min: 0.0,
                u_max: width,
                z0,
                z1,
                t0: depth - wall_t,
                t1: depth,
                u_axis_is_x: true,
            },
            &back_ops,
        );

        // Side walls (-X and +X) spanning [wall_t, depth - wall_t].
        side_ops.clear();
        for c in 0..side_cols {
            let cy = wall_t + (c as f32 + 0.5) * side_cell_w;
            let wy0 = (cy - side_ww * 0.5).max(wall_t + trim_pad);
            let wy1 = (cy + side_ww * 0.5).min(depth - wall_t - trim_pad);
            if wy1 <= wy0 {
                continue;
            }
            side_ops.push((wy0, wy1, wz0, wz1));

            // Left (-X) glass & trim.
            push_box_uv(
                &mut window,
                [recess, wy0, wz0],
                [recess + pane_t, wy1, wz1],
            );
            push_box_uv(
                &mut trim,
                [-sill_d, wy0 - trim_pad, wz0 - sill_h],
                [recess, wy1 + trim_pad, wz0],
            );
            push_box_uv(
                &mut trim,
                [-lintel_d, wy0 - trim_pad, wz1],
                [recess, wy1 + trim_pad, wz1 + lintel_h],
            );
            push_box_uv(
                &mut trim,
                [-jamb_d, wy0 - jamb_w, wz0],
                [recess, wy0, wz1],
            );
            push_box_uv(
                &mut trim,
                [-jamb_d, wy1, wz0],
                [recess, wy1 + jamb_w, wz1],
            );
            let my = (wy0 + wy1) * 0.5;
            push_box_uv(
                &mut trim,
                [recess - 0.02, my - mullion_w * 0.5, wz0],
                [recess + pane_t + 0.01, my + mullion_w * 0.5, wz1],
            );

            // Right (+X) glass & trim.
            push_box_uv(
                &mut window,
                [width - recess - pane_t, wy0, wz0],
                [width - recess, wy1, wz1],
            );
            push_box_uv(
                &mut trim,
                [width - recess, wy0 - trim_pad, wz0 - sill_h],
                [width + sill_d, wy1 + trim_pad, wz0],
            );
            push_box_uv(
                &mut trim,
                [width - recess, wy0 - trim_pad, wz1],
                [width + lintel_d, wy1 + trim_pad, wz1 + lintel_h],
            );
            push_box_uv(
                &mut trim,
                [width - recess, wy0 - jamb_w, wz0],
                [width + jamb_d, wy0, wz1],
            );
            push_box_uv(
                &mut trim,
                [width - recess, wy1, wz0],
                [width + jamb_d, wy1 + jamb_w, wz1],
            );
            push_box_uv(
                &mut trim,
                [width - recess - pane_t - 0.01, my - mullion_w * 0.5, wz0],
                [width - recess + 0.02, my + mullion_w * 0.5, wz1],
            );
        }

        push_wall_with_openings(
            &mut wall,
            WallStrip {
                u_min: wall_t,
                u_max: depth - wall_t,
                z0,
                z1,
                t0: 0.0,
                t1: wall_t,
                u_axis_is_x: false,
            },
            &side_ops,
        );
        push_wall_with_openings(
            &mut wall,
            WallStrip {
                u_min: wall_t,
                u_max: depth - wall_t,
                z0,
                z1,
                t0: width - wall_t,
                t1: width,
                u_axis_is_x: false,
            },
            &side_ops,
        );
    }

    // Horizontal cornice band around the roofline.
    let roof_z = floors as f32 * floor_height;
    let cornice_out = 0.12_f32;
    let cornice_z0 = roof_z - 0.12;
    let cornice_z1 = roof_z + 0.04;
    push_box_uv(
        &mut trim,
        [-cornice_out, -cornice_out, cornice_z0],
        [width + cornice_out, 0.0, cornice_z1],
    );
    push_box_uv(
        &mut trim,
        [-cornice_out, depth, cornice_z0],
        [width + cornice_out, depth + cornice_out, cornice_z1],
    );
    push_box_uv(
        &mut trim,
        [-cornice_out, 0.0, cornice_z0],
        [0.0, depth, cornice_z1],
    );
    push_box_uv(
        &mut trim,
        [width, 0.0, cornice_z0],
        [width + cornice_out, depth, cornice_z1],
    );

    // Flat roof slab + 4 raised parapet walls around the perimeter.
    push_box_uv(&mut roof, [0.0, 0.0, roof_z], [width, depth, roof_z + ROOF_T]);
    let pz0 = roof_z + ROOF_T;
    let pz1 = pz0 + 0.45;
    push_box_uv(&mut roof, [0.0, 0.0, pz0], [width, wall_t, pz1]);
    push_box_uv(
        &mut roof,
        [0.0, depth - wall_t, pz0],
        [width, depth, pz1],
    );
    push_box_uv(
        &mut roof,
        [0.0, wall_t, pz0],
        [wall_t, depth - wall_t, pz1],
    );
    push_box_uv(
        &mut roof,
        [width - wall_t, wall_t, pz0],
        [width, depth - wall_t, pz1],
    );

    let mut out = Vec::with_capacity(5);
    for bucket in [wall, trim, window, roof, door] {
        if !bucket.is_empty() {
            out.push(bucket);
        }
    }
    out
}

/// Roof silhouette style for [`generate_building_rich`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoofStyle {
    Parapet,
    Gable,
    Stepped,
}

/// Options controlling architectural richness in [`generate_building_rich`].
#[derive(Clone, Copy, Debug)]
pub struct DetailedBuildingOpts {
    pub roof_style: RoofStyle,
    pub balconies: bool,
    pub rooftop_props: bool,
    /// Fraction in `0..=1` of windows placed into the `"window_lit"` emissive bucket.
    pub lit_window_ratio: f32,
    pub storefront: bool,
}

impl Default for DetailedBuildingOpts {
    fn default() -> Self {
        Self {
            roof_style: RoofStyle::Parapet,
            balconies: true,
            rooftop_props: true,
            lit_window_ratio: 0.35,
            storefront: true,
        }
    }
}

fn window_hash_01(seed: u32, side: u32, floor: u32, col: u32) -> f32 {
    let mut x = seed
        .wrapping_add(side.wrapping_mul(0x9E37_79B9))
        .wrapping_add(floor.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(col.wrapping_mul(0xC2B2_AE35));
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 * (1.0 / 16_777_216.0)
}

fn push_quad_uv(out: &mut EnvMesh, pos: [[f32; 3]; 4], uv: [[f32; 2]; 4]) {
    let base = out.positions.len() as u32;
    out.positions.extend_from_slice(&pos);
    out.uvs.extend_from_slice(&uv);
    out.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn push_tri_uv(out: &mut EnvMesh, pos: [[f32; 3]; 3], uv: [[f32; 2]; 3]) {
    let base = out.positions.len() as u32;
    out.positions.extend_from_slice(&pos);
    out.uvs.extend_from_slice(&uv);
    out.indices.extend_from_slice(&[base, base + 1, base + 2]);
}

/// Emit two CCW-outward sloped gable roof planes (with soffit underside) and two
/// triangular gable end walls. Ridge runs along the X axis at `y = d * 0.5`.
fn push_gable_roof(
    roof: &mut EnvMesh,
    wall: &mut EnvMesh,
    w: f32,
    d: f32,
    z0: f32,
    ridge_h: f32,
    overhang: f32,
) {
    if w <= 0.0 || d <= 0.0 || ridge_h <= 0.0 {
        return;
    }
    let oh = overhang.max(0.0);
    let ym = d * 0.5;
    let z_ridge = z0 + ridge_h;
    let slope_len = (ym * ym + ridge_h * ridge_h).sqrt();
    if slope_len <= 1e-5 {
        return;
    }
    let x0 = -oh;
    let x1 = w + oh;
    let y_front = -oh * (ym / slope_len);
    let y_back = d + oh * (ym / slope_len);
    let z_eave = z0 - oh * (ridge_h / slope_len);
    let total_slope = slope_len + oh;

    // Front (-Y, +Z) sloped roof plane.
    push_quad_uv(
        roof,
        [
            [x0, y_front, z_eave],
            [x1, y_front, z_eave],
            [x1, ym, z_ridge],
            [x0, ym, z_ridge],
        ],
        [
            [x0, 0.0],
            [x1, 0.0],
            [x1, total_slope],
            [x0, total_slope],
        ],
    );
    // Front soffit underside (-Z).
    push_quad_uv(
        roof,
        [
            [x0, y_front, z_eave],
            [x0, ym, z_ridge],
            [x1, ym, z_ridge],
            [x1, y_front, z_eave],
        ],
        [
            [x0, 0.0],
            [x0, total_slope],
            [x1, total_slope],
            [x1, 0.0],
        ],
    );

    // Back (+Y, +Z) sloped roof plane.
    push_quad_uv(
        roof,
        [
            [x1, y_back, z_eave],
            [x0, y_back, z_eave],
            [x0, ym, z_ridge],
            [x1, ym, z_ridge],
        ],
        [
            [-x1, 0.0],
            [-x0, 0.0],
            [-x0, total_slope],
            [-x1, total_slope],
        ],
    );
    // Back soffit underside (-Z).
    push_quad_uv(
        roof,
        [
            [x1, y_back, z_eave],
            [x1, ym, z_ridge],
            [x0, ym, z_ridge],
            [x0, y_back, z_eave],
        ],
        [
            [-x1, 0.0],
            [-x1, total_slope],
            [-x0, total_slope],
            [-x0, 0.0],
        ],
    );

    // Left (-X) triangular gable end wall.
    push_tri_uv(
        wall,
        [[0.0, d, z0], [0.0, 0.0, z0], [0.0, ym, z_ridge]],
        [[-d, z0], [0.0, z0], [-ym, z_ridge]],
    );
    // Right (+X) triangular gable end wall.
    push_tri_uv(
        wall,
        [[w, 0.0, z0], [w, d, z0], [w, ym, z_ridge]],
        [[0.0, z0], [d, z0], [ym, z_ridge]],
    );
}

/// Generate richly detailed UV-mapped building meshes with storefronts, balconies,
/// selectable roof styles (`Parapet`/`Gable`/`Stepped`), rooftop props (HVAC, water tank,
/// antenna), and deterministic emissive `"window_lit"` panes.
///
/// Returns non-empty [`EnvMesh`] buckets from `["wall", "trim", "window", "window_lit", "roof", "door"]`.
pub fn generate_building_rich(s: &BuildingSpec, opts: &DetailedBuildingOpts) -> Vec<EnvMesh> {
    let floors = s.floors.clamp(1, 60);
    let cols = s.window_cols.clamp(1, 40);
    let width = size_or(s.width, 10.0);
    let depth = size_or(s.depth, 10.0);
    let floor_height = size_or(s.floor_height, 3.0);
    let window_w = size_or(s.window_w, 1.2);
    let window_h = size_or(s.window_h, 1.5);
    let wall_t = size_or(s.wall_t, 0.2)
        .min(width * 0.4)
        .min(depth * 0.4);
    let lit_ratio = if opts.lit_window_ratio.is_finite() {
        opts.lit_window_ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };

    let recess = 0.12_f32.min(wall_t * 0.5);
    let pane_t = 0.04_f32.min((wall_t - recess).max(0.01));

    let cell_w = width / cols as f32;
    let ww = window_w.min(cell_w * 0.85);
    let wh = window_h.min(floor_height * 0.82);

    let door_w = 1.0_f32.min(width * 0.8);
    let door_h = (floor_height * 0.8).min(2.1);
    let door_x0 = (width - door_w) * 0.5;
    let door_x1 = door_x0 + door_w;

    let inner_depth = (depth - 2.0 * wall_t).max(0.0);
    let has_side_windows = depth >= 2.0 * window_w + 1.0 && inner_depth > window_w * 0.5;
    let side_cols = if has_side_windows {
        ((inner_depth / (window_w + 1.0)).floor() as u32).clamp(1, 40)
    } else {
        0
    };
    let side_cell_w = if side_cols > 0 {
        inner_depth / side_cols as f32
    } else {
        0.0
    };
    let side_ww = if side_cols > 0 {
        window_w.min(side_cell_w * 0.85)
    } else {
        0.0
    };

    let mut wall = EnvMesh::new("wall");
    let mut trim = EnvMesh::new("trim");
    let mut window = EnvMesh::new("window");
    let mut window_lit = EnvMesh::new("window_lit");
    let mut roof = EnvMesh::new("roof");
    let mut door = EnvMesh::new("door");

    let sill_d = 0.08_f32;
    let sill_h = 0.06_f32;
    let lintel_d = 0.06_f32;
    let lintel_h = 0.08_f32;
    let trim_pad = 0.07_f32;
    let jamb_w = 0.05_f32;
    let jamb_d = 0.05_f32;
    let mullion_w = 0.04_f32;

    let mut front_ops: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(cols as usize + 1);
    let mut back_ops: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(cols as usize);
    let mut side_ops: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(side_cols as usize);

    for f in 0..floors {
        let z0 = f as f32 * floor_height;
        let z1 = z0 + floor_height;
        let z_center = (f as f32 + 0.5) * floor_height;
        let wz0 = z_center - wh * 0.5;
        let wz1 = z_center + wh * 0.5;

        front_ops.clear();
        back_ops.clear();

        if s.door && f == 0 {
            front_ops.push((door_x0, door_x1, z0, door_h));
            push_box_uv(
                &mut door,
                [door_x0, recess, z0],
                [door_x1, recess + pane_t, door_h],
            );
            push_box_uv(
                &mut trim,
                [door_x0 - jamb_w, -jamb_d, z0],
                [door_x0, recess, door_h + lintel_h],
            );
            push_box_uv(
                &mut trim,
                [door_x1, -jamb_d, z0],
                [door_x1 + jamb_w, recess, door_h + lintel_h],
            );
            push_box_uv(
                &mut trim,
                [door_x0 - jamb_w, -lintel_d, door_h],
                [door_x1 + jamb_w, recess, door_h + lintel_h],
            );
        }

        // Ground-floor storefront awning/canopy + side pilasters on front (-Y).
        if opts.storefront && f == 0 {
            let awning_z0 = (door_h + 0.14).min(floor_height - 0.14).max(z0 + 0.1);
            let awning_z1 = awning_z0 + 0.08;
            let aw_pad = 0.15_f32.min(width * 0.1);
            push_box_uv(
                &mut trim,
                [aw_pad, -0.75, awning_z0],
                [width - aw_pad, 0.0, awning_z1],
            );
            let pil_w = 0.22_f32.min(width * 0.12);
            push_box_uv(&mut trim, [0.0, -0.10, z0], [pil_w, 0.0, z1]);
            push_box_uv(&mut trim, [width - pil_w, -0.10, z0], [width, 0.0, z1]);
            if s.door {
                let dp_w = 0.14_f32.min((door_x0).max(0.0));
                if dp_w > 0.01 {
                    push_box_uv(
                        &mut trim,
                        [door_x0 - jamb_w - dp_w, -0.10, z0],
                        [door_x0 - jamb_w, 0.0, awning_z0],
                    );
                    push_box_uv(
                        &mut trim,
                        [door_x1 + jamb_w, -0.10, z0],
                        [door_x1 + jamb_w + dp_w, 0.0, awning_z0],
                    );
                }
            }
        }

        for c in 0..cols {
            let cx = (c as f32 + 0.5) * cell_w;
            let wx0 = (cx - ww * 0.5).max(wall_t);
            let wx1 = (cx + ww * 0.5).min(width - wall_t);
            if wx1 <= wx0 {
                continue;
            }

            // Back (+Y) window bay.
            back_ops.push((wx0, wx1, wz0, wz1));
            let back_bucket = if window_hash_01(s.seed, 1, f, c) < lit_ratio {
                &mut window_lit
            } else {
                &mut window
            };
            push_box_uv(
                back_bucket,
                [wx0, depth - recess - pane_t, wz0],
                [wx1, depth - recess, wz1],
            );
            push_box_uv(
                &mut trim,
                [wx0 - trim_pad, depth - recess, wz0 - sill_h],
                [wx1 + trim_pad, depth + sill_d, wz0],
            );
            push_box_uv(
                &mut trim,
                [wx0 - trim_pad, depth - recess, wz1],
                [wx1 + trim_pad, depth + lintel_d, wz1 + lintel_h],
            );
            push_box_uv(
                &mut trim,
                [wx0 - jamb_w, depth - recess, wz0],
                [wx0, depth + jamb_d, wz1],
            );
            push_box_uv(
                &mut trim,
                [wx1, depth - recess, wz0],
                [wx1 + jamb_w, depth + jamb_d, wz1],
            );
            let mx = (wx0 + wx1) * 0.5;
            push_box_uv(
                &mut trim,
                [mx - mullion_w * 0.5, depth - recess - pane_t - 0.01, wz0],
                [mx + mullion_w * 0.5, depth - recess + 0.02, wz1],
            );

            // Front (-Y) window bay.
            let hits_door = s.door
                && f == 0
                && wx1 > door_x0 - jamb_w
                && wx0 < door_x1 + jamb_w
                && wz1 > z0
                && wz0 < door_h + lintel_h;
            if !hits_door {
                front_ops.push((wx0, wx1, wz0, wz1));
                let front_bucket = if window_hash_01(s.seed, 0, f, c) < lit_ratio {
                    &mut window_lit
                } else {
                    &mut window
                };
                push_box_uv(
                    front_bucket,
                    [wx0, recess, wz0],
                    [wx1, recess + pane_t, wz1],
                );
                push_box_uv(
                    &mut trim,
                    [wx0 - trim_pad, -sill_d, wz0 - sill_h],
                    [wx1 + trim_pad, recess, wz0],
                );
                push_box_uv(
                    &mut trim,
                    [wx0 - trim_pad, -lintel_d, wz1],
                    [wx1 + trim_pad, recess, wz1 + lintel_h],
                );
                push_box_uv(
                    &mut trim,
                    [wx0 - jamb_w, -jamb_d, wz0],
                    [wx0, recess, wz1],
                );
                push_box_uv(
                    &mut trim,
                    [wx1, -jamb_d, wz0],
                    [wx1 + jamb_w, recess, wz1],
                );
                push_box_uv(
                    &mut trim,
                    [mx - mullion_w * 0.5, recess - 0.02, wz0],
                    [mx + mullion_w * 0.5, recess + pane_t + 0.01, wz1],
                );

                // Projecting balconies on alternating/seeded upper-floor front columns.
                if opts.balconies && f >= 1 && ((f + c + (s.seed & 1)) % 2 == 0) {
                    let bx0 = (wx0 - 0.18).max(0.0);
                    let bx1 = (wx1 + 0.18).min(width);
                    let b_depth = 0.85_f32;
                    let b_thick = 0.12_f32;
                    let r_h = 0.95_f32.min(floor_height * 0.45);
                    let r_t = 0.06_f32;
                    let bz_top = wz0;
                    // Floor slab.
                    push_box_uv(
                        &mut trim,
                        [bx0, -b_depth, bz_top - b_thick],
                        [bx1, 0.0, bz_top],
                    );
                    // Front, left, and right railing bars + top cap.
                    push_box_uv(
                        &mut trim,
                        [bx0, -b_depth, bz_top],
                        [bx1, -b_depth + r_t, bz_top + r_h],
                    );
                    push_box_uv(
                        &mut trim,
                        [bx0, -b_depth + r_t, bz_top],
                        [bx0 + r_t, 0.0, bz_top + r_h],
                    );
                    push_box_uv(
                        &mut trim,
                        [bx1 - r_t, -b_depth + r_t, bz_top],
                        [bx1, 0.0, bz_top + r_h],
                    );
                }
            }
        }

        front_ops.sort_by(|a, b| a.0.total_cmp(&b.0));
        push_wall_with_openings(
            &mut wall,
            WallStrip {
                u_min: 0.0,
                u_max: width,
                z0,
                z1,
                t0: 0.0,
                t1: wall_t,
                u_axis_is_x: true,
            },
            &front_ops,
        );
        push_wall_with_openings(
            &mut wall,
            WallStrip {
                u_min: 0.0,
                u_max: width,
                z0,
                z1,
                t0: depth - wall_t,
                t1: depth,
                u_axis_is_x: true,
            },
            &back_ops,
        );

        side_ops.clear();
        for c in 0..side_cols {
            let cy = wall_t + (c as f32 + 0.5) * side_cell_w;
            let wy0 = (cy - side_ww * 0.5).max(wall_t + trim_pad);
            let wy1 = (cy + side_ww * 0.5).min(depth - wall_t - trim_pad);
            if wy1 <= wy0 {
                continue;
            }
            side_ops.push((wy0, wy1, wz0, wz1));

            let left_bucket = if window_hash_01(s.seed, 2, f, c) < lit_ratio {
                &mut window_lit
            } else {
                &mut window
            };
            push_box_uv(
                left_bucket,
                [recess, wy0, wz0],
                [recess + pane_t, wy1, wz1],
            );
            push_box_uv(
                &mut trim,
                [-sill_d, wy0 - trim_pad, wz0 - sill_h],
                [recess, wy1 + trim_pad, wz0],
            );
            push_box_uv(
                &mut trim,
                [-lintel_d, wy0 - trim_pad, wz1],
                [recess, wy1 + trim_pad, wz1 + lintel_h],
            );
            push_box_uv(
                &mut trim,
                [-jamb_d, wy0 - jamb_w, wz0],
                [recess, wy0, wz1],
            );
            push_box_uv(
                &mut trim,
                [-jamb_d, wy1, wz0],
                [recess, wy1 + jamb_w, wz1],
            );
            let my = (wy0 + wy1) * 0.5;
            push_box_uv(
                &mut trim,
                [recess - 0.02, my - mullion_w * 0.5, wz0],
                [recess + pane_t + 0.01, my + mullion_w * 0.5, wz1],
            );

            let right_bucket = if window_hash_01(s.seed, 3, f, c) < lit_ratio {
                &mut window_lit
            } else {
                &mut window
            };
            push_box_uv(
                right_bucket,
                [width - recess - pane_t, wy0, wz0],
                [width - recess, wy1, wz1],
            );
            push_box_uv(
                &mut trim,
                [width - recess, wy0 - trim_pad, wz0 - sill_h],
                [width + sill_d, wy1 + trim_pad, wz0],
            );
            push_box_uv(
                &mut trim,
                [width - recess, wy0 - trim_pad, wz1],
                [width + lintel_d, wy1 + trim_pad, wz1 + lintel_h],
            );
            push_box_uv(
                &mut trim,
                [width - recess, wy0 - jamb_w, wz0],
                [width + jamb_d, wy0, wz1],
            );
            push_box_uv(
                &mut trim,
                [width - recess, wy1, wz0],
                [width + jamb_d, wy1 + jamb_w, wz1],
            );
            push_box_uv(
                &mut trim,
                [width - recess - pane_t - 0.01, my - mullion_w * 0.5, wz0],
                [width - recess + 0.02, my + mullion_w * 0.5, wz1],
            );
        }

        push_wall_with_openings(
            &mut wall,
            WallStrip {
                u_min: wall_t,
                u_max: depth - wall_t,
                z0,
                z1,
                t0: 0.0,
                t1: wall_t,
                u_axis_is_x: false,
            },
            &side_ops,
        );
        push_wall_with_openings(
            &mut wall,
            WallStrip {
                u_min: wall_t,
                u_max: depth - wall_t,
                z0,
                z1,
                t0: width - wall_t,
                t1: width,
                u_axis_is_x: false,
            },
            &side_ops,
        );
    }

    // Horizontal cornice band around the roofline.
    let roof_z = floors as f32 * floor_height;
    let cornice_out = 0.12_f32;
    let cornice_z0 = roof_z - 0.12;
    let cornice_z1 = roof_z + 0.04;
    push_box_uv(
        &mut trim,
        [-cornice_out, -cornice_out, cornice_z0],
        [width + cornice_out, 0.0, cornice_z1],
    );
    push_box_uv(
        &mut trim,
        [-cornice_out, depth, cornice_z0],
        [width + cornice_out, depth + cornice_out, cornice_z1],
    );
    push_box_uv(
        &mut trim,
        [-cornice_out, 0.0, cornice_z0],
        [0.0, depth, cornice_z1],
    );
    push_box_uv(
        &mut trim,
        [width, 0.0, cornice_z0],
        [width + cornice_out, depth, cornice_z1],
    );

    // Roof geometry & usable rooftop prop bounds.
    let (prop_x0, prop_y0, prop_x1, prop_y1, prop_z) = match opts.roof_style {
        RoofStyle::Parapet => {
            push_box_uv(&mut roof, [0.0, 0.0, roof_z], [width, depth, roof_z + ROOF_T]);
            let pz0 = roof_z + ROOF_T;
            let pz1 = pz0 + 0.45;
            push_box_uv(&mut roof, [0.0, 0.0, pz0], [width, wall_t, pz1]);
            push_box_uv(&mut roof, [0.0, depth - wall_t, pz0], [width, depth, pz1]);
            push_box_uv(
                &mut roof,
                [0.0, wall_t, pz0],
                [wall_t, depth - wall_t, pz1],
            );
            push_box_uv(
                &mut roof,
                [width - wall_t, wall_t, pz0],
                [width, depth - wall_t, pz1],
            );
            (wall_t + 0.25, wall_t + 0.25, width - wall_t - 0.25, depth - wall_t - 0.25, pz0)
        }
        RoofStyle::Gable => {
            let ridge_h = (width.min(depth) * 0.28).clamp(0.8, 3.5);
            push_gable_roof(&mut roof, &mut wall, width, depth, roof_z, ridge_h, 0.35);
            (0.0, 0.0, 0.0, 0.0, roof_z)
        }
        RoofStyle::Stepped => {
            push_box_uv(&mut roof, [0.0, 0.0, roof_z], [width, depth, roof_z + ROOF_T]);
            let pz0 = roof_z + ROOF_T;
            let pz1 = pz0 + 0.45;
            push_box_uv(&mut roof, [0.0, 0.0, pz0], [width, wall_t, pz1]);
            push_box_uv(&mut roof, [0.0, depth - wall_t, pz0], [width, depth, pz1]);
            push_box_uv(
                &mut roof,
                [0.0, wall_t, pz0],
                [wall_t, depth - wall_t, pz1],
            );
            push_box_uv(
                &mut roof,
                [width - wall_t, wall_t, pz0],
                [width, depth - wall_t, pz1],
            );
            // Centered setback mechanical penthouse tier.
            let pw = (width * 0.65).max(MIN_SIZE);
            let pd = (depth * 0.65).max(MIN_SIZE);
            let ph = (floor_height * 0.85).max(MIN_SIZE);
            let px0 = (width - pw) * 0.5;
            let py0 = (depth - pd) * 0.5;
            let px1 = px0 + pw;
            let py1 = py0 + pd;
            let p_wall_t = wall_t.min(pw * 0.2).min(pd * 0.2);
            push_box_uv(&mut wall, [px0, py0, pz0], [px1, py1, pz0 + ph]);
            let prz0 = pz0 + ph;
            let prz1 = prz0 + ROOF_T;
            push_box_uv(&mut roof, [px0, py0, prz0], [px1, py1, prz1]);
            let mpz1 = prz1 + 0.30;
            push_box_uv(&mut roof, [px0, py0, prz1], [px1, py0 + p_wall_t, mpz1]);
            push_box_uv(&mut roof, [px0, py1 - p_wall_t, prz1], [px1, py1, mpz1]);
            push_box_uv(
                &mut roof,
                [px0, py0 + p_wall_t, prz1],
                [px0 + p_wall_t, py1 - p_wall_t, mpz1],
            );
            push_box_uv(
                &mut roof,
                [px1 - p_wall_t, py0 + p_wall_t, prz1],
                [px1, py1 - p_wall_t, mpz1],
            );
            (
                px0 + p_wall_t + 0.2,
                py0 + p_wall_t + 0.2,
                px1 - p_wall_t - 0.2,
                py1 - p_wall_t - 0.2,
                prz1,
            )
        }
    };

    // Rooftop mechanical props on flat/stepped roofs.
    if opts.rooftop_props && opts.roof_style != RoofStyle::Gable {
        let uw = prop_x1 - prop_x0;
        let ud = prop_y1 - prop_y0;
        if uw > 0.6 && ud > 0.6 {
            let mut rng = Rng32::new(s.seed ^ 0xA5A5_5A5A);
            // 1-2 HVAC boxes.
            let hvac_count = 1 + (rng.next_u32() % 2);
            for i in 0..hvac_count {
                let hw = (uw * 0.22).clamp(0.45, 1.4);
                let hd = (ud * 0.22).clamp(0.45, 1.2);
                let hh = 0.65 + rng.next_f32() * 0.35;
                let fx = 0.15 + (i as f32) * 0.35 + rng.next_f32() * 0.12;
                let fy = 0.18 + rng.next_f32() * 0.22;
                let hx0 = (prop_x0 + uw * fx).min(prop_x1 - hw).max(prop_x0);
                let hy0 = (prop_y0 + ud * fy).min(prop_y1 - hd).max(prop_y0);
                push_box_uv(&mut trim, [hx0, hy0, prop_z], [hx0 + hw, hy0 + hd, prop_z + hh]);
            }

            // Rooftop water tank box on 4 corner leg posts.
            let tw = (uw * 0.24).clamp(0.5, 1.6);
            let td = (ud * 0.24).clamp(0.5, 1.6);
            if uw >= tw + 0.2 && ud >= td + 0.2 {
                let tx0 = prop_x1 - tw - 0.15;
                let ty0 = prop_y1 - td - 0.15;
                let tx1 = tx0 + tw;
                let ty1 = ty0 + td;
                let leg_h = 0.9_f32;
                let leg_t = 0.08_f32.min(tw * 0.15).min(td * 0.15);
                let tank_h = 1.25_f32;
                push_box_uv(&mut trim, [tx0, ty0, prop_z], [tx0 + leg_t, ty0 + leg_t, prop_z + leg_h]);
                push_box_uv(&mut trim, [tx1 - leg_t, ty0, prop_z], [tx1, ty0 + leg_t, prop_z + leg_h]);
                push_box_uv(&mut trim, [tx0, ty1 - leg_t, prop_z], [tx0 + leg_t, ty1, prop_z + leg_h]);
                push_box_uv(&mut trim, [tx1 - leg_t, ty1 - leg_t, prop_z], [tx1, ty1, prop_z + leg_h]);
                push_box_uv(
                    &mut trim,
                    [tx0, ty0, prop_z + leg_h],
                    [tx1, ty1, prop_z + leg_h + tank_h],
                );
            }

            // Slender antenna mast.
            let ax = prop_x0 + uw * (0.2 + rng.next_f32() * 0.3);
            let ay = prop_y1 - ud * (0.15 + rng.next_f32() * 0.2);
            let ant_r = 0.03_f32;
            let ant_h = 2.2 + rng.next_f32() * 1.4;
            push_box_uv(
                &mut trim,
                [ax - ant_r, ay - ant_r, prop_z],
                [ax + ant_r, ay + ant_r, prop_z + ant_h],
            );
        }
    }

    let mut out = Vec::with_capacity(6);
    for bucket in [wall, trim, window, window_lit, roof, door] {
        if !bucket.is_empty() {
            out.push(bucket);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn spec() -> BuildingSpec {
        BuildingSpec {
            width: 10.0,
            depth: 8.0,
            floors: 3,
            floor_height: 3.0,
            window_cols: 4,
            window_w: 1.2,
            window_h: 1.5,
            wall_t: 0.2,
            door: true,
            seed: 5,
        }
    }

    fn assert_boxes_valid(boxes: &[BoxOut]) {
        for b in boxes {
            for axis in 0..3 {
                assert!(b.min[axis].is_finite() && b.max[axis].is_finite());
                assert!(
                    b.min[axis] < b.max[axis],
                    "degenerate {:?} box on axis {axis}: {:?}",
                    b.kind,
                    b
                );
            }
        }
    }

    #[test]
    fn counts_match_formula() {
        let s = spec();
        let boxes = generate_building(&s);
        let floors = s.floors as usize;
        let cols = s.window_cols as usize;
        let cell_w = s.width / cols as f32;
        let door_x0 = (s.width - 1.0) * 0.5;
        let door_x1 = door_x0 + 1.0;
        let mut windows = 0usize;
        for c in 0..cols {
            let cx = (c as f32 + 0.5) * cell_w;
            let wx0 = cx - s.window_w * 0.5;
            let wx1 = cx + s.window_w * 0.5;
            let overlaps_door = wx1 > door_x0 && wx0 < door_x1;
            windows += floors - usize::from(overlaps_door);
        }
        let expected = floors * 4 + floors + 1 + windows + 1;
        assert_eq!(boxes.len(), expected);
        assert_eq!(boxes.len(), 29);

        let count = |k: BoxKind| boxes.iter().filter(|b| b.kind == k).count();
        assert_eq!(count(BoxKind::Wall), floors * 4);
        assert_eq!(count(BoxKind::Floor), floors);
        assert_eq!(count(BoxKind::Roof), 1);
        assert_eq!(count(BoxKind::Window), windows);
        assert_eq!(count(BoxKind::Door), 1);
        assert_boxes_valid(&boxes);

        // Without a door, no window is skipped.
        let mut no_door = s;
        no_door.door = false;
        let b2 = generate_building(&no_door);
        assert_eq!(b2.len(), floors * 4 + floors + 1 + floors * cols);
        assert_boxes_valid(&b2);
    }

    #[test]
    fn door_skips_overlapping_window() {
        let mut s = spec();
        s.window_cols = 5;
        s.width = 10.0;
        let boxes = generate_building(&s);
        let windows = boxes.iter().filter(|b| b.kind == BoxKind::Window).count();
        // Middle column sits over the centred door on the ground floor only.
        assert_eq!(windows, 3 * 5 - 1);
    }

    #[test]
    fn all_boxes_finite_and_roof_top() {
        let s = spec();
        let boxes = generate_building(&s);
        assert_boxes_valid(&boxes);
        let z_max = boxes
            .iter()
            .map(|b| b.max[2])
            .fold(f32::MIN, f32::max);
        let want = s.floors as f32 * s.floor_height + ROOF_T;
        assert!(
            (z_max - want).abs() < 1e-4,
            "bbox top {z_max} != {want}"
        );
        let roof = boxes.iter().find(|b| b.kind == BoxKind::Roof).unwrap();
        assert!(roof.min[2] < roof.max[2]);
        assert!((roof.max[2] - roof.min[2] - ROOF_T).abs() < 1e-6);
    }

    #[test]
    fn zero_inputs_are_clamped() {
        let s = BuildingSpec {
            width: 0.0,
            depth: 0.0,
            floors: 0,
            floor_height: 0.0,
            window_cols: 0,
            window_w: 0.0,
            window_h: 0.0,
            wall_t: 0.0,
            door: true,
            seed: 0,
        };
        let boxes = generate_building(&s);
        assert!(!boxes.is_empty());
        assert_boxes_valid(&boxes);
        let roof = boxes.iter().find(|b| b.kind == BoxKind::Roof).unwrap();
        let want = 1.0 * MIN_SIZE + ROOF_T;
        assert!((roof.max[2] - want).abs() < 1e-5, "roof top {}", roof.max[2]);

        // NaN sizes fall back and stay valid.
        let weird = BuildingSpec {
            width: f32::NAN,
            floors: 1000,
            window_cols: 1000,
            ..s
        };
        let wb = generate_building(&weird);
        assert_boxes_valid(&wb);
        // 60 floors * 40 cols max: floor count clamped to 60 and 40.
        assert!(wb.iter().filter(|b| b.kind == BoxKind::Wall).count() == 60 * 4);
        assert!(wb.iter().filter(|b| b.kind == BoxKind::Floor).count() == 60);
    }

    #[test]
    fn city_determinism_and_range() {
        let a = generate_city(4, 3, 6.0, 99);
        let b = generate_city(4, 3, 6.0, 99);
        let c = generate_city(4, 3, 6.0, 100);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 12);
        for (spec, pos) in &a {
            assert!((2..=12).contains(&spec.floors), "floors {}", spec.floors);
            assert!((8.0..14.0).contains(&spec.width), "width {}", spec.width);
            assert!((8.0..14.0).contains(&spec.depth), "depth {}", spec.depth);
            assert!(pos.iter().all(|v| v.is_finite()));
            assert_eq!(pos[2], 0.0);
            assert_boxes_valid(&generate_building(spec));
        }
        assert!(generate_city(0, 3, 6.0, 1).is_empty());
        assert!(generate_city(3, 0, 6.0, 1).is_empty());
    }

    #[test]
    fn detailed_building_has_trim_uvs_and_valid_indices() {
        let s = spec();
        let meshes = generate_building_detailed(&s);
        let tags: Vec<&str> = meshes.iter().map(|m| m.tag).collect();
        for required in ["wall", "trim", "window", "roof", "door"] {
            assert!(tags.contains(&required), "missing bucket {required} in {tags:?}");
        }
        for m in &meshes {
            assert_eq!(
                m.positions.len(),
                m.uvs.len(),
                "uv count mismatch for {}",
                m.tag
            );
            assert!(
                !m.indices.is_empty() && m.indices.len() % 3 == 0,
                "invalid triangle count for {}",
                m.tag
            );
            for p in &m.positions {
                assert!(p.iter().all(|v| v.is_finite()));
            }
            for uv in &m.uvs {
                assert!(uv.iter().all(|v| v.is_finite()));
            }
            for &idx in &m.indices {
                assert!(
                    (idx as usize) < m.positions.len(),
                    "index out of bounds in {}",
                    m.tag
                );
            }
        }
    }

    #[test]
    fn rich_building_has_lit_windows_roof_styles_and_props() {
        let s = spec();
        for style in [RoofStyle::Parapet, RoofStyle::Gable, RoofStyle::Stepped] {
            let opts = DetailedBuildingOpts {
                roof_style: style,
                balconies: true,
                rooftop_props: true,
                lit_window_ratio: 0.5,
                storefront: true,
            };
            let meshes = generate_building_rich(&s, &opts);
            let tags: Vec<&str> = meshes.iter().map(|m| m.tag).collect();
            for required in ["wall", "trim", "window", "window_lit", "roof", "door"] {
                assert!(
                    tags.contains(&required),
                    "style {style:?} missing bucket {required} in {tags:?}"
                );
            }
            for m in &meshes {
                assert_eq!(
                    m.positions.len(),
                    m.uvs.len(),
                    "uv count mismatch for {} ({style:?})",
                    m.tag
                );
                assert!(
                    !m.indices.is_empty() && m.indices.len() % 3 == 0,
                    "invalid triangle count for {} ({style:?})",
                    m.tag
                );
                for p in &m.positions {
                    assert!(p.iter().all(|v| v.is_finite()));
                }
                for uv in &m.uvs {
                    assert!(uv.iter().all(|v| v.is_finite()));
                }
                for &idx in &m.indices {
                    assert!(
                        (idx as usize) < m.positions.len(),
                        "index out of bounds in {} ({style:?})",
                        m.tag
                    );
                }
            }
        }
    }
}
