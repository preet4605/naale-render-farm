//! CPU surface recipes whose editable coordinates and relief are in millimeters.
//!
//! V1 uses two equal atlas columns with eight gutter texels on each chart
//! edge. Left spans [0,W/2] and Right spans [W/2,W]. The shared x edge
//! continues on the same physical sample lattice. Cloth wraps at the exterior
//! x edges as well; ceramic is planar and clamps there. Both clamp at the
//! true y edges. Charts share their physical edge, not a UV. Bilinear filtering
//! at the edge sees identical physical samples in the receiving tangent frame.
//! For content size (Cw,Ch), atlas size (Aw,Ah), and column i:
//!
//! - u = (i * Aw/2 + 8 + Cw * local_x / (W/2)) / Aw
//! - v_left = (8 + Ch * y/H) / Ah
//! - v_right = (8 + Ch * (1 - y/H)) / Ah
//!
//! These are the *edges* of the content, not texel centers. Tangent +X must
//! follow increasing physical x. With B = cross(N,T) * tangent.w following
//! increasing atlas v, the normal is (-dh/dx,-dh/dy,1) on Left, and
//! (-dh/dx,+dh/dy,1) on Right, normalized in both cases. Normal images
//! perturb shading only: this does not displace vertices or cast shadows.

use crate::noise::gradient_noise;
use serde::{Deserialize, Serialize};
use std::fmt;

pub const SURFACE_VERSION: u32 = 1;
pub const ATLAS_GUTTER: u32 = 8;
const MAX_LAYERS: usize = 16;
const MAX_ATLAS_PIXELS: u64 = 2_097_152;
const EPS: f64 = 1.0e-8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceError(String);

impl fmt::Display for SurfaceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for SurfaceError {}

type Result<T> = std::result::Result<T, SurfaceError>;

