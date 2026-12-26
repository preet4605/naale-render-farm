//! Closed, explicitly metre-based input contract for the first modular kit.

use serde_json::{json, Map, Value};
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub(super) const RECIPE_LIMIT: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Gate {
    pub(super) wall_width: f64,
    pub(super) wall_height: f64,
    pub(super) depth: f64,
    pub(super) opening_width: f64,
    pub(super) spring: f64,
    pub(super) rise: f64,
    pub(super) trim_width: f64,
    pub(super) segments: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Surface {
    Plain,
    Masonry,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spec {
    pub(super) gate: Gate,
    pub(super) crest_shift: f64,
    pub(super) surface: Surface,
}

fn object<'a>(
    value: &'a Value,
    label: &str,
    required: &[&str],
    optional: &[&str],
) -> Result<&'a Map<String, Value>, String> {
    let obj = value.as_object().ok_or_else(|| format!("{label} must be an object"))?;
    for field in obj.keys() {
        if !required.contains(&field.as_str()) && !optional.contains(&field.as_str()) {
            return Err(format!("{label}: unknown field {field}"));
        }
    }
    for field in required {
        if !obj.contains_key(*field) {
            return Err(format!("{label}: missing field {field}"));
        }
    }
    Ok(obj)
}

fn dim(obj: &Map<String, Value>, key: &str, min: f64, max: f64) -> Result<f64, String> {
    let v = obj[key].as_f64().ok_or_else(|| format!("{key} must be a number in metres"))?;
    if !v.is_finite() || v < min || v > max {
        return Err(format!("{key} must be in {min}..={max} metres"));
    }
    // Normalize the only two f64 representations that are numerically equal but print differently.
    Ok(if v == 0.0 { 0.0 } else { v })
}

