mod effects;
#[allow(dead_code)]
mod m;

use effects::{cam_basis, parse_params, render_effect, CamRow, EFFECTS};
use m::v;
use std::io::{self, BufWriter, Write};

fn load_camera(path: &str) -> Result<Vec<CamRow>, String> {
    let txt = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read camera table '{path}': {e}"))?;
    let mut rows = Vec::new();
    for (idx, line) in txt.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 9 {
            return Err(format!(
                "camera line {}: expected 9 columns, got {}",
                idx + 1,
                parts.len()
            ));
        }
        let mut p = [0.0f32; 9];
        for i in 0..9 {
            p[i] = parts[i].parse::<f32>().map_err(|_| {
                format!(
                    "camera line {}: invalid float '{}' in column {}",
                    idx + 1,
                    parts[i],
                    i + 1
                )
            })?;
            if !p[i].is_finite() {
                return Err(format!("camera line {}: non-finite value in column {}", idx + 1, i + 1));
            }
        }
        rows.push(CamRow {
            frame: p[0] as i32,
            eye: v(p[1], p[2], p[3]),
            tgt: v(p[4], p[5], p[6]),
            fov: p[7],
            roll: p[8],
        });
    }
    if rows.is_empty() {
        return Err(format!("camera table '{path}' contains no frames"));
    }
    Ok(rows)
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 8 {
        return Err(format!(
            "usage: ep02fx <effect> <start> <end_inclusive> <width> <height> <camera.txt> <params.txt>\n\
             effects: {}",
            EFFECTS.join(", ")
        ));
    }
    let effect = args[1].as_str();
    if !EFFECTS.contains(&effect) {
        return Err(format!(
            "unknown effect '{effect}'. expected one of: {}",
            EFFECTS.join(", ")
        ));
    }
    let start: f64 = args[2]
        .parse()
        .map_err(|_| format!("invalid start frame '{}'", args[2]))?;
    let end: f64 = args[3]
        .parse()
        .map_err(|_| format!("invalid end frame '{}'", args[3]))?;
    if !start.is_finite() || !end.is_finite() || start < 0.0 {
        return Err(format!("invalid non-finite or negative range: start={start}, end={end}"));
    }
    if end < start {
        return Err(format!("end frame ({end}) must be >= start frame ({start})"));
    }
    let times: Vec<f64> = if start.fract() == 0.0 {
        if end.fract() != 0.0 {
            return Err(format!("when start is whole, end must be whole (got start={start}, end={end})"));
        }
        ((start as usize)..=(end as usize)).map(|f| f as f64).collect()
    } else {
        if end != start {
            return Err(format!("when start is fractional, end must equal start (got start={start}, end={end})"));
        }
        vec![start]
    };
    let wd: usize = args[4]
        .parse()
        .map_err(|_| format!("invalid width '{}'", args[4]))?;
    let ht: usize = args[5]
        .parse()
        .map_err(|_| format!("invalid height '{}'", args[5]))?;
    if wd == 0 || ht == 0 {
        return Err(format!("width and height must be positive, got {wd}x{ht}"));
    }
    let cam_path = args[6].as_str();
    let params_path = args[7].as_str();

    let cams = load_camera(cam_path)?;
    let params_txt = std::fs::read_to_string(params_path)
        .map_err(|e| format!("failed to read params file '{params_path}': {e}"))?;
    let params = parse_params(effect, &params_txt)?;

    let stdout = io::stdout();
    let mut w = BufWriter::new(stdout.lock());

    for t in times {
        let f = t.floor() as usize;
        let c = cams[f.min(cams.len() - 1)];
        let bytes = render_effect(effect, &c, wd, ht, t, &params)?;
        w.write_all(&bytes)
            .map_err(|e| format!("failed to write frame {t} to stdout: {e}"))?;
    }
    w.flush()
        .map_err(|e| format!("failed to flush stdout: {e}"))?;
    Ok(())
}