fn invalid(message: impl Into<String>) -> SurfaceError {
    SurfaceError(message.into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceChart {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", deny_unknown_fields)]
pub enum WeaveDraft {
    #[serde(deserialize_with = "strict_plain_draft")]
    Plain,
    /// After shifting the crossing phase by step for each pick, lift the
    /// first over positions out of each period. A negative step slants left.
    Twill {
        period: u32,
        over: u32,
        step: i32,
    },
}

// Serde's default internally tagged unit visitor ignores leftover keys.
// Plain carries no parameters, so reject them instead of silently discarding
// an agent's misspelled or inapplicable controls.
fn strict_plain_draft<'de, D>(deserializer: D) -> std::result::Result<(), D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Empty {}
    Empty::deserialize(deserializer).map(|_| ())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarpFloatPattern {
    OverEight,
    SplitThreeTwoThree,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", deny_unknown_fields)]
pub enum SurfaceLayer {
    /// Warp centers are at integer pitches in x; picks at half pitches in y.
    /// Each family is an editable tread crown, lowered or raised at the draft's
    /// crossings. Piece-dyed yarns share the same intentional pigment field,
    /// independent of which crown sits highest.
    Weave {
        id: String,
        draft: WeaveDraft,
        pitch_mm: f64,
        warp_radius_mm: f64,
        weft_radius_mm: f64,
        warp_crown_mm: f64,
        weft_crown_mm: f64,
        crimp_mm: f64,
        dye_srgb: [u8; 3],
        dye_jitter: u8,
        pigment_seed: u32,
        /// Warp and unoccupied background finish.
        roughness: f64,
        /// Finish of the crossing weft, determined independently of dye.
        weft_roughness: f64,
        ao: f64,
    },
    /// One named repair with eight pick crossings and immovable endpoints.
    /// Coordinates are editable but must lie on the host draft's yarn grid.
    WarpFloat {
        id: String,
        warp_x_mm: f64,
        first_pick_y_mm: f64,
        pattern: WarpFloatPattern,
    },
    /// Periodic, interrupted chevrons as *pigment only*, never shadows.
    ChevronDye {
        id: String,
        center_y_mm: f64,
        period_mm: f64,
        rise_mm: f64,
        stroke_y_mm: f64,
        gap_mm: f64,
        dye_srgb: [u8; 3],
    },
    /// Ceramic-like ground with an irregular, shallow orange-peel profile.
    /// period_mm sets grain scale, not a repeating tile; phase_seed keys the
    /// grain. The color, roughness, and occlusion are independent parameters.
    GlazeGround {
        id: String,
        body_srgb: [u8; 3],
        roughness: f64,
        ao: f64,
        peel_mm: f64,
        period_mm: f64,
        phase_seed: u32,
    },
    /// A measurable rounded ink transfer layered over the ground.
    InkDeposit {
        id: String,
        center_x_mm: f64,
        center_y_mm: f64,
        width_mm: f64,
        height_mm: f64,
        corner_mm: f64,
        feather_mm: f64,
        film_mm: f64,
        edge_bead_mm: f64,
        dye_srgb: [u8; 3],
        roughness: f64,
        ao: f64,
    },
    /// A tapered clear coat rivulet. It changes roughness and height but not
    /// the ink/body color under it or independent AO.
    GlazeRun {
        id: String,
        center_x_mm: f64,
        from_y_mm: f64,
        to_y_mm: f64,
        width_mm: f64,
        sway_mm: f64,
        film_mm: f64,
        roughness: f64,
        opacity: f64,
    },
}

impl SurfaceLayer {
    pub fn id(&self) -> &str {
        match self {
            Self::Weave { id, .. }
            | Self::WarpFloat { id, .. }
            | Self::ChevronDye { id, .. }
            | Self::GlazeGround { id, .. }
            | Self::InkDeposit { id, .. }
            | Self::GlazeRun { id, .. } => id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceRecipe {
    pub version: u32,
    pub width_mm: f64,
    pub height_mm: f64,
    pub atlas_width: u32,
    pub atlas_height: u32,
    pub layers: Vec<SurfaceLayer>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", deny_unknown_fields)]
pub enum SurfaceEdit {
    SetWarpFloat {
        layer_id: String,
        pattern: WarpFloatPattern,
    },
    SetInkDepositWidth {
        layer_id: String,
        width_mm: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SurfaceSupport {
    pub layer_id: String,
    pub x_min_mm: f64,
    pub x_max_mm: f64,
    pub y_min_mm: f64,
    pub y_max_mm: f64,
    pub derivative_halo_texels: u32,
    pub filter_halo_texels: u32,
}

impl SurfaceSupport {
    /// Physical support plus the centered derivative and level-zero
    /// bilinear filter halos. Duplicated samples in horizontal gutters are
    /// included through the same physical mapping used by the baker. This is
    /// computed before any bake; coarser MIP footprints are not covered.
    pub fn contains_texel_for(&self, recipe: &SurfaceRecipe, x: u32, y: u32) -> bool {
        let Some((layout, [sx, sy])) = Layout::for_recipe(recipe)
            .ok()
            .and_then(|layout| layout.texel_mm(x, y).map(|p| (layout, p)))
        else {
            return false;
        };
        let halo = f64::from(self.derivative_halo_texels) + f64::from(self.filter_halo_texels);
        if sy < self.y_min_mm - halo * layout.dy() - EPS
            || sy > self.y_max_mm + halo * layout.dy() + EPS
        {
            return false;
        }
        let half = (self.x_max_mm - self.x_min_mm) * 0.5;
        let center = self.x_min_mm + half;
        let delta = if layout.wrap_x {
            periodic_delta(sx, center, layout.w_mm)
        } else {
            sx - center
        };
        delta.abs() <= half + halo * layout.dx() + EPS
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceBake {
    pub width: u32,
    pub height: u32,
    /// RGBA8, sRGB diffuse/base color; alpha is opaque.
    pub base_rgba: Vec<u8>,
    /// RGBA8, linear, positive-Z unit tangent normal mapped to UNORM.
    pub normal_rgba: Vec<u8>,
    /// RGBA8, linear: authored AO (R), perceptual roughness (G), metalness (B
    /// always zero for these materials), opaque A.
    pub orm_rgba: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Layout {
    aw: u32,
    ah: u32,
    cw: u32,
    ch: u32,
    w_mm: f64,
    h_mm: f64,
    wrap_x: bool,
}

impl Layout {
    fn for_recipe(recipe: &SurfaceRecipe) -> Result<Self> {
        require(range(recipe.width_mm, 1.0, 1024.0), "width_mm must be 1..=1024")?;
        require(range(recipe.height_mm, 1.0, 1024.0), "height_mm must be 1..=1024")?;
        let (aw, ah) = (recipe.atlas_width, recipe.atlas_height);
        require(
            aw.is_power_of_two()
                && ah.is_power_of_two()
                && (64..=4096).contains(&aw)
                && (32..=4096).contains(&ah)
                && u64::from(aw) * u64::from(ah) <= MAX_ATLAS_PIXELS,
            "atlas must be power-of-two, at least 64x32, and fit the v1 pixel budget",
        )?;
        Ok(Self {
            aw,
            ah,
            cw: aw / 2 - 2 * ATLAS_GUTTER,
            ch: ah - 2 * ATLAS_GUTTER,
            w_mm: recipe.width_mm,
            h_mm: recipe.height_mm,
            wrap_x: matches!(recipe.layers.first(), Some(SurfaceLayer::Weave { .. })),
        })
    }

    fn dx(self) -> f64 {
        0.5 * self.w_mm / f64::from(self.cw)
    }

    fn dy(self) -> f64 {
        self.h_mm / f64::from(self.ch)
    }

    fn texel_mm(self, x: u32, y: u32) -> Option<[f64; 2]> {
        if x >= self.aw || y >= self.ah {
            return None;
        }
        let half_width = self.aw / 2;
        let right = x >= half_width;
        let local_x = (x % half_width) as i32 - ATLAS_GUTTER as i32;
        let row = y.clamp(ATLAS_GUTTER, ATLAS_GUTTER + self.ch - 1);
        Some(self.physical(right, local_x, (row - ATLAS_GUTTER) as i32))
    }

    /// Signed lattice coordinates measured from the first content texel.
    /// Integer wrapping/clamping and mirroring happen before conversion to
    /// f64 so paired chart and gutter samples use the same physical positions.
    fn physical(self, right: bool, sx: i32, sy: i32) -> [f64; 2] {
        let cw = self.cw as i32;
        let x = sx + if right { cw } else { 0 };
        let col = if self.wrap_x { x.rem_euclid(2 * cw) } else { x.clamp(0, 2 * cw - 1) };
        let row = if right { self.ch as i32 - 1 - sy } else { sy };
        [
            (f64::from(col) + 0.5) * self.dx(),
            (f64::from(row) + 0.5) * self.dy(),
        ]
    }

    fn index(self, x: u32, y: u32) -> usize {
        ((y * self.aw + x) * 4) as usize
    }
}

fn range(value: f64, min: f64, max: f64) -> bool {
    value.is_finite() && value >= min && value <= max
}

fn require(ok: bool, message: impl Into<String>) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(invalid(message))
    }
}

fn integral(value: f64) -> bool {
    (value - value.round()).abs() <= EPS
}

fn periodic_delta(x: f64, center: f64, period: f64) -> f64 {
    (x - center + 0.5 * period).rem_euclid(period) - 0.5 * period
}

fn good_id(id: &str) -> bool {
    let mut bytes = id.bytes();
    id.len() <= 48
        && matches!(bytes.next(), Some(byte) if byte.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

impl SurfaceRecipe {
    pub fn cloth_example() -> Self {
        Self {
            version: SURFACE_VERSION,
            width_mm: 96.0,
            height_mm: 48.0,
            atlas_width: 1024,
            atlas_height: 512,
            layers: vec![
                SurfaceLayer::Weave {
                    id: "woven-body".into(),
                    draft: WeaveDraft::Plain,
                    pitch_mm: 0.75,
                    warp_radius_mm: 0.347,
                    weft_radius_mm: 0.332,
                    warp_crown_mm: 0.086,
                    weft_crown_mm: 0.080,
                    crimp_mm: 0.057,
                    dye_srgb: [151, 129, 99],
                    dye_jitter: 5,
                    pigment_seed: 107,
                    roughness: 0.82,
                    weft_roughness: 0.69,
                    ao: 1.0,
                },
                SurfaceLayer::ChevronDye {
                    id: "blue-resist-edge".into(),
                    center_y_mm: 5.0,
                    period_mm: 12.0,
                    rise_mm: 2.2,
                    stroke_y_mm: 1.05,
                    gap_mm: 1.4,
                    dye_srgb: [61, 89, 107],
                },
                SurfaceLayer::ChevronDye {
                    id: "thin-resist-edge".into(),
                    center_y_mm: 40.0,
                    period_mm: 12.0,
                    rise_mm: 1.45,
                    stroke_y_mm: 0.7,
                    gap_mm: 2.2,
                    dye_srgb: [51, 77, 93],
                },
                SurfaceLayer::WarpFloat {
                    id: "repair-r3".into(),
                    warp_x_mm: 48.0,
                    first_pick_y_mm: 22.125,
                    pattern: WarpFloatPattern::OverEight,
                },
            ],
        }
    }

    pub fn ink_glaze_example() -> Self {
        Self {
            version: SURFACE_VERSION,
            width_mm: 96.0,
            height_mm: 48.0,
            atlas_width: 1024,
            atlas_height: 512,
            layers: vec![
                SurfaceLayer::GlazeGround {
                    id: "warm-slip".into(),
                    body_srgb: [199, 175, 141],
                    roughness: 0.38,
                    ao: 1.0,
                    peel_mm: 0.009,
                    period_mm: 1.6,
                    phase_seed: 3913,
                },
                SurfaceLayer::InkDeposit {
                    id: "register-dark".into(),
                    center_x_mm: 24.0,
                    center_y_mm: 16.0,
                    width_mm: 17.0,
                    height_mm: 4.5,
                    corner_mm: 0.75,
                    feather_mm: 0.24,
                    film_mm: 0.040,
                    edge_bead_mm: 0.023,
                    dye_srgb: [66, 99, 111],
                    roughness: 0.47,
                    ao: 0.86,
                },
                SurfaceLayer::InkDeposit {
                    id: "rim-stamp".into(),
                    center_x_mm: 50.0,
                    center_y_mm: 25.0,
                    width_mm: 10.0,
                    height_mm: 3.6,
                    corner_mm: 0.8,
                    feather_mm: 0.23,
                    film_mm: 0.065,
                    edge_bead_mm: 0.029,
                    dye_srgb: [139, 57, 39],
                    roughness: 0.50,
                    ao: 1.0,
                },
                SurfaceLayer::InkDeposit {
                    id: "register-thin".into(),
                    center_x_mm: 24.0,
                    center_y_mm: 19.7,
                    width_mm: 7.5,
                    height_mm: 1.4,
                    corner_mm: 0.36,
                    feather_mm: 0.16,
                    film_mm: 0.028,
                    edge_bead_mm: 0.015,
                    dye_srgb: [66, 99, 111],
                    roughness: 0.46,
                    ao: 1.0,
                },
                SurfaceLayer::GlazeRun {
                    id: "fired-clear-rivulet".into(),
                    center_x_mm: 52.7,
                    from_y_mm: 7.0,
                    to_y_mm: 41.0,
                    width_mm: 2.8,
                    sway_mm: 1.6,
                    film_mm: 0.065,
                    roughness: 0.19,
                    opacity: 0.93,
                },
            ],
        }
    }

    /// Millimeters between neighboring native atlas texel centers in x and y.
    pub fn texel_pitch_mm(&self) -> Result<[f64; 2]> {
        let layout = Layout::for_recipe(self)?;
        Ok([layout.dx(), layout.dy()])
    }

    /// Invert the chart mapping at a level-zero texel center. Horizontal
    /// gutters are physical neighbors on the shared edge. At true edges,
    /// cloth wraps in x while ceramic clamps; both clamp in y.
    pub fn atlas_texel_mm(&self, x: u32, y: u32) -> Result<[f64; 2]> {
        Layout::for_recipe(self)?
            .texel_mm(x, y)
            .ok_or_else(|| invalid("atlas texel is out of bounds"))
    }

    pub fn atlas_uv(&self, x_mm: f64, y_mm: f64, chart: SurfaceChart) -> Result<[f64; 2]> {
        let layout = Layout::for_recipe(self)?;
        let right = chart == SurfaceChart::Right;
        let half_mm = 0.5 * self.width_mm;
        let shift = if right { half_mm } else { 0.0 };
        require(
            range(x_mm, shift - EPS, shift + half_mm + EPS)
                && range(y_mm, -EPS, self.height_mm + EPS),
            "surface point is outside its atlas chart",
        )?;
        let sx = (x_mm - shift).clamp(0.0, half_mm) / half_mm;
        let sy = y_mm.clamp(0.0, self.height_mm) / self.height_mm;
        let col = if right { layout.aw / 2 } else { 0 };
        Ok([
            (f64::from(col + ATLAS_GUTTER) + sx * f64::from(layout.cw)) / f64::from(layout.aw),
            (f64::from(ATLAS_GUTTER) + if right { 1.0 - sy } else { sy } * f64::from(layout.ch))
                / f64::from(layout.ah),
        ])
    }


    /// Validate the format, composition, physical bounds and atlas sampling
    /// before compiling or allocating pixel storage.
    pub fn validate(&self) -> Result<()> {
        require(self.version == SURFACE_VERSION, "unsupported surface version")?;
        let layout = Layout::for_recipe(self)?;
        require(
            !self.layers.is_empty() && self.layers.len() <= MAX_LAYERS,
            "surface needs 1..=16 layers",
        )?;
        let min_period = 3.0 * layout.dx().max(layout.dy());
        let ground = &self.layers[0];
        let pitch = match ground {
            SurfaceLayer::Weave {
                draft,
                pitch_mm,
                warp_radius_mm,
                weft_radius_mm,
                warp_crown_mm,
                weft_crown_mm,
                crimp_mm,
                dye_jitter,
                roughness,
                weft_roughness,
                ao,
                ..
            } => {
                let p = *pitch_mm;
                require(range(p, 0.2_f64.max(min_period), 20.0), "weave pitch is out of bounds or undersampled")?;
                let columns = self.width_mm / p;
                let repeat = match draft {
                    WeaveDraft::Plain => 2,
                    WeaveDraft::Twill { period, over, step } => {
                        require(
                            (3..=8).contains(period)
                                && (1..*period).contains(over)
                                && *step != 0
                                && step.unsigned_abs() < *period,
                            "twill draft is invalid",
                        )?;
                        *period
                    }
                };
                require(
                    integral(columns / f64::from(repeat)),
                    "weave draft must close periodically around the circumference",
                )?;
                require(
                    range(*warp_radius_mm, 0.24 * p, 0.49 * p)
                        && range(*weft_radius_mm, 0.24 * p, 0.49 * p)
                        && range(*warp_crown_mm, 0.011, 0.25 * p)
                        && range(*weft_crown_mm, 0.011, 0.25 * p)
                        && range(*crimp_mm, 0.008, warp_crown_mm.min(*weft_crown_mm))
                        && *crimp_mm * 2.0 > (warp_crown_mm - weft_crown_mm).abs()
                        && *dye_jitter <= 24
                        && range(*roughness, 0.03, 1.0)
                        && range(*weft_roughness, 0.03, 1.0)
                        && range(*ao, 0.0, 1.0),
                    "weave tread, pigment variation or channel is out of bounds",
                )?;
                Some(p)
            }
            SurfaceLayer::GlazeGround {
                roughness,
                ao,
                peel_mm,
                period_mm,
                ..
            } => {
                require(
                    range(*roughness, 0.03, 1.0)
                        && range(*ao, 0.0, 1.0)
                        && range(*period_mm, 0.4_f64.max(min_period), self.width_mm / 2.0)
                        && range(*peel_mm, 0.0, 0.16_f64.min(*period_mm / 12.0)),
                    "glaze ground coefficients or its grain scale are out of bounds",
                )?;
                None
            }
            _ => return Err(invalid("the first layer must be weave or glaze_ground")),
        };

        let mut repair_positions = Vec::<(i32, i32)>::new();
        for (i, layer) in self.layers.iter().enumerate() {
            let id = layer.id();
            require(good_id(id), format!("invalid layer id: {id}"))?;
            require(
                !self.layers[..i].iter().any(|old| old.id() == id),
                format!("duplicate layer id: {id}"),
            )?;
            if i == 0 {
                continue;
            }
            match layer {
                SurfaceLayer::WarpFloat {
                    warp_x_mm,
                    first_pick_y_mm,
                    ..
                } => {
                    let p = pitch.ok_or_else(|| invalid("warp float requires weave ground"))?;
                    require(
                        range(*warp_x_mm, 0.0, self.width_mm)
                            && *warp_x_mm < self.width_mm
                            && range(*first_pick_y_mm, p * 0.5, self.height_mm - p * 7.5)
                            && integral(*warp_x_mm / p)
                            && (*warp_x_mm / p).round() < (self.width_mm / p).round()
                            && integral(*first_pick_y_mm / p - 0.5),
                        format!("warp float {id} must align to eight physical yarn crossings"),
                    )?;
                    let pos = ((*warp_x_mm / p).round() as i32, (*first_pick_y_mm / p - 0.5).round() as i32);
                    require(
                        !repair_positions.iter().any(|old| old.0 == pos.0 && (old.1 - pos.1).abs() < 8),
                        format!("warp float {id} overlaps another named float"),
                    )?;
                    repair_positions.push(pos);
                }
                SurfaceLayer::ChevronDye {
                    center_y_mm,
                    period_mm,
                    rise_mm,
                    stroke_y_mm,
                    gap_mm,
                    ..
                } => {
                    require(
                        pitch.is_some()
                            && range(*period_mm, 1.0_f64.max(min_period), self.width_mm)
                            && integral(self.width_mm / period_mm)
                            && range(*rise_mm, 0.0, *period_mm)
                            && range(*stroke_y_mm, layout.dy(), *period_mm)
                            && range(*gap_mm, 0.0, *period_mm * 0.85)
                            && range(
                                *center_y_mm,
                                *stroke_y_mm * 0.5,
                                self.height_mm - *rise_mm - *stroke_y_mm * 0.5,
                            ),
                        format!("chevron dye {id} is outside the weave or undersampled"),
                    )?;
                }
                SurfaceLayer::InkDeposit {
                    center_x_mm,
                    center_y_mm,
                    width_mm,
                    height_mm,
                    corner_mm,
                    feather_mm,
                    film_mm,
                    edge_bead_mm,
                    roughness,
                    ao,
                    ..
                } => {
                    let half_h = height_mm * 0.5 + feather_mm;
                    require(
                        pitch.is_none()
                            && range(*center_x_mm, 0.0, self.width_mm)
                            && *center_x_mm < self.width_mm
                            && range(*center_y_mm, half_h, self.height_mm - half_h)
                            && range(*width_mm, min_period, self.width_mm * 0.85)
                            && range(*height_mm, min_period, self.height_mm)
                            && range(*corner_mm, 0.0, width_mm.min(*height_mm) * 0.5)
                            && range(*feather_mm, layout.dx().max(layout.dy()) * 0.5, width_mm.min(*height_mm) * 0.5)
                            && *width_mm * 0.5 + *feather_mm < self.width_mm * 0.5
                            && range(*film_mm, 0.0, 0.25)
                            && range(*edge_bead_mm, 0.0, 0.15_f64.min(*feather_mm * 0.8))
                            && range(*roughness, 0.03, 1.0)
                            && range(*ao, 0.0, 1.0),
                        format!("ink deposit {id} has invalid physical bounds or channels"),
                    )?;
                }
                SurfaceLayer::GlazeRun {
                    center_x_mm,
                    from_y_mm,
                    to_y_mm,
                    width_mm,
                    sway_mm,
                    film_mm,
                    roughness,
                    opacity,
                    ..
                } => {
                    require(
                        pitch.is_none()
                            && range(*center_x_mm, 0.0, self.width_mm)
                            && *center_x_mm < self.width_mm
                            && range(*from_y_mm, 0.0, self.height_mm)
                            && range(*to_y_mm, from_y_mm + min_period, self.height_mm)
                            && range(*width_mm, min_period, self.width_mm * 0.5)
                            && range(*sway_mm, -self.width_mm * 0.25, self.width_mm * 0.25)
                            && range(*film_mm, 0.0, 0.24)
                            && range(*roughness, 0.03, 1.0)
                            && range(*opacity, 0.01, 1.0),
                        format!("glaze run {id} has invalid physical bounds or channels"),
                    )?;
                }
                SurfaceLayer::Weave { .. } | SurfaceLayer::GlazeGround { .. } => {
                    return Err(invalid("a surface has exactly one ground, at layer zero"));
                }
            }
        }
        Ok(())
    }

    /// Apply one typed retake. The source remains unaltered on error and the
    /// support does not depend on sampled pixels or a comparison to the old bake.
    pub fn change(&self, edit: SurfaceEdit) -> Result<(Self, SurfaceSupport)> {
        self.validate()?;
        let id = match &edit {
            SurfaceEdit::SetWarpFloat { layer_id, .. }
            | SurfaceEdit::SetInkDepositWidth { layer_id, .. } => layer_id.clone(),
        };
        let mut new = self.clone();
        let layer = new
            .layers
            .iter_mut()
            .find(|part| part.id() == id)
            .ok_or_else(|| invalid(format!("unknown layer id: {id}")))?;
        let (x0, x1, y0, y1) = match (edit, layer) {
            (
                SurfaceEdit::SetWarpFloat { pattern: next, .. },
                SurfaceLayer::WarpFloat {
                    warp_x_mm,
                    first_pick_y_mm,
                    pattern,
                    ..
                },
            ) => {
                require(*pattern != next, "warp float retake makes no change")?;
                let p = match self.layers.first() {
                    Some(SurfaceLayer::Weave { pitch_mm, .. }) => *pitch_mm,
                    _ => return Err(invalid("warp float has no parent weave")),
                };
                *pattern = next;
                // Slots 3 and 4 change. Smooth crimp at each interpolation
                // interval reaches neighboring crossings (slots 2 and 5). The
                // weft switch reaches the adjacent warp axes at x +/- p.
                (
                    *warp_x_mm - p,
                    *warp_x_mm + p,
                    *first_pick_y_mm + 2.0 * p,
                    *first_pick_y_mm + 5.0 * p,
                )
            }
            (
                SurfaceEdit::SetInkDepositWidth { width_mm: next, .. },
                SurfaceLayer::InkDeposit {
                    center_x_mm,
                    center_y_mm,
                    width_mm,
                    height_mm,
                    feather_mm,
                    ..
                },
            ) => {
                require(next.is_finite() && next != *width_mm, "ink retake width must change and be finite")?;
                let xr = width_mm.max(next) * 0.5 + *feather_mm;
                let yr = *height_mm * 0.5 + *feather_mm;
                *width_mm = next;
                (*center_x_mm - xr, *center_x_mm + xr, *center_y_mm - yr, *center_y_mm + yr)
            }
            _ => return Err(invalid("retake operation does not match its target layer")),
        };
        new.validate()?;
        let support = SurfaceSupport {
            layer_id: id,
            x_min_mm: x0,
            x_max_mm: x1,
            y_min_mm: y0,
            y_max_mm: y1,
            derivative_halo_texels: 1,
            filter_halo_texels: 1,
        };
        Ok((new, support))
    }

    pub fn bake(&self) -> Result<SurfaceBake> {
        self.validate()?;
        let layout = Layout::for_recipe(self)?;
        let program = Program::from_recipe(self)?;
        let nbytes = (layout.aw * layout.ah * 4) as usize;
        let mut bake = SurfaceBake {
            width: layout.aw,
            height: layout.ah,
            base_rgba: vec![255; nbytes],
            normal_rgba: vec![0; nbytes],
            orm_rgba: vec![0; nbytes],
        };
        // Any atlas pixel not occupied by a chart would be white with a flat
        // tangent normal and inert ORM, never transparent/black fallback.
        for px in bake.normal_rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[128, 128, 255, 255]);
        }
        for px in bake.orm_rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[255, 255, 0, 255]);
        }

        // Bake all horizontal gutters as a physical continuation in each
        // chart's own tangent frame. Include one extra temporary texel for
        // centered differences beyond those gutters and beyond the y rows.
        let chart_width = layout.aw / 2;
        let gw = (chart_width + 2) as usize;
        let gh = (layout.ch + 2) as usize;
        let mut height = vec![0.0; gw * gh];
        for right in [false, true] {
            let col = if right { chart_width } else { 0 };
            for gy in 0..gh {
                for gx in 0..gw {
                    let [x, y] = layout.physical(right, gx as i32 - ATLAS_GUTTER as i32 - 1, gy as i32 - 1);
                    if gx > 0 && gy > 0 && gx < gw - 1 && gy < gh - 1 {
                        let i = layout.index(col + gx as u32 - 1, ATLAS_GUTTER + gy as u32 - 1);
                        let (relief, sample) = program.height_and_channels(x, y);
                        height[gy * gw + gx] = relief;
                        let color = sample.linear.map(linear_to_srgb8);
                        bake.base_rgba[i..i + 3].copy_from_slice(&color);
                        bake.orm_rgba[i] = unorm8(sample.ao);
                        bake.orm_rgba[i + 1] = unorm8(sample.roughness);
                    } else {
                        height[gy * gw + gx] = program.height(x, y);
                    }
                }
            }
            let factor_x = 0.5 / layout.dx();
            let factor_v = 0.5 / layout.dy();
            for gy in 1..gh - 1 {
                for gx in 1..gw - 1 {
                    let at = gy * gw + gx;
                    let x = -(height[at + 1] - height[at - 1]) * factor_x;
                    // Image rows follow positive V; on the right chart this
                    // difference already has the physical-y sign flipped.
                    let y = -(height[at + gw] - height[at - gw]) * factor_v;
                    let length = x.mul_add(x, y.mul_add(y, 1.0)).sqrt();
                    let i = layout.index(col + gx as u32 - 1, ATLAS_GUTTER + gy as u32 - 1);
                    // Quantize the physical-y component once, then reflect
                    // its integer code on Right. This preserves exact opposites
                    // even at half-LSB ties (128 on Left pairs with 127).
                    let green = if right {
                        255 - unorm8(0.5 - 0.5 * y / length)
                    } else {
                        unorm8(0.5 + 0.5 * y / length)
                    };
                    bake.normal_rgba[i..i + 3].copy_from_slice(&[
                        unorm8(0.5 + 0.5 * x / length),
                        green,
                        unorm8(0.5 + 0.5 / length),
                    ]);
                }
            }
            for y in 0..layout.ah {
                let core_y = y.clamp(ATLAS_GUTTER, ATLAS_GUTTER + layout.ch - 1);
                if core_y != y {
                    let src = layout.index(col, core_y);
                    let dst = layout.index(col, y);
                    let span = (chart_width * 4) as usize;
                    bake.base_rgba.copy_within(src..src + span, dst);
                    bake.normal_rgba.copy_within(src..src + span, dst);
                    bake.orm_rgba.copy_within(src..src + span, dst);
                }
            }
        }
        Ok(bake)
    }
}


#[derive(Clone, Copy)]
struct Channels {
    linear: [f64; 3],
    roughness: f64,
    ao: f64,
}

impl Channels {
    fn mix(&mut self, top: Self, a: f64) {
        for (channel, value) in self.linear.iter_mut().zip(top.linear) {
            *channel += (value - *channel) * a;
        }
        self.roughness += (top.roughness - self.roughness) * a;
        self.ao += (top.ao - self.ao) * a;
    }
}

struct NamedFloat {
    first_row: i32,
    kind: WarpFloatPattern,
}

struct Loom {
    pitch: f64,
    columns: i32,
    draft: WeaveDraft,
    warp_radius: f64,
    weft_radius: f64,
    warp_height: f64,
    weft_height: f64,
    crimp: f64,
    pigment: Channels,
    weft_roughness: f64,
    pigment_variations: Vec<[f64; 3]>,
    pigment_seed: u32,
    repairs: Vec<Vec<NamedFloat>>,
    bands: Vec<DyeBand>,
}

struct DyeBand {
    cy: f64,
    period: f64,
    rise: f64,
    stroke: f64,
    gap: f64,
    feather: f64,
    linear: [f64; 3],
}

fn srgb_to_linear(byte: u8) -> f64 {
    let s = f64::from(byte) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb8(linear: f64) -> u8 {
    unorm8(if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    })
}

fn unorm8(x: f64) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn smooth(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn tread_cross_section(u: f64) -> f64 {
    let profile = (1.0 - u * u).max(0.0);
    profile * profile
}

fn grain(index: i32, seed: u32) -> f64 {
    let mut v = (index as u32).wrapping_add(seed.rotate_left(16));
    v = (v ^ (v >> 16)).wrapping_mul(0x21f0_aaad);
    v = (v ^ (v >> 15)).wrapping_mul(0x735a_2d97);
    f64::from(((v ^ (v >> 15)) >> 16) as u16) / 32767.5 - 1.0
}

impl Loom {
    /// +1 means the warp passes over the pick; -1 means the weft passes over.
    fn crossing(&self, col: i32, row: i32) -> f64 {
        let ci = col.rem_euclid(self.columns);
        for repair in &self.repairs[ci as usize] {
            let slot = row - repair.first_row;
            if (0..8).contains(&slot) {
                return match repair.kind {
                    WarpFloatPattern::OverEight => 1.0,
                    WarpFloatPattern::SplitThreeTwoThree if slot == 3 || slot == 4 => -1.0,
                    WarpFloatPattern::SplitThreeTwoThree => 1.0,
                };
            }
        }
        let warp_top = match self.draft {
            WeaveDraft::Plain => (ci + row).rem_euclid(2) == 0,
            WeaveDraft::Twill { period, over, step } => {
                (ci - row * step).rem_euclid(period as i32) < over as i32
            }
        };
        if warp_top { 1.0 } else { -1.0 }
    }

    fn treads(&self, x: f64, y: f64) -> (f64, f64) {
        let p = self.pitch;
        let u = x / p;
        let v = y / p - 0.5;
        let closest_col = u.round();
        let closest_row = v.round();
        let ux = (u - closest_col) * p / self.warp_radius;
        let vy = (v - closest_row) * p / self.weft_radius;
        let mut warp = 0.0;
        let mut weft = 0.0;
        if ux.abs() < 1.0 {
            let col = closest_col as i32;
            let floor_y = v.floor();
            let row = floor_y as i32;
            let offset = mix(
                self.crossing(col, row),
                self.crossing(col, row + 1),
                smooth(v - floor_y),
            );
            warp = tread_cross_section(ux) * (self.warp_height + self.crimp * offset);
        }
        if vy.abs() < 1.0 {
            let row = closest_row as i32;
            let floor_x = u.floor();
            let col = floor_x as i32;
            let offset = mix(
                self.crossing(col, row),
                self.crossing(col + 1, row),
                smooth(u - floor_x),
            );
            weft = tread_cross_section(vy) * (self.weft_height - self.crimp * offset);
        }
        (warp, weft)
    }

    fn height(&self, x: f64, y: f64) -> f64 {
        let (warp, weft) = self.treads(x, y);
        // A single-valued visible relief: the upper yarn covers its neighbor
        // at the crossover while the neighbor emerges past its footprint.
        warp.max(weft)
    }

    fn channels(&self, x: f64, y: f64) -> Channels {
        let (warp, weft) = self.treads(x, y);
        self.channels_with_treads(x, y, warp, weft)
    }

    fn channels_with_treads(&self, x: f64, y: f64, warp: f64, weft: f64) -> Channels {
        let mut out = self.pigment;
        // A continuous visible-yarn coverage around equal heights avoids a
        // hard finish edge in mixed texels. This selects between two authored
        // yarn finishes; neither normals nor lighting modulate the pigment.
        let contact_band = 0.16 * self.warp_height.min(self.weft_height);
        let weft_top = smooth(0.5 + 0.5 * (weft - warp) / contact_band);
        let weft_present = smooth(weft / contact_band);
        out.roughness = mix(out.roughness, self.weft_roughness, weft_top * weft_present);
        let variation_count = self.pigment_variations.len();
        if variation_count > 1 {
            let u = x / self.pitch;
            let v = y / self.pitch - 0.5;
            let floor_u = u.floor();
            let floor_v = v.floor();
            let col = floor_u as i32;
            let row = floor_v as i32;
            let warp = mix(
                grain(col.rem_euclid(self.columns), self.pigment_seed),
                grain((col + 1).rem_euclid(self.columns), self.pigment_seed),
                smooth(u - floor_u),
            );
            let weft_seed = self.pigment_seed ^ 0xa731_b98d;
            let weft = mix(grain(row, weft_seed), grain(row + 1, weft_seed), smooth(v - floor_v));
            let j = (((0.64 * warp + 0.36 * weft + 1.0) * 0.5) * (variation_count - 1) as f64)
                .round()
                .clamp(0.0, (variation_count - 1) as f64) as usize;
            out.linear = self.pigment_variations[j];
        }
        for band in &self.bands {
            let phase = x.rem_euclid(band.period);
            let arc = 1.0 - (phase * 2.0 / band.period - 1.0).abs();
            let dist = (y - band.cy - band.rise * arc).abs();
            let half = band.stroke * 0.5;
            let coverage_y = 1.0 - smooth((dist - half + band.feather * 0.5) / band.feather);
            let coverage_x = if band.gap == 0.0 {
                1.0
            } else {
                smooth((phase.min(band.period - phase) - band.gap * 0.5) / band.feather)
            };
            let a = coverage_x * coverage_y;
            if a > 0.0 {
                for (channel, value) in out.linear.iter_mut().zip(band.linear) {
                    *channel = mix(*channel, value, a);
                }
            }
        }
        out
    }
}

struct Ground {
    channels: Channels,
    peel_mm: f64,
    cell_scale: f64,
    seed: u32,
    over: Vec<Overglaze>,
}

enum Overglaze {
    Ink(Ink),
    Run(Rivulet),
}

struct Ink {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    corner: f64,
    feather: f64,
    film: f64,
    bead: f64,
    channels: Channels,
}

impl Ink {
    fn distance(&self, x: f64, y: f64) -> f64 {
        let qx = (x - self.x).abs() - (self.width * 0.5 - self.corner);
        let qy = (y - self.y).abs() - (self.height * 0.5 - self.corner);
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - self.corner
    }

    fn opacity(&self, distance: f64) -> f64 {
        1.0 - smooth((distance + self.feather) / (2.0 * self.feather))
    }
}

struct Rivulet {
    x: f64,
    start: f64,
    end: f64,
    width: f64,
    sway: f64,
    film: f64,
    roughness: f64,
    opacity: f64,
}

impl Rivulet {
    fn profile(&self, x: f64, y: f64) -> f64 {
        if y <= self.start || y >= self.end {
            return 0.0;
        }
        let t = (y - self.start) / (self.end - self.start);
        let tip = smooth(t / 0.20) * smooth((1.0 - t) / 0.16);
        let offset = self.sway * 4.0 * t * (1.0 - t);
        let across = (x - self.x - offset).abs() / (self.width * (0.25 + 0.25 * tip));
        tip * tread_cross_section(across)
    }
}

impl Ground {
    fn peel_height(&self, x: f64, y: f64) -> f64 {
        if self.peel_mm == 0.0 {
            return 0.0;
        }
        let u = (x * self.cell_scale) as f32;
        let v = (y * self.cell_scale) as f32;
        let coarse = gradient_noise(
            self.seed ^ 0x6d48_356d,
            [0.78 * u + 0.37 * v + 13.3, -0.37 * u + 0.78 * v, 0.29],
        );
        let detail = gradient_noise(
            self.seed,
            [0.91 * u - 0.41 * v + 0.21 * coarse, 0.41 * u + 0.91 * v - 0.16 * coarse, 0.63],
        );
        self.peel_mm * f64::from((0.52 * coarse + 1.4 * detail).clamp(-1.0, 1.0))
    }

    fn height(&self, x: f64, y: f64) -> f64 {
        let mut out = self.peel_height(x, y);
        for layer in &self.over {
            match layer {
                Overglaze::Ink(ink) => {
                    let d = ink.distance(x, y);
                    out += ink.film * ink.opacity(d)
                        + ink.bead * (1.0 - smooth(d.abs() / ink.feather));
                }
                Overglaze::Run(run) => out += run.film * run.profile(x, y),
            }
        }
        out
    }

    fn channels(&self, x: f64, y: f64) -> Channels {
        let mut out = self.channels;
        for layer in &self.over {
            match layer {
                Overglaze::Ink(ink) => out.mix(ink.channels, ink.opacity(ink.distance(x, y))),
                Overglaze::Run(run) => {
                    let a = run.opacity * run.profile(x, y);
                    out.roughness = mix(out.roughness, run.roughness, a);
                }
            }
        }
        out
    }

    fn height_and_channels(&self, x: f64, y: f64) -> (f64, Channels) {
        let mut height = self.peel_height(x, y);
        let mut channels = self.channels;
        for layer in &self.over {
            match layer {
                Overglaze::Ink(ink) => {
                    let d = ink.distance(x, y);
                    let opacity = ink.opacity(d);
                    height += ink.film * opacity
                        + ink.bead * (1.0 - smooth(d.abs() / ink.feather));
                    channels.mix(ink.channels, opacity);
                }
                Overglaze::Run(run) => {
                    let profile = run.profile(x, y);
                    height += run.film * profile;
                    let a = run.opacity * profile;
                    channels.roughness = mix(channels.roughness, run.roughness, a);
                }
            }
        }
        (height, channels)
    }

}

enum Program {
    Cloth(Loom),
    Ceramic(Ground),
}

impl Program {
    fn from_recipe(recipe: &SurfaceRecipe) -> Result<Self> {
        match &recipe.layers[0] {
            SurfaceLayer::Weave {
                draft,
                pitch_mm,
                warp_radius_mm,
                weft_radius_mm,
                warp_crown_mm,
                weft_crown_mm,
                crimp_mm,
                dye_srgb,
                dye_jitter,
                pigment_seed,
                roughness,
                weft_roughness,
                ao,
                ..
            } => {
                let n = (recipe.width_mm / pitch_mm).round() as usize;
                let mut repairs: Vec<Vec<NamedFloat>> = (0..n).map(|_| Vec::new()).collect();
                let mut bands = Vec::new();
                for layer in &recipe.layers[1..] {
                    match layer {
                        SurfaceLayer::WarpFloat { warp_x_mm, first_pick_y_mm, pattern, .. } => {
                            let col = (warp_x_mm / pitch_mm).round() as usize;
                            repairs[col].push(NamedFloat {
                                first_row: (first_pick_y_mm / pitch_mm - 0.5).round() as i32,
                                kind: *pattern,
                            });
                        }
                        SurfaceLayer::ChevronDye {
                            center_y_mm,
                            period_mm,
                            rise_mm,
                            stroke_y_mm,
                            gap_mm,
                            dye_srgb,
                            ..
                        } => bands.push(DyeBand {
                            cy: *center_y_mm,
                            period: *period_mm,
                            rise: *rise_mm,
                            stroke: *stroke_y_mm,
                            gap: *gap_mm,
                            feather: (*stroke_y_mm * 0.22).max(0.035),
                            linear: dye_srgb.map(srgb_to_linear),
                        }),
                        _ => return Err(invalid("invalid composited weave layer")),
                    }
                }
                let jitter = i16::from(*dye_jitter);
                let pigment_variations = (-jitter..=jitter)
                    .map(|j| dye_srgb.map(|v| srgb_to_linear((i16::from(v) + j).clamp(0, 255) as u8)))
                    .collect();
                Ok(Self::Cloth(Loom {
                    pitch: *pitch_mm,
                    columns: n as i32,
                    draft: *draft,
                    warp_radius: *warp_radius_mm,
                    weft_radius: *weft_radius_mm,
                    warp_height: *warp_crown_mm,
                    weft_height: *weft_crown_mm,
                    crimp: *crimp_mm,
                    pigment: Channels {
                        linear: dye_srgb.map(srgb_to_linear),
                        roughness: *roughness,
                        ao: *ao,
                    },
                    weft_roughness: *weft_roughness,
                    pigment_variations,
                    pigment_seed: *pigment_seed,
                    repairs,
                    bands,
                }))
            }
            SurfaceLayer::GlazeGround {
                body_srgb, roughness, ao, peel_mm, period_mm, phase_seed, ..
            } => {
                let mut over = Vec::new();
                for layer in &recipe.layers[1..] {
                    over.push(match layer {
                        SurfaceLayer::InkDeposit {
                            center_x_mm, center_y_mm, width_mm, height_mm, corner_mm, feather_mm,
                            film_mm, edge_bead_mm, dye_srgb, roughness, ao, ..
                        } => Overglaze::Ink(Ink {
                            x: *center_x_mm,
                            y: *center_y_mm,
                            width: *width_mm,
                            height: *height_mm,
                            corner: *corner_mm,
                            feather: *feather_mm,
                            film: *film_mm,
                            bead: *edge_bead_mm,
                            channels: Channels {
                                linear: dye_srgb.map(srgb_to_linear),
                                roughness: *roughness,
                                ao: *ao,
                            },
                        }),
                        SurfaceLayer::GlazeRun {
                            center_x_mm, from_y_mm, to_y_mm, width_mm, sway_mm, film_mm,
                            roughness, opacity, ..
                        } => Overglaze::Run(Rivulet {
                            x: *center_x_mm,
                            start: *from_y_mm,
                            end: *to_y_mm,
                            width: *width_mm,
                            sway: *sway_mm,
                            film: *film_mm,
                            roughness: *roughness,
                            opacity: *opacity,
                        }),
                        _ => return Err(invalid("invalid composited glaze layer")),
                    });
                }
                Ok(Self::Ceramic(Ground {
                    channels: Channels { linear: body_srgb.map(srgb_to_linear), roughness: *roughness, ao: *ao },
                    peel_mm: *peel_mm,
                    cell_scale: 1.0 / period_mm,
                    seed: *phase_seed,
                    over,
                }))
            }
            _ => Err(invalid("invalid surface ground")),
        }
    }

    /// Same relief and channel arithmetic as the independent evaluators;
    /// share their identical geometric intermediate at an emitted texel.
    fn height_and_channels(&self, x: f64, y: f64) -> (f64, Channels) {
        match self {
            Self::Cloth(loom) => {
                let (warp, weft) = loom.treads(x, y);
                (warp.max(weft), loom.channels_with_treads(x, y, warp, weft))
            }
            Self::Ceramic(body) => body.height_and_channels(x, y),
        }
    }

    fn height(&self, x: f64, y: f64) -> f64 {
        match self {
            Self::Cloth(loom) => loom.height(x, y),
            Self::Ceramic(body) => body.height(x, y),
        }
    }

    fn channels(&self, x: f64, y: f64) -> Channels {
        match self {
            Self::Cloth(loom) => loom.channels(x, y),
            Self::Ceramic(body) => body.channels(x, y),
        }
    }
}


#[cfg(test)]
mod tests {
    use super::{
        srgb_to_linear, Layout, Program, SurfaceBake, SurfaceChart, SurfaceEdit, SurfaceLayer, SurfaceRecipe,
        SurfaceSupport, WarpFloatPattern, WeaveDraft, ATLAS_GUTTER,
    };

    fn split() -> SurfaceEdit {
        SurfaceEdit::SetWarpFloat {
            layer_id: "repair-r3".into(),
            pattern: WarpFloatPattern::SplitThreeTwoThree,
        }
    }

    fn px(bake: &SurfaceBake, x: u32, y: u32) -> usize {
        ((y * bake.width + x) * 4) as usize
    }

    fn to_pixel(recipe: &SurfaceRecipe, x_mm: f64, y_mm: f64) -> (u32, u32) {
        let chart = if x_mm < recipe.width_mm / 2.0 {
            SurfaceChart::Left
        } else {
            SurfaceChart::Right
        };
        let [u, v] = recipe.atlas_uv(x_mm, y_mm, chart).expect("valid test UV");
        (
            (u * f64::from(recipe.atlas_width)).floor() as u32,
            (v * f64::from(recipe.atlas_height)).floor() as u32,
        )
    }

    fn within_support(
        before: &SurfaceBake,
        after: &SurfaceBake,
        recipe: &SurfaceRecipe,
        support: &SurfaceSupport,
    ) -> [usize; 2] {
        assert_eq!((before.width, before.height), (after.width, after.height));
        let mut changed = [0, 0];
        for y in 0..before.height {
            for x in 0..before.width {
                let i = px(before, x, y);
                let j = i + 4;
                if before.base_rgba[i..j] != after.base_rgba[i..j]
                    || before.normal_rgba[i..j] != after.normal_rgba[i..j]
                    || before.orm_rgba[i..j] != after.orm_rgba[i..j]
                {
                    assert!(support.contains_texel_for(recipe, x, y), "unexpected change at {x},{y}");
                    changed[usize::from(x >= before.width / 2)] += 1;
                }
            }
        }
        changed
    }

    #[test]
    fn fused_surface_sample_preserves_independent_float_bits() {
        for recipe in [SurfaceRecipe::cloth_example(), SurfaceRecipe::ink_glaze_example()] {
            let layout = Layout::for_recipe(&recipe).expect("layout");
            let program = Program::from_recipe(&recipe).expect("program");
            for right in [false, true] {
                for y in (-1..=layout.ch as i32).step_by(3) {
                    for x in (-9..=layout.cw as i32 + 8).step_by(5) {
                        let [u, v] = layout.physical(right, x, y);
                        let (h, c) = program.height_and_channels(u, v);
                        assert_eq!(h.to_bits(), program.height(u, v).to_bits());
                        let prior = program.channels(u, v);
                        assert_eq!(c.linear.map(f64::to_bits), prior.linear.map(f64::to_bits));
                        assert_eq!(c.roughness.to_bits(), prior.roughness.to_bits());
                        assert_eq!(c.ao.to_bits(), prior.ao.to_bits());
                    }
                }
            }
        }
    }

    #[test]
    fn atlas_edge_uv_and_mirrored_texel_inverse_are_exact() {
        let recipe = SurfaceRecipe::cloth_example();
        let [dx, dy] = recipe.texel_pitch_mm().expect("pitch");
        assert!((dx - 48.0 / 496.0).abs() < 1.0e-13);
        assert!((dy - dx).abs() < 1.0e-13);
        assert_eq!(recipe.atlas_uv(0.0, 0.0, SurfaceChart::Left).expect("L0"), [8.0 / 1024.0, 8.0 / 512.0]);
        assert_eq!(recipe.atlas_uv(48.0, 48.0, SurfaceChart::Left).expect("L1"), [504.0 / 1024.0, 504.0 / 512.0]);
        assert_eq!(recipe.atlas_uv(48.0, 48.0, SurfaceChart::Right).expect("R0"), [520.0 / 1024.0, 8.0 / 512.0]);
        assert_eq!(recipe.atlas_uv(96.0, 0.0, SurfaceChart::Right).expect("R1"), [1016.0 / 1024.0, 504.0 / 512.0]);
        assert!(recipe.atlas_uv(48.1, 3.0, SurfaceChart::Left).is_err());
        assert!(recipe.atlas_uv(47.9, 3.0, SurfaceChart::Right).is_err());
        assert!(recipe.atlas_uv(0.0, f64::NAN, SurfaceChart::Left).is_err());
        assert!(recipe.atlas_texel_mm(1024, 0).is_err());
        for (x, y, chart) in [
            (8, 8, SurfaceChart::Left),
            (460, 308, SurfaceChart::Left),
            (520, 503, SurfaceChart::Right),
            (994, 26, SurfaceChart::Right),
        ] {
            let [sx, sy] = recipe.atlas_texel_mm(x, y).expect("known texel");
            let [u, v] = recipe.atlas_uv(sx, sy, chart).expect("known UV");
            assert!((u * 1024.0 - (f64::from(x) + 0.5)).abs() < 1.0e-10);
            assert!((v * 512.0 - (f64::from(y) + 0.5)).abs() < 1.0e-10);
        }
    }

    #[test]
    fn warp_retake_uses_local_relief_both_charts_and_undo_restores_bytes() {
        let recipe = SurfaceRecipe::cloth_example();
        let (new, support) = recipe.change(split()).expect("valid warp retake");
        assert_eq!(support.layer_id, "repair-r3");
        assert!((support.x_min_mm - 47.25).abs() < 1.0e-13);
        assert!((support.x_max_mm - 48.75).abs() < 1.0e-13);
        assert!((support.y_min_mm - 23.625).abs() < 1.0e-13);
        assert!((support.y_max_mm - 25.875).abs() < 1.0e-13);
        // Scope is self-contained before baking: it crosses the two atlas
        // charts and does not include unrelated texels near the motif.
        for (x, y) in [(47.9, 24.375), (48.1, 24.375)] {
            let (px, py) = to_pixel(&recipe, x, y);
            assert!(support.contains_texel_for(&recipe, px, py));
        }
        let (test_x, test_y) = to_pixel(&recipe, 48.0, 5.0);
        assert!(!support.contains_texel_for(&recipe, test_x, test_y));

        let a = recipe.bake().expect("cloth A");
        let b = new.bake().expect("cloth B");
        let changed = within_support(&a, &b, &recipe, &support);
        assert!(changed.iter().all(|count| (32..800).contains(count)), "{changed:?}");
        eprintln!("cloth changed map texels per chart: {changed:?}");
        assert_eq!(a.base_rgba, b.base_rgba);
        let mut roughness_changed = [0, 0];
        for (i, (pa, pb)) in a.orm_rgba.chunks_exact(4).zip(b.orm_rgba.chunks_exact(4)).enumerate() {
            assert_eq!([pa[0], pa[2], pa[3]], [pb[0], pb[2], pb[3]]);
            if pa[1] != pb[1] {
                let x = (i % a.width as usize) as u32;
                let y = (i / a.width as usize) as u32;
                assert!(support.contains_texel_for(&recipe, x, y));
                roughness_changed[usize::from(x >= a.width / 2)] += 1;
            }
        }
        assert!(roughness_changed.iter().all(|count| *count > 10), "{roughness_changed:?}");
        eprintln!("cloth changed roughness texels per chart: {roughness_changed:?}");
        assert_ne!(a.normal_rgba, b.normal_rgba);

        let (restored, _) = new
            .change(SurfaceEdit::SetWarpFloat {
                layer_id: "repair-r3".into(),
                pattern: WarpFloatPattern::OverEight,
            })
            .expect("inverse local edit");
        assert_eq!(restored, recipe);
        assert_eq!(restored.bake().expect("rebuild restored cloth"), a);
    }

    #[test]
    fn orthogonal_profiles_expose_the_two_crossing_directions() {
        let original = SurfaceRecipe::cloth_example();
        let (edited, _) = original.change(split()).expect("fixture");
        let a = Program::from_recipe(&original).expect("program A");
        let b = Program::from_recipe(&edited).expect("program B");
        let mid_cross = (48.0, 24.375);
        let dx = 0.22;
        let long_up = a.height(mid_cross.0, mid_cross.1 + dx);
        let long_right = a.height(mid_cross.0 + dx, mid_cross.1);
        let split_up = b.height(mid_cross.0, mid_cross.1 + dx);
        let split_right = b.height(mid_cross.0 + dx, mid_cross.1);
        assert!(long_up - long_right > 0.07);
        assert!(split_right - split_up > 0.07);
        for y in [22.125, 22.875, 23.625, 25.875, 26.625, 27.375] {
            assert!((a.height(48.0, y) - b.height(48.0, y)).abs() < 1.0e-13);
        }
        // Pitch and alternating upper yarn are recovered from transverse
        // sections, not read back from layer flags.
        let y = 13.875;
        for i in (20..40).step_by(2) {
            let x = f64::from(i) * 0.75;
            assert!(a.height(x, y + 0.23) - a.height(x + 0.23, y) > 0.04);
            let next = x + 0.75;
            assert!(a.height(next + 0.23, y) - a.height(next, y + 0.23) > 0.04);
        }
    }


    #[test]
    fn atlas_normals_recover_both_physical_pitches_without_using_weave_parameters() {
        let recipe = SurfaceRecipe::cloth_example();
        let bake = recipe.bake().expect("unlit cloth maps");
        let [dx, dy] = recipe.texel_pitch_mm().expect("mesh-to-atlas pitch");
        fn recovered_period(samples: &[f64], texel_mm: f64) -> f64 {
            let mut best = (0.0_f64, 0.0_f64);
            for k in 110..=190 {
                let mm = f64::from(k) * 0.005;
                let rate = std::f64::consts::TAU * texel_mm / mm;
                let (re, im) = samples.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, value)| {
                    let (s, c) = (i as f64 * rate).sin_cos();
                    (re + c * value, im + s * value)
                });
                let response = re.mul_add(re, im * im);
                if response > best.0 {
                    best = (response, mm);
                }
            }
            assert!(best.0 > 10.0, "normal pattern must have a nonzero physical response");
            best.1
        }
        for x_offset in [0, 512] {
            let slope = |i, channel| {
                let n = (f64::from(bake.normal_rgba[i + channel]) - 127.5) / 127.5;
                let z = (f64::from(bake.normal_rgba[i + 2]) - 127.5) / 127.5;
                n / z
            };
            let along_x: Vec<_> = (x_offset + 101..x_offset + 398)
                .map(|x| (81..423).map(|y| slope(px(&bake, x, y), 0)).sum::<f64>() / 342.0)
                .collect();
            let along_y: Vec<_> = (81..423)
                .map(|y| (x_offset + 101..x_offset + 398).map(|x| slope(px(&bake, x, y), 1)).sum::<f64>() / 297.0)
                .collect();
            for measured in [recovered_period(&along_x, dx), recovered_period(&along_y, dy)] {
                assert!((measured - 0.75).abs() <= 0.025, "recovered {measured} mm");
            }
        }
    }


    #[test]
    fn horizontal_gutters_match_the_receiving_tangent_frame_and_true_y_edges_clamp() {
        let recipe = SurfaceRecipe::cloth_example();
        let bake = recipe.bake().expect("cloth");
        let layout = Layout::for_recipe(&recipe).expect("layout");
        for map in [&bake.base_rgba, &bake.normal_rgba, &bake.orm_rgba] {
            assert_eq!(map.len(), 1024 * 512 * 4);
            assert!(map.chunks_exact(4).all(|color| color[3] == 255));
            for y in (0..ATLAS_GUTTER).chain(bake.height - ATLAS_GUTTER..bake.height) {
                let iy = y.clamp(ATLAS_GUTTER, ATLAS_GUTTER + layout.ch - 1);
                let at = px(&bake, 0, y);
                let edge = px(&bake, 0, iy);
                let row = (bake.width * 4) as usize;
                assert_eq!(map[at..at + row], map[edge..edge + row]);
            }
        }
        let half = layout.aw / 2;
        let mut nonflat_v = 0usize;
        for y in 0..bake.height {
            let mirrored_y = bake.height - 1 - y;
            for i in 0..ATLAS_GUTTER {
                for (lx, rx) in [
                    (i, half + layout.cw + i),
                    (layout.cw + i, half + i),
                    (ATLAS_GUTTER + layout.cw + i, half + ATLAS_GUTTER + i),
                    (ATLAS_GUTTER + i, half + ATLAS_GUTTER + layout.cw + i),
                ] {
                    assert_eq!(layout.texel_mm(lx, y), layout.texel_mm(rx, mirrored_y));
                    let l = px(&bake, lx, y);
                    let r = px(&bake, rx, mirrored_y);
                    for map in [&bake.base_rgba, &bake.orm_rgba] {
                        assert_eq!(map[l..l + 4], map[r..r + 4]);
                    }
                    for component in [0, 2, 3] {
                        assert_eq!(bake.normal_rgba[l + component], bake.normal_rgba[r + component]);
                    }
                    let a = i16::from(bake.normal_rgba[l + 1]);
                    let b = i16::from(bake.normal_rgba[r + 1]);
                    assert_eq!(a + b, 255);
                    nonflat_v += usize::from((a - 128).abs() > 6);
                }
            }
        }
        assert!(nonflat_v > 100, "right-chart sign check must include sloped texels");
        assert!(bake.normal_rgba.chunks_exact(4).all(|n| n[2] > 127));
    }

    fn sample_bilinear(
        bake: &SurfaceBake,
        map: &[u8],
        [u, v]: [f64; 2],
        srgb: bool,
    ) -> [f64; 4] {
        let sx = u * f64::from(bake.width) - 0.5;
        let sy = v * f64::from(bake.height) - 0.5;
        let ix = sx.floor() as i32;
        let iy = sy.floor() as i32;
        let fx = sx - sx.floor();
        let fy = sy - sy.floor();
        let mut out = [0.0; 4];
        for (x, wx) in [(ix, 1.0 - fx), (ix + 1, fx)] {
            for (y, wy) in [(iy, 1.0 - fy), (iy + 1, fy)] {
                let x = x.clamp(0, bake.width as i32 - 1) as u32;
                let y = y.clamp(0, bake.height as i32 - 1) as u32;
                let i = px(bake, x, y);
                for (channel, value) in out.iter_mut().enumerate() {
                    let byte = map[i + channel];
                    let decoded = if srgb && channel < 3 {
                        srgb_to_linear(byte)
                    } else {
                        f64::from(byte) / 255.0
                    };
                    *value += decoded * wx * wy;
                }
            }
        }
        out
    }

    fn physical_normal(rgba: [f64; 4], right: bool) -> [f64; 3] {
        let xyz = [2.0 * rgba[0] - 1.0, (2.0 * rgba[1] - 1.0) * if right { -1.0 } else { 1.0 }, 2.0 * rgba[2] - 1.0];
        let norm = xyz.iter().map(|v| v * v).sum::<f64>().sqrt();
        xyz.map(|v| v / norm)
    }

    #[test]
    fn both_states_agree_when_filtered_at_the_exact_shared_physical_edges() {
        let cloth_a = SurfaceRecipe::cloth_example();
        let (cloth_b, _) = cloth_a.change(split()).expect("cloth retake");
        let ink_a = SurfaceRecipe::ink_glaze_example();
        let (ink_b, _) = ink_a
            .change(SurfaceEdit::SetInkDepositWidth { layer_id: "rim-stamp".into(), width_mm: 3.8 })
            .expect("ink retake");
        for (label, recipe, wraps) in [
            ("cloth A", cloth_a, true), ("cloth B", cloth_b, true),
            ("ink A", ink_a, false), ("ink B", ink_b, false),
        ] {
            let bake = recipe.bake().expect("fixture bake");
            let half = recipe.width_mm * 0.5;
            let mut angles = Vec::new();
            let mut color_max = 0.0_f64;
            let mut orm_max = 0.0_f64;
            for (left_x, right_x) in [(half, half), (0.0, recipe.width_mm)].into_iter().take(if wraps { 2 } else { 1 }) {
                for y_step in 0..=1951 {
                    let y = recipe.height_mm * f64::from(y_step) / 1951.0;
                    let left = recipe.atlas_uv(left_x, y, SurfaceChart::Left).expect("left edge");
                    let right = recipe.atlas_uv(right_x, y, SurfaceChart::Right).expect("right edge");
                    let nl = physical_normal(sample_bilinear(&bake, &bake.normal_rgba, left, false), false);
                    let nr = physical_normal(sample_bilinear(&bake, &bake.normal_rgba, right, false), true);
                    let dot = nl.into_iter().zip(nr).map(|(l, r)| l * r).sum::<f64>();
                    angles.push(dot.clamp(-1.0, 1.0).acos().to_degrees());
                    for (map, srgb, max) in [
                        (&bake.base_rgba, true, &mut color_max),
                        (&bake.orm_rgba, false, &mut orm_max),
                    ] {
                        let l = sample_bilinear(&bake, map, left, srgb);
                        let r = sample_bilinear(&bake, map, right, srgb);
                        for (a, b) in l.into_iter().zip(r) {
                            *max = max.max((a - b).abs());
                        }
                    }
                }
            }
            angles.sort_by(f64::total_cmp);
            let max_angle = angles[angles.len() - 1];
            let p95 = angles[(angles.len() - 1) * 95 / 100];
            eprintln!("{label}: edge normal max={max_angle:.6} deg p95={p95:.6} deg, linear base max={color_max:.3e}, ORM max={orm_max:.3e}");
            assert!(max_angle <= 1.0, "{label} angle {max_angle}");
            assert!(color_max <= 1.0e-10, "{label} linear base jump {color_max}");
            assert!(orm_max <= 1.0e-10, "{label} ORM jump {orm_max}");
        }
    }

    #[test]
    fn ceramic_grain_is_bounded_irregular_and_changes_only_relief() {
        let original = SurfaceRecipe::ink_glaze_example();
        let mut smooth = original.clone();
        let SurfaceLayer::GlazeGround { peel_mm, .. } = &mut smooth.layers[0] else {
            panic!("fixture ground missing");
        };
        *peel_mm = 0.0;
        let a = Program::from_recipe(&original).expect("peel");
        let b = Program::from_recipe(&smooth).expect("flat ground");
        let mut nonrepeating = 0;
        let mut detail = 0;
        for j in 0..39 {
            for i in 0..51 {
                let x = 4.0 + f64::from(i) * 0.161;
                let y = 5.0 + f64::from(j) * 0.137;
                let h = a.height(x, y) - b.height(x, y);
                assert!(h.abs() <= 0.009 + 1.0e-12);
                detail += usize::from(h.abs() > 0.003);
                nonrepeating += usize::from((h - a.height(x + 1.6, y) + b.height(x + 1.6, y)).abs() > 0.002);
                let a_channels = a.channels(x, y);
                let b_channels = b.channels(x, y);
                assert_eq!(a_channels.linear, b_channels.linear);
                assert_eq!(a_channels.roughness, b_channels.roughness);
                assert_eq!(a_channels.ao, b_channels.ao);
            }
        }
        assert!(detail > 100);
        assert!(nonrepeating > 400);
    }

    #[test]
    fn planar_clamp_does_not_wrap_an_ink_edit_to_the_opposite_edge() {
        let mut a = SurfaceRecipe::ink_glaze_example();
        let SurfaceLayer::GlazeGround { period_mm, .. } = &mut a.layers[0] else {
            panic!("fixture ground missing");
        };
        *period_mm = 1.57; // Planar grain need not repeat across opposite edges.
        let SurfaceLayer::InkDeposit { center_x_mm, .. } = &mut a.layers[2] else {
            panic!("fixture ink missing");
        };
        *center_x_mm = 1.0;
        let (b, support) = a
            .change(SurfaceEdit::SetInkDepositWidth { layer_id: "rim-stamp".into(), width_mm: 3.8 })
            .expect("planar bake supports clipping at the true edge");
        let old = a.bake().expect("left-edge ink A");
        let new = b.bake().expect("left-edge ink B");
        let changed = within_support(&old, &new, &a, &support);
        assert!(changed[0] > 100);
        assert_eq!(changed[1], 0);
        let y = 251;
        let (left_edge, right_edge) = (ATLAS_GUTTER, a.atlas_width - ATLAS_GUTTER - 1);
        for edge in [(0, left_edge), (a.atlas_width - 1, right_edge)] {
            assert_eq!(a.atlas_texel_mm(edge.0, y), a.atlas_texel_mm(edge.1, y));
        }
        assert!(support.contains_texel_for(&a, 0, y));
        assert!(!support.contains_texel_for(&a, a.atlas_width - 1, y));
    }

    #[test]
    fn named_float_moves_to_either_chart_and_wraps_at_the_object_seam() {
        let mut recipe = SurfaceRecipe::cloth_example();
        for x in [0.0, 47.25, 48.75] {
            let SurfaceLayer::WarpFloat { warp_x_mm, .. } = &mut recipe.layers[3] else {
                panic!("missing test float");
            };
            *warp_x_mm = x;
            let old = Program::from_recipe(&recipe).expect("source positioned");
            let (changed, support) = recipe.change(split()).expect("scoped retake repositioned");
            let new = Program::from_recipe(&changed).expect("retake positioned");
            assert!((old.height(x + 0.2, 24.375) - new.height(x + 0.2, 24.375)).abs() > 0.04);
            let before_x = (x - 0.22).rem_euclid(96.0);
            let after_x = (x + 0.22).rem_euclid(96.0);
            for center in [before_x, after_x] {
                let (tx, ty) = to_pixel(&recipe, center, 24.375);
                assert!(support.contains_texel_for(&recipe, tx, ty));
            }
        }
        let a = Program::from_recipe(&recipe).expect("continuous source");
        for y in [3.52, 4.28, 18.22, 24.82, 40.96] {
            for x in [-0.17, -0.021, 0.04, 0.37] {
                assert!((a.height(x, y) - a.height(x + 96.0, y)).abs() < 1.0e-11);
                assert_eq!(a.channels(x, y).linear, a.channels(x + 96.0, y).linear);
            }
        }
    }

    #[test]
    fn independent_glaze_fixture_retake_changes_deposit_not_gloss_or_ao() {
        let recipe = SurfaceRecipe::ink_glaze_example();
        let a = recipe.bake().expect("ink A");
        let (changed, support) = recipe
            .change(SurfaceEdit::SetInkDepositWidth { layer_id: "rim-stamp".into(), width_mm: 3.8 })
            .expect("ink width retake");
        let b = changed.bake().expect("ink B");
        let changed_texels = within_support(&a, &b, &recipe, &support);
        assert!(changed_texels.iter().all(|count| *count >= 50));
        eprintln!("ink changed map texels per chart: {changed_texels:?}");
        assert_ne!(a.base_rgba, b.base_rgba);
        assert_ne!(a.normal_rgba, b.normal_rgba);
        assert_ne!(a.orm_rgba, b.orm_rgba);
        let red = |image: &SurfaceBake, x, y| {
            let (ix, iy) = to_pixel(&recipe, x, y);
            let i = px(image, ix, iy);
            image.base_rgba[i] > image.base_rgba[i + 1].saturating_add(55)
        };
        assert!(red(&a, 45.7, 25.0));
        assert!(!red(&b, 45.7, 25.0));
        assert!(red(&b, 50.0, 25.0));
        let (x0, y0) = to_pixel(&recipe, 24.0, 16.0);
        let i = px(&a, x0, y0);
        assert_eq!(a.base_rgba[i..i + 4], [66, 99, 111, 255]);
        assert_eq!(a.orm_rgba[i..i + 4], [219, 120, 0, 255]);
        assert_eq!(a.orm_rgba[i..i + 4], b.orm_rgba[i..i + 4]);
        let (gx, gy) = to_pixel(&recipe, 54.3, 20.0);
        let gl = px(&a, gx, gy);
        assert!(a.orm_rgba[gl + 1] < 62);
        assert_eq!(a.base_rgba[gl..gl + 4], [199, 175, 141, 255]);
        assert_eq!(a.orm_rgba[gl..gl + 4], b.orm_rgba[gl..gl + 4]);
    }

    #[test]
    fn serde_manifest_is_editable_unambiguous_and_version_checked() {
        let mut source = SurfaceRecipe::cloth_example();
        let SurfaceLayer::Weave { warp_crown_mm, .. } = &mut source.layers[0] else {
            panic!("wrong test recipe");
        };
        *warp_crown_mm = 0.086_129_746_733_648_51;
        let wire = serde_json::to_string_pretty(&source).expect("serialize recipe");
        let rebuilt: SurfaceRecipe = serde_json::from_str(&wire).expect("deserialize recipe");
        assert_eq!(source, rebuilt);
        assert!(rebuilt.validate().is_ok());
        let mut unknown = serde_json::to_value(&rebuilt).expect("serialize verify");
        unknown["layers"][0]["unknown_parameter"] = serde_json::Value::Bool(true);
        assert!(serde_json::from_value::<SurfaceRecipe>(unknown).is_err());
        let mut extra_draft_key = serde_json::to_value(&rebuilt).expect("serialize draft verify");
        extra_draft_key["layers"][0]["draft"]["step"] = serde_json::Value::from(2);
        assert!(serde_json::from_value::<SurfaceRecipe>(extra_draft_key).is_err());
        let mut wrong_version = serde_json::to_value(&rebuilt).expect("serialize version");
        wrong_version["version"] = serde_json::Value::from(900);
        let wrong_version: SurfaceRecipe = serde_json::from_value(wrong_version).expect("parse before validation");
        assert!(wrong_version.validate().is_err());
        let order = serde_json::to_string(&split()).expect("serialize edit");
        assert_eq!(serde_json::from_str::<SurfaceEdit>(&order).expect("deserialize edit"), split());
        assert!(serde_json::from_value::<SurfaceEdit>(serde_json::json!({
            "kind":"set_warp_float","layer_id":"repair-r3","pattern":"split_three_two_three","bypass":true
        })).is_err());
    }

    #[test]
    fn bad_allocation_period_duplicate_and_retake_inputs_fail_closed() {
        let source = SurfaceRecipe::cloth_example();
        assert!(source.change(SurfaceEdit::SetWarpFloat {
            layer_id: "repair-r3".into(),
            pattern: WarpFloatPattern::OverEight
        }).is_err());
        assert!(source.change(SurfaceEdit::SetInkDepositWidth { layer_id: "repair-r3".into(), width_mm: 4.0 }).is_err());
        assert!(source.change(SurfaceEdit::SetWarpFloat { layer_id: "not-present".into(), pattern: WarpFloatPattern::SplitThreeTwoThree }).is_err());
        let ink = SurfaceRecipe::ink_glaze_example();
        for width_mm in [f64::NAN, f64::INFINITY, 0.2, 98.0, 10.0] {
            assert!(ink.change(SurfaceEdit::SetInkDepositWidth { layer_id: "rim-stamp".into(), width_mm }).is_err());
        }
        let mut broken = source.clone();
        broken.atlas_width = 1 << 30;
        assert!(broken.bake().is_err());
        broken = source.clone();
        broken.width_mm = 95.5;
        assert!(broken.validate().is_err());
        broken = source.clone();
        broken.layers.push(broken.layers[3].clone());
        assert!(broken.validate().is_err());
        broken = source.clone();
        let SurfaceLayer::WarpFloat { id, .. } = &mut broken.layers[3] else {
            panic!("no repair");
        };
        *id = "../outside".into();
        assert!(broken.validate().is_err());
        broken = source.clone();
        let SurfaceLayer::WarpFloat { warp_x_mm, .. } = &mut broken.layers[3] else {
            panic!("no repair");
        };
        *warp_x_mm = 96.0 - 1.0e-12;
        assert!(broken.bake().is_err(), "rounded final index must not reach past the periodic grid");
        broken = source.clone();
        let SurfaceLayer::Weave { draft, .. } = &mut broken.layers[0] else {
            panic!("no weave");
        };
        *draft = WeaveDraft::Twill { period: 4, over: 2, step: -1 };
        assert!(broken.validate().is_ok(), "a different authorable structure");
        *match &mut broken.layers[0] { SurfaceLayer::Weave { draft, .. } => draft, _ => panic!("no weave") }
            = WeaveDraft::Twill { period: 3, over: 2, step: 1 };
        assert!(broken.validate().is_err(), "invalid repeat at the object seam");
    }
}