impl Spec {
    pub(super) fn read(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("recipe must be a regular file".into());
        }
        let mut raw = Vec::new();
        file.take((RECIPE_LIMIT + 1) as u64)
            .read_to_end(&mut raw)
            .map_err(|e| format!("read {}: {e}", path.display()))?;
        Self::parse(&raw)
    }

    pub(super) fn parse(raw: &[u8]) -> Result<Self, String> {
        if raw.len() > RECIPE_LIMIT {
            return Err(format!("recipe exceeds {RECIPE_LIMIT} bytes"));
        }
        let v: Value = serde_json::from_slice(raw).map_err(|e| format!("recipe JSON: {e}"))?;
        let obj = object(&v, "recipe", &["schema_version", "gate", "crest_shift"], &["surface"])?;
        if obj["schema_version"].as_u64() != Some(1) {
            return Err("schema_version must be 1".into());
        }
        let surface = match obj.get("surface") {
            None => Surface::Plain,
            Some(Value::String(name)) if name == "plain" => Surface::Plain,
            Some(Value::String(name)) if name == "masonry" => Surface::Masonry,
            Some(_) => return Err("surface must be \"plain\" or \"masonry\"".into()),
        };
        let g = object(
            &obj["gate"],
            "gate",
            &["wall_width", "wall_height", "depth", "opening_width", "spring", "rise", "trim_width", "segments"],
            &[],
        )?;
        let segments = g["segments"]
            .as_u64()
            .filter(|n| (8..=48).contains(n) && n % 2 == 0)
            .ok_or("segments must be an even integer in 8..=48")? as usize;
        let gate = Gate {
            wall_width: dim(g, "wall_width", 3.0, 10.0)?,
            wall_height: dim(g, "wall_height", 2.7, 7.0)?,
            depth: dim(g, "depth", 0.35, 3.0)?,
            opening_width: dim(g, "opening_width", 0.85, 6.0)?,
            spring: dim(g, "spring", 1.6, 4.0)?,
            rise: dim(g, "rise", 0.45, 2.3)?,
            trim_width: dim(g, "trim_width", 0.08, 0.32)?,
            segments,
        };
        if gate.wall_width * 0.5 - gate.opening_width * 0.5 < gate.trim_width + 0.30 {
            return Err("opening and trim leave less than 0.30 m of wall on each side".into());
        }
        if gate.wall_height - (gate.spring + gate.rise) < gate.trim_width + 0.22 {
            return Err("opening and trim leave insufficient room for the attached crest and cap".into());
        }
        let crest_shift = dim(obj, "crest_shift", -0.40, 0.40)?;
        if crest_shift.abs() + 0.20 >= gate.opening_width * 0.5 {
            return Err("crest attachment is outside its supported crown band".into());
        }
        Ok(Self { gate, crest_shift, surface })
    }

    pub(super) fn canonical(self) -> Vec<u8> {
        let g = self.gate;
        let mut value = json!({
            "schema_version": 1,
            "crest_shift": self.crest_shift,
            "gate": {
                "wall_width": g.wall_width, "wall_height": g.wall_height, "depth": g.depth,
                "opening_width": g.opening_width, "spring": g.spring, "rise": g.rise,
                "trim_width": g.trim_width, "segments": g.segments
            }
        });
        // Omit the default so existing canonical recipes and kit IDs stay unchanged.
        match self.surface {
            Surface::Plain => {}
            Surface::Masonry => value["surface"] = json!("masonry"),
        }
        let mut raw = serde_json::to_vec_pretty(&value)
            .expect("serialize validated kit recipe");
        raw.push(b'\n');
        raw
    }

    /// Changes to the full room/set belong to a new build, not this intentionally narrow revision operation.
    pub(super) fn check_revision_from(self, mut old: Self) -> Result<(), String> {
        let previous = old;
        old.gate.opening_width = self.gate.opening_width;
        old.crest_shift = self.crest_shift;
        if old != self {
            return Err("revise supports only gate.opening_width and crest_shift; use build for a new kit".into());
        }
        if previous == self {
            return Err("revision is identical to previous recipe".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(width: f64, shift: f64) -> Vec<u8> {
        format!(r#"{{"schema_version":1,"crest_shift":{shift},"gate":{{"wall_width":4.8,"wall_height":3.65,"depth":0.8,"opening_width":{width},"spring":1.95,"rise":1.2,"trim_width":0.18,"segments":20}}}}"#).into_bytes()
    }

    fn recipe_with_surface(width: f64, shift: f64, value: &str) -> Vec<u8> {
        let mut raw = recipe(width, shift);
        assert_eq!(raw.pop(), Some(b'}'));
        raw.extend_from_slice(b",\"surface\":");
        raw.extend_from_slice(value.as_bytes());
        raw.push(b'}');
        raw
    }

    #[test]
    fn omitted_and_explicit_plain_keep_legacy_canonical_bytes() {
        let expected = br#"{
  "crest_shift": 0.0,
  "gate": {
    "depth": 0.8,
    "opening_width": 2.4,
    "rise": 1.2,
    "segments": 20,
    "spring": 1.95,
    "trim_width": 0.18,
    "wall_height": 3.65,
    "wall_width": 4.8
  },
  "schema_version": 1
}
"#;
        let omitted = Spec::parse(&recipe(2.4, 0.0)).expect("legacy recipe");
        let explicit = Spec::parse(&recipe_with_surface(2.4, 0.0, r#""plain""#))
            .expect("plain recipe");
        assert_eq!(omitted.surface, Surface::Plain);
        assert_eq!(explicit, omitted);
        assert_eq!(omitted.canonical().as_slice(), expected);
        assert_eq!(explicit.canonical().as_slice(), expected);
    }

    #[test]
    fn masonry_roundtrips_but_surface_cannot_change_in_revise() {
        let plain = Spec::parse(&recipe(2.4, 0.0)).expect("legacy recipe");
        let masonry = Spec::parse(&recipe_with_surface(2.4, 0.0, r#""masonry""#))
            .expect("masonry recipe");
        let revised = Spec::parse(&recipe_with_surface(2.88, 0.14, r#""masonry""#))
            .expect("revised masonry recipe");
        let canonical = masonry.canonical();
        let value: Value = serde_json::from_slice(&canonical).expect("canonical JSON");
        assert_eq!(value["surface"], "masonry");
        assert_eq!(masonry.surface, Surface::Masonry);
        assert_eq!(Spec::parse(&canonical).expect("reopened recipe"), masonry);
        assert!(revised.check_revision_from(masonry).is_ok());
        for (after, before) in [(masonry, plain), (plain, masonry), (revised, plain)] {
            assert_eq!(
                after.check_revision_from(before).unwrap_err(),
                "revise supports only gate.opening_width and crest_shift; use build for a new kit"
            );
        }
    }

    #[test]
    fn surface_requires_an_exact_top_level_enum_value() {
        for invalid in [r#""stone""#, r#""Masonry""#, "null", "true", "1", "[]", "{}"] {
            assert_eq!(
                Spec::parse(&recipe_with_surface(2.4, 0.0, invalid)).unwrap_err(),
                "surface must be \"plain\" or \"masonry\"",
                "{invalid}"
            );
        }
        let nested = String::from_utf8(recipe(2.4, 0.0))
            .expect("recipe is UTF-8")
            .replace("\"gate\":{", "\"gate\":{\"surface\":\"masonry\",");
        assert_eq!(
            Spec::parse(nested.as_bytes()).unwrap_err(),
            "gate: unknown field surface"
        );
    }

    #[test]
    fn typed_validated_revisions_are_roundtrippable() {
        let a = Spec::parse(&recipe(2.4, -0.0)).unwrap();
        let b = Spec::parse(&recipe(2.88, 0.14)).unwrap();
        assert_eq!(a, Spec::parse(&a.canonical()).unwrap());
        assert_eq!(a.crest_shift.to_bits(), 0);
        assert!(b.check_revision_from(a).is_ok());
        assert!(a.check_revision_from(a).is_err());
        let mut other = b;
        other.gate.depth += 0.1;
        assert!(other.check_revision_from(a).is_err());
    }

    #[test]
    fn guard_geometry_and_request_scope() {
        assert!(Spec::parse(&recipe(4.8, 0.0)).is_err());
        assert!(Spec::parse(&recipe(2.4, 0.41)).is_err());
        assert!(Spec::parse(&vec![b' '; RECIPE_LIMIT + 1]).is_err());
        let raw = String::from_utf8(recipe(2.4, 0.0)).unwrap().replace(
            "\"segments\":20",
            "\"segments\":21,\"unsupported_behavior\":true"
        );
        assert!(Spec::parse(raw.as_bytes()).is_err());
    }
}
