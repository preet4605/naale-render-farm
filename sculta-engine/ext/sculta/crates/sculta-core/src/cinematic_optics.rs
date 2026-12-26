//! Editable schema for the opt-in native raster optics pass. Artist coordinates are Z-up, metres.
use sculta_render::raster::optics::{
    DofOpts, FogOpts, IndirectOpts, LightOpts, OpticsOptions, RimOpts, ScatterOpts, WaterOpts,
};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CinematicOptics {
    version: u8,
    #[serde(skip)]
    shadow_edge: Option<usize>,
    sun: Option<Sun>,
    indirect: Option<Indirect>,
    scatter: Option<Scatter>,
    rim: Option<Rim>,
    water: Option<Water>,
    fog: Option<Fog>,
    dof: Option<Dof>,
    emissive_bloom: Option<Bloom>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Indirect {
    sources: Vec<String>,
    strength: f32,
    samples: u32,
    distance: f32,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sun {
    radius_deg: f32,
    samples: u32,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Scatter {
    material: String,
    strength: f32,
    thickness: f32,
    color: [f32; 3],
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rim {
    material: String,
    strength: f32,
    power: f32,
    color: [f32; 3],
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Water {
    material: String,
    receiver: Option<String>,
    reflection: f32,
    caustics: f32,
    wavelength: f32,
    amplitude: f32,
    #[serde(default)]
    phase: f32,
    #[serde(default)]
    phase_speed: f32,
    ior: f32,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fog {
    min: [f32; 3],
    max: [f32; 3],
    density: f32,
    albedo: [f32; 3],
    g: f32,
    steps: u32,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Dof {
    focus_m: f32,
    fstop: f32,
    max_radius_px: f32,
    #[serde(default)]
    blades: u32,
}
impl Dof {
    fn lens(&self) -> DofOpts { DofOpts {focus_m:self.focus_m,fstop:self.fstop,max_radius_px:self.max_radius_px,blades:self.blades} }
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bloom {
    strength: f32,
    threshold: f32,
}

fn bounded(name: &str, x: f32, min: f32, max: f32) -> Result<(), String> {
    if x.is_finite() && (min..=max).contains(&x) {
        Ok(())
    } else {
        Err(format!(
            "E_OPTICS_RANGE: {name} must be finite in [{min}, {max}]"
        ))
    }
}
fn color_ok(name: &str, a: [f32; 3]) -> Result<(), String> {
    for x in a {
        bounded(name, x, 0., 1.)?;
    }
    Ok(())
}
fn selector_ok(s: &str) -> Result<(), String> {
    if s.is_empty() || s.len() > 255 || s.trim() != s || s.chars().any(char::is_control) {
        Err("E_OPTICS_SELECTOR: use a nonempty part/material selector up to 255 bytes".into())
    } else {
        Ok(())
    }
}
/// Multiple evaluated materials may have the same label; ambiguous overrides must not
/// change the wrong geometry. Ignore empty groups with no rendered triangles.
fn select(s: &str, names: &[(String, String)], used: &[bool]) -> Result<usize, String> {
    let mut found = None;
    for (i, (p, m)) in names
        .iter()
        .enumerate()
        .filter(|(i, _)| used.get(*i) == Some(&true))
    {
        let matches = if let Some((part, mat)) = s.rsplit_once('/') {
            p == part && m == mat
        } else {
            p == s || m == s
        };
        if matches && found.replace(i).is_some() {
            return Err(format!(
                "E_OPTICS_SELECTOR: '{s}' is ambiguous; use part/material"
            ));
        }
    }
    found.ok_or_else(|| format!("E_OPTICS_SELECTOR: '{s}' does not match a rendered material"))
}
impl CinematicOptics {
    pub const MAX_JSON_BYTES: usize = 64 * 1024;
    /// Parse, reject unknown settings, and validate bounded controls before geometry allocation.
    pub fn from_json(data: &[u8]) -> Result<Self, String> {
        if data.len() > Self::MAX_JSON_BYTES {
            return Err("E_OPTICS_SIZE: sidecar exceeds 64 KiB".into());
        }
        let value: Self =
            serde_json::from_slice(data).map_err(|e| format!("E_OPTICS_JSON: {e}"))?;
        value.validate()?;
        Ok(value)
    }
    fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err("E_OPTICS_VERSION: expected version 1".into());
        }
        if let Some(x) = &self.indirect {
            if !(1..=4).contains(&x.sources.len()) {
                return Err("E_OPTICS_INDIRECT: select 1..=4 diffuse source materials".into());
            }
            for (i, source) in x.sources.iter().enumerate() {
                selector_ok(source)?;
                if x.sources[..i].contains(source) {
                    return Err("E_OPTICS_INDIRECT: duplicate source selector".into());
                }
            }
            IndirectOpts {
                source_material_ids: (0..x.sources.len()).collect(),
                strength: x.strength, samples: x.samples, distance: x.distance,
            }.validate()?;
        }
        if let Some(x) = &self.sun {
            bounded("sun.radius_deg", x.radius_deg, 0., 30.)?;
            if !(4..=64).contains(&x.samples) {
                return Err("E_OPTICS_RANGE: sun.samples must be 4..=64".into());
            }
        }
        if let Some(x) = &self.scatter {
            selector_ok(&x.material)?;
            bounded("scatter.strength", x.strength, 0., 4.)?;
            bounded("scatter.thickness", x.thickness, 0.000001, 100.)?;
            color_ok("scatter.color", x.color)?;
        }
        if let Some(x) = &self.rim {
            selector_ok(&x.material)?;
            bounded("rim.strength", x.strength, 0., 4.)?;
            bounded("rim.power", x.power, 0.25, 16.)?;
            color_ok("rim.color", x.color)?;
        }
        if let Some(x) = &self.water {
            selector_ok(&x.material)?;
            if let Some(r) = &x.receiver {
                selector_ok(r)?;
            }
            if x.caustics > 0. && x.receiver.is_none() {
                return Err(
                    "E_OPTICS_WATER: positive caustics requires a submerged receiver".into(),
                );
            }
            bounded("water.reflection", x.reflection, 0., 1.)?;
            bounded("water.caustics", x.caustics, 0., 8.)?;
            bounded("water.wavelength", x.wavelength, 0.02, 512.)?;
            bounded("water.amplitude", x.amplitude, 0., x.wavelength * 0.22)?;
            bounded("water.phase", x.phase, -32768., 32768.)?;
            bounded("water.phase_speed", x.phase_speed, -100., 100.)?;
            bounded("water.ior", x.ior, 1., 2.5)?;
        }
        if let Some(x) = &self.fog {
            for i in 0..3 {
                bounded("fog.min", x.min[i], -1e6, 1e6)?;
                bounded("fog.max", x.max[i], -1e6, 1e6)?;
                if x.max[i] <= x.min[i] {
                    return Err("E_OPTICS_FOG: max must exceed min on each axis".into());
                }
            }
            bounded("fog.density", x.density, 0., 128.)?;
            color_ok("fog.albedo", x.albedo)?;
            bounded("fog.g", x.g, -0.95, 0.95)?;
            if !(1..=128).contains(&x.steps) {
                return Err("E_OPTICS_RANGE: fog.steps must be 1..=128".into());
            }
        }
        if let Some(x) = &self.dof { x.lens().validate().map_err(str::to_owned)?; }
        if let Some(x) = &self.emissive_bloom {
            bounded("emissive_bloom.strength", x.strength, 0., 8.)?;
            bounded("emissive_bloom.threshold", x.threshold, 0., 10000.)?;
        }
        Ok(())
    }
    pub(crate) fn resolve(
        &self,
        names: &[(String, String)],
        used: &[bool],
        t: f64,
    ) -> Result<OpticsOptions, String> {
        let pick = |s: &str| select(s, names, used);
        let indirect = self.indirect.as_ref().map(|x| {
            let opts = IndirectOpts {
                source_material_ids: x.sources.iter().map(|s| pick(s)).collect::<Result<Vec<_>,_>>()?,
                strength: x.strength, samples: x.samples, distance: x.distance,
            };
            opts.validate()?;
            Ok::<_,String>(opts)
        }).transpose()?;
        let scatter = self
            .scatter
            .as_ref()
            .map(|x| {
                Ok::<_, String>(ScatterOpts {
                    material_id: pick(&x.material)?,
                    strength: x.strength,
                    thickness: x.thickness,
                    color: x.color,
                })
            })
            .transpose()?;
        let rim = self
            .rim
            .as_ref()
            .map(|x| {
                Ok::<_, String>(RimOpts {
                    material_id: pick(&x.material)?,
                    strength: x.strength,
                    power: x.power,
                    color: x.color,
                })
            })
            .transpose()?;
        let (radius, samples) = self
            .sun
            .as_ref()
            .map_or((0., 16), |x| (x.radius_deg, x.samples));
        let light = if radius > 0. || scatter.is_some() || rim.is_some() {
            Some(LightOpts {
                sun_radius_deg: radius,
                sun_samples: samples,
                scatter,
                rim,
            })
        } else {
            None
        };
        let water = self
            .water
            .as_ref()
            .map(|x| {
                let mat = pick(&x.material)?;
                let rec = x.receiver.as_ref().map(|s| pick(s)).transpose()?;
                if rec == Some(mat) {
                    return Err("E_OPTICS_WATER: receiver cannot be water itself".into());
                }
                // The second wave runs at -1.17 times the first: its joint period
                // is 100 turns, not one. Never reset it at the first wave's seam.
                let raw = f64::from(x.phase) + t * f64::from(x.phase_speed);
                let phase = if raw.abs() <= 32_768.0 {
                    raw as f32
                } else {
                    (raw % (std::f64::consts::TAU * 100.0)) as f32
                };
                Ok::<_, String>(WaterOpts {
                    material_id: mat,
                    receiver_material_id: rec,
                    reflection: x.reflection,
                    caustics: x.caustics,
                    wavelength: x.wavelength,
                    amplitude: x.amplitude,
                    phase,
                    ior: x.ior,
                })
            })
            .transpose()?;
        let fog = self.fog.as_ref().map(|x| FogOpts {
            min: [x.min[0], x.min[2], -x.max[1]],
            max: [x.max[0], x.max[2], -x.min[1]],
            density: x.density,
            albedo: x.albedo,
            g: x.g,
            steps: x.steps,
        });
        let bloom = self
            .emissive_bloom
            .as_ref()
            .map(|x| (x.strength, x.threshold));
        Ok(OpticsOptions {
            shadow_edge: self.shadow_edge,
            light,
            indirect,
            water,
            fog,
            emissive_bloom: bloom,
            dof: self.dof.as_ref().map(Dof::lens),
        })
    }
}
impl CinematicOptics {
    /// Explicit preview policy only. The authored sidecar is never overwritten.
    pub fn apply_quality_tier(&mut self, plan: crate::render_quality::Plan) -> serde_json::Value {
        use crate::render_quality::QualityTier::*;
        let tier=plan.tier;
        self.shadow_edge=Some(match tier {Mobile=>256,Balanced=>512,Cinematic=>1024});
        if let Some(s)=&mut self.sun {
            if tier==Mobile {s.radius_deg=0.;}
            let max=match tier {Mobile=>4,Balanced=>8,Cinematic=>16};
            s.samples=s.samples.min(max);
        }
        if let Some(w)=&mut self.water {
            if tier==Mobile {w.reflection=0.;w.caustics=0.;}
        }
        if let Some(f)=&mut self.fog {
            f.steps=f.steps.min(match tier {Mobile=>6,Balanced=>12,Cinematic=>24});
        }
        if let Some(x)=&mut self.indirect {
            x.samples=x.samples.min(match tier {Mobile=>4,Balanced=>8,Cinematic=>16});
            // At a large requested size choose the highest bounded supported cache size.
            while x.samples>4 && plan.subsamples.saturating_mul(x.samples as usize)>40_000_000 {
                x.samples/=2;
            }
        }
        if let Some(d)=&mut self.dof {
            d.max_radius_px=d.max_radius_px.min(match tier {Mobile=>3.,Balanced=>8.,Cinematic=>16.});
        }
        serde_json::json!({
            "shadow_map_edge":self.shadow_edge,
            "point_shadow_map_edge":self.shadow_edge.map(|n|n/2),
            "dof_radius_px":self.dof.as_ref().map(|s|s.max_radius_px),
            "sun_samples":self.sun.as_ref().map(|s|s.samples),
            "sun_radius_deg":self.sun.as_ref().map(|s|s.radius_deg),
            "indirect_samples":self.indirect.as_ref().map(|s|s.samples),
            "fog_steps":self.fog.as_ref().map(|s|s.steps),
            "water_reflection":self.water.as_ref().map(|s|s.reflection),
            "water_caustics":self.water.as_ref().map(|s|s.caustics),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_controls_are_errors() {
        for json in [
            r#"{"version":2}"#,
            r#"{"version":1,"foggy":4}"#,
            r#"{"version":1,"sun":{"radius_deg":400,"samples":6}}"#,
            r#"{"version":1,"sun":{"radius_deg":3,"samples":128}}"#,
            r#"{"version":1,"fog":{"min":[1,0,0],"max":[0,1,1],"albedo":[1,1,1],"density":1,"g":0,"steps":8}}"#,
            r#"{"version":1,"emissive_bloom":{"strength":0.4,"threshold":-1}}"#,
        ] {
            assert!(
                CinematicOptics::from_json(json.as_bytes()).is_err(),
                "{json}"
            );
        }
        assert!(CinematicOptics::from_json(br#"{"version":1}"#).is_ok());
    }
    #[test]
    fn selectors_only_address_visible_unique_groups() {
        let names = vec![
            ("Tag".into(), "Clay".into()),
            ("B".into(), "Clay".into()),
            ("Tag".into(), "Unused".into()),
        ];
        assert_eq!(select("Tag", &names, &[true, true, false]).unwrap(), 0);
        assert_eq!(select("B/Clay", &names, &[true, true, false]).unwrap(), 1);
        assert!(select("Clay", &names, &[true, true, false]).is_err());
        assert!(select("Unused", &names, &[true, true, false]).is_err());
    }
    #[test]
    fn a_one_turn_animation_does_not_reset_the_second_wave() {
        let data=br#"{"version":1,"water":{"material":"pool","reflection":1,"caustics":0,"wavelength":1,"amplitude":0.05,"phase":6.0,"phase_speed":1,"ior":1.333}}"#;
        let spec = CinematicOptics::from_json(data).unwrap();
        let names = [("pool".into(), "surface".into())];
        assert_eq!(
            spec.resolve(&names, &[true], 0.5)
                .unwrap()
                .water
                .unwrap()
                .phase,
            6.5
        );
        let long = spec
            .resolve(&names, &[true], 86400.)
            .unwrap()
            .water
            .unwrap()
            .phase;
        assert!((long as f64 - 86406.0 % (std::f64::consts::TAU * 100.)).abs() < 0.0001);
    }
}