fn main() {
    if let Err(msg) = run() {
        eprintln!("ep02fx error: {msg}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::m::V;

    fn test_cam() -> CamRow {
        CamRow {
            frame: 0,
            eye: v(0.0, -6.0, 1.6),
            tgt: v(0.0, 0.0, 1.3),
            fov: 33.0,
            roll: 0.0,
        }
    }

    fn cam_for(effect: &str) -> CamRow {
        match effect {
            "crimson_sky" => CamRow {
                frame: 0,
                eye: v(0.0, 1.9, 1.8),
                tgt: v(0.0, 60.0, 14.0),
                fov: 45.0,
                roll: 0.0,
            },
            "white_dissolve" => CamRow {
                frame: 0,
                eye: v(0.0, 1.9, 1.8),
                tgt: v(-4.0, 60.0, -10.0),
                fov: 38.0,
                roll: 0.0,
            },
            "hologram" => CamRow {
                frame: 0,
                eye: v(0.0, -34.0, 6.0),
                tgt: v(0.0, 0.0, 4.0),
                fov: 40.0,
                roll: 0.0,
            },
            "forge_heat" => CamRow {
                frame: 0,
                eye: v(0.0, -3.0, 1.2),
                tgt: v(0.0, 0.0, 0.9),
                fov: 33.0,
                roll: 0.0,
            },
            _ => test_cam(),
        }
    }

    #[test]
    fn every_effect_gives_exact_byte_length() {
        let (w, h) = (54, 96);
        let expected = w * h * 4;
        for &eff in &EFFECTS {
            let p = parse_params(eff, "").expect("default params");
            let cam = cam_for(eff);
            let out = render_effect(eff, &cam, w, h, 5.0, &p).expect("render");
            assert_eq!(out.len(), expected, "effect {eff} byte length mismatch");
        }
    }

    #[test]
    fn alpha_effects_transparent_at_off_value() {
        let (w, h) = (54, 96);
        let cases = [
            ("white_dissolve", "opacity 0"),
            ("air_crack", "open 0\nshatter 0"),
            ("dome_glow", "grow 0"),
            ("forge_heat", "intensity 0"),
            ("hologram", "power 0"),
            ("kang_eyes", "open 0"),
            ("sandwall", "strength 0"),
            ("spray", "strength 0"),
            ("prints", "strength 0"),
            ("star", "power 0"),
            ("glass", "on 0"),
        ];
        for (eff, ptxt) in cases {
            let p = parse_params(eff, ptxt).expect("parse off params");
            let cam = cam_for(eff);
            let out = render_effect(eff, &cam, w, h, 10.0, &p).expect("render off");
            assert!(
                out.iter().skip(3).step_by(4).all(|&a| a == 0),
                "effect {eff} must be fully transparent at off value"
            );
        }
    }

    #[test]
    fn ep04_effects_repeat_exactly_and_reject_unknown_keys() {
        for eff in ["arena", "sandwall", "spray", "prints", "star", "glass", "dummy"] {
            let p = parse_params(eff, "").expect("defaults");
            let cam = cam_for(eff);
            let a = render_effect(eff, &cam, 54, 96, 12.0, &p).expect("first");
            assert!(a == render_effect(eff, &cam, 54, 96, 12.0, &p).expect("second"), "{eff} must repeat exactly");
            assert!(parse_params(eff, "no_such_key 1").is_err(), "{eff} must reject unknown keys");
        }
    }

    #[test]
    fn single_frame_equals_same_frame_in_three_frame_range() {
        let (w, h) = (54, 96);
        let frame_bytes = w * h * 4;
        for &eff in &EFFECTS {
            let ptxt = match eff {
                "crimson_sky" => "tear 0:0.2 2:0.8",
                "white_dissolve" => "distance 0:0 2:3",
                "air_crack" => "open 1\nshatter 0:0.1 2:0.5",
                "dome_glow" => "grow 1\nhit 0:0.1 2:0.7",
                "forge_heat" => "burst 0:0.2 2:0.8",
                "hologram" => "power 0:0.5 2:1.0",
                "kang_eyes" => "open 1\nlook 0:-0.5 2:0.5",
                _ => "",
            };
            let p = parse_params(eff, ptxt).expect("parse");
            let cam = cam_for(eff);
            let alone = render_effect(eff, &cam, w, h, 1.0, &p).expect("single frame");
            let mut range = Vec::with_capacity(frame_bytes * 3);
            for fr in 0..=2 {
                range.extend_from_slice(&render_effect(eff, &cam, w, h, fr as f64, &p).expect("range"));
            }
            let slice = &range[frame_bytes..frame_bytes * 2];
            assert_eq!(alone, slice, "determinism failed for {eff}");
        }
    }

    #[test]
    fn malformed_params_rejected() {
        assert!(parse_params("not_an_effect", "").is_err());
        assert!(parse_params("crimson_sky", "unknown_key 0.5").is_err());
        assert!(parse_params("crimson_sky", "tear abc").is_err());
        assert!(parse_params("crimson_sky", "tear").is_err());
        assert!(parse_params("crimson_sky", "tear 5:0.5 2:0.9").is_err());
        assert!(parse_params("air_crack", "center 1 2").is_err());
        assert!(parse_params("air_crack", "center 1,2,bad").is_err());
    }

    #[test]
    fn known_world_point_matches_cam_basis_within_one_px() {
        let cam = CamRow {
            frame: 0,
            eye: v(0.0, -6.0, 1.6),
            tgt: v(0.0, 0.0, 2.0),
            fov: 33.0,
            roll: 0.0,
        };
        let (f, r, u, th) = cam_basis(&cam);
        let (w, h) = (540usize, 960usize);
        let asp = w as f32 / h as f32;
        let center: V = v(0.0, 0.0, 2.2);

        // Compute expected pixel from cam_basis directly
        let d = center - cam.eye;
        let z = d.dot(f);
        let exp_x = (d.dot(r) / (z * th * asp) * 0.5 + 0.5) * w as f32;
        let exp_y = (0.5 - d.dot(u) / (z * th) * 0.5) * h as f32;

        // Render kang_eyes with tiny gap so the center of mass of alpha lands right at `center`
        let p = parse_params("kang_eyes", "center 0 0 2.2\ngap 0.34\nscale 1\nopen 1").unwrap();
        let out = render_effect("kang_eyes", &cam, w, h, 0.0, &p).unwrap();

        // Weighted centroid of the near-white eye cores (red > 200): halo and drifting mist are
        // blue, so they cannot skew the geometric projection check.
        let mut sx_sum = 0.0f64;
        let mut sy_sum = 0.0f64;
        let mut w_sum = 0.0f64;
        for y in 0..h {
            for x in 0..w {
                let a = out[(y * w + x) * 4] as f64;
                if a > 200.0 {
                    sx_sum += (x as f64 + 0.5) * a;
                    sy_sum += (y as f64 + 0.5) * a;
                    w_sum += a;
                }
            }
        }
        assert!(w_sum > 0.0, "expected visible pixels for kang_eyes");
        let got_x = (sx_sum / w_sum) as f32;
        let got_y = (sy_sum / w_sum) as f32;
        let dx = (got_x - exp_x).abs();
        let dy = (got_y - exp_y).abs();
        assert!(
            dx <= 1.0 && dy <= 1.0,
            "projection mismatch: got ({got_x:.2},{got_y:.2}) expected ({exp_x:.2},{exp_y:.2})"
        );
    }
}
