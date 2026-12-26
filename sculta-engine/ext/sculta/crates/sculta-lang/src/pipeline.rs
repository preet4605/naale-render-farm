//! Sculta-Pipe: Declarative pipeline modeling dialect (`name = prim(...) | op(...)`).
//!
//! Grammar overview:
//!   stmt  := ID '=' expr | expr
//!   expr  := pipe_item ('|' pipe_item)*
//!   item  := call | ID | scalar_expr | tuple | list
//!   call  := ID '(' [arg (',' arg)*] ')'
//!   arg   := [ID '='] expr

use crate::pipe_expr;
use sculta_core::boolean::BoolOp;
use sculta_core::math::{Aabb, Vec3};
use sculta_core::selector::{EdgeSelector, FaceSelector};
use sculta_core::{PolyMesh, Scene};
use std::collections::HashMap;
use std::sync::Arc;
use std::f64::consts::PI;

#[derive(Default)]
struct ArgNames {
    pos: Vec<Option<String>>,
    kw: HashMap<String, String>,
}

type ParsedCallArgs = (Vec<Val>, HashMap<String, Val>, ArgNames);

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Num(f64),
    Str(String),
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Eq,
    Pipe,
    Plus,
    Minus,
    Star,
    Percent,
    Slash,
    SlashSlash,
    Newline,
    Eof,
}

impl Tok {
    fn describe(&self) -> String {
        match self {
            Tok::Ident(s) => format!("identifier '{s}'"),
            Tok::Num(v) => format!("number '{v}'"),
            Tok::Str(s) => format!("string \"{s}\""),
            Tok::LParen => "'('".into(),
            Tok::RParen => "')'".into(),
            Tok::LBracket => "'['".into(),
            Tok::RBracket => "']'".into(),
            Tok::Comma => "','".into(),
            Tok::Eq => "'='".into(),
            Tok::Pipe => "'|'".into(),
            Tok::Plus => "'+'".into(),
            Tok::Minus => "'-'".into(),
            Tok::Star => "'*'".into(),
            Tok::Percent => "'%'".into(),
            Tok::Slash => "'/'".into(),
            Tok::SlashSlash => "'//'".into(),
            Tok::Newline => "end of line".into(),
            Tok::Eof => "end of input".into(),
        }
    }
}

fn tokenize(src: &str) -> Result<Vec<(Tok, usize)>, String> {
    let mut out = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut line = 1usize;
    let mut depth = 0i32;

    while i < chars.len() {
        let c = chars[i];
        if c == ' ' || c == '\t' || c == '\r' {
            i += 1;
            continue;
        }
        if c == '\\' && i + 1 < chars.len() && chars[i + 1] == '\n' {
            i += 2;
            line += 1;
            continue;
        }
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '\n' {
            line += 1;
            i += 1;
            if depth == 0 {
                // Consume the entire contiguous run of whitespace/newlines/comments in O(N) total
                // time; if the next real character is '|', suppress the newline (multi-line pipe).
                while i < chars.len() {
                    if chars[i] == '\n' {
                        line += 1;
                        i += 1;
                    } else if chars[i] == ' ' || chars[i] == '\t' || chars[i] == '\r' {
                        i += 1;
                    } else if chars[i] == '#' {
                        while i < chars.len() && chars[i] != '\n' {
                            i += 1;
                        }
                    } else {
                        break;
                    }
                }
                if i < chars.len() && chars[i] == '|' {
                    continue;
                }
                out.push((Tok::Newline, line));
            }
            continue;
        }
        match c {
            '(' => {
                depth += 1;
                out.push((Tok::LParen, line));
                i += 1;
            }
            ')' => {
                depth -= 1;
                out.push((Tok::RParen, line));
                i += 1;
            }
            '[' => {
                depth += 1;
                out.push((Tok::LBracket, line));
                i += 1;
            }
            ']' => {
                depth -= 1;
                out.push((Tok::RBracket, line));
                i += 1;
            }
            ',' => {
                out.push((Tok::Comma, line));
                i += 1;
            }
            '=' => {
                out.push((Tok::Eq, line));
                i += 1;
            }
            '|' => {
                out.push((Tok::Pipe, line));
                i += 1;
            }
            '+' => {
                out.push((Tok::Plus, line));
                i += 1;
            }
            '-' => {
                out.push((Tok::Minus, line));
                i += 1;
            }
            '*' => {
                out.push((Tok::Star, line));
                i += 1;
            }
            '/' => {
                if i + 1 < chars.len() && chars[i + 1] == '/' {
                    if depth == 0 && matches!(out.last(), None | Some((Tok::Newline, _))) {
                        return Err(pipe_expr::line_comment_error(line));
                    }
                    out.push((Tok::SlashSlash, line));
                    i += 2;
                } else {
                    out.push((Tok::Slash, line));
                    i += 1;
                }
            }
            '%' => {
                out.push((Tok::Percent, line));
                i += 1;
            }
            ':' if depth == 0 => {
                let start = out
                    .iter()
                    .rposition(|(t, _)| matches!(t, Tok::Newline))
                    .map_or(0, |p| p + 1);
                if matches!(
                    out.get(start..start + 3),
                    Some([(Tok::Ident(f), _), (Tok::Ident(_), _), (Tok::Ident(inkw), _)])
                        if f == "for" && inkw == "in"
                ) {
                    return Err(pipe_expr::statement_for_error(line));
                }
                return Err(format!("line {line}: unexpected character ':'"));
            }
            ';' => {
                out.push((Tok::Newline, line));
                i += 1;
            }
            '"' | '\'' => {
                let q = c;
                let start_line = line;
                i += 1;
                let mut s = String::new();
                while i < chars.len() && chars[i] != q {
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    s.push(chars[i]);
                    i += 1;
                }
                if i >= chars.len() {
                    return Err(format!("line {start_line}: unterminated string literal"));
                }
                i += 1;
                out.push((Tok::Str(s), start_line));
            }
            c if c.is_ascii_digit()
                || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) =>
            {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_ascii_digit()
                        || chars[i] == '.'
                        || chars[i] == 'e'
                        || chars[i] == 'E'
                        || ((chars[i] == '+' || chars[i] == '-')
                            && i > start
                            && (chars[i - 1] == 'e' || chars[i - 1] == 'E')))
                {
                    i += 1;
                }
                let s: String = chars[start..i].iter().collect();
                let v: f64 = s
                    .parse()
                    .map_err(|_| format!("line {line}: invalid number '{s}'"))?;
                // `1e999` parses fine but overflows to inf, which would leak into geometry and exports.
                if !v.is_finite() {
                    return Err(format!(
                        "line {line}: non-finite number '{s}' (out of range)"
                    ));
                }
                out.push((Tok::Num(v), line));
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let s: String = chars[start..i].iter().collect();
                out.push((Tok::Ident(s), line));
            }
            _ => return Err(format!("line {line}: unexpected character '{c}'")),
        }
    }
    out.push((Tok::Eof, line));
    Ok(out)
}

#[derive(Debug, Clone)]
pub(crate) enum Val {
    Num(f64),
    Bool(bool),
    Str(String),
    /// A selector is string-like, but numeric errors should distinguish x from "x".
    BareAxis(String),
    List(Vec<Val>),
    /// Shared with the scene part and the variable it came from, so reading a part into a
    /// boolean costs no copy of its mesh.
    Mesh(Arc<PolyMesh>),
}

impl Val {
    pub(crate) fn as_num(&self, ctx: &str) -> Result<f64, String> {
        match self {
            Val::Num(n) => Ok(*n),
            Val::BareAxis(s) => Err(format!(
                "{ctx}: expected number, got axis name '{s}' (assign a number to '{s}' before use)"
            )),
            _ => Err(format!("{ctx}: expected number")),
        }
    }
    fn as_bool(&self, ctx: &str) -> Result<bool, String> {
        match self {
            Val::Bool(b) => Ok(*b),
            Val::Num(n) => Ok(*n != 0.0),
            _ => Err(format!("{ctx}: expected bool")),
        }
    }
    fn as_str(&self, ctx: &str) -> Result<&str, String> {
        match self {
            Val::Str(s) | Val::BareAxis(s) => Ok(s.as_str()),
            _ => Err(format!("{ctx}: expected string")),
        }
    }
    fn as_pivot(&self, ctx: &str) -> Result<sculta_core::Pivot, String> {
        if let Val::List(_) = self {
            let p = self.as_vec3(ctx)?;
            Ok(sculta_core::Pivot::Point([p.x, p.y, p.z]))
        } else {
            sculta_core::Pivot::parse(self.as_str(ctx)?).map_err(|e| format!("{ctx}: {e}"))
        }
    }
    fn into_concat_text(self, ctx: &str) -> Result<String, String> {
        match self {
            Val::Str(s) => Ok(s),
            Val::Num(n) if n.is_finite() => Ok(pipe_expr::no_negative_zero(n).to_string()),
            _ => Err(format!("{ctx}: expected number")),
        }
    }
    fn as_vec2(&self, ctx: &str) -> Result<(f64, f64), String> {
        match self {
            Val::List(v) if v.len() == 2 => Ok((v[0].as_num(ctx)?, v[1].as_num(ctx)?)),
            Val::List(v) if v.len() == 3 => Ok((v[0].as_num(ctx)?, v[1].as_num(ctx)?)),
            _ => Err(format!("{ctx}: expected 2-tuple (x, y)")),
        }
    }
    fn as_vec3(&self, ctx: &str) -> Result<Vec3, String> {
        match self {
            Val::List(v) if v.len() == 3 => Ok(Vec3::new(
                v[0].as_num(ctx)?,
                v[1].as_num(ctx)?,
                v[2].as_num(ctx)?,
            )),
            _ => Err(format!("{ctx}: expected 3-tuple (x, y, z)")),
        }
    }
    fn as_rgba(&self, ctx: &str) -> Result<[f32; 4], String> {
        match self {
            Val::List(v) if v.len() == 3 => Ok([
                v[0].as_num(ctx)? as f32,
                v[1].as_num(ctx)? as f32,
                v[2].as_num(ctx)? as f32,
                1.0,
            ]),
            Val::List(v) if v.len() == 4 => Ok([
                v[0].as_num(ctx)? as f32,
                v[1].as_num(ctx)? as f32,
                v[2].as_num(ctx)? as f32,
                v[3].as_num(ctx)? as f32,
            ]),
            _ => Err(format!(
                "{ctx}: expected RGB (r, g, b) or RGBA (r, g, b, a) tuple"
            )),
        }
    }
    fn as_vec3_list(&self, ctx: &str) -> Result<Vec<Vec3>, String> {
        match self {
            // Three elements with no tuple among them can only be one point, so a wrong
            // element is reported as such, wherever it sits.
            Val::List(v)
                if v.len() == 3
                    && (matches!(v[0], Val::Num(_))
                        || !v.iter().any(|e| matches!(e, Val::List(_)))) =>
            {
                Ok(vec![self.as_vec3(ctx)?])
            }
            Val::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(it.as_vec3(ctx)?);
                }
                Ok(out)
            }
            _ => Err(format!("{ctx}: expected (x,y,z) or [(x,y,z), ...]")),
        }
    }
    fn as_vec2_list(&self, ctx: &str) -> Result<Vec<(f64, f64)>, String> {
        match self {
            Val::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    match it {
                        Val::List(p) if p.len() == 2 => {
                            out.push((p[0].as_num(ctx)?, p[1].as_num(ctx)?));
                        }
                        _ => return Err(format!("{ctx}: expected list of (a, b) pairs")),
                    }
                }
                Ok(out)
            }
            _ => Err(format!("{ctx}: expected list of (a, b) pairs")),
        }
    }
    fn as_mesh(&self, ctx: &str) -> Result<PolyMesh, String> {
        match self {
            Val::Mesh(m) => Ok((**m).clone()),
            _ => Err(format!("{ctx}: expected mesh")),
        }
    }
    fn contains_mesh(&self) -> bool {
        match self {
            Val::Mesh(_) => true,
            Val::List(items) => items.iter().any(Self::contains_mesh),
            _ => false,
        }
    }
}

const MAX_PARSE_DEPTH: usize = 128;
const MAX_BATCH_POINTS: usize = 512;

/// Every item of a non-empty list as a mesh (a list piped or passed where a mesh is expected).
fn mesh_list(items: Vec<Val>, ctx: &str) -> Result<Vec<PolyMesh>, String> {
    if items.is_empty() {
        return Err(format!("{ctx}: expected mesh, got an empty list"));
    }
    if items.len() > MAX_BATCH_POINTS {
        return Err(format!(
            "{ctx}: list of {} meshes exceeds limit ({MAX_BATCH_POINTS})",
            items.len()
        ));
    }
    items
        .into_iter()
        .enumerate()
        .map(|(i, v)| match v {
            Val::Mesh(m) => Ok(Arc::unwrap_or_clone(m)),
            _ => Err(format!("{ctx}: expected mesh or list of meshes (item {i} is not a mesh)")),
        })
        .collect()
}
// Keep repeated string joins bounded across loops and macro calls in one evaluation.
const MAX_JOIN_BYTES: usize = 16 * 1024 * 1024;
const MAX_COMP_ITERS: usize = 512;
const MAX_TOTAL_COMP_STEPS: usize = 8192;
const MAX_MACRO_DEPTH: usize = 16;
const MAX_MACRO_CALLS: usize = 2048;

/// Count-like arguments must be whole non-negative integers.
fn whole_count_named(v: f64, param: &str, ctx: &str) -> Result<usize, String> {
    if v.is_finite() && v >= 0.0 && v.fract() == 0.0 && v <= 1.0e9 {
        Ok(v as usize)
    } else {
        Err(format!("{ctx}: {param} must be whole numbers >= 0 (got {v})"))
    }
}

/// Count-like arguments (segs, levels, n, degree) must be whole non-negative integers.
fn whole_count(v: f64, ctx: &str) -> Result<usize, String> {
    whole_count_named(v, "count arguments (segs, levels, n, degree)", ctx)
}

#[inline(never)]
fn call_sdf(
    pos: &[Val],
    kw: &HashMap<String, Val>,
    op_id: u32,
    ctx: &str,
) -> Result<PolyMesh, String> {
    let tree_val = pos
        .first()
        .or_else(|| kw.get("tree"))
        .or_else(|| kw.get("node"))
        .ok_or_else(|| format!("{ctx}: sdf requires a tree/node argument"))?;
    let root = parse_sdf_node(tree_val, 0, ctx)?;
    let voxel = pos
        .get(1)
        .or_else(|| kw.get("voxel"))
        .or_else(|| kw.get("voxel_size"))
        .or_else(|| kw.get("res"))
        .map(|v| v.as_num(ctx))
        .transpose()?
        .unwrap_or(0.05);
    let (min, max) = match kw.get("bounds") {
        Some(bv) => {
            if kw.contains_key("min") || kw.contains_key("max") {
                return Err(format!(
                    "{ctx}: sdf cannot combine bounds= with min= or max="
                ));
            }
            match bv {
                Val::List(b) if b.len() == 2 => {
                    let lo = b[0].as_vec3(ctx)?;
                    let hi = b[1].as_vec3(ctx)?;
                    ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z])
                }
                _ => {
                    return Err(format!(
                        "{ctx}: sdf bounds= must be a 2-tuple ((x0,y0,z0), (x1,y1,z1))"
                    ));
                }
            }
        }
        None => {
            let lo = kw
                .get("min")
                .map(|v| v.as_vec3(ctx))
                .transpose()?
                .map(|p| [p.x, p.y, p.z])
                .unwrap_or([-1.0; 3]);
            let hi = kw
                .get("max")
                .map(|v| v.as_vec3(ctx))
                .transpose()?
                .map(|p| [p.x, p.y, p.z])
                .unwrap_or([1.0; 3]);
            (lo, hi)
        }
    };
    let sharp_deg = kw
        .get("sharp_deg")
        .or_else(|| kw.get("sharp"))
        .map(|v| v.as_num(ctx))
        .transpose()?
        .unwrap_or(0.0);
    let decimate_ratio = kw
        .get("decimate_ratio")
        .or_else(|| kw.get("decimate"))
        .map(|v| v.as_num(ctx))
        .transpose()?
        .unwrap_or(0.0);
    let opts = sculta_core::sdf::SdfMeshOpts {
        voxel,
        min,
        max,
        sharp_deg,
        decimate_ratio,
        op_id,
    };
    sculta_core::sdf::make_sdf(&root, &opts).map_err(|e| format!("{ctx}: {e}"))
}

#[inline(never)]
fn call_skin_mesh(
    pos: &[Val],
    kw: &HashMap<String, Val>,
    op_id: u32,
    ctx: &str,
) -> Result<PolyMesh, String> {
    let nodes_val = pos
        .first()
        .or_else(|| kw.get("nodes"))
        .or_else(|| kw.get("joints"))
        .ok_or_else(|| format!("{ctx}: skin_mesh requires nodes=[(x,y,z,r), ...]"))?;
    let nodes = match nodes_val {
        Val::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Val::List(t) if t.len() == 4 => {
                        let x = t[0].as_num(ctx)?;
                        let y = t[1].as_num(ctx)?;
                        let z = t[2].as_num(ctx)?;
                        let r = t[3].as_num(ctx)?;
                        out.push(([x, y, z], r));
                    }
                    Val::List(t) if t.len() == 2 => {
                        let p = t[0].as_vec3(ctx)?;
                        let r = t[1].as_num(ctx)?;
                        out.push(([p.x, p.y, p.z], r));
                    }
                    _ => {
                        return Err(format!(
                            "{ctx}: skin_mesh nodes must be (x, y, z, r) or ((x, y, z), r) tuples"
                        ));
                    }
                }
            }
            out
        }
        _ => {
            return Err(format!(
                "{ctx}: skin_mesh nodes must be a list of (x, y, z, r) or ((x, y, z), r) tuples"
            ));
        }
    };
    let edges = match pos
        .get(1)
        .or_else(|| kw.get("edges"))
        .or_else(|| kw.get("bones"))
    {
        Some(Val::List(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Val::List(t) if t.len() == 2 => {
                        let i = whole_count(t[0].as_num(ctx)?, ctx)?;
                        let j = whole_count(t[1].as_num(ctx)?, ctx)?;
                        out.push((i, j));
                    }
                    _ => {
                        return Err(format!(
                            "{ctx}: skin_mesh edges must be a list of (i, j) index pairs"
                        ));
                    }
                }
            }
            out
        }
        Some(_) => {
            return Err(format!(
                "{ctx}: skin_mesh edges must be a list of (i, j) index pairs"
            ));
        }
        None => Vec::new(),
    };
    let voxel = kw
        .get("voxel")
        .or_else(|| kw.get("voxel_size"))
        .or_else(|| kw.get("res"))
        .map(|v| v.as_num(ctx))
        .transpose()?
        .unwrap_or(0.04);
    let smooth = kw
        .get("smooth")
        .map(|v| v.as_num(ctx))
        .transpose()?
        .unwrap_or(0.08);
    let mirror_x = kw
        .get("mirror_x")
        .or_else(|| kw.get("mirror"))
        .map(|v| v.as_bool(ctx))
        .transpose()?
        .unwrap_or(false);
    sculta_core::organic::skin_mesh(&nodes, &edges, voxel, smooth, mirror_x, op_id)
        .map_err(|e| format!("{ctx}: {e}"))
}

#[inline(never)]
fn op_bridge(
    mut mesh: PolyMesh,
    pos: &[Val],
    kw: &HashMap<String, Val>,
    op_id: u32,
    ctx: &str,
) -> Result<PolyMesh, String> {
    let loop_a_val = kw.get("loop_a").or_else(|| pos.first());
    let loop_b_val = kw.get("loop_b").or_else(|| pos.get(1));
    let twist = kw
        .get("twist")
        .map(|v| whole_count(v.as_num(ctx)?, ctx))
        .transpose()?
        .unwrap_or(0);
    match (loop_a_val, loop_b_val) {
        (None, None) => {
            let loops = sculta_core::organic::boundary_loops(&mesh);
            if loops.len() != 2 {
                return Err(format!(
                    "{ctx}: bridge auto-detect requires exactly 2 boundary loops, found {}; pass loop_a= and loop_b=",
                    loops.len()
                ));
            }
            sculta_core::organic::bridge_loops(&mut mesh, &loops[0], &loops[1], twist, op_id)
                .map_err(|e| format!("{ctx}: {e}"))?;
        }
        (Some(av), Some(bv)) => {
            let parse_loop = |val: &Val, label: &str| -> Result<Vec<usize>, String> {
                match val {
                    Val::List(items) => items
                        .iter()
                        .map(|it| whole_count(it.as_num(ctx)?, ctx))
                        .collect(),
                    _ => Err(format!("{ctx}: {label} must be a list of vertex indices")),
                }
            };
            let la = parse_loop(av, "loop_a")?;
            let lb = parse_loop(bv, "loop_b")?;
            sculta_core::organic::bridge_loops(&mut mesh, &la, &lb, twist, op_id)
                .map_err(|e| format!("{ctx}: {e}"))?;
        }
        _ => {
            return Err(format!(
                "{ctx}: bridge requires both loop_a= and loop_b= (or neither to auto-detect)"
            ));
        }
    }
    Ok(mesh)
}

#[inline(never)]
fn op_lattice(
    mut mesh: PolyMesh,
    pos: &[Val],
    kw: &HashMap<String, Val>,
    ctx: &str,
) -> Result<PolyMesh, String> {
    let dims_val = kw
        .get("dims")
        .or_else(|| pos.first())
        .ok_or_else(|| format!("{ctx}: lattice requires dims=[nx, ny, nz]"))?;
    let dims: [usize; 3] = match dims_val {
        Val::List(items) if items.len() == 3 => [
            whole_count(items[0].as_num(ctx)?, ctx)?,
            whole_count(items[1].as_num(ctx)?, ctx)?,
            whole_count(items[2].as_num(ctx)?, ctx)?,
        ],
        _ => {
            return Err(format!(
                "{ctx}: dims must be a 3-element list [nx, ny, nz]"
            ));
        }
    };
    let disp_val = kw
        .get("displacements")
        .or_else(|| kw.get("deltas"))
        .or_else(|| pos.get(1))
        .ok_or_else(|| format!("{ctx}: lattice requires displacements=[(dx, dy, dz), ...]"))?;
    let disps: Vec<[f64; 3]> = disp_val
        .as_vec3_list(ctx)?
        .into_iter()
        .map(|v| [v.x, v.y, v.z])
        .collect();
    let aabb = mesh.aabb();
    let min = match kw.get("min") {
        Some(v) => {
            let p = v.as_vec3(ctx)?;
            [p.x, p.y, p.z]
        }
        None => [aabb.min.x, aabb.min.y, aabb.min.z],
    };
    let max = match kw.get("max") {
        Some(v) => {
            let p = v.as_vec3(ctx)?;
            [p.x, p.y, p.z]
        }
        None => [aabb.max.x, aabb.max.y, aabb.max.z],
    };
    sculta_core::organic::ffd_lattice(&mut mesh, min, max, dims, &disps)
        .map_err(|e| format!("{ctx}: {e}"))?;
    Ok(mesh)
}

#[inline(never)]
fn op_uv_project(
    mut mesh: PolyMesh,
    pos: &[Val],
    kw: &HashMap<String, Val>,
    ctx: &str,
) -> Result<PolyMesh, String> {
    let mode_s = kw
        .get("mode")
        .or_else(|| pos.first())
        .map(|v| v.as_str(ctx))
        .transpose()?
        .unwrap_or("box");
    let mode = match mode_s.trim().to_ascii_lowercase().as_str() {
        "planar" => sculta_core::uvproj::UvProjection::Planar,
        "box" => sculta_core::uvproj::UvProjection::Box,
        "triplanar" => sculta_core::uvproj::UvProjection::Triplanar,
        "cylindrical" | "cyl" => sculta_core::uvproj::UvProjection::Cylindrical,
        "spherical" | "sphere" => sculta_core::uvproj::UvProjection::Spherical,
        other => {
            return Err(format!(
                "{ctx}: unknown uv_project mode '{other}' (expected planar|box|triplanar|cylindrical|spherical)"
            ));
        }
    };
    let axis_s = kw
        .get("axis")
        .or_else(|| pos.get(1))
        .map(|v| v.as_str(ctx))
        .transpose()?
        .unwrap_or("z");
    let axis = match axis_s.trim().to_ascii_lowercase().as_str() {
        "x" => 'x',
        "y" => 'y',
        "z" => 'z',
        other => {
            return Err(format!(
                "{ctx}: uv_project axis must be x, y, or z (got '{other}')"
            ));
        }
    };
    let scale = match kw.get("scale") {
        None => [1.0, 1.0],
        Some(Val::Num(s)) => [*s, *s],
        Some(Val::List(l)) if l.len() == 2 => [l[0].as_num(ctx)?, l[1].as_num(ctx)?],
        Some(_) => {
            return Err(format!(
                "{ctx}: scale must be a number or 2-tuple (su, sv)"
            ));
        }
    };
    let offset = match kw.get("offset") {
        None => [0.0, 0.0],
        Some(Val::List(l)) if l.len() == 2 => [l[0].as_num(ctx)?, l[1].as_num(ctx)?],
        Some(_) => {
            return Err(format!("{ctx}: offset must be a 2-tuple (ou, ov)"));
        }
    };
    let center = kw
        .get("center")
        .map(|v| v.as_vec3(ctx))
        .transpose()?
        .map(|c| [c.x, c.y, c.z]);
    let opts = sculta_core::uvproj::UvProjectOpts {
        mode,
        axis,
        scale,
        offset,
        center,
    };
    sculta_core::uvproj::uv_project(&mut mesh, &opts).map_err(|e| format!("{ctx}: {e}"))?;
    Ok(mesh)
}

#[inline(never)]
fn op_bake_ao(
    mut mesh: PolyMesh,
    pos: &[Val],
    kw: &HashMap<String, Val>,
    ctx: &str,
) -> Result<PolyMesh, String> {
    let samples = kw
        .get("samples")
        .or_else(|| pos.first())
        .map(|v| Ok::<u32, String>(whole_count(v.as_num(ctx)?, ctx)? as u32))
        .transpose()?
        .unwrap_or(32);
    let max_dist = kw
        .get("max_dist")
        .or_else(|| pos.get(1))
        .map(|v| v.as_num(ctx))
        .transpose()?
        .unwrap_or(1.0);
    let bias = kw
        .get("bias")
        .map(|v| v.as_num(ctx))
        .transpose()?
        .unwrap_or(1e-4);
    let seed = kw
        .get("seed")
        .map(|v| Ok::<u32, String>(whole_count(v.as_num(ctx)?, ctx)? as u32))
        .transpose()?
        .unwrap_or(0);
    let opts = sculta_core::bake::AoOpts {
        samples,
        max_dist,
        bias,
        seed,
    };
    let vals = sculta_core::bake::bake_ao(&mesh, &opts).map_err(|e| format!("{ctx}: {e}"))?;
    sculta_core::bake::write_vertex_scalar_colors(&mut mesh, &vals)
        .map_err(|e| format!("{ctx}: {e}"))?;
    Ok(mesh)
}

#[inline(never)]
fn op_bake_curvature(mut mesh: PolyMesh, ctx: &str) -> Result<PolyMesh, String> {
    let vals: Vec<f32> = sculta_core::bake::bake_curvature(&mesh)
        .map_err(|e| format!("{ctx}: {e}"))?
        .into_iter()
        .map(|v| v.clamp(-1.0, 1.0) * 0.5 + 0.5)
        .collect();
    sculta_core::bake::write_vertex_scalar_colors(&mut mesh, &vals)
        .map_err(|e| format!("{ctx}: {e}"))?;
    Ok(mesh)
}

#[inline(never)]
fn op_edge_wear(
    mut mesh: PolyMesh,
    pos: &[Val],
    kw: &HashMap<String, Val>,
    ctx: &str,
) -> Result<PolyMesh, String> {
    let gain = kw
        .get("gain")
        .or_else(|| pos.first())
        .map(|v| v.as_num(ctx))
        .transpose()?
        .unwrap_or(2.0);
    let bias = kw
        .get("bias")
        .or_else(|| pos.get(1))
        .map(|v| v.as_num(ctx))
        .transpose()?
        .unwrap_or(0.0);
    let samples = kw
        .get("samples")
        .map(|v| Ok::<u32, String>(whole_count(v.as_num(ctx)?, ctx)? as u32))
        .transpose()?
        .unwrap_or(32);
    let max_dist = kw
        .get("max_dist")
        .map(|v| v.as_num(ctx))
        .transpose()?
        .unwrap_or(1.0);
    let ray_bias = kw
        .get("ray_bias")
        .map(|v| v.as_num(ctx))
        .transpose()?
        .unwrap_or(1e-4);
    let seed = kw
        .get("seed")
        .map(|v| Ok::<u32, String>(whole_count(v.as_num(ctx)?, ctx)? as u32))
        .transpose()?
        .unwrap_or(0);
    let ao_opts = sculta_core::bake::AoOpts {
        samples,
        max_dist,
        bias: ray_bias,
        seed,
    };
    let vals = sculta_core::bake::edge_wear(&mesh, gain, bias, &ao_opts)
        .map_err(|e| format!("{ctx}: {e}"))?;
    sculta_core::bake::write_vertex_scalar_colors(&mut mesh, &vals)
        .map_err(|e| format!("{ctx}: {e}"))?;
    Ok(mesh)
}

#[inline(never)]
fn parse_sdf_node(v: &Val, depth: usize, ctx: &str) -> Result<sculta_core::sdf::SdfNode, String> {
    use sculta_core::sdf::SdfNode;
    if depth > 128 {
        return Err(format!("{ctx}: sdf tree exceeds max nesting depth 128"));
    }
    let items = match v {
        Val::List(items) if !items.is_empty() => items,
        _ => {
            return Err(format!(
                "{ctx}: sdf node must be a non-empty tuple starting with a tag name"
            ));
        }
    };
    let tag = items[0].as_str(ctx)?.to_ascii_lowercase();
    let vec3_at = |idx: usize| -> Result<[f64; 3], String> {
        let p = items[idx].as_vec3(ctx)?;
        Ok([p.x, p.y, p.z])
    };
    let expect_len = |want: usize| -> Result<(), String> {
        if items.len() != want {
            Err(format!(
                "{ctx}: sdf '{tag}' expects tuple length {want}, got {}",
                items.len()
            ))
        } else {
            Ok(())
        }
    };
    Ok(match tag.as_str() {
        "sphere" => {
            expect_len(3)?;
            SdfNode::Sphere {
                c: vec3_at(1)?,
                r: items[2].as_num(ctx)?,
            }
        }
        "box" => {
            expect_len(3)?;
            SdfNode::Box {
                c: vec3_at(1)?,
                half: vec3_at(2)?,
            }
        }
        "round_box" => {
            expect_len(4)?;
            SdfNode::RoundBox {
                c: vec3_at(1)?,
                half: vec3_at(2)?,
                r: items[3].as_num(ctx)?,
            }
        }
        "capsule" => {
            expect_len(4)?;
            SdfNode::Capsule {
                a: vec3_at(1)?,
                b: vec3_at(2)?,
                r: items[3].as_num(ctx)?,
            }
        }
        "cylinder" | "cyl" => {
            expect_len(4)?;
            SdfNode::Cylinder {
                c: vec3_at(1)?,
                r: items[2].as_num(ctx)?,
                h: items[3].as_num(ctx)?,
            }
        }
        "torus" => {
            expect_len(4)?;
            SdfNode::Torus {
                c: vec3_at(1)?,
                major: items[2].as_num(ctx)?,
                minor: items[3].as_num(ctx)?,
            }
        }
        "cone" => {
            expect_len(4)?;
            SdfNode::Cone {
                c: vec3_at(1)?,
                r: items[2].as_num(ctx)?,
                h: items[3].as_num(ctx)?,
            }
        }
        "ellipsoid" => match items.len() {
            2 => SdfNode::Ellipsoid {
                c: [0.0; 3],
                radii: vec3_at(1)?,
            },
            3 => SdfNode::Ellipsoid {
                c: vec3_at(1)?,
                radii: vec3_at(2)?,
            },
            got => {
                return Err(format!(
                    "{ctx}: sdf 'ellipsoid' expects tuple length 2 or 3, got {got}"
                ));
            }
        },
        "union" => {
            expect_len(3)?;
            SdfNode::Union(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                Box::new(parse_sdf_node(&items[2], depth + 1, ctx)?),
            )
        }
        "sub" | "subtract" => {
            expect_len(3)?;
            SdfNode::Subtract(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                Box::new(parse_sdf_node(&items[2], depth + 1, ctx)?),
            )
        }
        "intersect" => {
            expect_len(3)?;
            SdfNode::Intersect(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                Box::new(parse_sdf_node(&items[2], depth + 1, ctx)?),
            )
        }
        "smooth_union" => {
            expect_len(4)?;
            SdfNode::SmoothUnion(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                Box::new(parse_sdf_node(&items[2], depth + 1, ctx)?),
                items[3].as_num(ctx)?,
            )
        }
        "smooth_sub" | "smooth_subtract" => {
            expect_len(4)?;
            SdfNode::SmoothSubtract(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                Box::new(parse_sdf_node(&items[2], depth + 1, ctx)?),
                items[3].as_num(ctx)?,
            )
        }
        "smooth_intersect" => {
            expect_len(4)?;
            SdfNode::SmoothIntersect(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                Box::new(parse_sdf_node(&items[2], depth + 1, ctx)?),
                items[3].as_num(ctx)?,
            )
        }
        "shell" => {
            expect_len(3)?;
            SdfNode::Shell(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                items[2].as_num(ctx)?,
            )
        }
        "offset" => {
            expect_len(3)?;
            SdfNode::Offset(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                items[2].as_num(ctx)?,
            )
        }
        "translate" => {
            expect_len(3)?;
            SdfNode::Translate(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                vec3_at(2)?,
            )
        }
        "twist" => {
            expect_len(3)?;
            SdfNode::Twist(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                items[2].as_num(ctx)?,
            )
        }
        "bend" => {
            expect_len(3)?;
            SdfNode::Bend(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                items[2].as_num(ctx)?,
            )
        }
        "mirror_x" | "mirror" => {
            expect_len(2)?;
            SdfNode::MirrorX(Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?))
        }
        "noise" | "noise_displace" => {
            if items.len() != 4 && items.len() != 5 {
                return Err(format!(
                    "{ctx}: sdf '{tag}' expects tuple length 4 or 5, got {}",
                    items.len()
                ));
            }
            let seed = if items.len() == 5 {
                let s = whole_count(items[4].as_num(ctx)?, ctx)?;
                u32::try_from(s).map_err(|_| format!("{ctx}: sdf '{tag}' seed out of u32 range"))?
            } else {
                1
            };
            SdfNode::NoiseDisplace(
                Box::new(parse_sdf_node(&items[1], depth + 1, ctx)?),
                items[2].as_num(ctx)?,
                items[3].as_num(ctx)?,
                seed,
            )
        }
        _ => {
            return Err(format!("{ctx}: unknown sdf node tag '{tag}'"));
        }
    })
}

/// Both dialects validate the level before casting it to an integer.
pub(crate) fn make_icosphere(r: f64, level: f64, op_id: u32, ctx: &str) -> Result<PolyMesh, String> {
    use sculta_core::primitives::{icosphere_face_count, MAX_ICOSPHERE_SUBDIV as MAX};
    if !r.is_finite() || r <= 1e-9 {
        return Err(format!("{ctx}: icosphere requires positive radius (r={r})"));
    }
    let subdiv = whole_count_named(level, "icosphere subdivision levels", ctx)?;
    if subdiv > MAX {
        return Err(format!(
            "{ctx}: icosphere subdiv={subdiv} ({} faces) exceeds max subdiv {MAX} ({} faces)",
            icosphere_face_count(subdiv),
            icosphere_face_count(MAX),
        ));
    }
    Ok(sculta_core::primitives::make_icosphere(r, subdiv, op_id))
}

/// Orients a z-axis primitive (cyl/cone/pipe) along `axis=` x, y or z in any case (default z).
/// Any other value is an error, never a silent z.
fn orient_along_axis(m: &mut PolyMesh, axis: Option<&Val>, ctx: &str) -> Result<(), String> {
    match axis {
        None => {}
        Some(Val::Str(s) | Val::BareAxis(s)) => match s.to_lowercase().as_str() {
            "x" => m.rotate_deg(0.0, 90.0, 0.0),
            "y" => m.rotate_deg(90.0, 0.0, 0.0),
            "z" => {}
            _ => return Err(format!("{ctx}: invalid axis '{s}' (use x, y, z)")),
        },
        // A bare x, y or z that names a variable or part arrives here as that value.
        Some(v) => {
            let got = match v {
                Val::Num(n) => n.to_string(),
                Val::Bool(b) => b.to_string(),
                Val::List(_) => "a list".into(),
                _ => "a mesh".into(),
            };
            return Err(format!("{ctx}: invalid axis: got {got}, not x, y or z (quote the axis if a variable or part has that name)"));
        }
    }
    Ok(())
}

fn check_finite(v: f64, ctx: &str) -> Result<f64, String> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("{ctx}: non-finite numeric result ({v})"))
    }
}

/// The axis of radial and deform, given by keyword or position: z when absent, else the first
/// letter of a string, as mirror and align read it; the kernel refuses a letter other than x, y or
/// z. Any other value used to mean z.
fn axis_letter(v: Option<&Val>, ctx: &str) -> Result<char, String> {
    let got = match v {
        None => return Ok('z'),
        Some(Val::Str(s) | Val::BareAxis(s)) => {
            return s
                .chars()
                .next()
                .ok_or_else(|| format!("{ctx}: invalid axis '' (use x, y, z)"))
        }
        // A bare x, y or z that names a variable or part arrives here as that value.
        Some(Val::Num(n)) => n.to_string(),
        Some(Val::Bool(b)) => b.to_string(),
        Some(Val::List(_)) => "a list".to_string(),
        Some(Val::Mesh(_)) => "a mesh".to_string(),
    };
    Err(format!("{ctx}: invalid axis: got {got}, not x, y or z (quote the axis if a variable or part has that name)"))
}

/// Result of a new maths function: an error if not finite (as `sqrt`), and `0.0` for `-0.0`.
fn finite_result(v: f64, ctx: &str) -> Result<Val, String> {
    Ok(Val::Num(pipe_expr::no_negative_zero(check_finite(v, ctx)?)))
}

/// SplitMix64 finaliser: every input bit affects every output bit.
fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A `rand` argument must be a whole number within 2^32. Platform maths (`sin`, `cos`, `atan2`, `pow`)
/// can differ in the last bit between native and WASM; below 2^32 that cannot turn one whole number into
/// another, so such a value passed straight in fails on at least one target (from 2^52 up every double is
/// whole). A whole number computed from it (`round`, a subtraction) can still differ between targets.
/// The message leaves the value out: the targets print it with different digits.
fn rand_arg(v: f64, arg: &str, ctx: &str) -> Result<f64, String> {
    if v.fract() == 0.0 && v.abs() <= 4_294_967_296.0 {
        Ok(v)
    } else {
        Err(format!("{ctx}: {arg} must be a whole number from -2^32 to 2^32, such as a loop index or a literal seed"))
    }
}

/// `rand(i, seed)`: a number in `[0, 1)` fixed by its two arguments. There is no generator state,
/// so the same arguments give the same number on every run and platform, whatever the call order.
fn seeded_rand(i: f64, seed: f64) -> f64 {
    let h = mix64(
        pipe_expr::no_negative_zero(i).to_bits()
            ^ mix64(pipe_expr::no_negative_zero(seed).to_bits()),
    );
    (h >> 11) as f64 / (1u64 << 53) as f64
}

fn edit_distance(a: &str, b: &str) -> usize {
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=bb.len()).collect();
    let mut curr = vec![0usize; bb.len() + 1];
    for (i, &ca) in ab.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in bb.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bb.len()]
}

fn check_allowed_kwargs(
    kw: &HashMap<String, Val>,
    allowed: &[&str],
    ctx: &str,
) -> Result<(), String> {
    if kw.is_empty() {
        return Ok(());
    }
    let mut unknown: Vec<&str> = kw
        .keys()
        .map(|k| k.as_str())
        .filter(|k| !allowed.contains(k))
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    unknown.sort_unstable();
    let first = unknown[0];
    let suggestion = allowed
        .iter()
        .map(|&cand| (edit_distance(first, cand), cand))
        .filter(|&(d, _)| d <= 2)
        .min_by_key(|&(d, _)| d)
        .map(|(_, cand)| format!(" — did you mean '{cand}'?"))
        .unwrap_or_default();
    if allowed.is_empty() {
        Err(format!(
            "{ctx}: unknown keyword argument '{first}' (accepts positional arguments only)"
        ))
    } else {
        Err(format!(
            "{ctx}: unknown keyword argument '{first}'{suggestion} (valid: {})",
            allowed.join(", ")
        ))
    }
}

fn warn_if_clamped(
    scene: &mut Scene,
    op: &str,
    param: &str,
    requested: usize,
    lo: usize,
    hi: usize,
) {
    if requested < lo || requested > hi {
        let clamped = requested.clamp(lo, hi);
        scene.push_warning(format!(
            "{op}: {param}={requested} clamped to {clamped} (supported range {lo}..={hi})"
        ));
    }
}

/// Maximum number of positional arguments each function accepts.
fn max_call_positional(name: &str) -> Option<usize> {
    Some(match name {
        "sqrt" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "abs" | "deg" | "rad" => 1,
        "atan2" => 2,
        "floor" | "ceil" | "round" => 1,
        "pow" | "rand" => 2,
        "clamp" => 3,
        "len" | "sum" => 1,
        "bezier" => 2,
        "nurbs" | "bspline" => 3,
        "clearance" | "section" => 2,
        "features" | "facts" => 1,
        "checkpoint" | "rollback" | "del" | "remove" | "units" | "unit" => 1,
        "undo" => 0,
        "box" => 3,
        "cyl" | "cylinder" | "prism" => 4,
        "cone" | "frustum" => 4,
        "sphere" => 2,
        "icosphere" => 2,
        "metaball" => 3,
        "sdf" => 2,
        "skin_mesh" => 2,
        "hair_cards" => 2,
        "voxel_remesh" => 1,
        "scatter_strands" => 2,
        "mat_def" => 5,
        "plane" => 3,
        "snap" => 2,
        "mocap" => 1,
        "torus" => 3,
        "revolve" => 2,
        "arc_tube" => 7,
        "tube" => 3,
        "extrude2d" => 3,
        "pipe" | "hollow_cyl" => 5,
        "loft" => 3,
        "sheet" => 3,
        "thread" | "helix" => 5,
        "sweep" => 2,
        "text3d" | "text" => 3,
        "gear" => 5,
        "load_scene" | "load_solid" => 2,
        "load" | "import" => 2,
        "pivot" | "group" => 2,
        "smooth" => 3,
        "flat" => 1,
        "between" => 2,
        "tangents" => 4,
        "decal_anchor" | "anchor" => 6,
        "light" | "point_light" | "spot" | "spot_light" | "sun" | "sun_light" | "camera" | "sky" => 0,
        "key" | "anim" | "constrain" | "bake_physics" | "pendulum" | "proc_tex" | "quat_key" => 0,
        "terrain" | "scatter" | "cloud_vol" | "scatter_mesh" => 0,
        "fog" | "water" | "building" | "city" | "post" | "cinema_post" | "toon" | "outline"
        | "pixelate" | "halftone" | "tilt_shift" => 0,
        "inst_group" | "road" | "anim_import" | "anim_clip" | "camera_named" | "shake" | "area_light" | "hdri" | "qa"
        | "posterize" | "kuwahara" | "step_anim" | "lut" | "palette" => 1,
        "parent" | "cut" | "autorig" => 2,
        "bone" | "skin" | "ik" | "foot_lock" | "pose_shape" => 0,
        "sim_cloth" | "sim_hair" | "tree" | "plant" | "humanoid" | "eye" | "garment" | "hair_groom" => 1,
        "shape" => 5,
        "weight" => 4,
        _ => return None,
    })
}

/// Most positional arguments each pipeline op reads (not counting the piped mesh).
fn max_pipe_positional(op_name: &str) -> Option<usize> {
    Some(match op_name {
        "add" | "union" | "cut" | "sub" | "diff" | "intersect" => 1,
        "bevel" => 3,
        "shell" | "extrude" | "subsurf" | "subdiv" => 2,
        "inset" => 3,
        "move" | "translate" | "rot" | "rotate" | "scale" => 3,
        "color" => 4,
        "align_z0" => 1,
        "align" => 3,
        "on" | "place_on" => 2,
        "mat" | "material" => 5,
        "mirror" => 2,
        "pattern_linear" | "array" | "pattern_radial" | "radial" => 3,
        "decimate" | "lod" | "remesh" | "group" => 1,
        "flat" => 0,
        "pivot" => 1,
        "smooth" | "unwrap" | "uv" | "bridge" | "lattice" | "uv_project" | "bake_ao"
        | "edge_wear" => 2,
        "shrinkwrap" => 1,
        "bake_curvature" => 0,
        "tangents" => 3,
        "decal_anchor" | "anchor" => 6,
        "vcolor" | "bake_color" => 1,
        "solidify" | "deform" | "bisect" => 3,
        "displace" => 5,
        "displace_tex" | "weight_mask" => 2,
        _ => return None,
    })
}

fn check_positional_count(
    n: usize,
    max: Option<usize>,
    allowed_kw: Option<&[&str]>,
    ctx: &str,
) -> Result<(), String> {
    let Some(max) = max else { return Ok(()) };
    if n <= max {
        return Ok(());
    }
    let kws = match allowed_kw {
        Some(k) if !k.is_empty() => format!("; keywords: {}", k.join(", ")),
        _ => String::new(),
    };
    Err(format!(
        "{ctx}: takes at most {max} positional argument(s), got {n}{kws}"
    ))
}

/// `slots` names the parameter each positional argument fills, in order. Fails when there are more
/// positional arguments than slots, or when a filled slot's parameter is also given by keyword. Such
/// an argument used to be ignored: deform("curve", path=p, "x") warped along z.
fn check_positional_slots(
    n: usize,
    slots: &[&str],
    kw: &HashMap<String, Val>,
    ctx: &str,
) -> Result<(), String> {
    if n > slots.len() {
        return Err(format!(
            "{ctx}: takes at most {} positional argument(s) ({}), got {n}",
            slots.len(),
            slots.join(", ")
        ));
    }
    match slots[..n].iter().find(|s| kw.contains_key(**s)) {
        Some(s) => Err(format!(
            "{ctx}: parameter '{s}' passed both positionally and by keyword (positional order: {})",
            slots.join(", ")
        )),
        None => Ok(()),
    }
}

const CALL_NAMES: &[&str] = &[
    "box",
    "cyl",
    "cylinder",
    "prism",
    "cone",
    "frustum",
    "sphere",
    "icosphere",
    "metaball",
    "sdf",
    "skin_mesh",
    "hair_cards",
    "humanoid",
    "hair_groom",
    "eye",
    "garment",
    "voxel_remesh",
    "scatter_strands",
    "mat_def",
    "plane",
    "snap",
    "mocap",
    "pixelate",
    "palette",
    "posterize",
    "halftone",
    "kuwahara",
    "lut",
    "tilt_shift",
    "step_anim",
    "torus",
    "revolve",
    "arc_tube",
    "tube",
    "extrude2d",
    "pipe",
    "hollow_cyl",
    "loft",
    "sheet",
    "thread",
    "helix",
    "sweep",
    "text3d",
    "text",
    "gear",
    "load",
    "import",
    "load_scene",
    "load_solid",
    "bezier",
    "nurbs",
    "bspline",
    "clearance",
    "section",
    "features",
    "facts",
    "checkpoint",
    "rollback",
    "undo",
    "units",
    "unit",
    "del",
    "remove",
    "group",
    "inst",
    "instance",
    "between",
    "tangents",
    "decal_anchor",
    "anchor",
    "sqrt",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "atan2",
    "abs",
    "deg",
    "rad",
    "floor",
    "ceil",
    "round",
    "min",
    "max",
    "clamp",
    "pow",
    "rand",
    "len",
    "sum",
    "light", "point_light", "spot", "spot_light", "sun", "sun_light", "camera", "sky",
    "key", "anim", "constrain",
    "bake_physics", "pendulum", "proc_tex",
    "terrain", "scatter",
    "fog", "cloud_vol", "water", "building", "city", "inst_group", "road", "scatter_mesh", "post",
    "anim_import", "anim_clip", "quat_key", "parent", "camera_named", "cut", "shake", "area_light", "hdri", "cinema_post", "toon", "outline", "qa", "autorig",
    "bone", "skin", "ik", "foot_lock",
    "sim_cloth", "sim_hair", "tree", "plant",
    "shape", "weight", "pose_shape",
];

const PIPE_OP_NAMES: &[&str] = &[
    "add",
    "union",
    "cut",
    "sub",
    "diff",
    "intersect",
    "bevel",
    "shell",
    "extrude",
    "inset",
    "subsurf",
    "subdiv",
    "move",
    "translate",
    "rot",
    "rotate",
    "scale",
    "align_z0",
    "align",
    "on",
    "place_on",
    "mat",
    "material",
    "color",
    "mirror",
    "pattern_linear",
    "array",
    "pattern_radial",
    "radial",
    "decimate",
    "lod",
    "smooth",
    "flat",
    "solidify",
    "deform",
    "displace",
    "displace_tex",
    "weight_mask",
    "unwrap",
    "uv",
    "shrinkwrap",
    "bridge",
    "lattice",
    "uv_project",
    "bake_ao",
    "bake_curvature",
    "edge_wear",
    "tangents",
    "decal_anchor",
    "anchor",
    "vcolor",
    "bake_color",
    "remesh",
    "bisect",
    "pivot",
    "group",
];

/// Render commands can look like typos for unrelated functions such as `sin`.
const RENDER_SCENE_NAMES: &[&str] = &[
    "camera", "light", "lamp", "sun", "spot", "point_light", "spot_light", "sun_light", "area_light", "env", "sky",
    "world", "environment", "hdri",
];
const RENDER_SCENE_HINT: &str = " (lights, camera and sky are scene statements on their own line: `light(at=(x, y, z))`, \
     `spot(at=..., target=...)`, `sun(dir=(x, y, z))`, `sky(elevation=35)`, `camera(eye=(x, y, z), target=(x, y, z))`; \
     area lights and HDRI environments are not supported yet)";

/// " — did you mean 'x'?" for the closest known name, plus the full list of accepted names.
fn unknown_name_hint(name: &str, known: &[&str]) -> String {
    let lower = name.to_lowercase();
    let suggestion = if RENDER_SCENE_NAMES.contains(&lower.as_str()) {
        RENDER_SCENE_HINT.to_string()
    } else {
        let best = known.iter().map(|k| (edit_distance(&lower, k), *k)).min();
        match best {
            Some((d, k)) if d <= 2.max(name.len() / 3) => format!(" (did you mean '{k}'?)"),
            _ => String::new(),
        }
    };
    format!("{suggestion}; accepted: {}", known.join(", "))
}

fn kw_vec3(kw: &HashMap<String, Val>, keys: &[&str], def: Vec3, ctx: &str) -> Result<Vec3, String> {
    match keys.iter().find_map(|k| kw.get(*k)) {
        Some(v) => v.as_vec3(ctx),
        None => Ok(def),
    }
}

fn kw_num(kw: &HashMap<String, Val>, keys: &[&str], def: f64, ctx: &str) -> Result<f64, String> {
    match keys.iter().find_map(|k| kw.get(*k)) {
        Some(v) => v.as_num(ctx),
        None => Ok(def),
    }
}

/// Edit any one parameter without discarding the other parameters of an inherited material.
/// No noise key means no new work, and both amplitudes zero remove the modifier entirely.
fn edit_world_noise(
    kw: &HashMap<String, Val>,
    mods: &mut Vec<sculta_core::mesh::MaterialMod>,
    ctx: &str,
) -> Result<(), String> {
    use sculta_core::mesh::MaterialMod::WorldNoise;
    const KEYS: [&str; 6] = ["noise_scale", "noise_seed", "noise_octaves",
                              "noise_repeat", "noise_color", "noise_roughness"];
    if !KEYS.iter().any(|key| kw.contains_key(*key)) { return Ok(()); }
    let old = mods.iter().find_map(|m| match *m {
        WorldNoise { scale, seed, octaves, repeat, color_amount, roughness_amount } =>
            Some((scale,seed,octaves,repeat,color_amount,roughness_amount)),
        _ => None,
    }).unwrap_or((1.0,0,3,0,0.35,0.0));
    let integer = |key: &str, default: u32, lo: u32, hi: u32| -> Result<u32,String> {
        let value = kw_num(kw, &[key], f64::from(default), ctx)?;
        if value.fract() != 0.0 || !(f64::from(lo)..=f64::from(hi)).contains(&value) {
            return Err(format!("{ctx}: {key} must be an integer in [{lo}, {hi}]"));
        }
        Ok(value as u32)
    };
    let scale = kw_num(kw,&["noise_scale"],f64::from(old.0),ctx)? as f32;
    if !scale.is_finite() || scale <= 0.0 {
        return Err(format!("{ctx}: noise_scale must be finite and greater than zero"));
    }
    let seed = integer("noise_seed", old.1, 0, u32::MAX)?;
    let octaves = integer("noise_octaves", old.2, 1, 8)?;
    let repeat = integer("noise_repeat", old.3, 0, 65_535)?;
    let color_amount = kw_num(kw,&["noise_color"],f64::from(old.4),ctx)?;
    if !(0.0..=1.0).contains(&color_amount) {
        return Err(format!("{ctx}: noise_color must be finite in [0, 1]"));
    }
    let roughness_amount = kw_num(kw,&["noise_roughness"],f64::from(old.5),ctx)?;
    if !(-1.0..=1.0).contains(&roughness_amount) {
        return Err(format!("{ctx}: noise_roughness must be finite in [-1, 1]"));
    }
    mods.retain(|m| !matches!(m, WorldNoise { .. }));
    if color_amount != 0.0 || roughness_amount != 0.0 {
        mods.push(WorldNoise { scale, seed, octaves, repeat,
            color_amount:color_amount as f32, roughness_amount:roughness_amount as f32 });
    }
    Ok(())
}

/// Weathering is an ordered coating (after ordinary color variation), not a geometry edit.
/// Preserve all other material values when using a material preset and overriding one field.
fn edit_weathering(
    kw: &HashMap<String, Val>, mods: &mut Vec<sculta_core::mesh::MaterialMod>, ctx: &str,
) -> Result<(), String> {
    use sculta_core::mesh::MaterialMod::Weathering;
    const KEYS: [&str; 10] = [
        "weathering", "weather_color", "weather_roughness", "weather_scale", "weather_seed",
        "weather_ground", "weather_height", "weather_upward", "weather_runoff", "weather_coverage",
    ];
    let prior = mods.iter().find_map(|m| match *m {
        Weathering { strength, color, roughness, scale, seed, ground, height, upward, runoff, coverage } =>
            Some((strength, color, roughness, scale, seed, ground, height, upward, runoff, coverage)),
        _ => None,
    });
    if !KEYS.iter().any(|key| kw.contains_key(*key)) {
        // If a material preset's ordinary noise was edited, keep its weathering coat last.
        if let Some(i) = mods.iter().position(|m| matches!(m, Weathering { .. })) {
            let m = mods.remove(i);
            mods.push(m);
        }
        return Ok(());
    }
    let old = prior.unwrap_or((0.65, [0.30, 0.35, 0.20], 0.90, 3.0, 0, 0.0, 0.35, 1.0, 0.15, 0.65));
    let unit = |key: &str, def: f32| -> Result<f32, String> {
        kw.get(key).map(|v| parse_unit_scalar(v,key,ctx)).transpose().map(|v| v.unwrap_or(def))
    };
    let strength = unit("weathering", old.0)?;
    let color = if let Some(v) = kw.get("weather_color") {
        let rgb = v.as_vec3(ctx)?;
        if [rgb.x, rgb.y, rgb.z].iter().any(|v| !(0.0..=1.0).contains(v)) {
            return Err(format!("{ctx}: weather_color components must be finite in [0, 1]"));
        }
        [rgb.x as f32, rgb.y as f32, rgb.z as f32]
    } else { old.1 };
    let roughness = unit("weather_roughness",old.2)?;
    let scale = kw_num(kw,&["weather_scale"],old.3 as f64,ctx)? as f32;
    if !(scale > 0.0 && scale <= 10_000.0) {
        return Err(format!("{ctx}: weather_scale must be finite in (0, 10000]"));
    }
    let seed = kw_num(kw,&["weather_seed"],old.4 as f64,ctx)?;
    if seed.fract()!=0.0 || !(0.0..=u32::MAX as f64).contains(&seed) {
        return Err(format!("{ctx}: weather_seed must be an integer in [0, 4294967295]"));
    }
    let ground = kw_num(kw,&["weather_ground"],old.5 as f64,ctx)? as f32;
    if !ground.is_finite() {
        return Err(format!("{ctx}: weather_ground must be finite (metres)"));
    }
    let height = kw_num(kw,&["weather_height"],old.6 as f64,ctx)? as f32;
    if !height.is_finite() || height < 0.0 {
        return Err(format!("{ctx}: weather_height must be finite and >= 0 (metres)"));
    }
    let upward = unit("weather_upward",old.7)?;
    let runoff = unit("weather_runoff",old.8)?;
    let coverage = unit("weather_coverage",old.9)?;
    mods.retain(|m| !matches!(m, Weathering { .. }));
    if strength > 0.0 && coverage > 0.0 {
        mods.push(Weathering { strength, color, roughness, scale, seed:seed as u32, ground,
            height, upward, runoff, coverage });
    }
    Ok(())
}

/// Parse an sRGB `(r, g, b)` tuple into `[0.0, 1.0]` clamped channels.
fn parse_rgb_tuple(val: &Val, ctx: &str) -> Result<[f32; 3], String> {
    let v = val.as_vec3(ctx)?;
    Ok([
        (v.x as f32).clamp(0.0, 1.0),
        (v.y as f32).clamp(0.0, 1.0),
        (v.z as f32).clamp(0.0, 1.0),
    ])
}

/// Parse a scalar keyword argument that must be finite and within `0.0..=1.0`.
fn parse_unit_scalar(val: &Val, name: &str, ctx: &str) -> Result<f32, String> {
    let n = val.as_num(ctx)?;
    if !(0.0..=1.0).contains(&n) {
        return Err(format!("{ctx}: {name} must be finite in [0, 1] (got {n})"));
    }
    Ok(n as f32)
}

/// Convert a correlated color temperature in Kelvin to linear RGB `[r, g, b]`.
fn kelvin_to_linear_rgb(kelvin: f64) -> [f64; 3] {
    let t = (kelvin / 100.0).clamp(10.0, 400.0);
    let r = if t <= 66.0 {
        1.0
    } else {
        (329.698_727_446 * (t - 60.0).powf(-0.133_204_759_2) / 255.0).clamp(0.0, 1.0)
    };
    let g = if t <= 66.0 {
        ((99.470_802_586_1 * t.ln() - 161.119_568_166_1) / 255.0).clamp(0.0, 1.0)
    } else {
        (288.122_169_528_3 * (t - 60.0).powf(-0.075_514_849_2) / 255.0).clamp(0.0, 1.0)
    };
    let b = if t >= 66.0 {
        1.0
    } else if t <= 19.0 {
        0.0
    } else {
        ((138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7) / 255.0).clamp(0.0, 1.0)
    };
    let srgb_to_linear = |c: f64| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)]
}

/// Append a compact 1-line usage signature when a progressive-topic op fails so agents can self-correct without an extra `inspect(topic=...)` turn.
fn attach_topic_usage_hint(name: &str, err: String) -> String {
    if let Some(usage) = crate::op_usage_hint(name) {
        if !err.contains("usage:") {
            return format!("{err} (usage: {usage})");
        }
    }
    err
}

fn is_reserved_constant(name: &str) -> bool {
    matches!(name, "true" | "True" | "false" | "False" | "pi" | "PI")
}

fn is_bare_selector_kw(id: &str) -> bool {
    matches!(
        id,
        "vertical"
            | "horizontal"
            | "top_rim"
            | "bottom_rim"
            | "outer_rim"
            | "rim"
            | "sharp"
            | "seam"
            | "cut_rim"
            | "boundary"
            | "all"
            | "top"
            | "bottom"
            | "front"
            | "back"
            | "left"
            | "right"
            | "sides"
            | "side"
            | "x"
            | "y"
            | "z"
            | "min"
            | "center"
            | "mid"
            | "max"
    )
}

fn is_builtin_name(name: &str) -> bool {
    CALL_NAMES.contains(&name)
        || PIPE_OP_NAMES.contains(&name)
        || matches!(name, "def" | "for" | "in" | "range")
        || is_reserved_constant(name)
}

fn allowed_call_kwargs(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "sqrt" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "abs" | "deg" | "rad" => &["x"],
        "atan2" => &["y", "x"],
        "floor" | "ceil" | "round" => &["x"],
        "min" | "max" => &[],
        "clamp" => &["x", "lo", "hi"],
        "pow" => &["base", "exp"],
        "rand" => &["i", "seed"],
        "len" | "sum" => &["xs", "list"],
        "bezier" => &["points", "pts", "segs", "segments"],
        "nurbs" | "bspline" => &[
            "points", "pts", "degree", "deg", "segs", "segments", "weights",
        ],
        "clearance" => &["a", "b"],
        "section" => &["part", "p", "z"],
        "features" | "facts" => &["part", "p"],
        "checkpoint" | "rollback" | "del" | "remove" => &["name", "tag"],
        "group" => &["path", "name", "parts", "children", "pivot"],
        "inst" | "instance" => &[
            "part", "mesh", "proto", "at", "pos", "rot", "rotate", "scale", "group", "parent",
            "name",
        ],
        "units" | "unit" => &["name", "unit"],
        "undo" => &[],
        "box" => &["sx", "x", "w", "width", "sy", "y", "d", "depth", "sz", "z", "h", "height", "rot", "rotate", "at", "center", "z0"],
        "cyl" | "cylinder" | "prism" => &["r", "radius", "h", "height", "len", "length", "segs", "segments", "sides", "axis", "rot", "rotate", "at", "center", "z0"],
        "cone" | "frustum" => &["r0", "r_bot", "r_bottom", "r1", "r_top", "h", "height", "segs", "segments", "axis", "rot", "rotate", "at", "center", "z0"],
        "sphere" => &["r", "radius", "segs", "segments", "rings", "rot", "rotate", "at", "center", "z0"],
        "icosphere" => &["r", "radius", "subdiv", "subdivisions", "level", "levels", "rot", "rotate", "at", "center", "z0"],
        "metaball" => &["points", "balls", "pts", "voxel", "voxel_size", "res", "smooth", "rot", "rotate", "at", "center", "z0"],
        "sdf" => &["tree", "node", "voxel", "voxel_size", "res", "min", "max", "bounds", "sharp_deg", "sharp", "decimate", "decimate_ratio", "rot", "rotate", "at", "center", "z0"],
        "skin_mesh" => &["nodes", "joints", "edges", "bones", "voxel", "voxel_size", "res", "smooth", "mirror_x", "mirror", "rot", "rotate", "at", "center", "z0"],
        "hair_cards" => &["curves", "scalp", "width", "tip_scale", "segments", "segments_per_curve", "twist", "twist_deg", "normal_hint", "count", "points", "length", "length_jitter", "gravity_dir", "gravity", "curl", "seed", "strand_tex", "color", "push_radius", "push_center", "rot", "rotate", "at", "center", "z0"],
        "humanoid" => &["name", "height", "build", "shoulder_ratio", "hip_ratio", "head_scale", "voxel", "eyes", "iris_color", "skin_color", "hair_color", "lip_tint", "hair", "hair_count", "brows", "lashes", "skin_pores", "auto_rig", "face_shapes", "at"],
        "hair_groom" => &["name", "style", "head_center", "head_radius", "count", "color", "seed"],
        "eye" => &["name", "radius", "iris_color", "pupil", "seed", "at"],
        "garment" => &["name", "target", "kind", "offset", "thickness", "subdiv", "color", "roughness", "metallic", "sheen", "double_sided"],
        "voxel_remesh" => &["parts", "meshes", "voxel", "voxel_size", "res", "smooth", "rot", "rotate", "at", "center", "z0"],
        "scatter_strands" => &["scalp", "count", "points", "length", "length_jitter", "gravity_dir", "gravity", "curl", "seed"],
        "mat_def" => MAT_DEF_KWARGS,
        "plane" => &["w", "width", "h", "d", "depth", "subdiv", "subdiv_x", "subdiv_y", "rot", "rotate", "at", "center", "z0"],
        "snap" => &["part", "to", "target", "dir"],
        "mocap" => &["path", "map", "yup", "scale"],
        "pixelate" => &["scale", "dither"],
        "palette" => &["colors"],
        "posterize" => &["levels"],
        "halftone" => &["freq", "cmyk"],
        "kuwahara" => &["radius"],
        "lut" => &["path"],
        "tilt_shift" => &["band", "blur_px", "sat"],
        "step_anim" => &["fps"],
        "torus" => &["R", "major", "r", "minor", "segs", "segments", "rings", "rot", "rotate", "at", "center", "z0"],
        "revolve" => &["profile", "points", "pts", "segs", "segments", "rot", "rotate", "at", "center", "z0"],
        "arc_tube" => &["center", "at", "rx", "r_x", "rz", "r_z", "start", "start_deg", "a0", "end", "end_deg", "a1", "r", "tube_r", "radius", "segs", "segments", "arc_segs", "rot", "rotate", "z0"],
        "tube" => &["points", "pts", "r", "radius", "segs", "segments", "closed", "rot", "rotate", "at", "center", "z0"],
        "extrude2d" => &["points", "pts", "z0", "z1", "holes", "rot", "rotate", "at", "center"],
        "pipe" | "hollow_cyl" => &["r_out", "ro", "outer", "r", "r_in", "ri", "inner", "h", "height", "len", "length", "segs", "segments", "axis", "rot", "rotate", "at", "center", "z0"],
        "loft" => &["sections", "profiles", "segs", "segments", "thickness", "t", "wall", "align", "exact", "rot", "rotate", "at", "center", "z0"],
        "sheet" => &["rows", "grid", "points", "pts", "thickness", "t", "wall", "wrap_u", "closed", "rot", "rotate", "at", "center", "z0"],
        "thread" | "helix" => &["r_minor", "r_min", "r_in", "r0", "r", "r_major", "r_maj", "r_out", "r1", "pitch", "p", "turns", "n", "segs", "segments", "rot", "rotate", "at", "center", "z0"],
        "sweep" => &["profile", "path", "closed", "scale_end", "taper", "twist", "twist_deg", "rot", "rotate", "at", "center", "z0"],
        "text3d" | "text" => &["text", "size", "h", "height", "depth", "d", "t", "rot", "rotate", "at", "center", "z0"],
        "gear" => &["teeth", "z", "n", "module", "m", "h", "height", "pressure_angle", "pa", "bore", "bore_r", "rot", "rotate", "at", "center", "z0"],
        "load_scene" => &["path", "yup", "frames", "rig", "anim"],
        "load_solid" => &["path", "yup"],
        "load" | "import" => &["path", "file", "yup", "rot", "rotate", "at", "center", "z0"],
        "pivot" => &["mode", "at"],
        "smooth" => &["angle", "weighted"],
        "flat" => &[],
        "between" => &["a", "b"],
        "tangents" => &["mode", "origin", "at", "axis"],
        "decal_anchor" | "anchor" => &[
            "part", "name", "size", "at", "origin", "normal", "up", "mode",
        ],
        "light" | "point_light" | "spot" | "spot_light" | "sun" | "sun_light" => &[
            "name", "at", "pos", "position", "dir", "direction", "target", "color", "intensity",
            "power", "strength", "range", "angle", "inner",
        ],
        "camera" => &["eye", "at", "pos", "position", "target", "look_at", "fov", "lens", "aspect", "near", "far"],
        "sky" => &["elevation", "azimuth", "turbidity", "strength"],
        "key" => &["node", "t", "pos", "rot", "scale", "ease", "fov", "focus_dist", "fstop", "roll"],
        "anim" => &["fps"],
        "constrain" => &["node", "track_to", "follow_path", "t0", "t1"],
        "bake_physics" => &["nodes", "seconds", "fps", "ground", "restitution", "gravity"],
        "pendulum" => &["node", "pivot", "seconds", "fps", "swing"],
        "proc_tex" => &[
            "name", "kind", "scale", "seed", "size", "color_a", "color_b", "normal",
            "normal_strength", "orm", "roughness_lo", "roughness_hi",
        ],
        "terrain" => &[
            "name", "w", "h", "cell", "height", "scale", "seed", "octaves", "erode", "base", "at",
            "paint",
        ],
        "scatter" => &[
            "on",
            "part",
            "count",
            "min_dist",
            "seed",
            "min_slope",
            "max_slope",
            "min_height",
            "max_height",
            "group",
        ],
        "fog" => &["density", "height_falloff", "color", "start"],
        "cloud_vol" => &[
            "name", "min", "max", "at", "size", "sphere", "density", "scale", "octaves",
            "coverage", "height_falloff", "anisotropy", "albedo", "color", "emission",
            "step_size", "max_steps", "seed",
        ],
        "inst_group" => &["prefix", "name", "at", "rot", "scale", "group"],
        "road" => &["name", "path", "width", "sidewalk", "curb_height", "thickness", "z_offset"],
        "scatter_mesh" => &[
            "on", "part", "name", "density", "count", "min_dist", "normal_align", "tilt",
            "scale_min", "scale_max", "z_offset", "seed", "group",
            "collision", "plant", "clearance", "keepout", "avoid", "max_slope", "attempts",
        ],
        "post" => &["exposure", "tonemap", "bloom", "vignette", "grain", "ao", "ao_radius"],
        "anim_import" => &["path"],
        "quat_key" => &["node", "t", "q", "rot", "ease"],
        "anim_clip" => &["name", "path", "start", "duration", "loop_mode", "fade_in", "fade_out", "weight", "blend"],
        "parent" => &["child", "parent"],
        "camera_named" => &[
            "name", "eye", "at", "pos", "position", "target", "look_at", "fov", "near", "far",
            "lens", "projection", "fstop", "focus", "focus_dist", "shutter",
        ],
        "cut" => &["t", "camera", "name", "other", "at"],
        "shake" => &["camera", "name", "preset", "influence", "speed"],
        "area_light" => &[
            "name", "at", "pos", "position", "dir", "direction", "target", "color", "kelvin",
            "intensity", "power", "strength", "radius", "spread", "visible",
        ],
        "hdri" => &["path", "file", "light", "camera", "rot"],
        "cinema_post" => &[
            "glare", "glare_threshold", "glare_length", "distortion", "dispersion", "fit",
            "lift", "gamma", "gain", "sat", "mist_start", "mist_depth", "mist_color",
            "mist_quadratic", "look",
        ],
        "toon" => &["bands", "softness", "shadow", "rim", "spec", "spec_thresh"],
        "outline" => &["width_px", "width", "depth_thresh", "normal_thresh", "id_edges", "color", "darken_albedo"],
        "qa" => &["part", "ground", "overlaps", "json"],
        "autorig" => &["part", "template", "skinning", "method", "smooth", "res"],
        "water" => &["name", "level", "size", "at", "color", "opacity", "roughness", "amplitude", "wavelength", "steepness", "time", "subdiv", "depth", "seed", "transmission"],
        "building" => &[
            "name", "width", "depth", "floors", "floor_height", "cols", "door", "at", "seed",
            "detailed", "rich", "roof", "balconies", "rooftop_props", "lit_ratio", "storefront",
        ],
        "city" => &[
            "name", "blocks_x", "blocks_y", "street", "seed", "at",
            "detailed", "rich", "instanced", "archetypes", "lit_ratio", "balconies", "rooftop_props",
        ],
        "bone" => &["name", "at", "parent", "to"],
        "skin" => &["part", "skinning", "method", "max_influences", "smooth", "res", "bones"],
        "ik" => &["chain", "target", "t", "ease", "pole", "limits"],
        "foot_lock" => &["chain", "t_start", "t_end", "pin", "blend_frames", "pole", "limits", "space", "steps", "initial_rot", "prop", "prop_rot"],
        "sim_cloth" | "sim_hair" => &["part", "fps", "seconds", "wind", "drag", "damping", "bend", "stretch", "gravity", "ground_z", "pin_top", "pin_indices", "substeps", "iterations", "collide_rig", "bone_radius"],
        "plant" => &["name","species","height","width","seed","lod","at","wind","vein_strength","bark_strength","transmission"],
        "tree" => &["name", "height", "trunk_radius", "levels", "branches", "spread", "taper", "leaf_size", "leaves", "seed", "at", "bark_color", "leaf_color"],
        "pose_shape" => &["part","shape","bone","pose","inner_deg","outer_deg","strength"],
        "shape" => &["part", "name", "kind", "amount", "vec"],
        "weight" => &["part", "shape", "t", "value"],
        _ => return None,
    })
}

const MAT_DEF_KWARGS: &[&str] = &[
    "name",
    "color",
    "metallic",
    "m",
    "roughness",
    "r",
    "alpha",
    "opacity",
    "a",
    "emissive",
    "emissive_strength",
    "transmission",
    "ior",
    "double_sided",
    "clearcoat",
    "clearcoat_roughness",
    "sheen",
    "sheen_roughness",
    "translucency",
    "sss",
    "anisotropy",
    "absorption",
    "alpha_cutoff",
    "base_color_tex",
    "emissive_tex",
    "normal_tex",
    "normal_scale",
    "orm_tex",
    "roughness_tex",
    "noise_scale",
    "noise_seed",
    "noise_octaves",
    "noise_repeat",
    "noise_color",
    "noise_roughness",
    "weathering",
    "weather_color",
    "weather_roughness",
    "weather_scale",
    "weather_seed",
    "weather_ground",
    "weather_height",
    "weather_upward",
    "weather_runoff",
    "weather_coverage",
    "occlusion_strength",
    "sss_color",
    "atmo_rim",
    "atmo_strength",
    "atmo_power",
    "slope_top",
    "slope_side",
    "slope_top_rough",
    "slope_side_rough",
    "slope_range",
    "height_range",
    "slope_noise",
    "skin_pores",
    "pore_scale",
    "skin_warmth",
    "skin_oil",
];

fn allowed_pipe_kwargs(op_name: &str) -> Option<&'static [&'static str]> {
    Some(match op_name {
        "add" | "union" | "cut" | "sub" | "diff" | "intersect" => &["other", "at"],
        "bevel" => &["edges", "w", "width", "r", "radius", "segs", "segments"],
        "shell" => &["t", "thickness", "wall", "open_top"],
        "extrude" => &["faces", "dist", "d"],
        "inset" => &["faces", "amt", "amount", "depth"],
        "subsurf" | "subdiv" => &["levels", "level", "n", "crease"],
        "move" | "translate" | "rot" | "rotate" | "scale" | "align_z0" | "flat" => &[],
        "color" => &["alpha", "opacity", "a", "faces", "tag"],
        "align" => &["axis", "mode", "val", "to"],
        "on" | "place_on" => &["base", "gap"],
        "mat" | "material" => &[
            "name",
            "color",
            "metallic",
            "m",
            "roughness",
            "r",
            "alpha",
            "opacity",
            "a",
            "emissive",
            "emissive_strength",
            "transmission",
            "ior",
            "double_sided",
            "clearcoat",
            "clearcoat_roughness",
            "sheen",
            "sheen_roughness",
            "translucency",
            "sss",
            "anisotropy",
            "absorption",
            "alpha_cutoff",
            "base_color_tex",
            "emissive_tex",
            "normal_tex",
            "normal_scale",
            "orm_tex",
            "roughness_tex",
            "noise_scale",
            "noise_seed",
            "noise_octaves",
            "noise_repeat",
            "noise_color",
            "noise_roughness",
            "weathering",
            "weather_color",
            "weather_roughness",
            "weather_scale",
            "weather_seed",
            "weather_ground",
            "weather_height",
            "weather_upward",
            "weather_runoff",
            "weather_coverage",
            "occlusion_strength",
            "sss_color",
            "atmo_rim",
            "atmo_strength",
            "atmo_power",
            "slope_top",
            "slope_side",
            "slope_top_rough",
            "slope_side_rough",
            "slope_range",
            "height_range",
            "slope_noise",
            "skin_pores",
            "pore_scale",
            "skin_warmth",
            "skin_oil",
            "faces",
            "tag",
        ],
        "mirror" => &["axis", "union"],
        "pattern_linear" | "array" => &["count", "n", "step", "union"],
        "pattern_radial" | "radial" => &["count", "n", "r", "radius", "axis", "union"],
        "decimate" | "lod" => &["ratio", "faces", "target_faces"],
        "smooth" => &["angle", "weighted"],
        "pivot" => &["mode", "at"],
        "solidify" => &["t", "thickness", "offset", "open_top"],
        "deform" => &[
            "mode", "axis", "path", "corners", "angle", "factor", "subdivs",
        ],
        "displace" => &["scale", "strength", "octaves", "seed", "z_only"],
        "displace_tex" => &["tex", "path", "strength", "mid", "mid_level", "spherical", "z_only", "weight"],
        "weight_mask" => &["name", "mode", "axis", "min", "max", "invert"],
        "unwrap" | "uv" => &["angle", "margin"],
        "shrinkwrap" => &["target", "offset", "max_dist", "keep_above", "smooth_iters", "smooth"],
        "bridge" => &["loop_a", "loop_b", "twist"],
        "lattice" => &["dims", "displacements", "deltas", "min", "max"],
        "uv_project" => &["mode", "axis", "scale", "offset", "center"],
        "bake_ao" => &["samples", "max_dist", "bias", "seed"],
        "bake_curvature" => &[],
        "edge_wear" => &["gain", "bias", "samples", "max_dist", "ray_bias", "seed"],
        "tangents" => &["mode", "origin", "at", "axis"],
        "decal_anchor" | "anchor" => &["name", "size", "at", "origin", "normal", "up", "mode"],
        "vcolor" | "bake_color" => &[
            "color", "low", "high", "axis", "sun", "shadow", "ambient", "steps", "ao", "faces",
            "multiply",
        ],
        "remesh" => &["voxel_size", "size"],
        "bisect" => &["normal", "offset", "clear_inner"],
        "group" => &["path", "name", "pivot"],
        _ => return None,
    })
}

#[derive(Clone)]
struct MacroParam {
    name: String,
    default_range: Option<(usize, usize)>,
}

#[derive(Clone)]
struct MacroDef {
    params: Vec<MacroParam>,
    body_start: usize,
    body_end: usize,
}

struct NameOnlyMaterial {
    line: usize,
    material: sculta_core::Material,
    used: bool,
    other_owner: Option<String>,
}

struct Parser<'a> {
    toks: Vec<(Tok, usize)>,
    pos: usize,
    depth: usize,
    stmts: usize,
    comp_steps: usize,
    join_bytes_left: usize,
    macro_depth: usize,
    macro_calls: usize,
    scene: &'a mut Scene,
    vars: HashMap<String, Val>,
    macros: HashMap<String, MacroDef>,
    last_stmt_bare_selector: Option<(usize, String, String)>,
    current_target: Option<String>,
    pending_group: Option<(String, Option<sculta_core::Pivot>)>,
    bool_read_depth: usize,
    consumed_reads: Vec<String>,
    refined_reads: Vec<String>,
    invariant_err: Option<crate::LangError>,
    /// First name-only assignment for each material in this evaluation.
    name_only_mats: HashMap<String, NameOnlyMaterial>,
    /// Named material presets registered via `mat_def("name", ...)`.
    mat_defs: HashMap<String, sculta_core::Material>,
}

#[inline]
fn is_boolean_op(name: &str) -> bool {
    matches!(name, "add" | "union" | "cut" | "sub" | "diff" | "intersect")
}

#[inline]
fn is_inplace_refinement_op(name: &str) -> bool {
    matches!(
        name,
        "bevel"
            | "shell"
            | "extrude"
            | "inset"
            | "subsurf"
            | "subdiv"
            | "mat"
            | "material"
            | "color"
            | "decimate"
            | "lod"
            | "smooth"
            | "flat"
            | "solidify"
            | "deform"
            | "displace"
            | "displace_tex"
            | "weight_mask"
            | "unwrap"
            | "uv"
            | "shrinkwrap"
            | "bridge"
            | "lattice"
            | "uv_project"
            | "bake_ao"
            | "bake_curvature"
            | "edge_wear"
            | "remesh"
            | "bisect"
    )
}

impl<'a> Parser<'a> {
    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_PARSE_DEPTH {
            // A bracket or call enters two parser levels (pipe, then unary), and the
            // statement itself takes the first two.
            return Err(format!(
                "line {}: expression nesting exceeds limit ({MAX_PARSE_DEPTH} parser levels). \
                 Brackets and calls use two levels each, so they can nest about {} deep",
                self.line(),
                MAX_PARSE_DEPTH / 2 - 1
            ));
        }
        Ok(())
    }
    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].0
    }
    fn line(&self) -> usize {
        self.toks[self.pos].1
    }
    fn bump(&mut self) -> Tok {
        let t = self.toks[self.pos].0.clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }
    fn expect(&mut self, expected: &Tok) -> Result<(), String> {
        if self.peek() == expected {
            self.bump();
            Ok(())
        } else {
            Err(format!(
                "line {}: expected {}, got {}",
                self.line(),
                expected.describe(),
                self.peek().describe()
            ))
        }
    }

    fn run(&mut self) -> Result<(), String> {
        while !matches!(self.peek(), Tok::Eof) {
            while matches!(self.peek(), Tok::Newline) {
                self.bump();
            }
            if matches!(self.peek(), Tok::Eof) {
                break;
            }
            self.stmts += 1;
            let max_stmts = self.scene.max_statements;
            if max_stmts > 0 && self.stmts > max_stmts {
                return Err(format!(
                    "script exceeds maximum statement limit ({max_stmts})"
                ));
            }
            self.parse_stmt()?;
            if !matches!(self.peek(), Tok::Newline | Tok::Eof) {
                return Err(format!(
                    "line {}: unexpected {} after end of statement (one statement per line, or separate with ';')",
                    self.line(),
                    self.peek().describe()
                ));
            }
            while matches!(self.peek(), Tok::Newline) {
                self.bump();
            }
        }
        if let Some((line, name, sel)) = self.last_stmt_bare_selector.take() {
            let fallback = self.scene.last_part_name().unwrap_or("none").to_string();
            if self.scene.strict_manifold {
                return Err(format!(
                    "line {line}: '{name} = {sel}' evaluates to selector keyword '{sel}', not a part (no part '{name}' was created; export would fall back to '{fallback}')"
                ));
            }
            self.scene.push_warning(format!(
                "line {line}: '{name} = {sel}' evaluates to selector keyword '{sel}', not a part; exporting '{fallback}'"
            ));
        }
        self.warn_name_only_mats();
        Ok(())
    }

    /// Only warn when both definitions are used by faces in the final scene.
    /// A part can be replaced or deleted later in the script, and its palette
    /// can retain unused entries after reassignment.
    fn warn_name_only_mats(&mut self) {
        let mut checks = std::mem::take(&mut self.name_only_mats);
        if checks.is_empty() {
            return;
        }
        let mut previous = None;
        for node in self.scene.placed_nodes() {
            // Consecutive instances share their prototype.
            if previous.is_some_and(|mesh| Arc::ptr_eq(mesh, node.mesh)) {
                continue;
            }
            previous = Some(node.mesh);
            let materials = &node.mesh.materials;
            if !materials.iter().any(|m| checks.contains_key(&m.name)) {
                continue;
            }
            let mut used = vec![false; materials.len()];
            for face in &node.mesh.faces {
                if let Some(slot) = used.get_mut(face.mat_id as usize) {
                    *slot = true;
                }
            }
            for (mat, active) in materials.iter().zip(used) {
                if !active {
                    continue;
                }
                let Some(check) = checks.get_mut(&mat.name) else {
                    continue;
                };
                if *mat == check.material {
                    check.used = true;
                } else if check.other_owner.is_none() {
                    check.other_owner = Some(node.name.to_owned());
                }
            }
        }
        let mut conflicts: Vec<_> = checks
            .into_iter()
            .filter_map(|(name, check)| {
                check
                    .other_owner
                    .filter(|_| check.used)
                    .map(|owner| (check.line, name, owner))
            })
            .collect();
        conflicts.sort_unstable();
        for (line, name, owner) in conflicts {
            self.scene.push_warning(format!(
                "line {line}: mat(\"{name}\") with only a name creates a default material. To reuse the material on {owner}, repeat its arguments."
            ));
        }
    }

    fn map_scene_err(&mut self, ctx: &str, err: sculta_core::SceneError) -> String {
        let typed = crate::LangError::from_scene(ctx, err);
        let msg = typed.to_string();
        if typed.is_invariant_violation() {
            self.invariant_err = Some(typed);
        }
        msg
    }

    fn register_building_parts(
        &mut self,
        prefix: &str,
        spec: &sculta_core::env::BuildingSpec,
        offset: Vec3,
        ctx: &str,
    ) -> Result<(), String> {
        use sculta_core::env::{generate_building, BoxKind};
        use sculta_core::primitives::make_box;

        let boxes = generate_building(spec);
        let kinds = [
            (
                BoxKind::Wall,
                "wall",
                sculta_core::Material {
                    name: "wall".to_string(),
                    color: [0.72, 0.70, 0.66, 1.0],
                    ..sculta_core::Material::default()
                },
            ),
            (
                BoxKind::Floor,
                "floor",
                sculta_core::Material {
                    name: "floor".to_string(),
                    color: [0.55, 0.55, 0.55, 1.0],
                    ..sculta_core::Material::default()
                },
            ),
            (
                BoxKind::Roof,
                "roof",
                sculta_core::Material {
                    name: "roof".to_string(),
                    color: [0.25, 0.25, 0.28, 1.0],
                    ..sculta_core::Material::default()
                },
            ),
            (
                BoxKind::Window,
                "window",
                sculta_core::Material {
                    name: "window".to_string(),
                    color: [0.35, 0.55, 0.75, 1.0],
                    metallic: 0.0,
                    roughness: 0.1,
                    ..sculta_core::Material::default()
                },
            ),
            (
                BoxKind::Door,
                "door",
                sculta_core::Material {
                    name: "door".to_string(),
                    color: [0.4, 0.25, 0.12, 1.0],
                    ..sculta_core::Material::default()
                },
            ),
        ];

        for (kind, suffix, mat) in kinds {
            let mut acc = PolyMesh::new();
            let mut count = 0usize;
            for b in boxes.iter().filter(|b| b.kind == kind) {
                let raw_sx = f64::from(b.max[0] - b.min[0]);
                let raw_sy = f64::from(b.max[1] - b.min[1]);
                let raw_sz = f64::from(b.max[2] - b.min[2]);
                // Tiny inset avoids coplanar touching between adjacent boxes in strict mode.
                let inset = 1e-4;
                let sx = if raw_sx > 4.0 * inset { raw_sx - 2.0 * inset } else { raw_sx };
                let sy = if raw_sy > 4.0 * inset { raw_sy - 2.0 * inset } else { raw_sy };
                let sz = if raw_sz > 4.0 * inset { raw_sz - 2.0 * inset } else { raw_sz };
                let cx = 0.5 * f64::from(b.min[0] + b.max[0]) + offset.x;
                let cy = 0.5 * f64::from(b.min[1] + b.max[1]) + offset.y;
                let cz = 0.5 * f64::from(b.min[2] + b.max[2]) + offset.z;
                let mut bm = make_box(sx, sy, sz, 1);
                bm.translate(Vec3::new(cx, cy, cz));
                acc.append_mesh(&bm);
                count += 1;
            }
            if count == 0 {
                continue;
            }
            acc.placement_count = count;
            acc.assign_material(mat, None);
            let part_name = format!("{prefix}_{suffix}");
            self.scene
                .set_part_certified(part_name.clone(), acc, None)
                .map_err(|e| self.map_scene_err(ctx, e))?;
            if let Ok(arc_mesh) = self.scene.get_part(&part_name) {
                self.vars.insert(part_name, Val::Mesh(Arc::clone(arc_mesh)));
            }
        }
        Ok(())
    }

    fn parse_stmt(&mut self) -> Result<(), String> {
        let stmt_line = self.line();
        self.last_stmt_bare_selector = None;
        self.current_target = None;
        self.pending_group = None;
        self.consumed_reads.clear();
        self.refined_reads.clear();
        // Check `def name(p1, p2=default) = expr`
        if matches!(self.peek(), Tok::Ident(s) if s == "def")
            && !matches!(self.toks.get(self.pos + 1).map(|t| &t.0), Some(Tok::Eq))
        {
            return self.parse_def_stmt();
        }
        if matches!(
            self.toks.get(self.pos..self.pos + 3),
            Some([(Tok::Ident(f), _), (Tok::Ident(_), _), (Tok::Ident(inkw), _)])
                if f == "for" && inkw == "in"
        ) {
            return Err(pipe_expr::statement_for_error(stmt_line));
        }
        // Check `ID = expr`
        if let Tok::Ident(name) = self.peek().clone() {
            if self.pos + 1 < self.toks.len() && matches!(self.toks[self.pos + 1].0, Tok::Eq) {
                if is_reserved_constant(&name) {
                    return Err(format!(
                        "line {stmt_line}: cannot assign to built-in constant '{name}'"
                    ));
                }
                self.bump(); // ident
                self.bump(); // '='
                self.current_target = Some(name.clone());
                let rhs_start = self.pos;
                let (val, val_certs) = self.parse_pipe_certified()?;
                let rhs_end = self.pos;
                if rhs_end == rhs_start + 1 {
                    if let Tok::Ident(ref rhs_id) = self.toks[rhs_start].0 {
                        if is_bare_selector_kw(rhs_id) && matches!(&val, Val::Str(s) | Val::BareAxis(s) if s == rhs_id)
                        {
                            self.last_stmt_bare_selector =
                                Some((stmt_line, name.clone(), rhs_id.clone()));
                        }
                    }
                }
                let stored_val = match val {
                    Val::Mesh(mut m) => {
                        if !name.starts_with('_') {
                            let ctx = format!("line {stmt_line}");
                            self.scene
                                .set_part_certified(name.clone(), Arc::unwrap_or_clone(m), val_certs)
                                .map_err(|e| self.map_scene_err(&ctx, e))?;
                            if let Some((grp, pivot)) = self.pending_group.take() {
                                self.scene
                                    .set_part_group(&name, &grp)
                                    .map_err(|e| self.map_scene_err(&ctx, e))?;
                                if let Some(pivot) = pivot {
                                    self.scene
                                        .set_group_pivot(&grp, pivot)
                                        .map_err(|e| self.map_scene_err(&ctx, e))?;
                                }
                            }
                            crate::bare_expr::mark_provenance(
                                self.scene,
                                &name,
                                std::mem::take(&mut self.consumed_reads),
                                std::mem::take(&mut self.refined_reads),
                            );
                            // Keep Parser::vars synced with the winding-corrected mesh stored in Scene.
                            Val::Mesh(Arc::clone(
                                self.scene
                                    .get_part(&name)
                                    .map_err(|e| format!("line {stmt_line}: {e}"))?,
                            ))
                        } else {
                            if let Some((si, mf)) = val_certs {
                                if let Some(inner) = Arc::get_mut(&mut m) {
                                    inner.add_certificates(si, mf);
                                }
                            }
                            Val::Mesh(m)
                        }
                    }
                    Val::Num(n) => {
                        if !name.starts_with('_') && n.is_finite() {
                            self.scene.set_scalar(name.clone(), n);
                        }
                        Val::Num(n)
                    }
                    other => other,
                };
                self.vars.insert(name, stored_val);
                return Ok(());
            }
        }
        let expr_start = self.pos;
        let (val, val_certs) = self.parse_pipe_certified()?;
        match val {
            // A single standalone mesh in an empty scene is the implicit result.
            Val::Mesh(m) if self.scene.last_part_name().is_none() => {
                let ctx = format!("line {stmt_line}");
                self.scene
                    .set_part_certified("result", Arc::unwrap_or_clone(m), val_certs)
                    .map_err(|e| self.map_scene_err(&ctx, e))?;
                crate::bare_expr::mark_provenance(
                    self.scene,
                    "result",
                    std::mem::take(&mut self.consumed_reads),
                    std::mem::take(&mut self.refined_reads),
                );
            }
            Val::Mesh(_) => {
                let head = match &self.toks[expr_start..self.pos] {
                    // Reading an existing part does not create geometry.
                    [(Tok::Ident(id), _)] if self.scene.get_part(id).is_ok() => return Ok(()),
                    [(Tok::Ident(id), _), (Tok::Pipe, _), (Tok::Ident(op), _), rest @ ..]
                        if !id.starts_with('_') =>
                    {
                        let chained = rest.iter().any(|(t, _)| matches!(t, Tok::Pipe));
                        Some((id.as_str(), op.as_str(), chained))
                    }
                    _ => None,
                };
                return Err(crate::bare_expr::discarded_expr_error(stmt_line, head));
            }
            Val::List(items) if items.iter().any(Val::contains_mesh) => {
                return Err(format!(
                    "line {stmt_line}: standalone mesh list would be discarded. Assign it to a variable or combine it with 'part = union([...])'."
                ));
            }
            _ => {}
        }
        Ok(())
    }

    fn parse_def_stmt(&mut self) -> Result<(), String> {
        let def_line = self.line();
        self.bump(); // 'def'
        let macro_name = match self.bump() {
            Tok::Ident(s) => s,
            other => {
                return Err(format!(
                    "line {def_line}: expected macro name after 'def', got {}",
                    other.describe()
                ))
            }
        };
        if is_builtin_name(&macro_name) {
            return Err(format!(
                "line {def_line}: cannot redefine built-in '{macro_name}'"
            ));
        }
        self.expect(&Tok::LParen)?;
        let mut params: Vec<MacroParam> = Vec::new();
        let mut seen_default = false;
        while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
            let p_line = self.line();
            let pname = match self.bump() {
                Tok::Ident(s) => s,
                other => {
                    return Err(format!(
                        "line {p_line}: expected parameter name in macro '{macro_name}', got {}",
                        other.describe()
                    ))
                }
            };
            if params.iter().any(|p| p.name == pname) {
                return Err(format!(
                    "line {p_line}: duplicate parameter '{pname}' in macro '{macro_name}'"
                ));
            }
            let default_range = if matches!(self.peek(), Tok::Eq) {
                self.bump(); // '='
                let d_start = self.pos;
                let mut p_depth = 0usize;
                let mut b_depth = 0usize;
                while !matches!(self.peek(), Tok::Eof) {
                    if p_depth == 0
                        && b_depth == 0
                        && matches!(self.peek(), Tok::Comma | Tok::RParen)
                    {
                        break;
                    }
                    match self.peek() {
                        Tok::LParen => p_depth += 1,
                        Tok::RParen => p_depth = p_depth.saturating_sub(1),
                        Tok::LBracket => b_depth += 1,
                        Tok::RBracket => b_depth = b_depth.saturating_sub(1),
                        _ => {}
                    }
                    self.bump();
                }
                let d_end = self.pos;
                if d_start == d_end {
                    return Err(format!(
                        "line {p_line}: missing default expression for parameter '{pname}' in macro '{macro_name}'"
                    ));
                }
                seen_default = true;
                Some((d_start, d_end))
            } else {
                if seen_default {
                    return Err(format!(
                        "line {p_line}: non-default parameter '{pname}' follows default parameter in macro '{macro_name}'"
                    ));
                }
                None
            };
            params.push(MacroParam {
                name: pname,
                default_range,
            });
            if matches!(self.peek(), Tok::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(&Tok::RParen)?;
        self.expect(&Tok::Eq)?;
        let body_start = self.pos;
        let mut p_depth = 0usize;
        let mut b_depth = 0usize;
        while !matches!(self.peek(), Tok::Newline | Tok::Eof) {
            match self.peek() {
                Tok::LParen => p_depth += 1,
                Tok::RParen => {
                    if p_depth == 0 {
                        return Err(format!(
                            "line {}: unmatched ')' in macro '{macro_name}'",
                            self.line()
                        ));
                    }
                    p_depth -= 1;
                }
                Tok::LBracket => b_depth += 1,
                Tok::RBracket => {
                    if b_depth == 0 {
                        return Err(format!(
                            "line {}: unmatched ']' in macro '{macro_name}'",
                            self.line()
                        ));
                    }
                    b_depth -= 1;
                }
                _ => {}
            }
            self.bump();
        }
        if p_depth != 0 || b_depth != 0 {
            return Err(format!(
                "line {def_line}: unclosed delimiter in macro '{macro_name}'"
            ));
        }
        let body_end = self.pos;
        if body_start == body_end {
            return Err(format!(
                "line {def_line}: macro '{macro_name}' requires a body expression after '='"
            ));
        }
        self.macros.insert(
            macro_name,
            MacroDef {
                params,
                body_start,
                body_end,
            },
        );
        Ok(())
    }

    fn parse_pipe(&mut self) -> Result<Val, String> {
        let (mut val, certs) = self.parse_pipe_certified()?;
        if let (Val::Mesh(ref mut m), Some((si, mf))) = (&mut val, certs) {
            if let Some(inner) = Arc::get_mut(m) {
                inner.add_certificates(si, mf);
            }
        }
        Ok(val)
    }

    fn parse_pipe_certified(&mut self) -> Result<(Val, Option<(bool, bool)>), String> {
        self.enter()?;
        let res = (|| {
            let head_start = self.pos;
            let mut cur = self.parse_add()?;
            let head_ident = if self.pos == head_start + 1 {
                if let Tok::Ident(ref id) = self.toks[head_start].0 {
                    Some(id.clone())
                } else {
                    None
                }
            } else {
                None
            };
            let mut used_bool_op = false;
            let mut used_refine_op = false;
            let mut pipe_certs: Option<(bool, bool)> = None;
            let mut first_pipe = true;
            while matches!(self.peek(), Tok::Pipe) {
                self.bump();
                let line = self.line();
                let op_name = match self.bump() {
                    Tok::Ident(s) => s,
                    other => {
                        return Err(format!(
                            "line {line}: expected op name after '|', got {}",
                            other.describe()
                        ))
                    }
                };
                let is_bool = is_boolean_op(&op_name);
                if is_inplace_refinement_op(&op_name) {
                    used_refine_op = true;
                }
                if is_bool {
                    self.bool_read_depth += 1;
                }
                let args_res = self.parse_call_args();
                if is_bool {
                    self.bool_read_depth = self.bool_read_depth.saturating_sub(1);
                    used_bool_op = true;
                }
                let (pos_args, kw_args) = args_res?;
                let was_list = matches!(cur, Val::List(_));
                let base = self.mesh_or_union(cur, &format!("line {line}: pipe into '{op_name}'"))?;
                if was_list
                    && pos_args.is_empty()
                    && kw_args.is_empty()
                    && matches!(op_name.as_str(), "add" | "union")
                {
                    first_pipe = false;
                    pipe_certs = None;
                    cur = Val::Mesh(base);
                    continue;
                }
                let in_certs = if first_pipe {
                    head_ident
                        .as_deref()
                        .and_then(|id| self.scene.part_certificates_for_arc(id, &base))
                } else {
                    pipe_certs
                };
                first_pipe = false;
                let (next_mesh, next_certs) =
                    self.apply_pipe_op_certified(base, in_certs, &op_name, pos_args, kw_args, line)?;
                pipe_certs = next_certs;
                cur = Val::Mesh(Arc::new(next_mesh));
            }
            if let Some(id) = head_ident {
                if self.scene.get_part(&id).is_ok() {
                    if used_bool_op {
                        self.consumed_reads.push(id);
                    } else if used_refine_op {
                        self.refined_reads.push(id);
                    }
                }
            }
            Ok((cur, pipe_certs))
        })();
        self.leave();
        res
    }

    fn parse_add(&mut self) -> Result<Val, String> {
        let mut lhs = self.parse_mul()?;
        while matches!(self.peek(), Tok::Plus | Tok::Minus) {
            let line = self.line();
            let op = self.bump();
            let rhs = self.parse_mul()?;
            let ctx = format!("line {line}: arithmetic");
            // `"book_" + n` joins strings (and numbers) so a palette macro can
            // mint a distinct material name per colour (#445). `-` never joins.
            if op == Tok::Plus && (matches!(lhs, Val::Str(_)) || matches!(rhs, Val::Str(_))) {
                let mut text = lhs.into_concat_text(&ctx)?;
                let suffix = rhs.into_concat_text(&ctx)?;
                self.join_bytes_left = self.join_bytes_left
                    .checked_sub(text.len().saturating_add(suffix.len()))
                    .ok_or_else(|| format!("{ctx}: string joins exceed {MAX_JOIN_BYTES} bytes per evaluation"))?;
                text.push_str(&suffix);
                lhs = Val::Str(text);
                continue;
            }
            lhs = match (op, lhs, rhs) {
                (Tok::Plus, Val::List(xs), Val::List(ys)) => {
                    Val::List(pipe_expr::concat_lists(xs, ys, MAX_BATCH_POINTS, &ctx)?)
                }
                (Tok::Plus, Val::List(_), _) | (Tok::Plus, _, Val::List(_)) => {
                    return Err(format!("{ctx}: '+' requires two numbers or two lists"));
                }
                (op, l, r) => {
                    let a = l.as_num(&ctx)?;
                    let b = r.as_num(&ctx)?;
                    let v = if op == Tok::Plus { a + b } else { a - b };
                    Val::Num(check_finite(v, &ctx)?)
                }
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Val, String> {
        let mut lhs = self.parse_unary()?;
        while matches!(
            self.peek(),
            Tok::Star | Tok::Slash | Tok::SlashSlash | Tok::Percent
        ) {
            let line = self.line();
            let op = self.bump();
            let rhs = self.parse_unary()?;
            let ctx = format!("line {line}: arithmetic");
            let a = lhs.as_num(&ctx)?;
            let b = rhs.as_num(&ctx)?;
            let r = match op {
                Tok::Star => a * b,
                Tok::Slash => a / b,
                Tok::SlashSlash => {
                    pipe_expr::floored_div(a, b).ok_or_else(|| format!("{ctx}: '//' by zero"))?
                }
                _ => pipe_expr::floored_rem(a, b).ok_or_else(|| format!("{ctx}: '%' by zero"))?,
            };
            lhs = Val::Num(check_finite(r, &ctx)?);
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Val, String> {
        self.enter()?;
        let res = if matches!(self.peek(), Tok::Minus) {
            let line = self.line();
            self.bump();
            let v = self.parse_unary()?;
            match v {
                Val::Str(ref s) | Val::BareAxis(ref s) if matches!(s.as_str(), "x" | "y" | "z") => {
                    Ok(Val::Str(format!("-{s}")))
                }
                other => Ok(Val::Num(-other.as_num(&format!("line {line}: unary '-'"))?)),
            }
        } else if matches!(self.peek(), Tok::Plus) {
            self.bump();
            self.parse_unary()
        } else {
            self.parse_atom()
        };
        self.leave();
        res
    }

    fn parse_atom(&mut self) -> Result<Val, String> {
        let line = self.line();
        match self.bump() {
            Tok::Num(n) => Ok(Val::Num(n)),
            Tok::Str(s) => Ok(Val::Str(s)),
            Tok::LParen => {
                if matches!(self.peek(), Tok::RParen) {
                    self.bump();
                    return Ok(Val::List(Vec::new()));
                }
                let first = self.parse_pipe()?;
                if matches!(self.peek(), Tok::Comma) {
                    let mut items = vec![first];
                    while matches!(self.peek(), Tok::Comma) {
                        self.bump();
                        if matches!(self.peek(), Tok::RParen) {
                            break;
                        }
                        items.push(self.parse_pipe()?);
                    }
                    self.expect(&Tok::RParen)?;
                    Ok(Val::List(items))
                } else {
                    self.expect(&Tok::RParen)?;
                    Ok(first)
                }
            }
            Tok::LBracket => {
                if let Some(for_pos) = self.find_list_comp_for() {
                    return self.parse_list_comp(self.pos, for_pos, line);
                }
                let mut items = Vec::new();
                while !matches!(self.peek(), Tok::RBracket | Tok::Eof) {
                    items.push(self.parse_pipe()?);
                    if matches!(self.peek(), Tok::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect(&Tok::RBracket)?;
                Ok(Val::List(items))
            }
            Tok::Ident(id) => {
                if matches!(self.peek(), Tok::LParen) {
                    let is_bool = is_boolean_op(&id);
                    if is_bool {
                        self.bool_read_depth += 1;
                    }
                    let args_res = self.parse_call_args_named();
                    if is_bool {
                        self.bool_read_depth = self.bool_read_depth.saturating_sub(1);
                    }
                    let (pos_args, kw_args, arg_names) = args_res?;
                    if is_inplace_refinement_op(&id) {
                        if let Some(Some(src_name)) = arg_names.pos.first() {
                            if self.scene.get_part(src_name).is_ok() {
                                self.refined_reads.push(src_name.clone());
                            }
                        }
                    }
                    return self.eval_call(&id, pos_args, kw_args, &arg_names, line);
                }
                match id.as_str() {
                    "true" | "True" => Ok(Val::Bool(true)),
                    "false" | "False" => Ok(Val::Bool(false)),
                    "pi" | "PI" => Ok(Val::Num(PI)),
                    _ => {
                        if let Some(v) = self.vars.get(&id) {
                            if self.bool_read_depth > 0 && self.scene.get_part(&id).is_ok() {
                                self.consumed_reads.push(id.clone());
                            }
                            Ok(v.clone())
                        } else if let Ok(m) = self.scene.get_part(&id) {
                            if self.bool_read_depth > 0 {
                                self.consumed_reads.push(id.clone());
                            }
                            Ok(Val::Mesh(Arc::clone(m)))
                        } else if matches!(id.as_str(), "x" | "y" | "z") {
                            Ok(Val::BareAxis(id))
                        } else if is_bare_selector_kw(id.as_str()) {
                            Ok(Val::Str(id))
                        } else {
                            let mut candidates: Vec<String> = self.vars.keys().cloned().collect();
                            for p in self.scene.part_names() {
                                if !self.vars.contains_key(&p) {
                                    candidates.push(p);
                                }
                            }
                            let lower = id.to_lowercase();
                            let best = candidates
                                .iter()
                                .map(|k| (edit_distance(&lower, &k.to_lowercase()), k.as_str()))
                                .min();
                            let hint = match best {
                                Some((d, k)) if d <= 2.max(id.len() / 3) => format!(" (did you mean '{k}'?)"),
                                _ if id.starts_with('_') => {
                                    " (`_`-prefixed names are local to a single eval and are not saved to the scene)"
                                        .into()
                                }
                                _ => String::new(),
                            };
                            Err(format!("line {line}: unknown identifier '{id}'{hint}"))
                        }
                    }
                }
            }
            other => Err(format!("line {line}: unexpected {}", other.describe())),
        }
    }

    /// Look ahead from just after `[` for a top-level `for` keyword before any depth-0 `,` or `]`.
    fn find_list_comp_for(&self) -> Option<usize> {
        let mut k = self.pos;
        let mut p_depth = 0usize;
        let mut b_depth = 0usize;
        while k < self.toks.len() {
            match &self.toks[k].0 {
                Tok::Eof => return None,
                Tok::LParen => p_depth += 1,
                Tok::RParen => p_depth = p_depth.saturating_sub(1),
                Tok::LBracket => b_depth += 1,
                Tok::RBracket => {
                    if b_depth == 0 && p_depth == 0 {
                        return None;
                    }
                    b_depth = b_depth.saturating_sub(1);
                }
                Tok::Comma if p_depth == 0 && b_depth == 0 => return None,
                Tok::Ident(s) if p_depth == 0 && b_depth == 0 && s == "for" => return Some(k),
                _ => {}
            }
            k += 1;
        }
        None
    }

    fn parse_list_comp(
        &mut self,
        body_start: usize,
        for_pos: usize,
        line: usize,
    ) -> Result<Val, String> {
        let ctx = format!("line {line}: list comprehension");
        if body_start == for_pos {
            return Err(format!("{ctx}: missing expression before 'for'"));
        }
        self.pos = for_pos + 1; // past 'for'
        let (var_names, unpack) = self.parse_comp_targets(&ctx)?;
        match self.bump() {
            Tok::Ident(ref s) if s == "in" => {}
            other => {
                return Err(format!(
                    "{ctx}: expected 'in' after '{}', got {}",
                    var_names.join(", "),
                    other.describe()
                ))
            }
        }
        let items = if matches!(self.peek(), Tok::Ident(s) if s == "range")
            && matches!(self.toks.get(self.pos + 1).map(|t| &t.0), Some(Tok::LParen))
        {
            self.bump(); // "range"
            let (r_pos, r_kw) = self.parse_call_args()?;
            self.expect(&Tok::RBracket)?;
            pipe_expr::expand_range(r_pos, r_kw, MAX_COMP_ITERS, &ctx)?
        } else {
            let iter_val = self.parse_pipe()?;
            self.expect(&Tok::RBracket)?;
            pipe_expr::expect_comp_list(iter_val, MAX_COMP_ITERS, &ctx)?
        };
        let after_bracket = self.pos;

        let prev_vars: Vec<(String, Option<Val>)> = var_names
            .iter()
            .map(|n| (n.clone(), self.vars.get(n).cloned()))
            .collect();
        let item_count = items.len();
        let eval_res: Result<Vec<Val>, String> = (|| {
            let mut out = Vec::with_capacity(items.len());
            for (idx, item) in items.into_iter().enumerate() {
                self.comp_steps += 1;
                if self.comp_steps > MAX_TOTAL_COMP_STEPS {
                    return Err(format!(
                        "{ctx}: total list comprehension iterations exceed limit ({MAX_TOTAL_COMP_STEPS})"
                    ));
                }
                if !unpack {
                    self.vars.insert(var_names[0].clone(), item);
                } else {
                    let values = pipe_expr::unpack_comp_item(item, var_names.len(), idx, item_count, &ctx)?;
                    for (name, v) in var_names.iter().zip(values) {
                        self.vars.insert(name.clone(), v);
                    }
                }
                self.pos = body_start;
                let item_val = self.parse_pipe()?;
                if self.pos != for_pos {
                    return Err(format!(
                        "line {}: unexpected {} before 'for' in list comprehension",
                        self.line(),
                        self.peek().describe()
                    ));
                }
                out.push(item_val);
            }
            Ok(out)
        })();

        for (name, prev) in prev_vars {
            match prev {
                Some(v) => {
                    self.vars.insert(name, v);
                }
                None => {
                    self.vars.remove(&name);
                }
            }
        }
        self.pos = after_bracket;
        Ok(Val::List(eval_res?))
    }

    /// Loop targets after `for`: `x`, `x, z`, `(x, z)`, `(x, z,)` or `(x,)`.
    /// Returns the target names and whether elements must be unpacked (true when
    /// a comma was present, so `(x)` binds whole elements while `(x,)` unpacks 1-tuples).
    fn parse_comp_targets(&mut self, ctx: &str) -> Result<(Vec<String>, bool), String> {
        let parenthesized = matches!(self.peek(), Tok::LParen);
        if parenthesized {
            self.bump();
        }
        let mut names: Vec<String> = Vec::new();
        let mut saw_comma = false;
        loop {
            let after = match (names.is_empty(), parenthesized) {
                (true, false) => "'for'",
                (true, true) => "'('",
                (false, _) => "','",
            };
            let name = match self.bump() {
                Tok::Ident(s) if !matches!(s.as_str(), "for" | "in" | "def") => s,
                other => {
                    return Err(format!(
                        "{ctx}: expected loop variable name after {after}, got {}",
                        other.describe()
                    ))
                }
            };
            if names.contains(&name) {
                return Err(format!("{ctx}: loop variable '{name}' is named twice"));
            }
            names.push(name);
            if matches!(self.peek(), Tok::Comma) {
                self.bump();
                saw_comma = true;
                if parenthesized && matches!(self.peek(), Tok::RParen) {
                    break;
                }
            } else {
                break;
            }
        }
        if parenthesized {
            self.expect(&Tok::RParen)?;
        }
        Ok((names, saw_comma))
    }

    fn eval_macro_call(
        &mut self,
        name: &str,
        mdef: MacroDef,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        line: usize,
    ) -> Result<Val, String> {
        let ctx = format!("line {line}: {name}()");
        if self.macro_depth >= MAX_MACRO_DEPTH {
            return Err(format!(
                "{ctx}: macro call depth exceeds limit ({MAX_MACRO_DEPTH})"
            ));
        }
        self.macro_calls += 1;
        if self.macro_calls > MAX_MACRO_CALLS {
            return Err(format!(
                "{ctx}: total macro calls exceed limit ({MAX_MACRO_CALLS})"
            ));
        }
        if pos.len() > mdef.params.len() {
            return Err(format!(
                "{ctx}: takes at most {} positional argument(s), got {}",
                mdef.params.len(),
                pos.len()
            ));
        }
        let param_names: Vec<&str> = mdef.params.iter().map(|p| p.name.as_str()).collect();
        check_allowed_kwargs(&kw, &param_names, &ctx)?;
        for (i, p) in mdef.params.iter().enumerate() {
            if i < pos.len() && kw.contains_key(&p.name) {
                return Err(format!(
                    "{ctx}: parameter '{}' passed both positionally and by keyword",
                    p.name
                ));
            }
        }

        let saved_pos = self.pos;
        self.macro_depth += 1;
        let mut shadowed: Vec<(String, Option<Val>)> = Vec::with_capacity(mdef.params.len());

        let result: Result<Val, String> = (|| {
            for (i, param) in mdef.params.iter().enumerate() {
                let val = if i < pos.len() {
                    pos[i].clone()
                } else if let Some(v) = kw.get(&param.name) {
                    v.clone()
                } else if let Some((d_start, d_end)) = param.default_range {
                    self.pos = d_start;
                    let v = self.parse_pipe()?;
                    if self.pos != d_end {
                        return Err(format!(
                            "line {}: unexpected {} in default value for parameter '{}'",
                            self.line(),
                            self.peek().describe(),
                            param.name
                        ));
                    }
                    v
                } else {
                    return Err(format!("{ctx}: missing required argument '{}'", param.name));
                };
                let old = self.vars.insert(param.name.clone(), val);
                shadowed.push((param.name.clone(), old));
            }
            self.pos = mdef.body_start;
            let val = self.parse_pipe()?;
            if self.pos != mdef.body_end {
                return Err(format!(
                    "line {}: unexpected {} in body of macro '{name}'",
                    self.line(),
                    self.peek().describe()
                ));
            }
            Ok(val)
        })();

        for (pname, old) in shadowed.into_iter().rev() {
            match old {
                Some(v) => {
                    self.vars.insert(pname, v);
                }
                None => {
                    self.vars.remove(&pname);
                }
            }
        }
        self.pos = saved_pos;
        self.macro_depth = self.macro_depth.saturating_sub(1);
        result
    }

    fn parse_call_args(&mut self) -> Result<(Vec<Val>, HashMap<String, Val>), String> {
        let (pos, kw, _) = self.parse_call_args_named()?;
        Ok((pos, kw))
    }

    fn parse_call_args_named(&mut self) -> Result<ParsedCallArgs, String> {
        self.expect(&Tok::LParen)?;
        let mut pos_args = Vec::new();
        let mut kw_args = HashMap::new();
        let mut names = ArgNames::default();
        while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
            if let Tok::Ident(k) = self.peek().clone() {
                if self.pos + 1 < self.toks.len() && matches!(self.toks[self.pos + 1].0, Tok::Eq) {
                    if kw_args.contains_key(&k) {
                        return Err(format!(
                            "line {}: duplicate keyword argument '{k}'",
                            self.line()
                        ));
                    }
                    self.bump();
                    self.bump();
                    let arg_start = self.pos;
                    let v = self.parse_pipe()?;
                    if self.pos == arg_start + 1 {
                        if let Tok::Ident(ref id) = self.toks[arg_start].0 {
                            names.kw.insert(k.clone(), id.clone());
                        }
                    }
                    kw_args.insert(k, v);
                } else {
                    let arg_start = self.pos;
                    let v = self.parse_pipe()?;
                    let arg_name = if self.pos == arg_start + 1 {
                        if let Tok::Ident(ref id) = self.toks[arg_start].0 {
                            Some(id.clone())
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    pos_args.push(v);
                    names.pos.push(arg_name);
                }
            } else {
                let arg_start = self.pos;
                let v = self.parse_pipe()?;
                let arg_name = if self.pos == arg_start + 1 {
                    if let Tok::Ident(ref id) = self.toks[arg_start].0 {
                        Some(id.clone())
                    } else {
                        None
                    }
                } else {
                    None
                };
                pos_args.push(v);
                names.pos.push(arg_name);
            }
            if matches!(self.peek(), Tok::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(&Tok::RParen)?;
        Ok((pos_args, kw_args, names))
    }

    fn eval_call(
        &mut self,
        name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        arg_names: &ArgNames,
        line: usize,
    ) -> Result<Val, String> {
        self.eval_call_inner(name, pos, kw, arg_names, line)
            .map_err(|err| attach_topic_usage_hint(name, err))
    }

    fn eval_call_inner(
        &mut self,
        name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        arg_names: &ArgNames,
        line: usize,
    ) -> Result<Val, String> {
        if let Some(mdef) = self.macros.get(name).cloned() {
            return self.eval_macro_call(name, mdef, pos, kw, line);
        }
        let ctx = format!("line {line}: {name}()");
        if let Some(allowed) = allowed_call_kwargs(name) {
            check_allowed_kwargs(&kw, allowed, &ctx)?;
        }
        check_positional_count(
            pos.len(),
            max_call_positional(name),
            allowed_call_kwargs(name),
            &ctx,
        )?;
        let get_num_any = |idx: usize, keys: &[&str], def: Option<f64>| -> Result<f64, String> {
            for &k in keys {
                if let Some(v) = kw.get(k) {
                    return v.as_num(&ctx);
                }
            }
            if idx < pos.len() {
                pos[idx].as_num(&ctx)
            } else if let Some(d) = def {
                Ok(d)
            } else {
                Err(format!("{ctx}: missing argument '{}' (pos {idx})", keys[0]))
            }
        };
        let get_num = |idx: usize, key: &str, def: Option<f64>| -> Result<f64, String> {
            get_num_any(idx, &[key], def)
        };

        // Math helpers & spatial inspection queries
        match name {
            "sqrt" => {
                return Ok(Val::Num(check_finite(
                    get_num(0, "x", None)?.sqrt(),
                    "sqrt",
                )?))
            }
            "sin" => return Ok(Val::Num(check_finite(get_num(0, "x", None)?.sin(), "sin")?)),
            "cos" => return Ok(Val::Num(check_finite(get_num(0, "x", None)?.cos(), "cos")?)),
            "tan" => return Ok(Val::Num(check_finite(get_num(0, "x", None)?.tan(), "tan")?)),
            "asin" => {
                return Ok(Val::Num(check_finite(
                    get_num(0, "x", None)?.asin(),
                    "asin",
                )?))
            }
            "acos" => {
                return Ok(Val::Num(check_finite(
                    get_num(0, "x", None)?.acos(),
                    "acos",
                )?))
            }
            "atan" => {
                return Ok(Val::Num(check_finite(
                    get_num(0, "x", None)?.atan(),
                    "atan",
                )?))
            }
            "atan2" => {
                let y = get_num(0, "y", None)?;
                let x = get_num(1, "x", None)?;
                return Ok(Val::Num(check_finite(y.atan2(x), "atan2")?));
            }
            "abs" => return Ok(Val::Num(get_num(0, "x", None)?.abs())),
            "deg" => {
                return Ok(Val::Num(check_finite(
                    get_num(0, "x", None)?.to_degrees(),
                    "deg",
                )?))
            }
            "rad" => return Ok(Val::Num(get_num(0, "x", None)?.to_radians())),
            "floor" | "ceil" | "round" => {
                let x = get_num(0, "x", None)?;
                let r = match name {
                    "floor" => x.floor(),
                    "ceil" => x.ceil(),
                    _ => x.round(),
                };
                return finite_result(r, &ctx);
            }
            "min" | "max" => {
                if pos.len() < 2 {
                    return Err(format!(
                        "{ctx}: takes at least 2 positional arguments, got {}",
                        pos.len()
                    ));
                }
                let mut acc = if name == "min" {
                    f64::INFINITY
                } else {
                    f64::NEG_INFINITY
                };
                for v in &pos {
                    let x = v.as_num(&ctx)?;
                    acc = if name == "min" {
                        acc.min(x)
                    } else {
                        acc.max(x)
                    };
                }
                return finite_result(acc, &ctx);
            }
            "clamp" => {
                let x = get_num(0, "x", None)?;
                let lo = get_num(1, "lo", None)?;
                let hi = get_num(2, "hi", None)?;
                if lo > hi {
                    return Err(format!(
                        "{ctx}: lo ({lo}) must not be greater than hi ({hi})"
                    ));
                }
                // max/min rather than f64::clamp, which panics on a NaN bound.
                return finite_result(x.max(lo).min(hi), &ctx);
            }
            "pow" => {
                let base = get_num(0, "base", None)?;
                let exp = get_num(1, "exp", None)?;
                return finite_result(base.powf(exp), &ctx);
            }
            "rand" => {
                let i = rand_arg(get_num(0, "i", None)?, "i", &ctx)?;
                let seed = rand_arg(get_num(1, "seed", Some(0.0))?, "seed", &ctx)?;
                return Ok(Val::Num(seeded_rand(i, seed)));
            }
            "len" | "sum" => {
                // Both keyword aliases name the same input as position zero.
                if pos.len() + kw.len() > 1 {
                    return Err(format!("{ctx}: multiple values for argument 'xs'"));
                }
                let v = pos
                    .first()
                    .or_else(|| kw.values().next())
                    .ok_or_else(|| format!("{ctx}: missing argument 'xs' (pos 0)"))?;
                let items = match v {
                    Val::List(items) if name == "len" => return Ok(Val::Num(items.len() as f64)),
                    Val::List(items) => items,
                    Val::Str(s) | Val::BareAxis(s) if name == "len" => {
                        return Ok(Val::Num(s.chars().count() as f64));
                    }
                    _ if name == "len" => return Err(format!("{ctx}: expected list or string")),
                    _ => return Err(format!("{ctx}: expected list of numbers")),
                };
                let mut total = 0.0;
                for item in items {
                    total += item.as_num(&ctx)?;
                }
                return finite_result(total, &ctx);
            }
            "bezier" => {
                let ctrl = kw
                    .get("points")
                    .or_else(|| kw.get("pts"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing control points"))?
                    .as_vec3_list(&ctx)?;
                let segs = whole_count(get_num_any(1, &["segs", "segments"], Some(24.0))?, &ctx)?;
                warn_if_clamped(self.scene, "bezier", "segs", segs, 4, 128);
                let pts = sculta_core::curves::eval_bezier_3d(&ctrl, segs)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                return Ok(Val::List(
                    pts.into_iter()
                        .map(|p| Val::List(vec![Val::Num(p.x), Val::Num(p.y), Val::Num(p.z)]))
                        .collect(),
                ));
            }
            "nurbs" | "bspline" => {
                let ctrl = kw
                    .get("points")
                    .or_else(|| kw.get("pts"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing control points"))?
                    .as_vec3_list(&ctx)?;
                let degree = whole_count(get_num_any(1, &["degree", "deg"], Some(3.0))?, &ctx)?;
                let segs = whole_count(get_num_any(2, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "nurbs", "segs", segs, 4, 128);
                let weights: Option<Vec<f64>> = kw
                    .get("weights")
                    .map(|v| match v {
                        Val::List(items) => items
                            .iter()
                            .map(|it| it.as_num(&ctx))
                            .collect::<Result<Vec<_>, _>>(),
                        _ => Err(format!("{ctx}: weights must be list of numbers")),
                    })
                    .transpose()?;
                let pts =
                    sculta_core::curves::eval_nurbs_3d(&ctrl, weights.as_deref(), degree, segs)
                        .map_err(|e| format!("{ctx}: {e}"))?;
                return Ok(Val::List(
                    pts.into_iter()
                        .map(|p| Val::List(vec![Val::Num(p.x), Val::Num(p.y), Val::Num(p.z)]))
                        .collect(),
                ));
            }
            "clearance" => {
                let (ma, a_name) = if let Some(v) = pos.first() {
                    (
                        v.as_mesh(&ctx)?,
                        arg_names
                            .pos
                            .first()
                            .and_then(|o| o.as_deref())
                            .unwrap_or("a"),
                    )
                } else if let Some(v) = kw.get("a") {
                    (
                        v.as_mesh(&ctx)?,
                        arg_names.kw.get("a").map(String::as_str).unwrap_or("a"),
                    )
                } else {
                    return Err(format!("{ctx}: missing part a"));
                };
                let (mb, b_name) = if let Some(v) = pos.get(1) {
                    (
                        v.as_mesh(&ctx)?,
                        arg_names
                            .pos
                            .get(1)
                            .and_then(|o| o.as_deref())
                            .unwrap_or("b"),
                    )
                } else if let Some(v) = kw.get("b") {
                    (
                        v.as_mesh(&ctx)?,
                        arg_names.kw.get("b").map(String::as_str).unwrap_or("b"),
                    )
                } else {
                    return Err(format!("{ctx}: missing part b"));
                };
                let rep = sculta_core::spatial::clearance(&ma, &mb);
                self.scene.push_note(rep.summary(a_name, b_name));
                return Ok(Val::Num(rep.min_distance));
            }
            "section" => {
                let (m, part_name) = if let Some(v) = pos.first() {
                    (
                        v.as_mesh(&ctx)?,
                        arg_names
                            .pos
                            .first()
                            .and_then(|o| o.as_deref())
                            .unwrap_or("part"),
                    )
                } else if let Some(v) = kw.get("part") {
                    (
                        v.as_mesh(&ctx)?,
                        arg_names
                            .kw
                            .get("part")
                            .map(String::as_str)
                            .unwrap_or("part"),
                    )
                } else if let Some(v) = kw.get("p") {
                    (
                        v.as_mesh(&ctx)?,
                        arg_names.kw.get("p").map(String::as_str).unwrap_or("part"),
                    )
                } else {
                    return Err(format!("{ctx}: missing part"));
                };
                let z = get_num(1, "z", Some(0.0))?;
                let rep = sculta_core::spatial::section_z(&m, z);
                self.scene.push_note(rep.summary(part_name));
                return Ok(Val::Num(rep.area));
            }
            "features" | "facts" => {
                let (val, part_name) = if let Some(v) = pos.first() {
                    (v, arg_names.pos.first().and_then(|o| o.as_deref()))
                } else if let Some(v) = kw.get("part") {
                    (v, arg_names.kw.get("part").map(String::as_str))
                } else if let Some(v) = kw.get("p") {
                    (v, arg_names.kw.get("p").map(String::as_str))
                } else {
                    return Err(format!("{ctx}: missing part"));
                };
                if let Some(name) = part_name {
                    if let Ok((_, rep)) = self.scene.features(Some(name)) {
                        let count = (rep.planes.len() + rep.cylinders.len()) as f64;
                        let summary = rep.summary(name, self.scene.unit);
                        self.scene.push_note(summary);
                        return Ok(Val::Num(count));
                    }
                }
                let m = val.as_mesh(&ctx)?;
                let rep = sculta_core::features::extract_features(&m);
                let count = (rep.planes.len() + rep.cylinders.len()) as f64;
                self.scene
                    .push_note(rep.summary(part_name.unwrap_or("part"), self.scene.unit));
                return Ok(Val::Num(count));
            }
            "checkpoint" => {
                let tag = pos
                    .first()
                    .or_else(|| kw.get("name"))
                    .or_else(|| kw.get("tag"))
                    .ok_or(format!("{ctx}: missing tag"))?
                    .as_str(&ctx)?;
                self.scene.checkpoint(tag);
                return Ok(Val::Bool(true));
            }
            "rollback" => {
                let tag = pos
                    .first()
                    .or_else(|| kw.get("name"))
                    .or_else(|| kw.get("tag"))
                    .ok_or(format!("{ctx}: missing tag"))?
                    .as_str(&ctx)?;
                self.scene
                    .rollback(tag)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                self.vars.clear();
                for (k, &v) in self.scene.scalars() {
                    self.vars.insert(k.clone(), Val::Num(v));
                }
                return Ok(Val::Bool(true));
            }
            "units" | "unit" => {
                let name = pos
                    .first()
                    .or_else(|| kw.get("unit"))
                    .or_else(|| kw.get("name"))
                    .ok_or(format!("{ctx}: missing unit name (m, cm, mm, um, in, ft)"))?
                    .as_str(&ctx)?;
                self.scene.unit =
                    sculta_core::Unit::parse(name).map_err(|e| format!("{ctx}: {e}"))?;
                return Ok(Val::Bool(true));
            }
            "undo" => {
                self.scene.undo().map_err(|e| match e {
                    sculta_core::SceneError::NothingToUndo => format!(
                        "{ctx}: {e}. Undo reverts a whole earlier eval. \
                         Within this script, use checkpoint(\"x\") before editing and rollback(\"x\") to restore it."
                    ),
                    e => format!("{ctx}: {e}"),
                })?;
                self.vars.clear();
                for (k, &v) in self.scene.scalars() {
                    self.vars.insert(k.clone(), Val::Num(v));
                }
                return Ok(Val::Bool(true));
            }
            "del" | "remove" => {
                let target = pos
                    .first()
                    .or_else(|| kw.get("name"))
                    .or_else(|| kw.get("tag"))
                    .ok_or(format!("{ctx}: missing part name"))?
                    .as_str(&ctx)?;
                self.scene
                    .remove_part(target)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                self.vars.remove(target);
                return Ok(Val::Bool(true));
            }
            // Scene lights, camera and sky: stored on the scene, exported with the scene glTF.
            "light" | "point_light" | "spot" | "spot_light" | "sun" | "sun_light" => {
                return self.call_light(name, &kw, &ctx);
            }
            "camera" => return self.call_camera(&kw, &ctx),
            "sky" => return self.call_sky(&kw, &ctx),
            "key" => return self.call_key(&kw, &ctx),
            "bone" => return self.call_bone(&kw, &ctx),
            "skin" => return self.call_skin(&kw, &ctx),
            "pose_shape" => {
                let need = |k: &str| kw.get(k).ok_or_else(||format!("{ctx}: missing {k}"));
                let part=need("part")?.as_str(&ctx)?;let shape=need("shape")?.as_str(&ctx)?;
                let bone=need("bone")?.as_str(&ctx)?; let pose=need("pose")?.as_vec3(&ctx)?;
                let inner=need("inner_deg")?.as_num(&ctx)?;let outer=need("outer_deg")?.as_num(&ctx)?;
                let strength=kw.get("strength").map(|v|v.as_num(&ctx)).transpose()?.unwrap_or(1.0);
                sculta_core::pose_shape::bind(self.scene,part,shape,bone,pose,inner,outer,strength)
                    .map_err(|e|format!("{ctx}: {e}"))?;
                return Ok(Val::Str(shape.to_owned()));
            }
            "shape" => return self.call_shape(&pos, &kw, &ctx),
            "weight" => return self.call_weight(&pos, &kw, &ctx),
            "ik" => return self.call_ik(&kw, &ctx),
            "foot_lock" => return self.call_foot_lock(&kw, &ctx),
            "sim_cloth" => return self.call_sim_cloth(&pos, &kw, false, &ctx),
            "sim_hair" => return self.call_sim_cloth(&pos, &kw, true, &ctx),
            "tree" => return self.call_tree(&pos, &kw, &ctx),
            "plant" => return self.call_botanical_plant(&pos, &kw, &ctx),
            "humanoid" => return self.call_humanoid(&pos, &kw, &ctx),
            "hair_groom" => return self.call_hair_groom(&pos, &kw, &ctx),
            "eye" => return self.call_eye(&pos, &kw, &ctx),
            "garment" => return self.call_garment(&pos, &kw, &ctx),
            "anim" => {
                let fps = kw_num(&kw, &["fps"], 24.0, &ctx)?;
                if !fps.is_finite() || !(1.0..=120.0).contains(&fps) {
                    return Err(format!("{ctx}: fps must be a finite number in 1..=120"));
                }
                self.scene.anim.fps = fps as f32;
                return Ok(Val::Num(fps));
            }
            "constrain" => return self.call_constrain(&kw, &ctx),
            "bake_physics" => return self.call_bake_physics(&kw, &ctx),
            "pendulum" => return self.call_pendulum(&kw, &ctx),
            "proc_tex" => return self.call_proc_tex(&kw, &ctx),
            "scatter_strands" => return self.call_scatter_strands(&pos, &kw, &ctx),
            "mat_def" => return self.call_mat_def(&pos, &kw, &ctx),
            "terrain" => return self.call_terrain(&kw, &ctx),
            "scatter" => return self.call_scatter(&kw, &ctx),
            "fog" => return self.call_fog(&kw, &ctx),
            "cloud_vol" => return self.call_cloud_vol(&kw, &ctx),
            "inst_group" => return self.call_inst_group(&pos, &kw, &ctx),
            "road" => return self.call_road(&pos, &kw, &ctx),
            "scatter_mesh" => return self.call_scatter_mesh(&kw, &ctx),
            "post" => return self.call_post(&kw, &ctx),
            "anim_import" => return self.call_anim_import(&pos, &kw, &ctx),
            "quat_key" => return self.call_quat_key(&kw, &ctx),
            "anim_clip" => return self.call_anim_clip(&pos, &kw, &ctx),
            "parent" => return self.call_parent(&pos, &kw, &ctx),
            "camera_named" => return self.call_camera_named(&pos, &kw, &ctx),
            "cut" if !matches!(pos.first(), Some(Val::Mesh(_) | Val::List(_))) && !kw.contains_key("other") => {
                return self.call_cut(&pos, &kw, &ctx);
            }
            "shake" => return self.call_shake(&pos, &kw, &ctx),
            "area_light" => return self.call_area_light(&pos, &kw, &ctx),
            "hdri" => return self.call_hdri(&pos, &kw, &ctx),
            "cinema_post" => return self.call_cinema_post(&kw, &ctx),
            "toon" => return self.call_toon(&kw, &ctx),
            "outline" => return self.call_outline(&kw, &ctx),
            "snap" => return self.call_snap(&pos, &kw, &ctx),
            "mocap" => return self.call_mocap(&pos, &kw, &ctx),
            "pixelate" => return self.call_pixelate(&kw, &ctx),
            "palette" => return self.call_palette(&pos, &kw, &ctx),
            "posterize" => return self.call_posterize(&pos, &kw, &ctx),
            "halftone" => return self.call_halftone(&kw, &ctx),
            "kuwahara" => return self.call_kuwahara(&pos, &kw, &ctx),
            "lut" => return self.call_lut(&pos, &kw, &ctx),
            "tilt_shift" => return self.call_tilt_shift(&kw, &ctx),
            "step_anim" => return self.call_step_anim(&pos, &kw, &ctx),
            "qa" => return self.call_qa(&pos, &kw, &ctx),
            "autorig" => return self.call_autorig(&pos, &kw, &ctx),
            "water" => return self.call_water(&kw, &ctx),
            "building" => return self.call_building(&kw, &ctx),
            "city" => return self.call_city(&kw, &ctx),
            // Scene-wide glTF export defaults: `pivot("base")`, `smooth(50)`, `flat()` (no mesh argument).
            "pivot" | "smooth" | "flat" if !matches!(pos.first(), Some(Val::Mesh(_))) => {
                match name {
                    "pivot" => {
                        let v = pos.first().or_else(|| kw.get("mode")).ok_or(format!(
                            "{ctx}: missing pivot mode (\"origin\", \"center\", \"base\")"
                        ))?;
                        if kw.contains_key("at") || matches!(v, Val::List(_)) {
                            return Err(format!("{ctx}: a point pivot applies to one part: `part | pivot((x, y, z))`"));
                        }
                        self.scene.export_settings.pivot =
                            sculta_core::Pivot::parse(v.as_str(&ctx)?)
                                .map_err(|e| format!("{ctx}: {e}"))?;
                    }
                    "smooth" => {
                        if kw.contains_key("weighted") || pos.len() > 1 {
                            return Err(format!("{ctx}: the scene default takes only an angle; use `part | smooth(angle, weighted)` per part"));
                        }
                        let angle = kw
                            .get("angle")
                            .or_else(|| pos.first())
                            .map(|v| v.as_num(&ctx))
                            .transpose()?
                            .unwrap_or(sculta_core::mesh::DEFAULT_SMOOTH_ANGLE_DEG);
                        self.scene.export_settings.smooth_deg = Some(angle.clamp(0.0, 180.0));
                    }
                    // Bare `flat()`: parts are flat-shaded unless they call `smooth()` themselves.
                    _ => self.scene.export_settings.smooth_deg = Some(0.0),
                }
                return Ok(Val::Bool(true));
            }
            "group" => {
                let path = pos
                    .first()
                    .or_else(|| kw.get("path"))
                    .or_else(|| kw.get("name"))
                    .ok_or(format!(
                        "{ctx}: missing group path (e.g. group(\"pavilion/drum\", [\"a\", \"b\"]))"
                    ))?
                    .as_str(&ctx)?
                    .to_string();
                let parts_val = kw
                    .get("parts")
                    .or_else(|| kw.get("children"))
                    .or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: missing parts list (e.g. [\"a\", \"b\"])"))?;
                let mut count = 0usize;
                match parts_val {
                    Val::Str(s) | Val::BareAxis(s) => {
                        self.scene
                            .set_part_group(s, &path)
                            .map_err(|e| format!("{ctx}: {e}"))?;
                        count += 1;
                    }
                    Val::List(items) => {
                        for it in items {
                            let pname = it.as_str(&ctx)?;
                            self.scene
                                .set_part_group(pname, &path)
                                .map_err(|e| format!("{ctx}: {e}"))?;
                            count += 1;
                        }
                    }
                    _ => {
                        return Err(format!(
                            "{ctx}: parts must be a part name string or list of part name strings"
                        ))
                    }
                }
                if let Some(v) = kw.get("pivot") {
                    self.scene
                        .set_group_pivot(&path, v.as_pivot(&ctx)?)
                        .map_err(|e| format!("{ctx}: {e}"))?;
                }
                return Ok(Val::Num(count as f64));
            }
            "inst" | "instance" => {
                let proto = kw
                    .get("part")
                    .or_else(|| kw.get("mesh"))
                    .or_else(|| kw.get("proto"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing prototype mesh"))?
                    .as_mesh(&ctx)?;
                let at_val = kw
                    .get("at")
                    .or_else(|| kw.get("pos"))
                    .or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: missing at=(x,y,z) or at=[(x,y,z), ...]"))?;
                let positions: Vec<Vec3> = if let Ok(v) = at_val.as_vec3(&ctx) {
                    vec![v]
                } else {
                    at_val.as_vec3_list(&ctx)?
                };
                let n = positions.len();
                if n == 0 {
                    return Err(format!("{ctx}: at list must not be empty"));
                }
                let rots: Vec<Vec3> = if let Some(rv) = kw
                    .get("rot")
                    .or_else(|| kw.get("rotate"))
                    .or_else(|| pos.get(2))
                {
                    if let Ok(v) = rv.as_vec3(&ctx) {
                        vec![v; n]
                    } else {
                        let list = rv.as_vec3_list(&ctx)?;
                        if list.len() == 1 {
                            vec![list[0]; n]
                        } else if list.len() == n {
                            list
                        } else {
                            return Err(format!(
                                "{ctx}: rot list length ({}) must match at length ({n})",
                                list.len()
                            ));
                        }
                    }
                } else {
                    vec![Vec3::ZERO; n]
                };
                let parse_scale_item = |v: &Val| -> Result<Vec3, String> {
                    if let Ok(s) = v.as_num(&ctx) {
                        if !s.is_finite() || s <= 1e-9 {
                            return Err(format!("{ctx}: scale must be positive (got {s})"));
                        }
                        Ok(Vec3::splat(s))
                    } else {
                        let sv = v.as_vec3(&ctx)?;
                        if sv.x <= 1e-9 || sv.y <= 1e-9 || sv.z <= 1e-9 {
                            return Err(format!("{ctx}: scale components must be positive"));
                        }
                        Ok(sv)
                    }
                };
                let scales: Vec<Vec3> = if let Some(sv) = kw.get("scale").or_else(|| pos.get(3)) {
                    if let Ok(one) = parse_scale_item(sv) {
                        // A flat triple is also one number per instance at n = 3.
                        // Scalars and equal triples give the same result either way.
                        if n == 3 && (one.x != one.y || one.y != one.z) {
                            return Err(format!(
                                "{ctx}: three scale numbers for 3 instances are ambiguous. Use [(s, s, s), ...] for one scale per instance or [(sx, sy, sz)] for one shared scale"
                            ));
                        }
                        vec![one; n]
                    } else if let Val::List(items) = sv {
                        let mut out = Vec::with_capacity(items.len());
                        for it in items {
                            out.push(parse_scale_item(it)?);
                        }
                        if out.len() == 1 {
                            vec![out[0]; n]
                        } else if out.len() == n {
                            out
                        } else {
                            return Err(format!(
                                "{ctx}: scale list length ({}) must match at length ({n})",
                                out.len()
                            ));
                        }
                    } else {
                        return Err(format!("{ctx}: invalid scale value"));
                    }
                } else {
                    vec![Vec3::new(1.0, 1.0, 1.0); n]
                };
                let grp = kw
                    .get("group")
                    .or_else(|| kw.get("parent"))
                    .map(|v| v.as_str(&ctx).map(str::to_string))
                    .transpose()?;
                let default_name = arg_names
                    .pos
                    .first()
                    .and_then(|o| o.as_deref())
                    .or_else(|| arg_names.kw.get("part").map(String::as_str))
                    .or_else(|| arg_names.kw.get("proto").map(String::as_str))
                    .map(|s| s.trim_start_matches('_'))
                    .filter(|s| !s.is_empty())
                    .unwrap_or("inst");
                let inst_name = kw
                    .get("name")
                    .map(|v| v.as_str(&ctx))
                    .transpose()?
                    .unwrap_or(default_name)
                    .to_string();
                let transforms: Vec<sculta_core::instancing::Trs> = (0..n)
                    .map(|i| {
                        sculta_core::instancing::Trs::from_translation_rot_deg_scale(
                            positions[i],
                            rots[i],
                            scales[i],
                        )
                    })
                    .collect();
                let added = self
                    .scene
                    .add_instances(inst_name, proto, transforms, grp)
                    .map_err(|e| self.map_scene_err(&ctx, e))?;
                return Ok(Val::Num(added as f64));
            }
            "between" => {
                let a = kw
                    .get("a")
                    .or_else(|| pos.first())
                    .ok_or_else(|| {
                        format!("{ctx}: missing first face selector (e.g. between(top, sides))")
                    })?
                    .as_str(&ctx)?;
                let b = kw
                    .get("b")
                    .or_else(|| pos.get(1))
                    .ok_or_else(|| {
                        format!("{ctx}: missing second face selector (e.g. between(top, sides))")
                    })?
                    .as_str(&ctx)?;
                FaceSelector::parse_simple(a).map_err(|e| format!("{ctx}: {e}"))?;
                FaceSelector::parse_simple(b).map_err(|e| format!("{ctx}: {e}"))?;
                return Ok(Val::Str(format!("between:{a},{b}")));
            }
            "decal_anchor" | "anchor" if !matches!(pos.first(), Some(Val::Mesh(_))) => {
                let part_opt = kw.get("part").map(|v| v.as_str(&ctx)).transpose()?;
                let target_mesh = match part_opt {
                    Some(p) => self.scene.get_part(p).ok(),
                    None => self
                        .scene
                        .last_part_name()
                        .and_then(|p| self.scene.get_part(p).ok()),
                };
                let anchor = parse_decal_anchor_val(
                    &pos,
                    &kw,
                    target_mesh.map(std::sync::Arc::as_ref),
                    &ctx,
                )?;
                self.scene
                    .add_part_decal_anchor(part_opt, anchor)
                    .map_err(|e| self.map_scene_err(&ctx, e))?;
                return Ok(Val::Bool(true));
            }
            // Functional call equivalents of pipeline ops: e.g. cut(base, cyl(...)), bevel(nut, top_rim, 0.1)
            "add" | "union" | "cut" | "sub" | "diff" | "intersect" | "bevel" | "shell"
            | "extrude" | "inset" | "subsurf" | "subdiv" | "move" | "translate" | "rot"
            | "rotate" | "scale" | "align_z0" | "align" | "on" | "place_on" | "mirror"
            | "pattern_linear" | "pattern_radial" | "array" | "radial" | "mat" | "material"
            | "color" | "decimate" | "lod" | "smooth" | "flat" | "solidify" | "deform" | "displace"
            | "displace_tex" | "weight_mask"
            | "unwrap" | "uv" | "tangents" | "decal_anchor" | "anchor" | "vcolor"
            | "bake_color" | "remesh" | "bisect" | "pivot" | "shrinkwrap" | "bridge"
            | "lattice" | "uv_project" | "bake_ao" | "bake_curvature" | "edge_wear" => {
                if pos.is_empty() {
                    return Err(format!("{ctx}: requires target mesh as first argument (or use `mesh | {name}(...)`)"));
                }
                let mut rest = pos;
                let first = rest.remove(0);
                let was_list = matches!(first, Val::List(_));
                let base = self.mesh_or_union(first, &ctx)?;
                // `union([a, b, c])` / `add([a, b, c])`: the list is the whole operation.
                if was_list && rest.is_empty() && kw.is_empty() && matches!(name, "add" | "union") {
                    return Ok(Val::Mesh(base));
                }
                let out = self.apply_pipe_op(base, name, rest, kw, line)?;
                return Ok(Val::Mesh(Arc::new(out)));
            }
            _ => {}
        }

        let op_id = self.scene.next_op();
        let mut mesh = match name {
            "box" => {
                let sx = get_num_any(0, &["sx", "x", "w", "width"], None)?;
                let sy = get_num_any(1, &["sy", "y", "d", "depth"], Some(sx))?;
                let sz = get_num_any(2, &["sz", "z", "h", "height"], Some(sy))?;
                if !sx.is_finite()
                    || !sy.is_finite()
                    || !sz.is_finite()
                    || sx <= 1e-9
                    || sy <= 1e-9
                    || sz <= 1e-9
                {
                    return Err(format!(
                        "{ctx}: box requires finite dimensions > 1e-9 (sx={sx}, sy={sy}, sz={sz})"
                    ));
                }
                sculta_core::primitives::make_box(sx, sy, sz, op_id)
            }
            "cyl" | "cylinder" | "prism" => {
                let r = get_num_any(0, &["r", "radius"], None)?;
                let h = get_num_any(1, &["h", "height", "len", "length"], None)?;
                if !r.is_finite() || !h.is_finite() || r <= 1e-9 || h <= 1e-9 {
                    return Err(format!(
                        "{ctx}: cyl requires positive radius and height (r={r}, h={h})"
                    ));
                }
                let segs = whole_count(
                    get_num_any(2, &["segs", "segments", "sides"], Some(32.0))?,
                    &ctx,
                )?;
                warn_if_clamped(self.scene, "cyl", "segs", segs, 3, 128);
                let mut m = sculta_core::primitives::make_cylinder(r, h, segs, op_id);
                orient_along_axis(&mut m, kw.get("axis").or_else(|| pos.get(3)), &ctx)?;
                m
            }
            "cone" | "frustum" => {
                let r0 = get_num_any(0, &["r0", "r_bot", "r_bottom"], None)?;
                let r1 = get_num_any(1, &["r1", "r_top"], None)?;
                let h = get_num_any(2, &["h", "height"], None)?;
                if !h.is_finite()
                    || h <= 1e-9
                    || !r0.is_finite()
                    || !r1.is_finite()
                    || r0 < 0.0
                    || r1 < 0.0
                    || r0.max(r1) <= 1e-9
                {
                    return Err(format!("{ctx}: cone requires positive height and at least one positive radius (r0={r0}, r1={r1}, h={h})"));
                }
                let segs = whole_count(get_num_any(3, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "cone", "segs", segs, 3, 128);
                let mut m = sculta_core::primitives::make_cone(r0, r1, h, segs, op_id);
                orient_along_axis(&mut m, kw.get("axis"), &ctx)?;
                m
            }
            "sphere" => {
                let r = get_num_any(0, &["r", "radius"], None)?;
                if !r.is_finite() || r <= 1e-9 {
                    return Err(format!("{ctx}: sphere requires positive radius (r={r})"));
                }
                let segs = whole_count(get_num_any(1, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "sphere", "segs", segs, 4, 96);
                // rings= sets the latitude bands explicitly, so a low-poly ball
                // (e.g. segs=6, rings=4) is possible; the default keeps at least 12.
                let rings = match kw.get("rings") {
                    Some(v) => {
                        let n = whole_count(v.as_num(&ctx)?, &ctx)?;
                        warn_if_clamped(self.scene, "sphere", "rings", n, 3, 48);
                        n
                    }
                    None => (segs / 2).max(12),
                };
                sculta_core::primitives::make_sphere(r, segs, rings, op_id)
            }
            "icosphere" => {
                let r = get_num_any(0, &["r", "radius"], None)?;
                let level = get_num_any(1, &["subdiv", "subdivisions", "level", "levels"], Some(1.0))?;
                make_icosphere(r, level, op_id, &ctx)?
            }
            "metaball" => {
                let pts_val = pos
                    .first()
                    .or_else(|| kw.get("points"))
                    .or_else(|| kw.get("balls"))
                    .or_else(|| kw.get("pts"))
                    .ok_or_else(|| format!("{ctx}: metaball requires points=[(x,y,z,r), ...]"))?;
                let balls = match pts_val {
                    Val::List(items) => {
                        let mut out = Vec::with_capacity(items.len());
                        for item in items {
                            match item {
                                Val::List(t) if t.len() == 4 => {
                                    let x = t[0].as_num(&ctx)?;
                                    let y = t[1].as_num(&ctx)?;
                                    let z = t[2].as_num(&ctx)?;
                                    let r = t[3].as_num(&ctx)?;
                                    out.push(([x, y, z], r));
                                }
                                _ => {
                                    return Err(format!(
                                        "{ctx}: metaball points must be a list of (x, y, z, r) 4-tuples"
                                    ));
                                }
                            }
                        }
                        out
                    }
                    _ => {
                        return Err(format!(
                            "{ctx}: metaball points must be a list of (x, y, z, r) 4-tuples"
                        ));
                    }
                };
                let voxel = get_num_any(1, &["voxel", "voxel_size", "res"], Some(0.03))?;
                let smooth = get_num_any(2, &["smooth"], Some(0.1))?;
                sculta_core::metaball::make_metaball(&balls, voxel, smooth, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "sdf" => call_sdf(&pos, &kw, op_id, &ctx)?,
            "skin_mesh" => call_skin_mesh(&pos, &kw, op_id, &ctx)?,
            "hair_cards" => self.call_hair_cards(&pos, &kw, op_id, &ctx)?,
            "voxel_remesh" => self.call_voxel_remesh(&pos, &kw, op_id, &ctx)?,
            "plane" => {
                let w = get_num_any(0, &["w", "width"], Some(1.0))?;
                let h = get_num_any(1, &["h", "d", "depth"], Some(w))?;
                let subdiv = whole_count(get_num_any(2, &["subdiv"], Some(1.0))?, &ctx)?;
                let sx = match kw.get("subdiv_x") {
                    Some(v) => whole_count(v.as_num(&ctx)?, &ctx)?,
                    None => subdiv,
                };
                let sy = match kw.get("subdiv_y") {
                    Some(v) => whole_count(v.as_num(&ctx)?, &ctx)?,
                    None => subdiv,
                };
                sculta_core::primitives::make_plane(w, h, sx, sy, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "torus" => {
                let maj = get_num_any(0, &["R", "major"], None)?;
                let min = get_num_any(1, &["r", "minor"], None)?;
                sculta_core::primitives::validate_torus_radii(maj, min).map_err(|e| format!("{ctx}: {e}"))?;
                let segs = whole_count(get_num_any(2, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "torus", "segs", segs, 3, 96);
                // rings= sets the tube's cross-section segments explicitly, so a
                // low-poly ring (e.g. segs=8, rings=4) is possible; the default keeps at least 12.
                let rings = match kw.get("rings") {
                    Some(v) => {
                        let n = whole_count(v.as_num(&ctx)?, &ctx)?;
                        warn_if_clamped(self.scene, "torus", "rings", n, 3, 48);
                        n
                    }
                    None => (segs / 2).max(12),
                };
                sculta_core::primitives::make_torus(maj, min, segs, rings, op_id)
            }
            "revolve" => {
                let prof_val = kw
                    .get("profile")
                    .or_else(|| kw.get("points"))
                    .or_else(|| kw.get("pts"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing profile list"))?;
                let prof = prof_val.as_vec2_list(&ctx)?;
                let segs = whole_count(get_num_any(1, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "revolve", "segs", segs, 3, 128);
                let (mesh, warning) = sculta_core::primitives::make_revolve_with_warning(&prof, segs, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                if let Some(msg) = warning {
                    self.scene.push_warning(format!("line {line}: {msg}"));
                }
                mesh
            }
            "arc_tube" => {
                let center = if let Some(v) = kw
                    .get("center")
                    .or_else(|| kw.get("at"))
                    .or_else(|| pos.first())
                {
                    v.as_vec3(&ctx)?
                } else {
                    Vec3::ZERO
                };
                let rx = get_num_any(1, &["rx", "r_x"], None)?;
                let rz = get_num_any(2, &["rz", "r_z"], Some(rx))?;
                let start = get_num_any(3, &["start", "start_deg", "a0"], Some(-90.0))?;
                let end = get_num_any(4, &["end", "end_deg", "a1"], Some(90.0))?;
                let r = get_num_any(5, &["r", "tube_r", "radius"], Some(0.08))?;
                let segs = whole_count(
                    get_num_any(6, &["segs", "segments", "arc_segs"], Some(16.0))?,
                    &ctx,
                )?;
                warn_if_clamped(self.scene, "arc_tube", "segs", segs, 4, 128);
                sculta_core::primitives::make_arc_tube(
                    center, rx, rz, start, end, r, segs, 12, op_id,
                )
                .map_err(|e| format!("{ctx}: {e}"))?
            }
            "tube" => {
                let pts = kw
                    .get("points")
                    .or_else(|| kw.get("pts"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing points"))?
                    .as_vec3_list(&ctx)?;
                let r = get_num_any(1, &["r", "radius"], Some(0.08))?;
                let segs = whole_count(get_num_any(2, &["segs", "segments"], Some(12.0))?, &ctx)?;
                warn_if_clamped(self.scene, "tube", "segs", segs, 6, 64);
                let closed = kw
                    .get("closed")
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(false);
                sculta_core::primitives::make_tube(&pts, r, segs, closed, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "extrude2d" => {
                let pts = kw
                    .get("points")
                    .or_else(|| kw.get("pts"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing points"))?
                    .as_vec2_list(&ctx)?;
                let z0 = get_num(1, "z0", Some(0.0))?;
                let z1 = get_num(2, "z1", Some(1.0))?;
                if let Some(holes_v) = kw.get("holes") {
                    let mut holes: Vec<Vec<(f64, f64)>> = Vec::new();
                    if let Val::List(items) = holes_v {
                        for h in items {
                            holes.push(h.as_vec2_list(&ctx)?);
                        }
                    } else {
                        return Err(format!("{ctx}: holes must be list of 2D polygons"));
                    }
                    sculta_core::curves::make_extrude_2d_with_holes(&pts, &holes, z0, z1, op_id)
                        .map_err(|e| format!("{ctx}: {e}"))?
                } else {
                    sculta_core::primitives::make_extrude_2d(&pts, z0, z1, op_id)
                        .map_err(|e| format!("{ctx}: {e}"))?
                }
            }
            "pipe" | "hollow_cyl" => {
                let r_out = get_num_any(0, &["r_out", "ro", "outer", "r"], None)?;
                let r_in = get_num_any(1, &["r_in", "ri", "inner"], None)?;
                let h = get_num_any(2, &["h", "height", "len", "length"], None)?;
                let segs = whole_count(get_num_any(3, &["segs", "segments"], Some(32.0))?, &ctx)?;
                warn_if_clamped(self.scene, "pipe", "segs", segs, 3, 128);
                let mut m = sculta_core::primitives::make_pipe(r_out, r_in, h, segs, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                orient_along_axis(&mut m, kw.get("axis").or_else(|| pos.get(4)), &ctx)?;
                m
            }
            "loft" => {
                let secs_val = kw
                    .get("sections")
                    .or_else(|| kw.get("profiles"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing sections [(z, [(x,y),...]), ...]"))?;
                let mut sections: Vec<(f64, Vec<(f64, f64)>)> = Vec::new();
                if let Val::List(items) = secs_val {
                    for it in items {
                        if let Val::List(pair) = it {
                            if pair.len() == 2 {
                                let z = pair[0].as_num(&ctx)?;
                                let poly = pair[1].as_vec2_list(&ctx)?;
                                sections.push((z, poly));
                                continue;
                            }
                        }
                        return Err(format!(
                            "{ctx}: each loft section must be (z, [(x,y), ...])"
                        ));
                    }
                } else {
                    return Err(format!("{ctx}: sections must be a list"));
                }
                let exact = kw
                    .get("exact")
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(false);
                let k0 = sections.first().map(|(_, p)| p.len()).unwrap_or(0);
                let all_same_k = k0 >= 3 && sections.iter().all(|(_, p)| p.len() == k0);
                let segs = if exact {
                    0
                } else {
                    let s = whole_count(get_num_any(1, &["segs", "segments"], Some(24.0))?, &ctx)?;
                    if !all_same_k {
                        warn_if_clamped(self.scene, "loft", "segs", s, 8, 128);
                    }
                    // Zero is reserved for explicit exact mode in the kernel.
                    s.clamp(8, 128)
                };
                let thickness = get_num_any(2, &["thickness", "t", "wall"], Some(0.0))?;
                let align = kw
                    .get("align")
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(true);
                sculta_core::primitives::make_loft_ext(&sections, segs, thickness, align, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "sheet" => {
                let rows_val = kw
                    .get("rows")
                    .or_else(|| kw.get("grid"))
                    .or_else(|| kw.get("points"))
                    .or_else(|| kw.get("pts"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing 3D point grid [[(x,y,z),...], ...]"))?;
                let mut grid: Vec<Vec<Vec3>> = Vec::new();
                if let Val::List(row_vals) = rows_val {
                    for rv in row_vals {
                        grid.push(rv.as_vec3_list(&ctx)?);
                    }
                } else {
                    return Err(format!("{ctx}: rows must be a list of 3D point lists"));
                }
                let thickness = get_num_any(1, &["thickness", "t", "wall"], Some(0.02))?;
                let wrap_u = kw
                    .get("wrap_u")
                    .or_else(|| kw.get("closed"))
                    .or_else(|| pos.get(2))
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(false);
                sculta_core::primitives::make_sheet(&grid, thickness, wrap_u, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "thread" | "helix" => {
                let r_min = get_num_any(0, &["r_minor", "r_min", "r_in", "r0", "r"], None)?;
                let r_maj =
                    get_num_any(1, &["r_major", "r_maj", "r_out", "r1"], Some(r_min * 1.15))?;
                let pitch = get_num_any(2, &["pitch", "p"], Some(r_min * 0.3))?;
                let turns = get_num_any(3, &["turns", "n"], Some(4.0))?;
                let segs = whole_count(get_num_any(4, &["segs", "segments"], Some(28.0))?, &ctx)?;
                warn_if_clamped(self.scene, "thread", "segs", segs, 12, 96);
                if turns.is_finite() && turns * sculta_core::primitives::THREAD_RINGS_PER_PITCH as f64 > sculta_core::primitives::THREAD_MAX_RINGS as f64 {
                    let per = sculta_core::primitives::THREAD_MAX_RINGS as f64 / turns;
                    self.scene.push_warning(format!(
                        "thread: turns={turns} exceeds full resolution ({} turns); only {per:.1} rings per pitch, the profile is under-sampled: stack shorter thread() segments",
                        sculta_core::primitives::THREAD_MAX_RINGS / sculta_core::primitives::THREAD_RINGS_PER_PITCH
                    ));
                }
                sculta_core::primitives::make_thread(r_min, r_maj, pitch, turns, segs, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "sweep" => {
                let prof = kw
                    .get("profile")
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing 2D profile"))?
                    .as_vec2_list(&ctx)?;
                let path = kw
                    .get("path")
                    .or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: missing 3D path"))?
                    .as_vec3_list(&ctx)?;
                let closed = kw
                    .get("closed")
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(false);
                let scale_end = kw
                    .get("scale_end")
                    .or_else(|| kw.get("taper"))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(1.0);
                let twist_deg = kw
                    .get("twist")
                    .or_else(|| kw.get("twist_deg"))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                if (scale_end - 1.0).abs() > 1e-6 || twist_deg.abs() > 1e-6 {
                    sculta_core::curves::make_sweep_advanced(
                        &prof, &path, scale_end, twist_deg, closed, op_id,
                    )
                    .map_err(|e| format!("{ctx}: {e}"))?
                } else {
                    sculta_core::primitives::make_sweep(&prof, &path, closed, op_id)
                        .map_err(|e| format!("{ctx}: {e}"))?
                }
            }
            "text3d" | "text" => {
                let txt = kw
                    .get("text")
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing text string"))?
                    .as_str(&ctx)?;
                let h = get_num_any(1, &["size", "h", "height"], Some(0.5))?;
                let d = get_num_any(2, &["depth", "d", "t"], Some(0.1))?;
                sculta_core::primitives::make_text_3d(txt, h, d, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "gear" => {
                let teeth = whole_count_named(
                    get_num_any(0, &["teeth", "z", "n"], None)?,
                    "teeth (z)",
                    &ctx,
                )?;
                let module = get_num_any(1, &["module", "m"], Some(1.0))?;
                let h = get_num_any(2, &["h", "height"], Some(1.0))?;
                let pa = get_num_any(3, &["pressure_angle", "pa"], Some(20.0))?;
                let bore = get_num_any(4, &["bore", "bore_r"], Some(0.0))?;
                sculta_core::primitives::make_gear(teeth, module, h, pa, bore, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))?
            }
            "load_scene" | "load_solid" => {
                let path = kw
                    .get("path")
                    .or_else(|| pos.first())
                    .ok_or_else(|| format!("{ctx}: missing GLB path or asset"))?
                    .as_str(&ctx)?;
                let yup = kw
                    .get("yup")
                    .or_else(|| pos.get(1))
                    .map(|value| value.as_bool(&ctx))
                    .transpose()?;
                let mut warnings = sculta_core::import::GlbImportWarnings::default();
                if name == "load_solid" {
                    let parts = self.scene.load_glb_parts_with_warnings(path, yup, &mut warnings)
                        .map_err(|e| format!("{ctx}: {e}"))?;
                    let mesh = sculta_core::import::union_glb_parts(parts)
                        .map_err(|e| format!("{ctx}: {e}"))?;
                    if let Some(w) = warnings.message() {
                        self.scene.push_warning(format!("{ctx}: {w}"));
                    }
                    mesh
                } else {
                    let frames = kw.get("frames").map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(false);
                    let rig = kw.get("rig").map(|v| v.as_bool(&ctx)).transpose()?.unwrap_or(false);
                    let anim = kw
                        .get("anim")
                        .map(|v| v.as_str(&ctx).map(str::to_owned))
                        .transpose()?;
                    let use_rig = rig || anim.is_some();
                    if use_rig && frames {
                        return Err(format!("{ctx}: rig=true / anim= cannot be combined with frames=true"));
                    }
                    let names = if use_rig {
                        self.scene
                            .import_glb_rigged_with_anim(path, yup, anim.as_deref())
                            .map_err(|err| self.map_scene_err(&ctx, err))?
                    } else {
                        let names = self.scene.import_glb_scene_with_warnings(path, yup, frames, &mut warnings)
                            .map_err(|err| self.map_scene_err(&ctx, err))?;
                        if let Some(w) = warnings.message() {
                            self.scene.push_warning(format!("{ctx}: {w}"));
                        }
                        names
                    };
                    for part in names {
                        self.vars.remove(&part);
                    }
                    return Ok(Val::Bool(true));
                }
            }
            "load" | "import" => {
                let path_or_key = kw
                    .get("path")
                    .or_else(|| kw.get("file"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing path/asset string"))?
                    .as_str(&ctx)?;
                let yup = kw
                    .get("yup")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?;
                let mut warnings = sculta_core::import::GlbImportWarnings::default();
                let mesh = self.scene.load_asset_mesh_with_warnings(path_or_key, yup, &mut warnings)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                if let Some(w) = warnings.message() {
                    self.scene.push_warning(format!("{ctx}: {w}"));
                }
                mesh
            }
            _ => {
                // Some names are both a call and a pipe op (group, anchor): list each once.
                let mut known: Vec<&str> = CALL_NAMES.to_vec();
                known.extend(PIPE_OP_NAMES.iter().filter(|op| !CALL_NAMES.contains(op)));
                return Err(format!(
                    "{ctx}: unknown function '{name}'{}",
                    unknown_name_hint(name, &known)
                ));
            }
        };

        // Optional placement kwargs common to all primitives: rot=, at= (single OR multi-point!), z0=
        if let Some(rot) = kw.get("rot").or_else(|| kw.get("rotate")) {
            let rv = rot.as_vec3(&ctx)?;
            mesh.rotate_deg(rv.x, rv.y, rv.z);
        }
        if name != "arc_tube" {
            if let Some(at) = kw.get("at").or_else(|| kw.get("center")) {
                let pts = at.as_vec3_list(&ctx)?;
                if pts.len() > MAX_BATCH_POINTS {
                    let key = if kw.contains_key("at") { "at" } else { "center" };
                    return Err(format!(
                        "{ctx}: {key}=[...] count {} exceeds limit ({MAX_BATCH_POINTS}). \
                         For separate copies of one shape, use inst(shape, at=[...])",
                        pts.len()
                    ));
                }
                if pts.len() == 1 {
                    mesh.translate(pts[0]);
                } else if pts.len() > 1 {
                    let base = mesh;
                    let base_bb = base.aabb();
                    let mut combined = PolyMesh::new();
                    let mut inst_bbs: Vec<Aabb> = Vec::with_capacity(pts.len());
                    for p in pts {
                        let mut inst = base.clone();
                        inst.translate(p);
                        let ibb = if base_bb.is_valid() {
                            Aabb {
                                min: base_bb.min + p,
                                max: base_bb.max + p,
                            }
                        } else {
                            inst.aabb()
                        };
                        if combined.faces.is_empty() {
                            combined = inst;
                        } else if inst_bbs.iter().any(|b| b.overlaps(&ibb, 1e-5)) {
                            combined = sculta_core::boolean::boolean_op(
                                &combined,
                                &inst,
                                BoolOp::Union,
                                None,
                                op_id,
                            )
                            .map_err(|e| format!("{ctx}: {e}"))?;
                        } else {
                            combined.append_mesh(&inst);
                        }
                        if self.scene.max_faces_per_part > 0
                            && combined.faces.len() > self.scene.max_faces_per_part
                        {
                            return Err(format!(
                                "{ctx}: at=[...] exceeded face limit ({} > {})",
                                combined.faces.len(),
                                self.scene.max_faces_per_part
                            ));
                        }
                        inst_bbs.push(ibb);
                    }
                    combined.placement_count = inst_bbs.len();
                    mesh = combined;
                }
            }
        }
        if name != "extrude2d" {
            if let Some(z0v) = kw.get("z0") {
                let z0 = z0v.as_num(&ctx)?;
                let bb = mesh.aabb();
                if bb.is_valid() {
                    mesh.translate(Vec3::new(0.0, 0.0, z0 - bb.min.z));
                }
            }
        }
        Ok(Val::Mesh(Arc::new(mesh)))
    }

    #[inline(never)]
    fn call_light(
        &mut self,
        name: &str,
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        use sculta_core::lighting::{LightKind, SceneLight};
        let is_sun = matches!(name, "sun" | "sun_light");
        let is_spot = matches!(name, "spot" | "spot_light");
        if !is_spot && (kw.contains_key("angle") || kw.contains_key("inner")) {
            return Err(format!("{ctx}: angle/inner are spot light arguments; use spot(...)"));
        }
        if is_sun && kw.contains_key("range") {
            return Err(format!("{ctx}: a sun has no range"));
        }
        let at = kw_vec3(kw, &["at", "pos", "position"], Vec3::new(0.0, 0.0, if is_sun { 10.0 } else { 5.0 }), ctx)?;
        let dir = match kw.get("target") {
            Some(t) => {
                let t = t.as_vec3(ctx)?;
                Vec3::new(t.x - at.x, t.y - at.y, t.z - at.z)
            }
            None => kw_vec3(
                kw,
                &["dir", "direction"],
                if is_sun { Vec3::new(-0.5, -0.5, -1.0) } else { Vec3::new(0.0, 0.0, -1.0) },
                ctx,
            )?,
        };
        if [at.x, at.y, at.z, dir.x, dir.y, dir.z].iter().any(|c| !c.is_finite()) {
            return Err(format!("{ctx}: at/dir/target must be finite"));
        }
        if (is_sun || is_spot) && dir.x == 0.0 && dir.y == 0.0 && dir.z == 0.0 {
            return Err(format!("{ctx}: dir must not be (0, 0, 0) (target equals at?)"));
        }
        let color = match kw.get("color") {
            Some(v) => {
                let c = v.as_rgba(ctx)?;
                [f64::from(c[0]), f64::from(c[1]), f64::from(c[2])]
            }
            None => [1.0, 1.0, 1.0],
        };
        if color.iter().any(|c| !c.is_finite() || *c < 0.0) {
            return Err(format!("{ctx}: color components must be finite and >= 0"));
        }
        let intensity = kw_num(kw, &["intensity", "power", "strength"], if is_sun { 3.0 } else { 20.0 }, ctx)?;
        if !intensity.is_finite() || intensity < 0.0 {
            return Err(format!("{ctx}: intensity must be a finite number >= 0"));
        }
        let range = kw.get("range").map(|v| v.as_num(ctx)).transpose()?;
        if range.is_some_and(|r| !(r.is_finite() && r > 0.0)) {
            return Err(format!("{ctx}: range must be a finite number > 0"));
        }
        let kind = if is_sun {
            LightKind::Sun
        } else if is_spot {
            let outer = kw_num(kw, &["angle"], 30.0, ctx)?;
            if !(outer > 0.0 && outer <= 90.0) {
                return Err(format!("{ctx}: angle (cone half-angle) must be in (0, 90] degrees"));
            }
            let inner = kw_num(kw, &["inner"], outer * 0.8, ctx)?;
            if !(inner >= 0.0 && inner < outer) {
                return Err(format!("{ctx}: inner must be in [0, angle) degrees"));
            }
            LightKind::Spot { inner_deg: inner, outer_deg: outer }
        } else {
            LightKind::Point
        };
        let base = if is_sun { "sun" } else if is_spot { "spot" } else { "light" };
        let lname = match kw.get("name") {
            Some(v) => v.as_str(ctx)?.to_string(),
            None => {
                let same_kind = |l: &&SceneLight| std::mem::discriminant(&l.kind) == std::mem::discriminant(&kind);
                let n = self.scene.lighting.lights.iter().filter(same_kind).count();
                format!("{base}{}", n + 1)
            }
        };
        self.scene.lighting.set_light(SceneLight { name: lname.clone(), kind, at, dir, color, intensity, range });
        Ok(Val::Str(lname))
    }

    #[inline(never)]
    fn call_camera(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        let eye = kw_vec3(kw, &["eye", "at", "pos", "position"], Vec3::new(6.0, -6.0, 4.0), ctx)?;
        let target = kw_vec3(kw, &["target", "look_at"], Vec3::new(0.0, 0.0, 0.0), ctx)?;
        if [eye.x, eye.y, eye.z, target.x, target.y, target.z].iter().any(|c| !c.is_finite()) {
            return Err(format!("{ctx}: eye/target must be finite"));
        }
        if eye.x == target.x && eye.y == target.y && eye.z == target.z {
            return Err(format!("{ctx}: target must differ from eye"));
        }
        if kw.contains_key("fov") && kw.contains_key("lens") {
            return Err(format!("{ctx}: give fov or lens, not both"));
        }
        let fov_deg = match kw.get("lens") {
            Some(v) => {
                let lens = v.as_num(ctx)?;
                if !(lens.is_finite() && lens > 0.0) {
                    return Err(format!("{ctx}: lens (focal length, mm) must be > 0"));
                }
                // 36 x 24 mm full-frame sensor: vertical fov from the 24 mm height.
                (2.0 * (12.0 / lens).atan()).to_degrees()
            }
            None => kw_num(kw, &["fov"], 40.0, ctx)?,
        };
        if !(fov_deg > 0.0 && fov_deg < 180.0) {
            return Err(format!("{ctx}: fov must be in (0, 180) degrees"));
        }
        let aspect = kw.get("aspect").map(|v| v.as_num(ctx)).transpose()?;
        if aspect.is_some_and(|a| !(a.is_finite() && a > 0.0)) {
            return Err(format!("{ctx}: aspect must be > 0"));
        }
        let near = kw_num(kw, &["near"], 0.1, ctx)?;
        if !(near.is_finite() && near > 0.0) {
            return Err(format!("{ctx}: near must be > 0"));
        }
        let far = kw.get("far").map(|v| v.as_num(ctx)).transpose()?;
        if far.is_some_and(|f| !(f.is_finite() && f > near)) {
            return Err(format!("{ctx}: far must be greater than near"));
        }
        self.scene.lighting.camera =
            Some(sculta_core::lighting::SceneCamera { eye, target, fov_deg, aspect, near, far });
        Ok(Val::Str("camera".into()))
    }

    #[inline(never)]
    fn call_sky(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        let elevation_deg = kw_num(kw, &["elevation"], 35.0, ctx)?;
        let azimuth_deg = kw_num(kw, &["azimuth"], 45.0, ctx)?;
        let turbidity = kw_num(kw, &["turbidity"], 2.5, ctx)?;
        let strength = kw_num(kw, &["strength"], 1.0, ctx)?;
        if !(-90.0..=90.0).contains(&elevation_deg) || !azimuth_deg.is_finite() {
            return Err(format!("{ctx}: elevation must be in [-90, 90] and azimuth finite"));
        }
        if !(1.0..=10.0).contains(&turbidity) {
            return Err(format!("{ctx}: turbidity must be in [1, 10]"));
        }
        if !(strength.is_finite() && strength >= 0.0) {
            return Err(format!("{ctx}: strength must be >= 0"));
        }
        self.scene.lighting.sky =
            Some(sculta_core::lighting::SkySettings { elevation_deg, azimuth_deg, turbidity, strength });
        Ok(Val::Str("sky".into()))
    }

    #[inline(never)]
    fn call_key(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::anim::{validate_ease, AnimProp};
        let node = kw
            .get("node")
            .ok_or_else(|| format!("{ctx}: missing required argument 'node'"))?
            .as_str(ctx)?
            .to_string();
        let exists = self.scene.placed_nodes().any(|n| n.name == node)
            || self.scene.lighting.lights.iter().any(|l| l.name == node)
            || (node == "camera" && self.scene.lighting.camera.is_some())
            || self.scene.lighting.cameras.iter().any(|c| c.name == node)
            || self.scene.rig.has_bone(&node);
        if !exists {
            return Err(format!("{ctx}: unknown node '{node}'"));
        }
        let t_num = kw
            .get("t")
            .ok_or_else(|| format!("{ctx}: missing required argument 't'"))?
            .as_num(ctx)?;
        if !t_num.is_finite() || t_num < 0.0 {
            return Err(format!("{ctx}: t must be a finite number >= 0"));
        }
        let t = t_num as f32;
        let ease = match kw.get("ease") {
            Some(v) => v.as_str(ctx)?.to_string(),
            None => "linear".to_string(),
        };
        validate_ease(&ease).map_err(|e| format!("{ctx}: {e}"))?;

        let pos_val = kw.get("pos").map(|v| v.as_vec3(ctx)).transpose()?;
        let rot_val = kw.get("rot").map(|v| v.as_vec3(ctx)).transpose()?;
        let scale_val = kw.get("scale").map(|v| v.as_vec3(ctx)).transpose()?;
        let fov_val = kw.get("fov").map(|v| v.as_num(ctx)).transpose()?;
        let focus_dist_val = kw.get("focus_dist").map(|v| v.as_num(ctx)).transpose()?;
        let fstop_val = kw.get("fstop").map(|v| v.as_num(ctx)).transpose()?;
        let roll_val = kw.get("roll").map(|v| v.as_num(ctx)).transpose()?;
        if pos_val.is_none()
            && rot_val.is_none()
            && scale_val.is_none()
            && fov_val.is_none()
            && focus_dist_val.is_none()
            && fstop_val.is_none()
            && roll_val.is_none()
        {
            return Err(format!(
                "{ctx}: give at least one of pos, rot, or scale (or a camera property: fov, focus_dist, fstop, roll)"
            ));
        }
        for (label, opt) in [("pos", pos_val), ("rot", rot_val), ("scale", scale_val)] {
            if let Some(v) = opt {
                if !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite() {
                    return Err(format!("{ctx}: {label} components must be finite"));
                }
            }
        }
        if let Some(v) = fov_val {
            if !v.is_finite() || v <= 1.0 || v >= 170.0 {
                return Err(format!("{ctx}: fov must be finite and in (1, 170)"));
            }
        }
        if let Some(v) = focus_dist_val {
            if !v.is_finite() || v <= 0.0 {
                return Err(format!("{ctx}: focus_dist must be finite and > 0"));
            }
        }
        if let Some(v) = fstop_val {
            if !v.is_finite() || v <= 0.0 {
                return Err(format!("{ctx}: fstop must be finite and > 0"));
            }
        }
        if let Some(v) = roll_val {
            if !v.is_finite() {
                return Err(format!("{ctx}: roll must be finite"));
            }
        }
        if let Some(v) = pos_val {
            self.scene.anim.set_key(&node, AnimProp::Pos, t, [v.x, v.y, v.z], &ease);
        }
        if let Some(v) = rot_val {
            self.scene.anim.set_key(&node, AnimProp::Rot, t, [v.x, v.y, v.z], &ease);
        }
        if let Some(v) = scale_val {
            self.scene.anim.set_key(&node, AnimProp::Scale, t, [v.x, v.y, v.z], &ease);
        }
        if let Some(v) = fov_val {
            self.scene.anim.set_scalar_key(&node, "fov", t, v);
        }
        if let Some(v) = focus_dist_val {
            self.scene.anim.set_scalar_key(&node, "focus_dist", t, v);
        }
        if let Some(v) = fstop_val {
            self.scene.anim.set_scalar_key(&node, "fstop", t, v);
        }
        if let Some(v) = roll_val {
            self.scene.anim.set_scalar_key(&node, "roll", t, v);
        }
        Ok(Val::Str(node))
    }

    #[inline(never)]
    fn call_bone(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::rig::BoneSpec;
        let name = kw
            .get("name")
            .ok_or_else(|| format!("{ctx}: missing required argument 'name'"))?
            .as_str(ctx)?
            .to_string();
        let at = kw
            .get("at")
            .ok_or_else(|| format!("{ctx}: missing required argument 'at'"))?
            .as_vec3(ctx)?;
        if !at.x.is_finite() || !at.y.is_finite() || !at.z.is_finite() {
            return Err(format!("{ctx}: at components must be finite"));
        }
        let parent = match kw.get("parent") {
            Some(v) => {
                let s = v.as_str(ctx)?;
                if s.is_empty() {
                    None
                } else {
                    Some(s.to_string())
                }
            }
            None => None,
        };
        let tail = match kw.get("to") {
            Some(v) => {
                let tv = v.as_vec3(ctx)?;
                if !tv.x.is_finite() || !tv.y.is_finite() || !tv.z.is_finite() {
                    return Err(format!("{ctx}: to components must be finite"));
                }
                Some([tv.x, tv.y, tv.z])
            }
            None => None,
        };
        let collides = self.scene.placed_nodes().any(|n| n.name == name)
            || self.scene.lighting.lights.iter().any(|l| l.name == name)
            || (name == "camera" && self.scene.lighting.camera.is_some());
        if collides {
            return Err(format!(
                "{ctx}: bone '{name}' collides with an existing node name"
            ));
        }
        self.scene
            .rig
            .add_bone(BoneSpec {
                name: name.clone(),
                parent,
                head: [at.x, at.y, at.z],
                tail,
            })
            .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Str(name))
    }

    #[inline(never)]
    fn call_skin(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::rig::{SkinMode, SkinSpec, WeightMethod};

        let part = kw
            .get("part")
            .ok_or_else(|| format!("{ctx}: missing required argument 'part'"))?
            .as_str(ctx)?
            .to_string();
        let Some(node) = self.scene.placed_nodes().find(|n| n.name == part) else {
            return Err(format!("{ctx}: unknown part '{part}'"));
        };
        if !node.trs.is_identity() {
            return Err(format!(
                "{ctx}: cannot skin '{part}': it has a node transform (move/rotate the mesh geometry before skin(), or skin the untransformed part)"
            ));
        }
        if self.scene.rig.bones.is_empty() {
            return Err(format!("{ctx}: define bones first"));
        }

        let mut spec = SkinSpec::new(part.clone());
        if let Some(v) = kw.get("skinning") {
            let s = v.as_str(ctx)?.to_ascii_lowercase();
            spec.skinning = match s.as_str() {
                "lbs" => SkinMode::Lbs,
                "dqs" => SkinMode::Dqs,
                _ => return Err(format!("{ctx}: skinning must be \"lbs\" or \"dqs\"")),
            };
        }
        if let Some(v) = kw.get("method") {
            let s = v.as_str(ctx)?.to_ascii_lowercase();
            spec.method = match s.as_str() {
                "distance" => WeightMethod::Distance,
                "geodesic" => WeightMethod::Geodesic,
                "imported" if self.scene.rig.imported_weights.contains_key(&part) => WeightMethod::Imported,
                "imported" => return Err(format!("{ctx}: no imported artist weights for '{part}'")),
                _ => return Err(format!("{ctx}: method must be \"distance\", \"geodesic\" or \"imported\"")),
            };
        }
        let int_range = |key: &str, min: usize, max: usize, default: usize| -> Result<usize, String> {
            match kw.get(key) {
                None => Ok(default),
                Some(v) => {
                    let n = v.as_num(ctx)?;
                    if !n.is_finite() || n.fract() != 0.0 || n < min as f64 || n > max as f64 {
                        return Err(format!(
                            "{ctx}: {key} must be an integer in {min}..={max} (got {n})"
                        ));
                    }
                    Ok(n as usize)
                }
            }
        };
        spec.max_influences = int_range("max_influences", 1, 4, 4)?;
        spec.smooth = int_range("smooth", 0, 20, 0)? as u32;
        spec.res = int_range("res", 16, 256, 64)? as u32;

        if let Some(value)=kw.get("bones") {
            let Val::List(items)=value else {return Err(format!("{ctx}: bones must be a nonempty list"));};
            if items.is_empty() {return Err(format!("{ctx}: bones must be a nonempty list"));}
            spec.bones=items.iter().map(|i| i.as_str(ctx).map(str::to_string)).collect::<Result<Vec<_>,_>>()?;
            sculta_core::rig::scoped_skin_indices(&self.scene.rig,&spec)
                .map_err(|e|format!("{ctx}: {e}"))?;
        }
        self.scene.rig.set_skin(spec);
        Ok(Val::Str(part))
    }

    #[inline(never)]
    fn call_shape(&mut self, pos: &[Val], kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::shape::{ShapeKind, ShapeSpec};
        let part = kw
            .get("part")
            .or_else(|| pos.first())
            .ok_or_else(|| format!("{ctx}: missing required argument 'part'"))?
            .as_str(ctx)?
            .to_string();
        if !self.scene.placed_nodes().any(|n| n.name == part) {
            return Err(format!("{ctx}: unknown part '{part}'"));
        }
        let name = kw
            .get("name")
            .or_else(|| pos.get(1))
            .ok_or_else(|| format!("{ctx}: missing required argument 'name'"))?
            .as_str(ctx)?
            .to_string();
        let kind_str = kw
            .get("kind")
            .or_else(|| pos.get(2))
            .ok_or_else(|| format!("{ctx}: missing required argument 'kind'"))?
            .as_str(ctx)?
            .to_ascii_lowercase();
        let amount = match kw.get("amount").or_else(|| pos.get(3)) {
            Some(v) => v.as_num(ctx)?,
            None => 1.0,
        };
        if !amount.is_finite() {
            return Err(format!("{ctx}: amount must be finite"));
        }
        let vec_val = kw.get("vec").or_else(|| pos.get(4));
        let kind = match kind_str.as_str() {
            "offset" => {
                let v = vec_val
                    .ok_or_else(|| format!("{ctx}: kind 'offset' requires vec=(x,y,z)"))?
                    .as_vec3(ctx)?;
                if !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite() {
                    return Err(format!("{ctx}: vec components must be finite"));
                }
                ShapeKind::Offset([v.x, v.y, v.z])
            }
            "scale" => {
                let v = match vec_val {
                    Some(val) => {
                        let vv = val.as_vec3(ctx)?;
                        if !vv.x.is_finite() || !vv.y.is_finite() || !vv.z.is_finite() {
                            return Err(format!("{ctx}: vec components must be finite"));
                        }
                        [vv.x, vv.y, vv.z]
                    }
                    None => [1.0, 1.0, 1.0],
                };
                ShapeKind::Scale(v)
            }
            "twist" => {
                if vec_val.is_some() {
                    return Err(format!("{ctx}: vec is not allowed for kind 'twist'"));
                }
                ShapeKind::Twist
            }
            "taper" => {
                if vec_val.is_some() {
                    return Err(format!("{ctx}: vec is not allowed for kind 'taper'"));
                }
                ShapeKind::Taper
            }
            other => {
                return Err(format!(
                    "{ctx}: unknown shape kind '{other}'; valid: offset, scale, twist, taper"
                ));
            }
        };
        self.scene
            .shapes
            .add_shape(ShapeSpec {
                part,
                name: name.clone(),
                kind,
                amount,
            })
            .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Str(name))
    }

    #[inline(never)]
    fn call_weight(&mut self, pos: &[Val], kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::shape::WeightKey;
        let part = kw
            .get("part")
            .or_else(|| pos.first())
            .ok_or_else(|| format!("{ctx}: missing required argument 'part'"))?
            .as_str(ctx)?
            .to_string();
        let shape = kw
            .get("shape")
            .or_else(|| pos.get(1))
            .ok_or_else(|| format!("{ctx}: missing required argument 'shape'"))?
            .as_str(ctx)?
            .to_string();
        let t = kw
            .get("t")
            .or_else(|| pos.get(2))
            .ok_or_else(|| format!("{ctx}: missing required argument 't'"))?
            .as_num(ctx)?;
        let value = kw
            .get("value")
            .or_else(|| pos.get(3))
            .ok_or_else(|| format!("{ctx}: missing required argument 'value'"))?
            .as_num(ctx)?;
        self.scene
            .shapes
            .add_weight(WeightKey {
                part,
                shape,
                t,
                value,
            })
            .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Num(value))
    }

    #[inline(never)]
    fn parse_joint_limits(
        val: &Val,
        ctx: &str,
    ) -> Result<Vec<sculta_core::rig::JointLimit>, String> {
        use sculta_core::rig::JointLimit;
        let Val::List(entries) = val else {
            return Err(format!("{ctx}: limits must be a list of limit entries"));
        };
        let mut out = Vec::with_capacity(entries.len());
        for entry in entries {
            match entry {
                Val::Str(s) if s == "none" => out.push(JointLimit::None),
                Val::List(items) if !items.is_empty() => match items[0].as_str(ctx)? {
                    "none" if items.len() == 1 => out.push(JointLimit::None),
                    "cone" if items.len() == 2 => {
                        let max_deg = items[1].as_num(ctx)?;
                        out.push(JointLimit::Cone {
                            max_rad: max_deg.to_radians() as f32,
                        });
                    }
                    "hinge" if items.len() == 4 => {
                        let a = items[1].as_vec3(ctx)?;
                        let min_deg = items[2].as_num(ctx)?;
                        let max_deg = items[3].as_num(ctx)?;
                        out.push(JointLimit::Hinge {
                            axis: [a.x as f32, a.y as f32, a.z as f32],
                            min_rad: min_deg.to_radians() as f32,
                            max_rad: max_deg.to_radians() as f32,
                        });
                    }
                    other => {
                        return Err(format!(
                            "{ctx}: invalid joint limit entry '{other}' (expected \"none\", [\"cone\", max_deg], or [\"hinge\", (ax,ay,az), min_deg, max_deg])"
                        ));
                    }
                },
                _ => {
                    return Err(format!(
                        "{ctx}: invalid joint limit entry (expected \"none\", [\"cone\", max_deg], or [\"hinge\", (ax,ay,az), min_deg, max_deg])"
                    ));
                }
            }
        }
        Ok(out)
    }

    #[inline(never)]
    fn call_ik(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::anim::validate_ease;
        use sculta_core::rig::{solve_ik_limited_to_anim, solve_ik_to_anim};
        let chain_val = kw
            .get("chain")
            .ok_or_else(|| format!("{ctx}: missing required argument 'chain'"))?;
        let chain = match chain_val {
            Val::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(it.as_str(ctx)?.to_string());
                }
                out
            }
            _ => return Err(format!("{ctx}: chain must be a list of bone names")),
        };
        let target = kw
            .get("target")
            .ok_or_else(|| format!("{ctx}: missing required argument 'target'"))?
            .as_vec3(ctx)?;
        if !target.x.is_finite() || !target.y.is_finite() || !target.z.is_finite() {
            return Err(format!("{ctx}: target components must be finite"));
        }
        let t_num = kw_num(kw, &["t"], 0.0, ctx)?;
        if !t_num.is_finite() || t_num < 0.0 {
            return Err(format!("{ctx}: t must be a finite number >= 0"));
        }
        let ease = match kw.get("ease") {
            Some(v) => v.as_str(ctx)?.to_string(),
            None => "linear".to_string(),
        };
        validate_ease(&ease).map_err(|e| format!("{ctx}: {e}"))?;
        let pole = match kw.get("pole") {
            Some(v) => {
                let pv = v.as_vec3(ctx)?;
                if !pv.x.is_finite() || !pv.y.is_finite() || !pv.z.is_finite() {
                    return Err(format!("{ctx}: pole components must be finite"));
                }
                Some([pv.x, pv.y, pv.z])
            }
            None => None,
        };
        let reached = if let Some(lv) = kw.get("limits") {
            let limits = Self::parse_joint_limits(lv, ctx)?;
            solve_ik_limited_to_anim(
                &self.scene.rig,
                &mut self.scene.anim,
                &chain,
                [target.x, target.y, target.z],
                pole,
                &limits,
                t_num as f32,
                &ease,
            )
        } else {
            solve_ik_to_anim(
                &self.scene.rig,
                &mut self.scene.anim,
                &chain,
                [target.x, target.y, target.z],
                pole,
                t_num as f32,
                &ease,
            )
        }
        .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Bool(reached))
    }

    #[inline(never)]
    fn call_foot_lock(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        let chain_val = kw
            .get("chain")
            .ok_or_else(|| format!("{ctx}: missing required argument 'chain'"))?;
        let chain = match chain_val {
            Val::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(it.as_str(ctx)?.to_string());
                }
                out
            }
            _ => return Err(format!("{ctx}: chain must be a list of bone names")),
        };
        let t_start = kw
            .get("t_start")
            .ok_or_else(|| format!("{ctx}: missing required argument 't_start'"))?
            .as_num(ctx)?;
        let t_end = kw
            .get("t_end")
            .ok_or_else(|| format!("{ctx}: missing required argument 't_end'"))?
            .as_num(ctx)?;
        let pin = kw
            .get("pin")
            .ok_or_else(|| format!("{ctx}: missing required argument 'pin'"))?
            .as_vec3(ctx)?;
        if !pin.x.is_finite() || !pin.y.is_finite() || !pin.z.is_finite() {
            return Err(format!("{ctx}: pin components must be finite"));
        }
        let blend_frames = match kw.get("blend_frames") {
            Some(v) => whole_count_named(v.as_num(ctx)?, "blend_frames", ctx)? as u32,
            None => 3,
        };
        let pole = match kw.get("pole") {
            Some(v) => {
                let pv = v.as_vec3(ctx)?;
                if !pv.x.is_finite() || !pv.y.is_finite() || !pv.z.is_finite() {
                    return Err(format!("{ctx}: pole components must be finite"));
                }
                Some([pv.x, pv.y, pv.z])
            }
            None => None,
        };
        let limits = match kw.get("limits") {
            Some(lv) => Self::parse_joint_limits(lv, ctx)?,
            None => Vec::new(),
        };
        let space = kw.get("space").map(|v|v.as_str(ctx)).transpose()?.unwrap_or("legacy");
        if space == "world_prop" {
            if kw.contains_key("steps") || kw.contains_key("initial_rot") ||
                limits.iter().any(|limit|!matches!(limit,sculta_core::rig::JointLimit::None)) {
                return Err(format!("{ctx}: world_prop does not support steps, initial_rot or joint limits"));
            }
            let pole=pole.ok_or_else(||format!("{ctx}: world_prop requires explicit pole"))?;
            let prop=kw.get("prop").ok_or_else(||format!("{ctx}: world_prop requires prop"))?.as_str(ctx)?;
            let r=kw.get("prop_rot").ok_or_else(||format!("{ctx}: world_prop requires prop_rot"))?.as_vec3(ctx)?;
            if !r.to_array().iter().all(|v|v.is_finite()){return Err(format!("{ctx}: prop_rot must be finite"));}
            let q=sculta_core::instancing::Trs::from_translation_rot_deg_scale(Vec3::ZERO,r,Vec3::new(1.,1.,1.)).rotation;
            let written=sculta_core::rig::apply_prop_contact(&mut self.scene,&chain,t_start as f32,t_end as f32,
                prop,[pin.x,pin.y,pin.z],q,blend_frames,pole).map_err(|e|format!("{ctx}: {e}"))?;
            return Ok(Val::Num(written as f64));
        }
        if kw.contains_key("prop") || kw.contains_key("prop_rot") {
            return Err(format!("{ctx}: prop and prop_rot require world_prop"));
        }
        if space == "world_steps" {
            use sculta_core::rig::{LimbStep,LimbSteps,apply_pose_limb_steps};
            if limits.iter().any(|limit|!matches!(limit,sculta_core::rig::JointLimit::None)) {
                return Err(format!("{ctx}: world_steps does not support joint limits"));
            }
            let pole=pole.ok_or_else(||format!("{ctx}: world_steps requires an explicit pole"))?;
            let rotation=|v:&Val|->Result<[f64;4],String>{
                let r=v.as_vec3(ctx)?;
                if !r.to_array().iter().all(|v|v.is_finite()) {
                    return Err(format!("{ctx}: initial and landing rotations must be finite"));
                }
                Ok(sculta_core::instancing::Trs::from_translation_rot_deg_scale(
                    Vec3::ZERO,r,Vec3::new(1.0,1.0,1.0)).rotation)
            };
            let initial_rotation=rotation(kw.get("initial_rot")
                .ok_or_else(||format!("{ctx}: world_steps requires initial_rot"))?)?;
            let Val::List(rows)=kw.get("steps")
                .ok_or_else(||format!("{ctx}: world_steps requires steps"))?
            else{return Err(format!("{ctx}: steps must be a list"));};
            if rows.is_empty() || rows.len()>256 {return Err(format!("{ctx}: require 1..=256 steps"));}
            let mut steps=Vec::with_capacity(rows.len());
            let frame=|v:&Val|->Result<u32,String>{
                let n=v.as_num(ctx)?;
                if n.is_finite() && n.fract()==0. && (0. ..=9999.).contains(&n) {Ok(n as u32)}
                else {Err(format!("{ctx}: step frame must be an integer in 0..=9999"))}
            };
            for row in rows {
                let Val::List(values)=row else{return Err(format!("{ctx}: step must be [lift_frame,land_frame,point,rotation,clearance,pitch_deg]"));};
                if values.len()!=6 {return Err(format!("{ctx}: step requires exactly six values"));}
                steps.push(LimbStep{lift:frame(&values[0])?,land:frame(&values[1])?,
                    point:values[2].as_vec3(ctx)?.to_array(),rotation:rotation(&values[3])?,
                    clearance:values[4].as_num(ctx)?,pitch_deg:values[5].as_num(ctx)?});
            }
            let path=LimbSteps{initial_rotation,steps};
            let written=apply_pose_limb_steps(&self.scene.rig,&mut self.scene.anim,&chain,t_start as f32,
                t_end as f32,[pin.x,pin.y,pin.z],blend_frames,pole,&path).map_err(|e|format!("{ctx}: {e}"))?;
            return Ok(Val::Num(written as f64));
        }
        if kw.contains_key("steps") || kw.contains_key("initial_rot") {
            return Err(format!("{ctx}: steps and initial_rot are only valid for world_steps"));
        }
        if space == "world_pose" {
            if limits.iter().any(|limit| !matches!(limit, sculta_core::rig::JointLimit::None)) {
                return Err(format!("{ctx}: world_pose does not support joint limits"));
            }
            let pole = pole.ok_or_else(||format!("{ctx}: world_pose requires an explicit pole"))?;
            let written = sculta_core::rig::apply_pose_contact_lock(
                &self.scene.rig, &mut self.scene.anim, &chain, t_start as f32, t_end as f32,
                [pin.x,pin.y,pin.z], blend_frames, pole,
            ).map_err(|e|format!("{ctx}: {e}"))?;
            return Ok(Val::Num(written as f64));
        }
        if space != "legacy" {
            return Err(format!("{ctx}: space must be legacy, world_pose, world_steps, or world_prop"));
        }
        let written = sculta_core::rig::apply_foot_lock(
            &self.scene.rig,
            &mut self.scene.anim,
            &chain,
            t_start as f32,
            t_end as f32,
            [pin.x, pin.y, pin.z],
            blend_frames,
            pole,
            &limits,
        )
        .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Num(written as f64))
    }

    #[inline(never)]
    fn call_sim_cloth(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        is_hair: bool,
        ctx: &str,
    ) -> Result<Val, String> {
        use sculta_core::phys::SimClothOpts;
        let part = kw
            .get("part")
            .or_else(|| pos.first())
            .ok_or_else(|| format!("{ctx}: missing required argument 'part'"))?
            .as_str(ctx)?
            .to_string();
        let mut opts = SimClothOpts::default();
        if let Some(v) = kw.get("fps") {
            opts.fps = v.as_num(ctx)? as f32;
        }
        if let Some(v) = kw.get("seconds") {
            opts.seconds = v.as_num(ctx)? as f32;
        }
        if kw.contains_key("wind") {
            let w = kw_vec3(kw, &["wind"], Vec3::ZERO, ctx)?;
            opts.wind = [w.x as f32, w.y as f32, w.z as f32];
        }
        if let Some(v) = kw.get("drag") {
            opts.drag = v.as_num(ctx)? as f32;
        }
        if let Some(v) = kw.get("damping") {
            opts.damping = v.as_num(ctx)? as f32;
        }
        if let Some(v) = kw.get("bend") {
            opts.bend_compliance = v.as_num(ctx)? as f32;
        }
        if let Some(v) = kw.get("stretch") {
            opts.stretch_compliance = v.as_num(ctx)? as f32;
        }
        if kw.contains_key("gravity") {
            let g = kw_vec3(kw, &["gravity"], Vec3::new(0.0, 0.0, -9.81), ctx)?;
            opts.gravity = [g.x as f32, g.y as f32, g.z as f32];
        }
        if let Some(v) = kw.get("ground_z") {
            opts.ground_z = match v {
                Val::Bool(false) => None,
                Val::Str(s) if s.eq_ignore_ascii_case("none") => None,
                _ => Some(v.as_num(ctx)? as f32),
            };
        }
        if let Some(v) = kw.get("pin_top") {
            opts.pin_top_eps = v.as_num(ctx)?;
        }
        if let Some(v) = kw.get("pin_indices") {
            let Val::List(items) = v else {
                return Err(format!("{ctx}: pin_indices must be a list of vertex indices"));
            };
            let mut pins = Vec::with_capacity(items.len());
            for it in items {
                pins.push(whole_count(it.as_num(ctx)?, ctx)?);
            }
            opts.pin_indices = pins;
        }
        if let Some(v) = kw.get("substeps") {
            opts.substeps = whole_count_named(v.as_num(ctx)?, "substeps", ctx)? as u32;
        }
        if let Some(v) = kw.get("iterations") {
            opts.iterations = whole_count_named(v.as_num(ctx)?, "iterations", ctx)? as u32;
        }
        if let Some(v) = kw.get("collide_rig") {
            opts.collide_rig = v.as_bool(ctx)?;
        }
        if let Some(v) = kw.get("bone_radius") {
            opts.bone_radius = v.as_num(ctx)? as f32;
        }
        let frames = if is_hair {
            sculta_core::phys::sim_hair(self.scene, &part, &opts)
        } else {
            sculta_core::phys::sim_cloth(self.scene, &part, &opts)
        }
        .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Num(frames as f64))
    }

    #[inline(never)]
    /// Opt-in visual foliage, deliberately separate from the legacy card-tree recipe.
    fn call_botanical_plant(&mut self,pos:&[Val],kw:&HashMap<String,Val>,ctx:&str)->Result<Val,String>{
        use sculta_core::env::botanical::{Species,Lod,PlantSpec};
        let name=kw.get("name").or_else(||pos.first()).map(|v|v.as_str(ctx)).transpose()?.unwrap_or("plant").to_string();
        if name.is_empty()||name.len()>64||!name.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){
            return Err(format!("{ctx}: E_PLANT_NAME: expected 1..64 ASCII identifier characters"))
        }
        if self.scene.strict_manifold{
            return Err(format!("{ctx}: E_PLANT_VISUAL: genuine thin laminae and joined botanical tubes are visual surfaces, not certified manufacturing solids; use --no-strict for plant scenes"))
        }
        let species=Species::parse(kw.get("species").map(|v|v.as_str(ctx)).transpose()?.unwrap_or("olive")).map_err(|e|format!("{ctx}: {e}"))?;
        let mpu=self.scene.unit.meters_per_unit();
        let (default_h,default_w)=match species {Species::Olive=>(2.4,2.),Species::Rubber=>(1.2,0.8),Species::Fern=>(0.62,1.0),Species::Grass=>(0.52,0.55)};
        let h=kw_num(kw,&["height"],default_h/mpu,ctx)?;let w=kw_num(kw,&["width"],default_w/mpu,ctx)?;
        let raw_seed=kw_num(kw,&["seed"],1.,ctx)?;
        if !raw_seed.is_finite()||raw_seed.fract()!=0.||raw_seed<0.||raw_seed>u32::MAX as f64{return Err(format!("{ctx}: E_PLANT_SEED: expected integer 0..u32::MAX"))}
        let raw=kw.get("lod").map(|v|v.as_str(ctx)).transpose()?.unwrap_or("auto");
        let limit=self.scene.env.botanical_default_lod;
        let lod=if raw=="auto"{limit.unwrap_or(Lod::Balanced)}else{let authored=Lod::parse(raw).map_err(|e|format!("{ctx}: {e}"))?;limit.map_or(authored,|max|authored.min(max))};
        let at=kw_vec3(kw,&["at"],Vec3::ZERO,ctx)?;
        let scalar=|name:&str,default:f64,max:f64|->Result<f64,String>{
            let x=kw_num(kw,&[name],default,ctx)?;
            if !x.is_finite()||!(0.0..=max).contains(&x){return Err(format!("{ctx}: E_PLANT_RANGE: {name} 0..{max}"))}Ok(x)
        };
        let veins=scalar("vein_strength",1.,1.)? as f32;
        let bark_strength=scalar("bark_strength",1.,1.)? as f32;
        let wind=scalar("wind",0.,0.12)?;
        let transmission=kw.get("transmission").map(|_|scalar("transmission",0.,1.)).transpose()?.map(|v|v as f32);
        let spec=PlantSpec{species,height:(h*mpu) as f32,width:(w*mpu) as f32,seed:raw_seed as u32,lod};
        spec.validate().map_err(|e|format!("{ctx}: {e}"))?;
        let stem_name=format!("{name}_stem");let leaf_name=format!("{name}_leaves");
        if !self.scene.env.botanical_plants.contains_key(&name)
            && (self.scene.get_part(&stem_name).is_ok()||self.scene.get_part(&leaf_name).is_ok())
        {return Err(format!("{ctx}: E_PLANT_OWNERSHIP: choose a new plant name; existing non-plant parts would be overwritten"))}
        let (mut stems,mut leaves,record)=sculta_core::env::botanical_meshes(&spec,self.scene.next_op()).map_err(|e|format!("{ctx}: {e}"))?;
        let (bark,mut leaf)=sculta_core::botanical_material::materials_with_strength(&spec,veins,bark_strength).map_err(|e|format!("{ctx}: {e}"))?;
        if let Some(x)=transmission{
            for m in &mut leaf.surface_mods{
                if let sculta_core::mesh::MaterialMod::BotanicalLeaf{strength,..}=m {*strength=x;}
            }
            leaf.translucency=x;
        }
        for (mesh,mat) in [(&mut stems,bark),(&mut leaves,leaf)]{
            if !mesh.faces.is_empty(){
                mesh.scale(Vec3::new(mpu.recip(),mpu.recip(),mpu.recip()));mesh.translate(at);
                mesh.assign_material(mat,None);
                sculta_core::botanical_wind::attach(mesh,at,h,h*wind,raw_seed as u32).map_err(|e|format!("{ctx}: {e}"))?;
            }
        }
        if stems.faces.is_empty(){
            if self.scene.get_part(&stem_name).is_ok(){self.scene.remove_part(&stem_name).map_err(|e|self.map_scene_err(ctx,e))?;}
        }else{self.scene.set_part_certified(stem_name,stems,None).map_err(|e|self.map_scene_err(ctx,e))?;}
        self.scene.set_part_certified(leaf_name,leaves,None).map_err(|e|self.map_scene_err(ctx,e))?;
        self.scene.env.botanical_plants.insert(name.clone(),record);
        Ok(Val::Str(name))
    }

    fn call_tree(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        use sculta_core::env::flora::TreeSpec;
        let tname = kw
            .get("name")
            .or_else(|| pos.first())
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("tree")
            .to_string();
        if tname.is_empty() {
            return Err(format!("{ctx}: name must not be empty"));
        }
        let mut spec = TreeSpec::default();
        if let Some(v) = kw.get("height") {
            spec.height = v.as_num(ctx)? as f32;
        }
        if let Some(v) = kw.get("trunk_radius") {
            spec.trunk_radius = v.as_num(ctx)? as f32;
        }
        if let Some(v) = kw.get("levels") {
            spec.levels = whole_count_named(v.as_num(ctx)?, "levels", ctx)? as u32;
        }
        if let Some(v) = kw.get("branches") {
            spec.branch_factor = whole_count_named(v.as_num(ctx)?, "branches", ctx)? as u32;
        }
        if let Some(v) = kw.get("spread") {
            spec.spread_deg = v.as_num(ctx)? as f32;
        }
        if let Some(v) = kw.get("taper") {
            spec.taper = v.as_num(ctx)? as f32;
        }
        if let Some(v) = kw.get("leaf_size") {
            spec.leaf_size = v.as_num(ctx)? as f32;
        }
        if let Some(v) = kw.get("leaves") {
            spec.leaves_per_tip = whole_count_named(v.as_num(ctx)?, "leaves", ctx)? as u32;
        }
        if let Some(v) = kw.get("seed") {
            let seed_f = v.as_num(ctx)?;
            if !seed_f.is_finite() || seed_f < 0.0 || seed_f.fract() != 0.0 || seed_f > u32::MAX as f64 {
                return Err(format!("{ctx}: seed must be an integer in 0..={} (got {seed_f})", u32::MAX));
            }
            spec.seed = seed_f as u32;
        }
        let at = kw_vec3(kw, &["at"], Vec3::ZERO, ctx)?;
        let bark_color = kw_vec3(kw, &["bark_color"], Vec3::new(0.28, 0.18, 0.11), ctx)?;
        let leaf_color = kw_vec3(kw, &["leaf_color"], Vec3::new(0.22, 0.48, 0.18), ctx)?;
        let op_id = self.scene.next_op();
        let (mut bark, mut leaves) =
            sculta_core::env::tree_meshes(&spec, op_id).map_err(|e| format!("{ctx}: {e}"))?;
        bark.translate(at);
        leaves.translate(at);
        bark.assign_material(
            sculta_core::Material {
                name: "bark".to_string(),
                color: [
                    (bark_color.x as f32).clamp(0.0, 1.0),
                    (bark_color.y as f32).clamp(0.0, 1.0),
                    (bark_color.z as f32).clamp(0.0, 1.0),
                    1.0,
                ],
                roughness: 0.85,
                ..sculta_core::Material::default()
            },
            None,
        );
        let bark_name = format!("{tname}_bark");
        self.scene
            .set_part_certified(bark_name, bark, None)
            .map_err(|e| self.map_scene_err(ctx, e))?;
        if !leaves.faces.is_empty() {
            let leaf_png = sculta_core::env::default_leaf_texture_png(64)
                .map_err(|e| format!("{ctx}: {e}"))?;
            let tex = sculta_core::Texture {
                name: "__sculta_leaf.png".into(),
                mime: "image/png",
                data: Arc::from(leaf_png.as_slice()),
                sampler: [0; 4],
            };
            leaves.assign_material(
                sculta_core::Material {
                    name: "leaf".to_string(),
                    color: [
                        (leaf_color.x as f32).clamp(0.0, 1.0),
                        (leaf_color.y as f32).clamp(0.0, 1.0),
                        (leaf_color.z as f32).clamp(0.0, 1.0),
                        1.0,
                    ],
                    roughness: 0.65,
                    double_sided: true,
                    alpha_cutoff: Some(0.5),
                    base_color_tex: Some(tex),
                    ..sculta_core::Material::default()
                },
                None,
            );
            let leaves_name = format!("{tname}_leaves");
            self.scene
                .set_part_certified(leaves_name, leaves, None)
                .map_err(|e| self.map_scene_err(ctx, e))?;
        }
        Ok(Val::Str(tname))
    }

    #[inline(never)]
    fn call_humanoid(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        use sculta_core::character::{
            generate_eye, generate_face_blendshapes, generate_humanoid, EyeSpec, HumanoidSpec,
        };
        use sculta_core::mesh::MaterialMod;
        use sculta_core::rig::SkinSpec;
        use sculta_core::shape::{ShapeKind, ShapeSpec};

        let name = kw
            .get("name")
            .or_else(|| pos.first())
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("hero")
            .to_string();
        if name.is_empty() {
            return Err(format!("{ctx}: name must not be empty"));
        }
        let skin_color = kw
            .get("skin_color")
            .map(|v| parse_rgb_tuple(v, ctx))
            .transpose()?
            .unwrap_or([0.76, 0.56, 0.44]);
        let hair_color = kw
            .get("hair_color")
            .map(|v| parse_rgb_tuple(v, ctx))
            .transpose()?
            .unwrap_or([0.14, 0.09, 0.06]);
        let lip_tint = kw_num(kw, &["lip_tint"], 0.45, ctx)?.clamp(0.0, 1.0) as f32;
        let hair_style = kw
            .get("hair")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("none")
            .trim()
            .to_ascii_lowercase();
        let hair_count = whole_count(kw_num(kw, &["hair_count"], 200.0, ctx)?, ctx)?;
        let brows_on = kw
            .get("brows")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(true);
        let lashes_on = kw
            .get("lashes")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(true);
        let spec = HumanoidSpec {
            height: kw_num(kw, &["height"], 1.75, ctx)?,
            build: kw_num(kw, &["build"], 0.0, ctx)?,
            shoulder_ratio: kw_num(kw, &["shoulder_ratio"], 1.0, ctx)?,
            hip_ratio: kw_num(kw, &["hip_ratio"], 1.0, ctx)?,
            head_scale: kw_num(kw, &["head_scale"], 1.0, ctx)?,
            voxel: kw_num(kw, &["voxel"], 0.022, ctx)?,
            skin_color,
            hair_color,
            lip_tint,
        };
        let eyes = kw
            .get("eyes")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(true);
        let iris_color = kw
            .get("iris_color")
            .map(|v| parse_rgb_tuple(v, ctx))
            .transpose()?
            .unwrap_or([0.22, 0.44, 0.62]);
        let skin_pores = kw_num(kw, &["skin_pores"], 0.22, ctx)? as f32;
        let auto_rig = kw
            .get("auto_rig")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(true);
        let face_shapes = kw
            .get("face_shapes")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(true);
        let at = kw_vec3(kw, &["at"], Vec3::ZERO, ctx)?;

        let op_id = self.scene.next_op();
        let mut h = generate_humanoid(&spec, op_id).map_err(|e| format!("{ctx}: {e}"))?;
        let shift = |p: [f64; 3]| [p[0] + at.x, p[1] + at.y, p[2] + at.z];
        h.body.translate(at);
        h.head_center = shift(h.head_center);
        h.left_eye_pos = shift(h.left_eye_pos);
        h.right_eye_pos = shift(h.right_eye_pos);
        for bone in &mut h.bones {
            bone.head = shift(bone.head);
            bone.tail = bone.tail.map(shift);
        }

        let surface_mods = if skin_pores > 0.0 {
            vec![MaterialMod::SkinPores {
                pore_scale: 150.0,
                pore_strength: skin_pores,
                warmth_variation: 0.12,
                oiliness: 0.16,
            }]
        } else {
            Vec::new()
        };
        let body_skin_mat = sculta_core::Material {
            name: format!("{name}_skin"),
            color: [
                skin_color[0].clamp(0.0, 1.0),
                skin_color[1].clamp(0.0, 1.0),
                skin_color[2].clamp(0.0, 1.0),
                1.0,
            ],
            roughness: 0.48,
            sss: 0.32,
            sss_color: [1.0, 0.34, 0.20],
            sheen_color: [0.25, 0.20, 0.18],
            sheen_roughness: 0.75,
            surface_mods: surface_mods.clone(),
            ..sculta_core::Material::default()
        };
        let head_albedo_tex = sculta_core::Texture {
            name: "__sculta_head_albedo.png".into(),
            mime: "image/png",
            data: Arc::from(h.head_albedo_png.as_slice()),
            sampler: [0; 4],
        };
        let head_orm_tex = sculta_core::Texture {
            name: "__sculta_head_orm.png".into(),
            mime: "image/png",
            data: Arc::from(h.head_orm_png.as_slice()),
            sampler: [0; 4],
        };
        let head_skin_mat = sculta_core::Material {
            name: format!("{name}_head_skin"),
            color: [1.0, 1.0, 1.0, 1.0],
            roughness: 1.0,
            metallic: 0.0,
            sss: 0.32,
            sss_color: [1.0, 0.34, 0.20],
            sheen_color: [0.25, 0.20, 0.18],
            sheen_roughness: 0.75,
            base_color_tex: Some(head_albedo_tex),
            orm_tex: Some(head_orm_tex),
            occlusion_strength: 0.85,
            surface_mods,
            ..sculta_core::Material::default()
        };
        h.body.materials = vec![body_skin_mat, head_skin_mat];

        let body_for_shapes = if face_shapes {
            Some(h.body.clone())
        } else {
            None
        };
        self.scene
            .set_part_certified(name.clone(), h.body, None)
            .map_err(|e| self.map_scene_err(ctx, e))?;
        if let Ok(arc_mesh) = self.scene.get_part(&name) {
            self.vars.insert(name.clone(), Val::Mesh(Arc::clone(arc_mesh)));
        }

        if eyes {
            let eye_op = self.scene.next_op();
            let eye = generate_eye(
                &EyeSpec {
                    radius: h.eye_radius,
                    iris_color,
                    pupil_ratio: 0.34,
                    seed: 1,
                },
                eye_op,
            )
            .map_err(|e| format!("{ctx}: {e}"))?;
            let iris_tex = sculta_core::Texture {
                name: "__sculta_iris.png".into(),
                mime: "image/png",
                data: Arc::from(eye.iris_png.as_slice()),
                sampler: [0; 4],
            };
            let eyeball_mat = sculta_core::Material {
                name: format!("{name}_iris"),
                color: [1.0, 1.0, 1.0, 1.0],
                roughness: 0.22,
                base_color_tex: Some(iris_tex),
                ..sculta_core::Material::default()
            };
            let cornea_mat = sculta_core::Material {
                name: format!("{name}_cornea"),
                color: [1.0, 1.0, 1.0, 1.0],
                transmission: 1.0,
                ior: 1.376,
                roughness: 0.01,
                ..sculta_core::Material::default()
            };
            for (side, pos_arr) in [("l", h.left_eye_pos), ("r", h.right_eye_pos)] {
                let offset = Vec3::from_array(pos_arr);
                let mut eb = eye.eyeball.clone();
                eb.translate(offset);
                eb.assign_material(eyeball_mat.clone(), None);
                self.scene
                    .set_part_certified(format!("{name}_eye_{side}"), eb, None)
                    .map_err(|e| self.map_scene_err(ctx, e))?;

                let mut co = eye.cornea.clone();
                co.translate(offset);
                co.assign_material(cornea_mat.clone(), None);
                self.scene
                    .set_part_certified(format!("{name}_cornea_{side}"), co, None)
                    .map_err(|e| self.map_scene_err(ctx, e))?;
            }
        }

        if brows_on && !h.brows.faces.is_empty() {
            h.brows.translate(at);
            let brow_png = sculta_core::hair::default_hair_strand_texture_png(128, 3)
                .map_err(|e| format!("{ctx}: {e}"))?;
            let brow_tex = sculta_core::Texture {
                name: "__sculta_brow.png".into(),
                mime: "image/png",
                data: Arc::from(brow_png.as_slice()),
                sampler: [0; 4],
            };
            h.brows.assign_material(
                sculta_core::Material {
                    name: format!("{name}_brows"),
                    color: [
                        hair_color[0].clamp(0.0, 1.0),
                        hair_color[1].clamp(0.0, 1.0),
                        hair_color[2].clamp(0.0, 1.0),
                        1.0,
                    ],
                    roughness: 0.48,
                    double_sided: true,
                    alpha_cutoff: Some(0.28),
                    base_color_tex: Some(brow_tex),
                    sheen_color: [0.28, 0.22, 0.18],
                    sheen_roughness: 0.45,
                    ..sculta_core::Material::default()
                },
                None,
            );
            self.scene
                .set_part_certified(format!("{name}_brows"), h.brows, None)
                .map_err(|e| self.map_scene_err(ctx, e))?;
        }

        if lashes_on && !h.lashes.faces.is_empty() {
            h.lashes.translate(at);
            h.lashes.assign_material(
                sculta_core::Material {
                    name: format!("{name}_lashes"),
                    color: [
                        (hair_color[0] * 0.55).clamp(0.0, 1.0),
                        (hair_color[1] * 0.55).clamp(0.0, 1.0),
                        (hair_color[2] * 0.55).clamp(0.0, 1.0),
                        1.0,
                    ],
                    roughness: 0.35,
                    double_sided: true,
                    ..sculta_core::Material::default()
                },
                None,
            );
            self.scene
                .set_part_certified(format!("{name}_lashes"), h.lashes, None)
                .map_err(|e| self.map_scene_err(ctx, e))?;
        }

        if hair_style != "none" && !hair_style.is_empty() {
            let hair_op = self.scene.next_op();
            let mut groom = sculta_core::hair::generate_hair_groom(
                &sculta_core::hair::HairGroomSpec {
                    head_center: h.head_center,
                    head_radius: h.head_radius,
                    style: hair_style,
                    count: hair_count,
                    seed: 7,
                },
                hair_op,
            )
            .map_err(|e| format!("{ctx}: {e}"))?;
            groom.cap.assign_material(
                sculta_core::Material {
                    name: format!("{name}_hair_cap"),
                    color: [
                        (hair_color[0] * 0.82).clamp(0.0, 1.0),
                        (hair_color[1] * 0.82).clamp(0.0, 1.0),
                        (hair_color[2] * 0.82).clamp(0.0, 1.0),
                        1.0,
                    ],
                    roughness: 0.62,
                    double_sided: true,
                    ..sculta_core::Material::default()
                },
                None,
            );
            self.scene
                .set_part_certified(format!("{name}_hair_cap"), groom.cap, None)
                .map_err(|e| self.map_scene_err(ctx, e))?;

            let strand_tex = sculta_core::Texture {
                name: "__sculta_hair_strand.png".into(),
                mime: "image/png",
                data: Arc::from(groom.strand_png.as_slice()),
                sampler: [0; 4],
            };
            groom.strands.assign_material(
                sculta_core::Material {
                    name: format!("{name}_hair"),
                    color: [
                        hair_color[0].clamp(0.0, 1.0),
                        hair_color[1].clamp(0.0, 1.0),
                        hair_color[2].clamp(0.0, 1.0),
                        1.0,
                    ],
                    roughness: 0.42,
                    double_sided: true,
                    alpha_cutoff: Some(0.32),
                    base_color_tex: Some(strand_tex),
                    sheen_color: [0.38, 0.30, 0.24],
                    sheen_roughness: 0.38,
                    ..sculta_core::Material::default()
                },
                None,
            );
            self.scene
                .set_part_certified(format!("{name}_hair"), groom.strands, None)
                .map_err(|e| self.map_scene_err(ctx, e))?;
        }

        if auto_rig {
            for bone in h.bones {
                self.scene
                    .rig
                    .add_bone(bone)
                    .map_err(|e| format!("{ctx}: {e}"))?;
            }
            self.scene.rig.set_skin(SkinSpec::new(name.clone()));
        }

        if let Some(body_mesh) = body_for_shapes {
            let shapes = generate_face_blendshapes(&body_mesh, h.head_center, h.head_radius);
            for (sname, deltas) in shapes {
                self.scene
                    .shapes
                    .keys
                    .retain(|k| !(k.part == name && k.name == sname));
                self.scene
                    .shapes
                    .add_shape(ShapeSpec {
                        part: name.clone(),
                        name: sname,
                        kind: ShapeKind::Deltas(Arc::new(deltas)),
                        amount: 1.0,
                    })
                    .map_err(|e| format!("{ctx}: {e}"))?;
            }
        }

        Ok(Val::Str(name))
    }

    #[inline(never)]
    fn call_hair_groom(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        use sculta_core::hair::{generate_hair_groom, HairGroomSpec};

        let name = kw
            .get("name")
            .or_else(|| pos.first())
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("hair_groom")
            .to_string();
        if name.is_empty() {
            return Err(format!("{ctx}: name must not be empty"));
        }
        let style = kw
            .get("style")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("medium")
            .trim()
            .to_ascii_lowercase();
        let head_center = kw_vec3(kw, &["head_center"], Vec3::new(0.0, 0.006, 1.595), ctx)?
            .to_array();
        let head_radius = kw_num(kw, &["head_radius"], 0.098, ctx)?;
        let count = whole_count(kw_num(kw, &["count"], 200.0, ctx)?, ctx)?;
        let color = kw
            .get("color")
            .map(|v| parse_rgb_tuple(v, ctx))
            .transpose()?
            .unwrap_or([0.14, 0.09, 0.06]);
        let seed_f = kw_num(kw, &["seed"], 7.0, ctx)?;
        if !seed_f.is_finite() || seed_f < 0.0 || seed_f.fract() != 0.0 || seed_f > u32::MAX as f64 {
            return Err(format!(
                "{ctx}: seed must be an integer in 0..={} (got {seed_f})",
                u32::MAX
            ));
        }
        let seed = seed_f as u32;

        let op_id = self.scene.next_op();
        let mut groom = generate_hair_groom(
            &HairGroomSpec {
                head_center,
                head_radius,
                style,
                count,
                seed,
            },
            op_id,
        )
        .map_err(|e| format!("{ctx}: {e}"))?;

        groom.cap.assign_material(
            sculta_core::Material {
                name: format!("{name}_cap"),
                color: [
                    (color[0] * 0.82).clamp(0.0, 1.0),
                    (color[1] * 0.82).clamp(0.0, 1.0),
                    (color[2] * 0.82).clamp(0.0, 1.0),
                    1.0,
                ],
                roughness: 0.62,
                double_sided: true,
                ..sculta_core::Material::default()
            },
            None,
        );
        self.scene
            .set_part_certified(format!("{name}_cap"), groom.cap, None)
            .map_err(|e| self.map_scene_err(ctx, e))?;

        let strand_tex = sculta_core::Texture {
            name: "__sculta_hair_strand.png".into(),
            mime: "image/png",
            data: Arc::from(groom.strand_png.as_slice()),
            sampler: [0; 4],
        };
        groom.strands.assign_material(
            sculta_core::Material {
                name: name.clone(),
                color: [
                    color[0].clamp(0.0, 1.0),
                    color[1].clamp(0.0, 1.0),
                    color[2].clamp(0.0, 1.0),
                    1.0,
                ],
                roughness: 0.42,
                double_sided: true,
                alpha_cutoff: Some(0.32),
                base_color_tex: Some(strand_tex),
                sheen_color: [0.38, 0.30, 0.24],
                sheen_roughness: 0.38,
                ..sculta_core::Material::default()
            },
            None,
        );
        self.scene
            .set_part_certified(name.clone(), groom.strands, None)
            .map_err(|e| self.map_scene_err(ctx, e))?;
        if let Ok(arc_mesh) = self.scene.get_part(&name) {
            self.vars.insert(name.clone(), Val::Mesh(Arc::clone(arc_mesh)));
        }

        Ok(Val::Str(name))
    }

    #[inline(never)]
    fn call_eye(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        use sculta_core::character::{generate_eye, EyeSpec};

        let name = kw
            .get("name")
            .or_else(|| pos.first())
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("eye")
            .to_string();
        if name.is_empty() {
            return Err(format!("{ctx}: name must not be empty"));
        }
        let radius = kw_num(kw, &["radius"], 0.0125, ctx)?;
        let iris_color = kw
            .get("iris_color")
            .map(|v| parse_rgb_tuple(v, ctx))
            .transpose()?
            .unwrap_or([0.22, 0.44, 0.62]);
        let pupil_ratio = kw_num(kw, &["pupil"], 0.34, ctx)?;
        let seed_f = kw_num(kw, &["seed"], 42.0, ctx)?;
        if !seed_f.is_finite() || seed_f < 0.0 || seed_f.fract() != 0.0 || seed_f > u32::MAX as f64 {
            return Err(format!(
                "{ctx}: seed must be an integer in 0..={} (got {seed_f})",
                u32::MAX
            ));
        }
        let seed = seed_f as u32;
        let at = kw_vec3(kw, &["at"], Vec3::ZERO, ctx)?;

        let op_id = self.scene.next_op();
        let mut eye = generate_eye(
            &EyeSpec {
                radius,
                iris_color,
                pupil_ratio,
                seed,
            },
            op_id,
        )
        .map_err(|e| format!("{ctx}: {e}"))?;
        let iris_tex = sculta_core::Texture {
            name: "__sculta_iris.png".into(),
            mime: "image/png",
            data: Arc::from(eye.iris_png.as_slice()),
            sampler: [0; 4],
        };
        eye.eyeball.translate(at);
        eye.eyeball.assign_material(
            sculta_core::Material {
                name: format!("{name}_iris"),
                color: [1.0, 1.0, 1.0, 1.0],
                roughness: 0.22,
                base_color_tex: Some(iris_tex),
                ..sculta_core::Material::default()
            },
            None,
        );
        self.scene
            .set_part_certified(name.clone(), eye.eyeball, None)
            .map_err(|e| self.map_scene_err(ctx, e))?;
        if let Ok(arc_mesh) = self.scene.get_part(&name) {
            self.vars.insert(name.clone(), Val::Mesh(Arc::clone(arc_mesh)));
        }

        eye.cornea.translate(at);
        eye.cornea.assign_material(
            sculta_core::Material {
                name: format!("{name}_cornea"),
                color: [1.0, 1.0, 1.0, 1.0],
                transmission: 1.0,
                ior: 1.376,
                roughness: 0.01,
                ..sculta_core::Material::default()
            },
            None,
        );
        self.scene
            .set_part_certified(format!("{name}_cornea"), eye.cornea, None)
            .map_err(|e| self.map_scene_err(ctx, e))?;

        Ok(Val::Str(name))
    }

    #[inline(never)]
    fn call_garment(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let name = kw
            .get("name")
            .or_else(|| pos.first())
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("garment")
            .to_string();
        if name.is_empty() {
            return Err(format!("{ctx}: name must not be empty"));
        }
        let target_val = kw
            .get("target")
            .ok_or_else(|| format!("{ctx}: missing required keyword argument 'target'"))?;
        let target = match target_val {
            Val::Str(part_name) => Arc::clone(
                self.scene
                    .get_part(part_name)
                    .map_err(|e| format!("{ctx}: {e}"))?,
            ),
            other => self.mesh_or_union(other.clone(), ctx)?,
        };
        let kind = kw
            .get("kind")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("tunic")
            .to_string();
        let kind_lc = kind.trim().to_ascii_lowercase();
        let is_armor = kind_lc == "armor";
        let is_cloak = kind_lc == "cloak";

        let offset = kw_num(kw, &["offset"], 0.012, ctx)?;
        let thickness = kw_num(kw, &["thickness"], if is_cloak { 0.0 } else { 0.006 }, ctx)?;
        let subdiv = whole_count(kw_num(kw, &["subdiv"], 24.0, ctx)?, ctx)?;

        let color = kw
            .get("color")
            .map(|v| parse_rgb_tuple(v, ctx))
            .transpose()?
            .unwrap_or(if is_armor {
                [0.62, 0.64, 0.68]
            } else if is_cloak {
                [0.42, 0.12, 0.12]
            } else {
                [0.24, 0.30, 0.42]
            });
        let roughness = kw_num(kw, &["roughness"], if is_armor { 0.32 } else { 0.78 }, ctx)? as f32;
        let metallic = kw_num(kw, &["metallic"], if is_armor { 0.85 } else { 0.0 }, ctx)? as f32;
        let sheen_color = kw
            .get("sheen")
            .map(|v| parse_rgb_tuple(v, ctx))
            .transpose()?
            .unwrap_or(if is_armor {
                [0.0, 0.0, 0.0]
            } else {
                [0.35, 0.32, 0.30]
            });
        let double_sided = kw
            .get("double_sided")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(is_cloak);

        let op_id = self.scene.next_op();
        let mut mesh =
            sculta_core::character::generate_garment(&target, &kind, offset, thickness, subdiv, op_id)
                .map_err(|e| format!("{ctx}: {e}"))?;
        mesh.assign_material(
            sculta_core::Material {
                name: format!("{name}_mat"),
                color: [
                    color[0].clamp(0.0, 1.0),
                    color[1].clamp(0.0, 1.0),
                    color[2].clamp(0.0, 1.0),
                    1.0,
                ],
                metallic: metallic.clamp(0.0, 1.0),
                roughness: roughness.clamp(0.0, 1.0),
                sheen_color,
                sheen_roughness: 0.6,
                double_sided,
                ..sculta_core::Material::default()
            },
            None,
        );
        self.scene
            .set_part_certified(name.clone(), mesh, None)
            .map_err(|e| self.map_scene_err(ctx, e))?;
        if let Ok(arc_mesh) = self.scene.get_part(&name) {
            self.vars.insert(name.clone(), Val::Mesh(Arc::clone(arc_mesh)));
        }
        Ok(Val::Str(name))
    }

    #[inline(never)]
    fn call_constrain(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::anim::AnimConstraint;
        let node = kw
            .get("node")
            .ok_or_else(|| format!("{ctx}: missing required argument 'node'"))?
            .as_str(ctx)?
            .to_string();
        let node_exists = |s: &Scene, name: &str| {
            s.placed_nodes().any(|n| n.name == name)
                || s.lighting.lights.iter().any(|l| l.name == name)
                || (name == "camera" && s.lighting.camera.is_some())
                || s.lighting.cameras.iter().any(|c| c.name == name)
        };
        if !node_exists(self.scene, &node) {
            return Err(format!("{ctx}: unknown node '{node}'"));
        }
        let has_track = kw.contains_key("track_to");
        let has_path = kw.contains_key("follow_path");
        if has_track && has_path {
            return Err(format!("{ctx}: give track_to or follow_path, not both"));
        }
        if !has_track && !has_path {
            return Err(format!("{ctx}: give track_to or follow_path"));
        }
        if let Some(target_v) = kw.get("track_to") {
            if kw.contains_key("t0") || kw.contains_key("t1") {
                return Err(format!("{ctx}: t0/t1 only apply to follow_path"));
            }
            let target = target_v.as_str(ctx)?.to_string();
            if !node_exists(self.scene, &target) && !self.scene.rig.has_bone(&target) {
                return Err(format!("{ctx}: unknown node '{target}'"));
            }
            self.scene
                .anim
                .set_constraint(AnimConstraint::TrackTo { node: node.clone(), target });
        } else if let Some(path_v) = kw.get("follow_path") {
            let pts = path_v.as_vec3_list(ctx)?;
            if pts.len() < 2 {
                return Err(format!("{ctx}: follow_path requires at least 2 points"));
            }
            if pts.iter().any(|p| !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite()) {
                return Err(format!("{ctx}: follow_path points must be finite"));
            }
            let t0 = kw_num(kw, &["t0"], 0.0, ctx)?;
            let t1 = kw_num(kw, &["t1"], 1.0, ctx)?;
            if !t0.is_finite() || !t1.is_finite() || t0 < 0.0 || t1 <= t0 {
                return Err(format!("{ctx}: t0/t1 must be finite with 0 <= t0 < t1"));
            }
            let path = pts.into_iter().map(|p| [p.x, p.y, p.z]).collect();
            self.scene.anim.set_constraint(AnimConstraint::FollowPath {
                node: node.clone(),
                path,
                t0: t0 as f32,
                t1: t1 as f32,
            });
        }
        Ok(Val::Str(node))
    }

    #[inline(never)]
    fn call_bake_physics(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::phys::bake_spheres_to_anim;
        let nodes_val = kw
            .get("nodes")
            .ok_or_else(|| format!("{ctx}: missing required argument 'nodes'"))?;
        let nodes = match nodes_val {
            Val::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(it.as_str(ctx)?.to_string());
                }
                out
            }
            _ => return Err(format!("{ctx}: nodes must be a list of part names")),
        };
        let seconds = kw_num(kw, &["seconds"], 3.0, ctx)?;
        let fps = kw_num(kw, &["fps"], 24.0, ctx)?;
        let ground = kw_num(kw, &["ground"], 0.0, ctx)?;
        let restitution = kw_num(kw, &["restitution"], 0.4, ctx)?;
        let gravity = kw_num(kw, &["gravity"], -9.81, ctx)?;
        bake_spheres_to_anim(
            self.scene,
            &nodes,
            seconds,
            fps,
            ground,
            restitution,
            gravity,
        )
        .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Num(nodes.len() as f64))
    }

    #[inline(never)]
    fn call_pendulum(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::phys::bake_pendulum_to_anim;
        let node = kw
            .get("node")
            .ok_or_else(|| format!("{ctx}: missing required argument 'node'"))?
            .as_str(ctx)?
            .to_string();
        let pivot = kw
            .get("pivot")
            .ok_or_else(|| format!("{ctx}: missing required argument 'pivot'"))?
            .as_vec3(ctx)?;
        let seconds = kw_num(kw, &["seconds"], 4.0, ctx)?;
        let fps = kw_num(kw, &["fps"], 24.0, ctx)?;
        let swing = kw_num(kw, &["swing"], 30.0, ctx)?;
        bake_pendulum_to_anim(
            self.scene,
            &node,
            [pivot.x, pivot.y, pivot.z],
            seconds,
            fps,
            swing,
        )
        .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Str(node))
    }

    #[inline(never)]
    fn call_proc_tex(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::proc_tex::{bake_proc_tex, ProcTexSpec};
        let name = kw
            .get("name")
            .ok_or_else(|| format!("{ctx}: missing required argument 'name'"))?
            .as_str(ctx)?
            .to_string();
        let kind = kw
            .get("kind")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("fbm")
            .to_string();
        let scale = kw_num(kw, &["scale"], 4.0, ctx)?;
        let seed_f = kw_num(kw, &["seed"], 1.0, ctx)?;
        if !seed_f.is_finite()
            || seed_f < 0.0
            || seed_f.fract() != 0.0
            || seed_f > u32::MAX as f64
        {
            return Err(format!(
                "{ctx}: seed must be an integer in 0..={} (got {seed_f})",
                u32::MAX
            ));
        }
        let seed = seed_f as u32;
        let size_f = kw_num(kw, &["size"], 256.0, ctx)?;
        let size = whole_count_named(size_f, "size", ctx)?;
        let color_a = match kw.get("color_a") {
            Some(v) => v.as_rgba(ctx)?,
            None => [0.2, 0.2, 0.2, 1.0],
        };
        let color_b = match kw.get("color_b") {
            Some(v) => v.as_rgba(ctx)?,
            None => [0.7, 0.65, 0.6, 1.0],
        };
        let normal = kw
            .get("normal")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("")
            .to_string();
        let normal_strength = kw_num(kw, &["normal_strength"], 2.0, ctx)?;
        let orm = kw
            .get("orm")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("")
            .to_string();
        let roughness_lo = kw_num(kw, &["roughness_lo"], 0.4, ctx)?;
        let roughness_hi = kw_num(kw, &["roughness_hi"], 0.9, ctx)?;

        bake_proc_tex(
            self.scene,
            &ProcTexSpec {
                name: &name,
                kind: &kind,
                scale,
                seed,
                size,
                color_a,
                color_b,
                normal: &normal,
                normal_strength,
                orm: &orm,
                roughness_lo,
                roughness_hi,
            },
        )
        .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Str(name))
    }

    #[inline(never)]
    fn call_terrain(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::env::{terrain_mesh_with_paint, TerrainSpec};
        let tname = kw
            .get("name")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("hill")
            .to_string();
        if tname.is_empty() {
            return Err(format!("{ctx}: name must not be empty"));
        }
        let w_f = kw_num(kw, &["w"], 64.0, ctx)?;
        let w = whole_count_named(w_f, "w", ctx)?;
        if !(2..=256).contains(&w) {
            return Err(format!("{ctx}: w must be an integer in 2..=256 (got {w})"));
        }
        let h_f = kw_num(kw, &["h"], 64.0, ctx)?;
        let h = whole_count_named(h_f, "h", ctx)?;
        if !(2..=256).contains(&h) {
            return Err(format!("{ctx}: h must be an integer in 2..=256 (got {h})"));
        }
        let cell = kw_num(kw, &["cell"], 1.0, ctx)?;
        if !cell.is_finite() || cell <= 0.0 {
            return Err(format!("{ctx}: cell must be finite and > 0 (got {cell})"));
        }
        let height = kw_num(kw, &["height"], 10.0, ctx)?;
        if !height.is_finite() || height < 0.0 {
            return Err(format!("{ctx}: height must be finite and >= 0 (got {height})"));
        }
        let scale = kw_num(kw, &["scale"], 0.08, ctx)?;
        if !scale.is_finite() || scale <= 0.0 {
            return Err(format!("{ctx}: scale must be finite and > 0 (got {scale})"));
        }
        let seed_f = kw_num(kw, &["seed"], 1.0, ctx)?;
        if !seed_f.is_finite() || seed_f < 0.0 || seed_f.fract() != 0.0 || seed_f > u32::MAX as f64 {
            return Err(format!("{ctx}: seed must be an integer in 0..={} (got {seed_f})", u32::MAX));
        }
        let seed = seed_f as u32;
        let octaves_f = kw_num(kw, &["octaves"], 4.0, ctx)?;
        let octaves = whole_count_named(octaves_f, "octaves", ctx)?;
        if !(1..=8).contains(&octaves) {
            return Err(format!("{ctx}: octaves must be an integer in 1..=8 (got {octaves})"));
        }
        let erode_f = kw_num(kw, &["erode"], 0.0, ctx)?;
        let erode = whole_count_named(erode_f, "erode", ctx)?;
        if erode > 200_000 {
            return Err(format!("{ctx}: erode must be an integer in 0..=200000 (got {erode})"));
        }
        let base = kw_num(kw, &["base"], 1.0, ctx)?;
        if !base.is_finite() || base <= 0.0 {
            return Err(format!("{ctx}: base must be finite and > 0 (got {base})"));
        }
        let at = kw_vec3(kw, &["at"], Vec3::ZERO, ctx)?;
        if !at.x.is_finite() || !at.y.is_finite() || !at.z.is_finite() {
            return Err(format!("{ctx}: at must be finite"));
        }
        let paint = kw
            .get("paint")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(true);
        let spec = TerrainSpec {
            w,
            h,
            cell,
            height,
            scale,
            seed,
            octaves: octaves as u32,
            erode: erode as u32,
            base,
            origin: [at.x, at.y, at.z],
        };
        let mut mesh =
            terrain_mesh_with_paint(&spec, paint).map_err(|e| format!("{ctx}: {e}"))?;
        if !paint {
            mesh.assign_material(
                sculta_core::Material {
                    name: "terrain".to_string(),
                    color: [0.35, 0.5, 0.25, 1.0],
                    ..sculta_core::Material::default()
                },
                None,
            );
        }
        self.scene
            .set_part_certified(tname.clone(), mesh, None)
            .map_err(|e| self.map_scene_err(ctx, e))?;
        self.scene.env.terrains.insert(tname.clone(), spec);
        if let Ok(arc_mesh) = self.scene.get_part(&tname) {
            self.vars.insert(tname.clone(), Val::Mesh(Arc::clone(arc_mesh)));
        }
        Ok(Val::Str(tname))
    }

    #[inline(never)]
    fn call_scatter(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::env::{scatter_terrain, ScatterOpts};
        let on = kw
            .get("on")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("hill")
            .to_string();
        let spec = self
            .scene
            .env
            .terrains
            .get(&on)
            .cloned()
            .ok_or_else(|| format!("{ctx}: unknown terrain '{on}'"))?;
        let part = kw
            .get("part")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("tree")
            .to_string();
        let proto = self
            .scene
            .get_part(&part)
            .map(|arc| (**arc).clone())
            .map_err(|_| format!("{ctx}: unknown part '{part}'"))?;
        let count_f = kw_num(kw, &["count"], 50.0, ctx)?;
        let count = whole_count_named(count_f, "count", ctx)?;
        if !(1..=2000).contains(&count) {
            return Err(format!("{ctx}: count must be an integer in 1..=2000 (got {count})"));
        }
        let min_dist = kw_num(kw, &["min_dist"], 3.0, ctx)?;
        if !min_dist.is_finite() || min_dist <= 0.0 {
            return Err(format!("{ctx}: min_dist must be finite and > 0 (got {min_dist})"));
        }
        let seed_f = kw_num(kw, &["seed"], 1.0, ctx)?;
        if !seed_f.is_finite() || seed_f < 0.0 || seed_f.fract() != 0.0 || seed_f > u32::MAX as f64 {
            return Err(format!("{ctx}: seed must be an integer in 0..={} (got {seed_f})", u32::MAX));
        }
        let seed = seed_f as u32;
        let min_slope = kw_num(kw, &["min_slope"], 0.0, ctx)?;
        let max_slope = kw_num(kw, &["max_slope"], 35.0, ctx)?;
        if !min_slope.is_finite()
            || !max_slope.is_finite()
            || !(0.0..=90.0).contains(&min_slope)
            || !(0.0..=90.0).contains(&max_slope)
            || min_slope > max_slope
        {
            return Err(format!(
                "{ctx}: min_slope/max_slope must be in 0..=90 with min_slope <= max_slope"
            ));
        }
        let min_height = kw_num(kw, &["min_height"], -1e9, ctx)?;
        let max_height = kw_num(kw, &["max_height"], 1e9, ctx)?;
        if !min_height.is_finite() || !max_height.is_finite() || min_height > max_height {
            return Err(format!(
                "{ctx}: min_height/max_height must be finite with min_height <= max_height"
            ));
        }
        let group = kw
            .get("group")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("")
            .to_string();
        let opts = ScatterOpts {
            seed,
            min_dist: min_dist as f32,
            max_points: count,
            min_slope_deg: min_slope as f32,
            max_slope_deg: max_slope as f32,
            min_height: (min_height - spec.origin[2]) as f32,
            max_height: (max_height - spec.origin[2]) as f32,
        };
        let pts = scatter_terrain(&spec, &opts);
        if pts.is_empty() {
            return Err(format!("{ctx}: no points fit the slope/height limits"));
        }
        let transforms: Vec<sculta_core::instancing::Trs> = pts
            .iter()
            .map(|pt| {
                let pos = Vec3::new(
                    spec.origin[0] + f64::from(pt.pos[0]),
                    spec.origin[1] + f64::from(pt.pos[1]),
                    spec.origin[2] + f64::from(pt.pos[2]),
                );
                let rot_deg = Vec3::new(0.0, 0.0, f64::from(pt.yaw).to_degrees());
                let scale = Vec3::splat(f64::from(pt.scale));
                sculta_core::instancing::Trs::from_translation_rot_deg_scale(
                    pos, rot_deg, scale,
                )
            })
            .collect();
        let grp = if group.is_empty() { None } else { Some(group) };
        let added = self
            .scene
            .add_instances_indexed(part, proto, transforms, grp)
            .map_err(|e| self.map_scene_err(ctx, e))?;
        Ok(Val::Num(added as f64))
    }

    #[inline(never)]
    fn call_fog(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::env::FogSpec;
        let density = kw_num(kw, &["density"], 0.02, ctx)?;
        if !density.is_finite() || !(0.0..=10.0).contains(&density) {
            return Err(format!("{ctx}: density must be in 0..=10 (got {density})"));
        }
        let height_falloff = kw_num(kw, &["height_falloff"], 0.1, ctx)?;
        if !height_falloff.is_finite() || !(-5.0..=5.0).contains(&height_falloff) {
            return Err(format!(
                "{ctx}: height_falloff must be in -5..=5 (got {height_falloff})"
            ));
        }
        let color_v = kw_vec3(kw, &["color"], Vec3::new(0.7, 0.8, 0.9), ctx)?;
        let color = [color_v.x, color_v.y, color_v.z];
        if color.iter().any(|c| !c.is_finite() || !(0.0..=1.0).contains(c)) {
            return Err(format!("{ctx}: color components must be in 0..=1"));
        }
        let start = kw_num(kw, &["start"], 0.0, ctx)?;
        if !start.is_finite() || start < 0.0 {
            return Err(format!("{ctx}: start must be finite and >= 0 (got {start})"));
        }
        if density == 0.0 {
            self.scene.env.fog = None;
        } else {
            self.scene.env.fog = Some(FogSpec {
                density,
                height_falloff,
                color,
                start,
            });
        }
        Ok(Val::Str("fog".into()))
    }

    #[inline(never)]
    fn call_post(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::lighting::{PostSettings, PostTonemap};
        let mut s: PostSettings = self.scene.lighting.post.unwrap_or_default();
        if kw.contains_key("exposure") {
            let v = kw_num(kw, &["exposure"], s.exposure, ctx)?;
            if !v.is_finite() || !(0.01..=16.0).contains(&v) {
                return Err(format!("{ctx}: exposure must be in 0.01..=16 (got {v})"));
            }
            s.exposure = v;
        }
        if let Some(val) = kw.get("tonemap") {
            let tm = val.as_str(ctx)?;
            s.tonemap = match tm.to_ascii_lowercase().as_str() {
                "agx" => PostTonemap::Agx,
                "aces" => PostTonemap::Aces,
                "reinhard" => PostTonemap::Reinhard,
                "none" => PostTonemap::None,
                _ => {
                    return Err(format!(
                        "{ctx}: tonemap must be agx, aces, reinhard or none (got '{tm}')"
                    ));
                }
            };
        }
        if kw.contains_key("bloom") {
            let v = kw_num(kw, &["bloom"], s.bloom, ctx)?;
            if !v.is_finite() || !(0.0..=2.0).contains(&v) {
                return Err(format!("{ctx}: bloom must be in 0..=2 (got {v})"));
            }
            s.bloom = v;
        }
        if kw.contains_key("vignette") {
            let v = kw_num(kw, &["vignette"], s.vignette, ctx)?;
            if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                return Err(format!("{ctx}: vignette must be in 0..=1 (got {v})"));
            }
            s.vignette = v;
        }
        if kw.contains_key("grain") {
            let v = kw_num(kw, &["grain"], s.grain, ctx)?;
            if !v.is_finite() || !(0.0..=0.2).contains(&v) {
                return Err(format!("{ctx}: grain must be in 0..=0.2 (got {v})"));
            }
            s.grain = v;
        }
        if kw.contains_key("ao") {
            let v = kw_num(kw, &["ao"], s.ao, ctx)?;
            if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                return Err(format!("{ctx}: ao must be in 0..=1 (got {v})"));
            }
            s.ao = v;
        }
        if kw.contains_key("ao_radius") {
            let v = kw_num(kw, &["ao_radius"], s.ao_radius, ctx)?;
            if !v.is_finite() || !(0.01..=5.0).contains(&v) {
                return Err(format!("{ctx}: ao_radius must be in 0.01..=5 (got {v})"));
            }
            s.ao_radius = v;
        }
        self.scene.lighting.post = Some(s);
        Ok(Val::Str("post".into()))
    }

    #[inline(never)]
    fn call_anim_import(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let path_or_key = pos
            .first()
            .or_else(|| kw.get("path"))
            .ok_or_else(|| format!("{ctx}: missing animation JSON path or asset key"))?
            .as_str(ctx)?;
        let json_str = if let Some(bytes) = self.scene.assets.get(path_or_key) {
            std::str::from_utf8(bytes)
                .map_err(|e| format!("{ctx}: invalid UTF-8 in asset '{path_or_key}': {e}"))?
                .to_owned()
        } else {
            let resolved = self.resolve_fs_import_path(path_or_key, ctx)?;
            std::fs::read_to_string(&resolved)
                .map_err(|e| format!("{ctx}: cannot read '{path_or_key}': {e}"))?
        };
        let count = self
            .scene
            .anim
            .import_json(&json_str)
            .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Num(count as f64))
    }

    #[inline(never)]
    fn call_quat_key(
        &mut self,
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let node = kw
            .get("node")
            .ok_or_else(|| format!("{ctx}: missing required 'node'"))?
            .as_str(ctx)?;
        if node.trim().is_empty() {
            return Err(format!("{ctx}: 'node' must be a non-empty string"));
        }
        let t = kw
            .get("t")
            .ok_or_else(|| format!("{ctx}: missing required 't'"))?
            .as_num(ctx)?;
        if !t.is_finite() || t < 0.0 {
            return Err(format!("{ctx}: 't' must be finite and >= 0"));
        }
        let q_arg = kw.get("q");
        let rot_arg = kw.get("rot");
        let q: [f64; 4] = match (q_arg, rot_arg) {
            (Some(v), None) => match v {
                Val::List(items) if items.len() == 4 => {
                    let x = items[0].as_num(ctx)?;
                    let y = items[1].as_num(ctx)?;
                    let z = items[2].as_num(ctx)?;
                    let w = items[3].as_num(ctx)?;
                    if !x.is_finite() || !y.is_finite() || !z.is_finite() || !w.is_finite() {
                        return Err(format!("{ctx}: 'q' components must be finite"));
                    }
                    [x, y, z, w]
                }
                _ => return Err(format!("{ctx}: 'q' must be a 4-tuple (x, y, z, w)")),
            },
            (None, Some(v)) => {
                let rot_v = v.as_vec3(ctx)?;
                if !rot_v.x.is_finite() || !rot_v.y.is_finite() || !rot_v.z.is_finite() {
                    return Err(format!("{ctx}: 'rot' components must be finite"));
                }
                sculta_core::instancing::Trs::from_translation_rot_deg_scale(
                    Vec3::ZERO,
                    rot_v,
                    Vec3::splat(1.0),
                )
                .rotation
            }
            (Some(_), Some(_)) => {
                return Err(format!("{ctx}: specify either 'q' or 'rot', not both"));
            }
            (None, None) => {
                return Err(format!("{ctx}: missing required 'q' or 'rot'"));
            }
        };
        let ease = match kw.get("ease") {
            Some(v) => v.as_str(ctx)?.to_string(),
            None => "linear".to_string(),
        };
        sculta_core::anim::validate_ease(&ease).map_err(|e| format!("{ctx}: {e}"))?;
        self.scene.anim.set_quat_key_eased(node, t as f32, q, &ease);
        Ok(Val::Bool(true))
    }

    #[inline(never)]
    fn call_anim_clip(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let name = kw
            .get("name")
            .or_else(|| pos.first())
            .ok_or_else(|| format!("{ctx}: missing clip name"))?
            .as_str(ctx)?
            .to_string();
        if name.trim().is_empty() {
            return Err(format!("{ctx}: clip name must be non-empty"));
        }
        let path_or_key = kw
            .get("path")
            .ok_or_else(|| format!("{ctx}: missing required 'path'"))?
            .as_str(ctx)?;
        let json_str = if let Some(bytes) = self.scene.assets.get(path_or_key) {
            std::str::from_utf8(bytes)
                .map_err(|e| format!("{ctx}: invalid UTF-8 in asset '{path_or_key}': {e}"))?
                .to_owned()
        } else {
            let resolved = self.resolve_fs_import_path(path_or_key, ctx)?;
            std::fs::read_to_string(&resolved)
                .map_err(|e| format!("{ctx}: cannot read '{path_or_key}': {e}"))?
        };
        let mut clip_anim = sculta_core::anim::SceneAnim::default();
        clip_anim
            .import_json(&json_str)
            .map_err(|e| format!("{ctx}: {e}"))?;
        let start = match kw.get("start") {
            Some(v) => {
                let n = v.as_num(ctx)?;
                if !n.is_finite() {
                    return Err(format!("{ctx}: 'start' must be finite"));
                }
                n as f32
            }
            None => 0.0,
        };
        let duration = match kw.get("duration") {
            Some(v) => {
                let n = v.as_num(ctx)?;
                if !n.is_finite() || n < 0.0 {
                    return Err(format!("{ctx}: 'duration' must be finite and >= 0"));
                }
                n as f32
            }
            None => 0.0,
        };
        let loop_mode = match kw.get("loop_mode") {
            Some(v) => match v.as_str(ctx)?.to_ascii_lowercase().as_str() {
                "once" => sculta_core::anim::LoopMode::Once,
                "loop" => sculta_core::anim::LoopMode::Loop,
                "pingpong" => sculta_core::anim::LoopMode::PingPong,
                other => {
                    return Err(format!(
                        "{ctx}: invalid loop_mode '{other}': expected once|loop|pingpong"
                    ));
                }
            },
            None => sculta_core::anim::LoopMode::Once,
        };
        let fade_in = match kw.get("fade_in") {
            Some(v) => {
                let n = v.as_num(ctx)?;
                if !n.is_finite() || n < 0.0 {
                    return Err(format!("{ctx}: 'fade_in' must be finite and >= 0"));
                }
                n as f32
            }
            None => 0.0,
        };
        let fade_out = match kw.get("fade_out") {
            Some(v) => {
                let n = v.as_num(ctx)?;
                if !n.is_finite() || n < 0.0 {
                    return Err(format!("{ctx}: 'fade_out' must be finite and >= 0"));
                }
                n as f32
            }
            None => 0.0,
        };
        let weight = match kw.get("weight") {
            Some(v) => {
                let n = v.as_num(ctx)?;
                if !n.is_finite() || n < 0.0 {
                    return Err(format!("{ctx}: 'weight' must be finite and >= 0"));
                }
                n as f32
            }
            None => 1.0,
        };
        let rotation_overlay = match kw.get("blend") {
            Some(v) => match v.as_str(ctx)? {
                "legacy" => false,
                "overlay" => true,
                other => return Err(format!("{ctx}: unsupported blend '{other}', expected legacy|overlay")),
            },
            None => false,
        };
        if rotation_overlay {
            let effective_duration = if duration == 0.0 { clip_anim.duration() } else { duration };
            // Rotation-only, finite Once cue with an actual fade at both ends.
            // Avoid promising non-rigid scale, IK/cloth, or arbitrary scene node blending.
            if loop_mode != sculta_core::anim::LoopMode::Once
                || ![start, effective_duration, fade_in, fade_out, weight].iter().all(|x| x.is_finite())
                || start < 0.0 || effective_duration <= 0.0
                || fade_in <= 0.0 || fade_out <= 0.0
                || fade_in + fade_out > effective_duration
                || !(0.0..=1.0).contains(&weight)
                || !(start + effective_duration).is_finite()
                || !clip_anim.scalar_tracks.is_empty() || !clip_anim.parents.is_empty()
                || !clip_anim.constraints.is_empty()
                || (clip_anim.tracks.is_empty() && clip_anim.quat_tracks.is_empty())
            {
                return Err(format!("{ctx}: overlay requires finite nonnegative start, Once duration, positive non-overlapping fades, weight 0..1, and rotation-only named bone tracks"));
            }
            let mut names = std::collections::HashSet::new();
            for track in &clip_anim.tracks {
                if track.prop != sculta_core::anim::AnimProp::Rot
                    || !self.scene.rig.has_bone(&track.node)
                    || !names.insert(track.node.as_str())
                    || track.keys.is_empty()
                    || track.keys.iter().any(|k| !k.t.is_finite() || k.t < 0.0 || k.t > effective_duration)
                {
                    return Err(format!("{ctx}: invalid or unsupported overlay rotation track '{}'", track.node));
                }
            }
            for track in &clip_anim.quat_tracks {
                if !self.scene.rig.has_bone(&track.node)
                    || !names.insert(track.node.as_str())
                    || track.keys.is_empty()
                    || track.keys.iter().any(|k| !k.t.is_finite() || k.t < 0.0 || k.t > effective_duration
                        || sculta_core::anim::validate_ease(&k.ease).is_err()
                        || k.ease == "constant" || k.ease == "step")
                {
                    return Err(format!("{ctx}: invalid or unsupported overlay quaternion track '{}'", track.node));
                }
            }
        }
        self.scene.anim.add_clip(sculta_core::anim::AnimClipEntry {
            name: name.clone(),
            anim: clip_anim,
            start,
            duration,
            loop_mode,
            fade_in,
            fade_out,
            weight,
            rotation_overlay,
        });
        Ok(Val::Str(name))
    }

    fn resolve_fs_import_path(
        &self,
        path_or_key: &str,
        ctx: &str,
    ) -> Result<std::path::PathBuf, String> {
        let target = std::path::Path::new(path_or_key);
        if !self.scene.allow_fs_import {
            return Err(format!(
                "{ctx}: filesystem import disabled in sandboxed mode; upload '{path_or_key}' in request assets"
            ));
        }
        let extra_roots = self.scene.fs_import_roots();
        if self.scene.fs_import_root.is_none() && extra_roots.is_empty() {
            return Ok(target.to_owned());
        }
        let resolved_target = if target.is_relative() && !target.exists() {
            if let Some(root) = &self.scene.fs_import_root {
                let candidate = root.join(target);
                if candidate.exists() {
                    candidate
                } else if let Some(found) = extra_roots
                    .iter()
                    .map(|r| r.join(target))
                    .find(|p| p.exists())
                {
                    found
                } else {
                    candidate
                }
            } else if let Some(found) = extra_roots
                .iter()
                .map(|r| r.join(target))
                .find(|p| p.exists())
            {
                found
            } else {
                target.to_owned()
            }
        } else {
            target.to_owned()
        };
        let canon_file = std::fs::canonicalize(&resolved_target)
            .map_err(|e| format!("{ctx}: cannot resolve import path '{path_or_key}': {e}"))?;
        if let Some(root) = &self.scene.fs_import_root {
            let canon_root = std::fs::canonicalize(root).map_err(|e| {
                format!("{ctx}: invalid filesystem import root '{}': {e}", root.display())
            })?;
            if canon_file.starts_with(&canon_root) {
                return Ok(canon_file);
            }
            if extra_roots.is_empty() {
                return Err(format!(
                    "{ctx}: filesystem import path '{path_or_key}' escapes allowed directory '{}'",
                    root.display()
                ));
            }
        }
        for root in extra_roots {
            if let Ok(canon_root) = std::fs::canonicalize(root) {
                if canon_file.starts_with(&canon_root) {
                    return Ok(canon_file);
                }
            }
        }
        let list: Vec<String> = self
            .scene
            .fs_import_root
            .iter()
            .chain(extra_roots.iter())
            .map(|r| r.display().to_string())
            .collect();
        Err(format!(
            "{ctx}: filesystem import path '{path_or_key}' is outside the allowed --root folder(s): {}",
            list.join(", ")
        ))
    }

    #[inline(never)]
    fn call_parent(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let child = pos
            .first()
            .or_else(|| kw.get("child"))
            .ok_or_else(|| format!("{ctx}: missing child node name"))?
            .as_str(ctx)?;
        let parent = pos
            .get(1)
            .or_else(|| kw.get("parent"))
            .ok_or_else(|| format!("{ctx}: missing parent node name"))?
            .as_str(ctx)?;
        if child.is_empty() || parent.is_empty() {
            return Err(format!("{ctx}: child and parent names must not be empty"));
        }
        self.scene.anim.set_parent(child, parent);
        Ok(Val::Str(child.to_string()))
    }

    #[inline(never)]
    fn call_camera_named(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        use sculta_core::lighting::{CameraLens, NamedCamera};
        let cname = pos
            .first()
            .or_else(|| kw.get("name"))
            .ok_or_else(|| format!("{ctx}: missing camera name"))?
            .as_str(ctx)?
            .to_string();
        if cname.is_empty() {
            return Err(format!("{ctx}: camera name must not be empty"));
        }
        let eye = kw_vec3(kw, &["eye", "at", "pos", "position"], Vec3::new(6.0, -6.0, 4.0), ctx)?;
        let target = kw_vec3(kw, &["target", "look_at"], Vec3::new(0.0, 0.0, 0.0), ctx)?;
        if [eye.x, eye.y, eye.z, target.x, target.y, target.z].iter().any(|c| !c.is_finite()) {
            return Err(format!("{ctx}: eye/target must be finite"));
        }
        if eye.x == target.x && eye.y == target.y && eye.z == target.z {
            return Err(format!("{ctx}: target must differ from eye"));
        }
        let parse_projection = |s: &str, key: &str| -> Result<CameraLens, String> {
            match s.to_ascii_lowercase().as_str() {
                "perspective" => Ok(CameraLens::Perspective),
                "fisheye_equisolid" => Ok(CameraLens::FisheyeEquisolid),
                _ => Err(format!(
                    "{ctx}: {key} must be 'perspective' or 'fisheye_equisolid' (got '{s}')"
                )),
            }
        };
        let proj_opt = match kw.get("projection") {
            Some(v) => Some(parse_projection(v.as_str(ctx)?, "projection")?),
            None => None,
        };
        let (lens, fov_deg) = match kw.get("lens") {
            Some(Val::Num(mm)) => {
                if kw.contains_key("fov") {
                    return Err(format!("{ctx}: give fov or lens, not both"));
                }
                let mm = *mm;
                if !(mm.is_finite() && mm > 0.0) {
                    return Err(format!("{ctx}: lens (focal length, mm) must be > 0"));
                }
                let fov = (2.0 * (12.0 / mm).atan()).to_degrees();
                (proj_opt.unwrap_or(CameraLens::Perspective), fov)
            }
            Some(v) => {
                let s = v.as_str(ctx)?;
                if proj_opt.is_some() {
                    return Err(format!("{ctx}: give lens=\"...\" or projection=, not both"));
                }
                let l = parse_projection(s, "lens")?;
                let fov = kw_num(kw, &["fov"], 45.0, ctx)?;
                (l, fov)
            }
            None => (
                proj_opt.unwrap_or(CameraLens::Perspective),
                kw_num(kw, &["fov"], 45.0, ctx)?,
            ),
        };
        let max_fov = match lens {
            CameraLens::Perspective => 180.0,
            CameraLens::FisheyeEquisolid => 360.0,
        };
        if !fov_deg.is_finite() || fov_deg <= 0.0 || fov_deg >= max_fov {
            return Err(format!("{ctx}: fov must be in (0, {max_fov}) degrees"));
        }
        let near = kw_num(kw, &["near"], 0.05, ctx)?;
        if !(near.is_finite() && near > 0.0) {
            return Err(format!("{ctx}: near must be > 0"));
        }
        let far_val = kw_num(kw, &["far"], 500.0, ctx)?;
        if !(far_val.is_finite() && far_val > near) {
            return Err(format!("{ctx}: far must be greater than near"));
        }
        let fstop_val = kw_num(kw, &["fstop"], 0.0, ctx)?;
        if !fstop_val.is_finite() || fstop_val < 0.0 {
            return Err(format!("{ctx}: fstop must be finite and >= 0"));
        }
        let focus_val = kw_num(kw, &["focus", "focus_dist"], 0.0, ctx)?;
        if !focus_val.is_finite() || focus_val < 0.0 {
            return Err(format!("{ctx}: focus must be finite and >= 0"));
        }
        let shutter = kw_num(kw, &["shutter"], 0.0, ctx)?;
        if !shutter.is_finite() || shutter < 0.0 {
            return Err(format!("{ctx}: shutter must be finite and >= 0"));
        }
        self.scene.lighting.set_named_camera(NamedCamera {
            name: cname.clone(),
            eye,
            target,
            fov_deg,
            near,
            far: Some(far_val),
            lens,
            fstop: (fstop_val > 0.0).then_some(fstop_val),
            focus_dist: (focus_val > 0.0).then_some(focus_val),
            shutter,
        });
        Ok(Val::Str(cname))
    }

    #[inline(never)]
    fn call_cut(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let t = pos
            .first()
            .or_else(|| kw.get("t"))
            .ok_or_else(|| format!("{ctx}: missing cut time 't'"))?
            .as_num(ctx)?;
        if !t.is_finite() || t < 0.0 {
            return Err(format!("{ctx}: cut time 't' must be finite and >= 0"));
        }
        let cam = pos
            .get(1)
            .or_else(|| kw.get("camera"))
            .or_else(|| kw.get("name"))
            .ok_or_else(|| format!("{ctx}: missing camera name"))?
            .as_str(ctx)?;
        if cam.is_empty() {
            return Err(format!("{ctx}: camera name must not be empty"));
        }
        self.scene.lighting.add_camera_cut(t, cam);
        Ok(Val::Str(cam.to_string()))
    }

    #[inline(never)]
    fn call_shake(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        use sculta_core::anim::CameraShakeSpec;
        let camera = pos
            .first()
            .or_else(|| kw.get("camera"))
            .or_else(|| kw.get("name"))
            .ok_or_else(|| format!("{ctx}: missing camera name"))?
            .as_str(ctx)?
            .to_string();
        if camera.is_empty() {
            return Err(format!("{ctx}: camera name must not be empty"));
        }
        let preset_raw = kw
            .get("preset")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("handheld");
        let preset = match preset_raw.to_ascii_lowercase().as_str() {
            "investigation" => "investigation",
            "the_closeup" => "the_closeup",
            "handheld" => "handheld",
            "car_window" => "car_window",
            _ => {
                return Err(format!(
                    "{ctx}: preset must be investigation, the_closeup, handheld or car_window (got '{preset_raw}')"
                ));
            }
        }
        .to_string();
        let influence = kw_num(kw, &["influence"], 0.5, ctx)?;
        if !influence.is_finite() || influence < 0.0 {
            return Err(format!("{ctx}: influence must be finite and >= 0"));
        }
        let speed = kw_num(kw, &["speed"], 1.0, ctx)?;
        if !speed.is_finite() || speed < 0.0 {
            return Err(format!("{ctx}: speed must be finite and >= 0"));
        }
        self.scene.anim.camera_shakes.push(CameraShakeSpec {
            camera: camera.clone(),
            preset,
            influence,
            speed,
        });
        Ok(Val::Str(camera))
    }

    #[inline(never)]
    fn call_area_light(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        use sculta_core::lighting::AreaLight;
        let lname = match pos.first().or_else(|| kw.get("name")) {
            Some(v) => v.as_str(ctx)?.to_string(),
            None => format!("area{}", self.scene.lighting.area_lights.len() + 1),
        };
        let at = kw_vec3(kw, &["at", "pos", "position"], Vec3::new(0.0, 0.0, 5.0), ctx)?;
        let dir = match kw.get("target") {
            Some(t) => {
                let t = t.as_vec3(ctx)?;
                Vec3::new(t.x - at.x, t.y - at.y, t.z - at.z)
            }
            None => kw_vec3(kw, &["dir", "direction"], Vec3::new(0.0, 0.0, -1.0), ctx)?,
        };
        if [at.x, at.y, at.z, dir.x, dir.y, dir.z].iter().any(|c| !c.is_finite()) {
            return Err(format!("{ctx}: at/dir/target must be finite"));
        }
        if dir.x == 0.0 && dir.y == 0.0 && dir.z == 0.0 {
            return Err(format!("{ctx}: dir must not be (0, 0, 0)"));
        }
        let kelvin = kw_num(kw, &["kelvin"], 0.0, ctx)?;
        if !kelvin.is_finite() || kelvin < 0.0 {
            return Err(format!("{ctx}: kelvin must be finite and >= 0"));
        }
        let color = if kelvin > 0.0 {
            kelvin_to_linear_rgb(kelvin)
        } else {
            match kw.get("color") {
                Some(v) => {
                    let c = v.as_rgba(ctx)?;
                    [f64::from(c[0]), f64::from(c[1]), f64::from(c[2])]
                }
                None => [1.0, 1.0, 1.0],
            }
        };
        if color.iter().any(|c| !c.is_finite() || *c < 0.0) {
            return Err(format!("{ctx}: color components must be finite and >= 0"));
        }
        let intensity = kw_num(kw, &["intensity", "power", "strength"], 100.0, ctx)?;
        if !intensity.is_finite() || intensity < 0.0 {
            return Err(format!("{ctx}: intensity must be finite and >= 0"));
        }
        let radius = kw_num(kw, &["radius"], 1.0, ctx)?;
        if !radius.is_finite() || radius <= 0.0 {
            return Err(format!("{ctx}: radius must be finite and > 0"));
        }
        let spread_deg = kw_num(kw, &["spread"], 120.0, ctx)?;
        if !spread_deg.is_finite() || !(spread_deg > 0.0 && spread_deg <= 180.0) {
            return Err(format!("{ctx}: spread must be in (0, 180] degrees"));
        }
        let visible_camera = kw
            .get("visible")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        self.scene.lighting.set_area_light(AreaLight {
            name: lname.clone(),
            at,
            dir,
            color,
            intensity,
            radius,
            spread_deg,
            visible_camera,
        });
        Ok(Val::Str(lname))
    }

    #[inline(never)]
    fn call_hdri(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        use sculta_core::lighting::HdriSettings;
        let path = pos
            .first()
            .or_else(|| kw.get("path"))
            .or_else(|| kw.get("file"))
            .ok_or_else(|| format!("{ctx}: missing HDRI path"))?
            .as_str(ctx)?
            .to_string();
        if path.is_empty() {
            return Err(format!("{ctx}: HDRI path must not be empty"));
        }
        let light_strength = kw_num(kw, &["light"], 1.0, ctx)?;
        if !light_strength.is_finite() || light_strength < 0.0 {
            return Err(format!("{ctx}: light must be finite and >= 0"));
        }
        let camera_strength = kw_num(kw, &["camera"], 1.0, ctx)?;
        if !camera_strength.is_finite() || camera_strength < 0.0 {
            return Err(format!("{ctx}: camera must be finite and >= 0"));
        }
        let rotation_deg = kw_num(kw, &["rot"], 0.0, ctx)?;
        if !rotation_deg.is_finite() {
            return Err(format!("{ctx}: rot must be finite"));
        }
        self.scene.lighting.hdri = Some(HdriSettings {
            path: path.clone(),
            light_strength,
            camera_strength,
            rotation_deg,
        });
        Ok(Val::Str(path))
    }

    #[inline(never)]
    fn call_cinema_post(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::lighting::{CinemaLook, CinemaPost};
        let mut s = self.scene.lighting.cinema_post.unwrap_or(CinemaPost {
            glare_streaks: 0.0,
            glare_threshold: 1.2,
            glare_length: 32,
            lens_distortion: 0.0,
            dispersion: 0.0,
            lens_fit: true,
            lift: [0.0, 0.0, 0.0],
            gamma: [1.0, 1.0, 1.0],
            gain: [1.0, 1.0, 1.0],
            saturation: 1.0,
            mist_start: 0.0,
            mist_depth: 0.0,
            mist_color: [0.7, 0.8, 0.9],
            mist_quadratic: true,
            look: CinemaLook::Default,
        });
        if kw.contains_key("glare") {
            let v = kw_num(kw, &["glare"], s.glare_streaks, ctx)?;
            if !v.is_finite() || v < 0.0 {
                return Err(format!("{ctx}: glare must be finite and >= 0 (got {v})"));
            }
            s.glare_streaks = v;
        }
        if kw.contains_key("glare_threshold") {
            let v = kw_num(kw, &["glare_threshold"], s.glare_threshold, ctx)?;
            if !v.is_finite() || v < 0.0 {
                return Err(format!("{ctx}: glare_threshold must be finite and >= 0 (got {v})"));
            }
            s.glare_threshold = v;
        }
        if kw.contains_key("glare_length") {
            let v = kw_num(kw, &["glare_length"], s.glare_length as f64, ctx)?;
            if !v.is_finite() || v < 0.0 {
                return Err(format!("{ctx}: glare_length must be finite and >= 0 (got {v})"));
            }
            s.glare_length = v.round() as usize;
        }
        if kw.contains_key("distortion") {
            let v = kw_num(kw, &["distortion"], s.lens_distortion, ctx)?;
            if !v.is_finite() {
                return Err(format!("{ctx}: distortion must be finite (got {v})"));
            }
            s.lens_distortion = v;
        }
        if kw.contains_key("dispersion") {
            let v = kw_num(kw, &["dispersion"], s.dispersion, ctx)?;
            if !v.is_finite() || v < 0.0 {
                return Err(format!("{ctx}: dispersion must be finite and >= 0 (got {v})"));
            }
            s.dispersion = v;
        }
        if let Some(val) = kw.get("fit") {
            s.lens_fit = val.as_bool(ctx)?;
        }
        if let Some(val) = kw.get("lift") {
            let v = val.as_vec3(ctx)?;
            if ![v.x, v.y, v.z].iter().all(|c| c.is_finite()) {
                return Err(format!("{ctx}: lift components must be finite"));
            }
            s.lift = [v.x, v.y, v.z];
        }
        if let Some(val) = kw.get("gamma") {
            let v = val.as_vec3(ctx)?;
            if ![v.x, v.y, v.z].iter().all(|c| c.is_finite() && *c > 0.0) {
                return Err(format!("{ctx}: gamma components must be finite and > 0"));
            }
            s.gamma = [v.x, v.y, v.z];
        }
        if let Some(val) = kw.get("gain") {
            let v = val.as_vec3(ctx)?;
            if ![v.x, v.y, v.z].iter().all(|c| c.is_finite() && *c >= 0.0) {
                return Err(format!("{ctx}: gain components must be finite and >= 0"));
            }
            s.gain = [v.x, v.y, v.z];
        }
        if kw.contains_key("sat") {
            let v = kw_num(kw, &["sat"], s.saturation, ctx)?;
            if !v.is_finite() || v < 0.0 {
                return Err(format!("{ctx}: sat must be finite and >= 0 (got {v})"));
            }
            s.saturation = v;
        }
        if kw.contains_key("mist_start") {
            let v = kw_num(kw, &["mist_start"], s.mist_start, ctx)?;
            if !v.is_finite() || v < 0.0 {
                return Err(format!("{ctx}: mist_start must be finite and >= 0 (got {v})"));
            }
            s.mist_start = v;
        }
        if kw.contains_key("mist_depth") {
            let v = kw_num(kw, &["mist_depth"], s.mist_depth, ctx)?;
            if !v.is_finite() || v < 0.0 {
                return Err(format!("{ctx}: mist_depth must be finite and >= 0 (got {v})"));
            }
            s.mist_depth = v;
        }
        if let Some(val) = kw.get("mist_color") {
            let v = val.as_vec3(ctx)?;
            if ![v.x, v.y, v.z].iter().all(|c| c.is_finite() && *c >= 0.0) {
                return Err(format!("{ctx}: mist_color components must be finite and >= 0"));
            }
            s.mist_color = [v.x, v.y, v.z];
        }
        if let Some(val) = kw.get("mist_quadratic") {
            s.mist_quadratic = val.as_bool(ctx)?;
        }
        if let Some(val) = kw.get("look") {
            let lk = val.as_str(ctx)?;
            s.look = match lk.to_ascii_lowercase().as_str() {
                "default" => CinemaLook::Default,
                "filmic_hc" => CinemaLook::FilmicHighContrast,
                "agx_hc" => CinemaLook::AgxHighContrast,
                _ => {
                    return Err(format!(
                        "{ctx}: look must be default, filmic_hc or agx_hc (got '{lk}')"
                    ));
                }
            };
        }
        self.scene.lighting.cinema_post = Some(s);
        Ok(Val::Str("cinema_post".into()))
    }

    #[inline(never)]
    fn call_toon(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        if kw.contains_key("spec") && kw.contains_key("spec_thresh") {
            return Err(format!("{ctx}: give spec or spec_thresh, not both"));
        }
        let mut s = self.scene.lighting.toon.unwrap_or_default();
        if kw.contains_key("bands") {
            let v = kw_num(kw, &["bands"], s.bands as f64, ctx)?;
            s.bands = u32::try_from(whole_count(v, ctx)?)
                .map_err(|_| format!("{ctx}: bands out of range"))?;
        }
        if kw.contains_key("softness") {
            s.softness = kw_num(kw, &["softness"], s.softness, ctx)?;
        }
        if let Some(val) = kw.get("shadow") {
            let v = val.as_vec3(ctx)?;
            s.shadow = [v.x, v.y, v.z];
        }
        if kw.contains_key("rim") {
            s.rim = kw_num(kw, &["rim"], s.rim, ctx)?;
        }
        if kw.contains_key("spec") || kw.contains_key("spec_thresh") {
            s.spec = kw_num(kw, &["spec", "spec_thresh"], s.spec, ctx)?;
        }
        s.validate().map_err(|e| format!("{ctx}: {e}"))?;
        self.scene.lighting.toon = Some(s);
        Ok(Val::Str("toon".into()))
    }

    #[inline(never)]
    fn call_outline(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        if kw.contains_key("width_px") && kw.contains_key("width") {
            return Err(format!("{ctx}: give width_px or width, not both"));
        }
        let mut s = self.scene.lighting.outline.unwrap_or_default();
        if kw.contains_key("width_px") || kw.contains_key("width") {
            s.width_px = kw_num(kw, &["width_px", "width"], s.width_px, ctx)?;
        }
        if kw.contains_key("depth_thresh") {
            s.depth_thresh = kw_num(kw, &["depth_thresh"], s.depth_thresh, ctx)?;
        }
        if kw.contains_key("normal_thresh") {
            s.normal_thresh = kw_num(kw, &["normal_thresh"], s.normal_thresh, ctx)?;
        }
        if let Some(val) = kw.get("id_edges") {
            s.id_edges = val.as_bool(ctx)?;
        }
        if let Some(val) = kw.get("color") {
            s.color = match val {
                Val::Str(st) if st.eq_ignore_ascii_case("auto") => None,
                _ => {
                    let v = val.as_vec3(ctx)?;
                    Some([v.x, v.y, v.z])
                }
            };
        }
        if kw.contains_key("darken_albedo") {
            s.darken_albedo = kw_num(kw, &["darken_albedo"], s.darken_albedo, ctx)?;
        }
        s.validate().map_err(|e| format!("{ctx}: {e}"))?;
        self.scene.lighting.outline = Some(s);
        Ok(Val::Str("outline".into()))
    }

    fn update_stylize(
        &mut self,
        ctx: &str,
        f: impl FnOnce(&mut sculta_core::lighting::StylizeSpec) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut s = self.scene.lighting.stylize.clone().unwrap_or_default();
        f(&mut s)?;
        s.validate().map_err(|e| format!("{ctx}: {e}"))?;
        self.scene.lighting.stylize = Some(s);
        Ok(())
    }

    #[inline(never)]
    fn call_pixelate(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        self.update_stylize(ctx, |s| {
            let (def_scale, def_dither) = s.pixelate.unwrap_or((4, 0.08));
            let scale_v = kw_num(kw, &["scale"], def_scale as f64, ctx)?;
            let scale = u32::try_from(whole_count(scale_v, ctx)?)
                .map_err(|_| format!("{ctx}: scale out of range"))?;
            let dither = kw_num(kw, &["dither"], def_dither, ctx)?;
            s.pixelate = Some((scale, dither));
            Ok(())
        })?;
        Ok(Val::Str("pixelate".into()))
    }

    #[inline(never)]
    fn call_palette(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let val = pos
            .first()
            .or_else(|| kw.get("colors"))
            .ok_or_else(|| format!("{ctx}: missing required argument 'colors'"))?;
        let items = match val {
            Val::List(items) => items,
            _ => return Err(format!("{ctx}: colors must be a list of (r, g, b) tuples")),
        };
        let mut colors = Vec::with_capacity(items.len());
        for item in items {
            let v = item.as_vec3(ctx)?;
            colors.push([v.x, v.y, v.z]);
        }
        self.update_stylize(ctx, |s| {
            s.palette = colors;
            Ok(())
        })?;
        Ok(Val::Str("palette".into()))
    }

    #[inline(never)]
    fn call_posterize(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        self.update_stylize(ctx, |s| {
            let def = if s.posterize_levels != 0 {
                s.posterize_levels as f64
            } else {
                6.0
            };
            let levels_v = match pos.first().or_else(|| kw.get("levels")) {
                Some(v) => v.as_num(ctx)?,
                None => def,
            };
            s.posterize_levels = u32::try_from(whole_count(levels_v, ctx)?)
                .map_err(|_| format!("{ctx}: levels out of range"))?;
            Ok(())
        })?;
        Ok(Val::Str("posterize".into()))
    }

    #[inline(never)]
    fn call_halftone(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        self.update_stylize(ctx, |s| {
            let (def_freq, def_cmyk) = s.halftone.unwrap_or((6.0, true));
            let freq = kw_num(kw, &["freq"], def_freq, ctx)?;
            let cmyk = match kw.get("cmyk") {
                Some(v) => v.as_bool(ctx)?,
                None => def_cmyk,
            };
            s.halftone = Some((freq, cmyk));
            Ok(())
        })?;
        Ok(Val::Str("halftone".into()))
    }

    #[inline(never)]
    fn call_kuwahara(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        self.update_stylize(ctx, |s| {
            let def = if s.kuwahara_radius != 0 {
                s.kuwahara_radius as f64
            } else {
                3.0
            };
            let rad_v = match pos.first().or_else(|| kw.get("radius")) {
                Some(v) => v.as_num(ctx)?,
                None => def,
            };
            s.kuwahara_radius = u32::try_from(whole_count(rad_v, ctx)?)
                .map_err(|_| format!("{ctx}: radius out of range"))?;
            Ok(())
        })?;
        Ok(Val::Str("kuwahara".into()))
    }

    #[inline(never)]
    fn call_lut(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let path = pos
            .first()
            .or_else(|| kw.get("path"))
            .ok_or_else(|| format!("{ctx}: missing required argument 'path'"))?
            .as_str(ctx)?
            .to_string();
        self.update_stylize(ctx, |s| {
            s.lut_path = Some(path);
            Ok(())
        })?;
        Ok(Val::Str("lut".into()))
    }

    #[inline(never)]
    fn call_tilt_shift(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        self.update_stylize(ctx, |s| {
            let (def_band, def_blur, def_sat) = s.tilt_shift.unwrap_or((0.15, 6.0, 1.15));
            let band = kw_num(kw, &["band"], def_band, ctx)?;
            let blur_px = kw_num(kw, &["blur_px"], def_blur, ctx)?;
            let sat = kw_num(kw, &["sat"], def_sat, ctx)?;
            s.tilt_shift = Some((band, blur_px, sat));
            Ok(())
        })?;
        Ok(Val::Str("tilt_shift".into()))
    }

    #[inline(never)]
    fn call_step_anim(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        self.update_stylize(ctx, |s| {
            let def = s.step_anim_fps.unwrap_or(12.0);
            let fps = match pos.first().or_else(|| kw.get("fps")) {
                Some(v) => v.as_num(ctx)?,
                None => def,
            };
            s.step_anim_fps = Some(fps);
            Ok(())
        })?;
        Ok(Val::Str("step_anim".into()))
    }

    #[inline(never)]
    fn call_snap(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let part = pos
            .first()
            .or_else(|| kw.get("part"))
            .ok_or_else(|| format!("{ctx}: missing required argument 'part'"))?
            .as_str(ctx)?
            .to_string();
        let to = pos
            .get(1)
            .or_else(|| kw.get("to"))
            .or_else(|| kw.get("target"))
            .ok_or_else(|| format!("{ctx}: missing required argument 'to'"))?
            .as_str(ctx)?
            .to_string();
        let dir = match kw.get("dir") {
            None => sculta_core::math::Vec3::new(0.0, 0.0, -1.0),
            Some(Val::Str(s)) => match s.trim().to_ascii_lowercase().as_str() {
                "-z" => sculta_core::math::Vec3::new(0.0, 0.0, -1.0),
                "z" | "+z" => sculta_core::math::Vec3::new(0.0, 0.0, 1.0),
                "-x" => sculta_core::math::Vec3::new(-1.0, 0.0, 0.0),
                "x" | "+x" => sculta_core::math::Vec3::new(1.0, 0.0, 0.0),
                "-y" => sculta_core::math::Vec3::new(0.0, -1.0, 0.0),
                "y" | "+y" => sculta_core::math::Vec3::new(0.0, 1.0, 0.0),
                other => {
                    return Err(format!(
                        "{ctx}: dir must be a direction string (-z/+z/-x/+x/-y/+y) or (x, y, z) vector, got '{other}'"
                    ));
                }
            },
            Some(v) => v.as_vec3(ctx)?,
        };
        let part_node = self
            .scene
            .placed_nodes()
            .find(|n| n.name == part)
            .ok_or_else(|| format!("{ctx}: unknown part '{part}'"))?;
        let target_node = self
            .scene
            .placed_nodes()
            .find(|n| n.name == to)
            .ok_or_else(|| format!("{ctx}: unknown target part '{to}'"))?;
        let part_mesh = part_node.world_mesh();
        let target_mesh = target_node.world_mesh();
        let offset = sculta_core::spatial::snap_part_offset(&part_mesh, &target_mesh, dir)
            .map_err(|e| format!("{ctx}: {e}"))?;
        self.scene
            .translate_placed(&part, offset)
            .map_err(|e| format!("{ctx}: {e}"))?;
        self.vars.remove(&part);
        Ok(Val::Str(format!("snap:{part}")))
    }

    #[inline(never)]
    fn call_mocap(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let path_or_key = pos
            .first()
            .or_else(|| kw.get("path"))
            .ok_or_else(|| format!("{ctx}: missing BVH path or asset key"))?
            .as_str(ctx)?;
        let bvh_text = if let Some(bytes) = self.scene.assets.get(path_or_key) {
            std::str::from_utf8(bytes)
                .map_err(|e| format!("{ctx}: invalid UTF-8 in asset '{path_or_key}': {e}"))?
                .to_owned()
        } else {
            let resolved = self.resolve_fs_import_path(path_or_key, ctx)?;
            std::fs::read_to_string(&resolved)
                .map_err(|e| format!("{ctx}: cannot read '{path_or_key}': {e}"))?
        };
        let bvh_map = match kw.get("map") {
            None => sculta_core::rig::BvhMap::Auto,
            Some(v) => match v.as_str(ctx)?.trim().to_ascii_lowercase().as_str() {
                "auto" => sculta_core::rig::BvhMap::Auto,
                "cmu" => sculta_core::rig::BvhMap::Cmu,
                "mixamo" => sculta_core::rig::BvhMap::Mixamo,
                "smpl" => sculta_core::rig::BvhMap::Smpl,
                "raw" => sculta_core::rig::BvhMap::Raw,
                other => {
                    return Err(format!(
                        "{ctx}: map must be \"auto\", \"cmu\", \"mixamo\", \"smpl\", or \"raw\" (got '{other}')"
                    ));
                }
            },
        };
        let yup = match kw.get("yup") {
            None => true,
            Some(v) => v.as_bool(ctx)?,
        };
        let scale = match kw.get("scale") {
            None => None,
            Some(Val::Str(s)) if s.trim().eq_ignore_ascii_case("auto") => None,
            Some(v) => {
                let n = v.as_num(ctx)?;
                if !n.is_finite() || n <= 0.0 {
                    return Err(format!(
                        "{ctx}: scale must be \"auto\" or a finite number > 0 (got {n})"
                    ));
                }
                Some(n)
            }
        };
        let frames = sculta_core::rig::import_bvh_mocap(self.scene, &bvh_text, bvh_map, yup, scale)
            .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Num(frames as f64))
    }

    #[inline(never)]
    fn call_qa(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let part_filter = pos
            .first()
            .or_else(|| kw.get("part"))
            .map(|v| v.as_str(ctx).map(str::to_owned))
            .transpose()?;
        let ground = kw_num(kw, &["ground"], 0.0, ctx)?;
        let overlaps = kw
            .get("overlaps")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(true);
        let as_json = kw
            .get("json")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        let rep = sculta_core::qa::run_qa(self.scene, part_filter.as_deref(), ground, overlaps)
            .map_err(|e| format!("{ctx}: {e}"))?;
        let text = if as_json {
            rep.to_json_string()
        } else {
            rep.summary()
        };
        self.scene.push_note(text.clone());
        Ok(Val::Str(text))
    }

    #[inline(never)]
    fn call_autorig(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        use sculta_core::rig::{autorig_part, AutoRigTemplate, SkinMode, WeightMethod};

        let part = pos
            .first()
            .or_else(|| kw.get("part"))
            .ok_or_else(|| format!("{ctx}: missing required argument 'part'"))?
            .as_str(ctx)?
            .to_string();
        let tmpl = match pos.get(1).or_else(|| kw.get("template")) {
            None => AutoRigTemplate::Humanoid,
            Some(v) => match v.as_str(ctx)?.to_ascii_lowercase().as_str() {
                "humanoid" => AutoRigTemplate::Humanoid,
                "quadruped" => AutoRigTemplate::Quadruped,
                other => {
                    return Err(format!(
                        "{ctx}: template must be \"humanoid\" or \"quadruped\" (got '{other}')"
                    ));
                }
            },
        };
        let skin_mode = match kw.get("skinning") {
            None => SkinMode::Dqs,
            Some(v) => match v.as_str(ctx)?.to_ascii_lowercase().as_str() {
                "lbs" => SkinMode::Lbs,
                "dqs" => SkinMode::Dqs,
                _ => return Err(format!("{ctx}: skinning must be \"lbs\" or \"dqs\"")),
            },
        };
        let weight_method = match kw.get("method") {
            None => WeightMethod::Geodesic,
            Some(v) => match v.as_str(ctx)?.to_ascii_lowercase().as_str() {
                "distance" => WeightMethod::Distance,
                "geodesic" => WeightMethod::Geodesic,
                _ => return Err(format!("{ctx}: method must be \"distance\" or \"geodesic\"")),
            },
        };
        let smooth_v = kw_num(kw, &["smooth"], 2.0, ctx)?;
        let smooth = u32::try_from(whole_count(smooth_v, ctx)?)
            .map_err(|_| format!("{ctx}: smooth out of range"))?;
        let res_v = kw_num(kw, &["res"], 64.0, ctx)?;
        let res = u32::try_from(whole_count(res_v, ctx)?)
            .map_err(|_| format!("{ctx}: res out of range"))?;

        let count = autorig_part(
            self.scene,
            &part,
            tmpl,
            skin_mode,
            weight_method,
            smooth,
            res,
        )
        .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Str(format!("autorig:{part}:{count}")))
    }

    #[inline(never)]
    fn call_water(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::primitives::make_box;
        let wname = kw
            .get("name")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("water")
            .to_string();
        if wname.is_empty() {
            return Err(format!("{ctx}: name must not be empty"));
        }
        let level = kw_num(kw, &["level"], 0.0, ctx)?;
        if !level.is_finite() {
            return Err(format!("{ctx}: level must be finite (got {level})"));
        }
        let size = kw_num(kw, &["size"], 200.0, ctx)?;
        if !size.is_finite() || !(1.0..=100_000.0).contains(&size) {
            return Err(format!("{ctx}: size must be in 1..=100000 (got {size})"));
        }
        let (ax, ay) = match kw.get("at") {
            Some(v) => v.as_vec2(ctx)?,
            None => (0.0, 0.0),
        };
        if !ax.is_finite() || !ay.is_finite() {
            return Err(format!("{ctx}: at must be finite"));
        }
        let color_v = kw_vec3(kw, &["color"], Vec3::new(0.05, 0.25, 0.35), ctx)?;
        let color = [color_v.x, color_v.y, color_v.z];
        if color.iter().any(|c| !c.is_finite() || !(0.0..=1.0).contains(c)) {
            return Err(format!("{ctx}: color components must be in 0..=1"));
        }
        let opacity = kw_num(kw, &["opacity"], 0.8, ctx)?;
        if !opacity.is_finite() || !(0.0..=1.0).contains(&opacity) {
            return Err(format!("{ctx}: opacity must be in 0..=1 (got {opacity})"));
        }
        let roughness = kw_num(kw, &["roughness"], 0.05, ctx)?;
        if !roughness.is_finite() || !(0.0..=1.0).contains(&roughness) {
            return Err(format!("{ctx}: roughness must be in 0..=1 (got {roughness})"));
        }
        let amplitude = kw_num(kw, &["amplitude"], 0.0, ctx)?;
        let wavelength = kw_num(kw, &["wavelength"], 2.2, ctx)?;
        let steepness = kw_num(kw, &["steepness"], 0.35, ctx)?;
        let time = kw_num(kw, &["time"], 0.0, ctx)?;
        let subdiv_f = kw_num(kw, &["subdiv"], 32.0, ctx)?;
        let subdiv = whole_count_named(subdiv_f, "subdiv", ctx)?;
        let depth = kw_num(kw, &["depth"], 0.5, ctx)?;
        let seed_f = kw_num(kw, &["seed"], 1.0, ctx)?;
        if !seed_f.is_finite() || seed_f < 0.0 || seed_f.fract() != 0.0 || seed_f > u32::MAX as f64 {
            return Err(format!("{ctx}: seed must be an integer in 0..={} (got {seed_f})", u32::MAX));
        }
        let transmission = kw_num(kw, &["transmission"], 0.6, ctx)?;
        let mut mesh = if amplitude > 0.0 {
            let mut m = sculta_core::env::water_mesh(
                &sculta_core::env::water::WaterSpec {
                    size: size as f32,
                    subdiv,
                    level: level as f32,
                    amplitude: amplitude as f32,
                    wavelength: wavelength as f32,
                    steepness: steepness as f32,
                    time: time as f32,
                    depth: depth as f32,
                    seed: seed_f as u32,
                },
                1,
            );
            m.translate(Vec3::new(ax, ay, 0.0));
            m.smooth_angle_deg = Some(60.0);
            m
        } else {
            let mut m = make_box(size, size, 0.2, 1);
            m.translate(Vec3::new(ax, ay, level - 0.1));
            m
        };
        mesh.assign_material(
            sculta_core::Material {
                name: "water".to_string(),
                color: [
                    color[0] as f32,
                    color[1] as f32,
                    color[2] as f32,
                    opacity as f32,
                ],
                metallic: 0.0,
                roughness: roughness as f32,
                transmission: (transmission as f32).clamp(0.0, 1.0),
                ior: 1.33,
                double_sided: false,
                translucency: 0.0,
                sss: 0.0,
                anisotropy: 0.0,
                absorption: [0.0; 3],
                ..sculta_core::Material::default()
            },
            None,
        );
        self.scene
            .set_part_certified(wname.clone(), mesh, None)
            .map_err(|e| self.map_scene_err(ctx, e))?;
        if let Ok(arc_mesh) = self.scene.get_part(&wname) {
            self.vars.insert(wname.clone(), Val::Mesh(Arc::clone(arc_mesh)));
        }
        Ok(Val::Str(wname))
    }

    #[inline(never)]
    fn building_bucket_material(tag: &str) -> sculta_core::Material {
        match tag {
            "wall" => sculta_core::Material {
                name: "wall".to_string(),
                color: [0.78, 0.74, 0.68, 1.0],
                roughness: 0.88,
                ..sculta_core::Material::default()
            },
            "trim" => sculta_core::Material {
                name: "trim".to_string(),
                color: [0.86, 0.84, 0.80, 1.0],
                roughness: 0.78,
                ..sculta_core::Material::default()
            },
            "window" => sculta_core::Material {
                name: "window".to_string(),
                color: [0.12, 0.18, 0.24, 1.0],
                roughness: 0.06,
                metallic: 0.1,
                transmission: 0.35,
                ..sculta_core::Material::default()
            },
            "window_lit" => sculta_core::Material {
                name: "window_lit".to_string(),
                color: [1.0, 0.88, 0.65, 1.0],
                emissive: [1.0, 0.88, 0.65],
                emissive_strength: 3.5,
                roughness: 0.25,
                ..sculta_core::Material::default()
            },
            "roof" => sculta_core::Material {
                name: "roof".to_string(),
                color: [0.28, 0.29, 0.32, 1.0],
                roughness: 0.82,
                ..sculta_core::Material::default()
            },
            "door" => sculta_core::Material {
                name: "door".to_string(),
                color: [0.32, 0.19, 0.11, 1.0],
                roughness: 0.68,
                ..sculta_core::Material::default()
            },
            other => sculta_core::Material {
                name: other.to_string(),
                color: [0.72, 0.70, 0.66, 1.0],
                roughness: 0.85,
                ..sculta_core::Material::default()
            },
        }
    }

    fn parse_roof_style(s: &str, ctx: &str) -> Result<sculta_core::env::RoofStyle, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "parapet" => Ok(sculta_core::env::RoofStyle::Parapet),
            "gable" => Ok(sculta_core::env::RoofStyle::Gable),
            "stepped" => Ok(sculta_core::env::RoofStyle::Stepped),
            other => Err(format!(
                "{ctx}: unknown roof style '{other}' (expected 'parapet', 'gable', or 'stepped')"
            )),
        }
    }

    fn building_box_archetype_meshes(
        spec: &sculta_core::env::BuildingSpec,
    ) -> Vec<(&'static str, PolyMesh)> {
        use sculta_core::env::{generate_building, BoxKind};
        use sculta_core::primitives::make_box;
        let boxes = generate_building(spec);
        let kinds = [
            (BoxKind::Wall, "wall"),
            (BoxKind::Floor, "floor"),
            (BoxKind::Roof, "roof"),
            (BoxKind::Window, "window"),
            (BoxKind::Door, "door"),
        ];
        let mut out = Vec::new();
        for (kind, tag) in kinds {
            let mut acc = PolyMesh::new();
            let mut count = 0usize;
            for b in boxes.iter().filter(|b| b.kind == kind) {
                let raw_sx = f64::from(b.max[0] - b.min[0]);
                let raw_sy = f64::from(b.max[1] - b.min[1]);
                let raw_sz = f64::from(b.max[2] - b.min[2]);
                let inset = 1e-4;
                let sx = if raw_sx > 4.0 * inset { raw_sx - 2.0 * inset } else { raw_sx };
                let sy = if raw_sy > 4.0 * inset { raw_sy - 2.0 * inset } else { raw_sy };
                let sz = if raw_sz > 4.0 * inset { raw_sz - 2.0 * inset } else { raw_sz };
                let cx = 0.5 * f64::from(b.min[0] + b.max[0]);
                let cy = 0.5 * f64::from(b.min[1] + b.max[1]);
                let cz = 0.5 * f64::from(b.min[2] + b.max[2]);
                let mut bm = make_box(sx, sy, sz, 1);
                bm.translate(Vec3::new(cx, cy, cz));
                acc.append_mesh(&bm);
                count += 1;
            }
            if count > 0 {
                acc.placement_count = count;
                out.push((tag, acc));
            }
        }
        out
    }

    #[inline(never)]
    fn call_building(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::env::{BuildingSpec, DetailedBuildingOpts};
        let bname = kw
            .get("name")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("b1")
            .to_string();
        if bname.is_empty() {
            return Err(format!("{ctx}: name must not be empty"));
        }
        let width = kw_num(kw, &["width"], 10.0, ctx)?;
        if !width.is_finite() || width <= 0.0 {
            return Err(format!("{ctx}: width must be finite and > 0 (got {width})"));
        }
        let depth = kw_num(kw, &["depth"], 10.0, ctx)?;
        if !depth.is_finite() || depth <= 0.0 {
            return Err(format!("{ctx}: depth must be finite and > 0 (got {depth})"));
        }
        let floors_f = kw_num(kw, &["floors"], 5.0, ctx)?;
        let floors = whole_count_named(floors_f, "floors", ctx)?;
        if !(1..=60).contains(&floors) {
            return Err(format!("{ctx}: floors must be an integer in 1..=60 (got {floors})"));
        }
        let floor_height = kw_num(kw, &["floor_height"], 3.0, ctx)?;
        if !floor_height.is_finite() || floor_height <= 0.0 {
            return Err(format!(
                "{ctx}: floor_height must be finite and > 0 (got {floor_height})"
            ));
        }
        let cols_f = kw_num(kw, &["cols"], 4.0, ctx)?;
        let cols = whole_count_named(cols_f, "cols", ctx)?;
        if !(1..=40).contains(&cols) {
            return Err(format!("{ctx}: cols must be an integer in 1..=40 (got {cols})"));
        }
        let door = kw
            .get("door")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(true);
        let at = kw_vec3(kw, &["at"], Vec3::ZERO, ctx)?;
        if !at.x.is_finite() || !at.y.is_finite() || !at.z.is_finite() {
            return Err(format!("{ctx}: at must be finite"));
        }
        let seed_f = kw_num(kw, &["seed"], 1.0, ctx)?;
        if !seed_f.is_finite() || seed_f < 0.0 || seed_f.fract() != 0.0 || seed_f > u32::MAX as f64 {
            return Err(format!("{ctx}: seed must be an integer in 0..={} (got {seed_f})", u32::MAX));
        }
        let spec = BuildingSpec {
            width: width as f32,
            depth: depth as f32,
            floors: floors as u32,
            floor_height: floor_height as f32,
            window_cols: cols as u32,
            window_w: 1.2,
            window_h: 1.4,
            wall_t: 0.3,
            door,
            seed: seed_f as u32,
        };
        let detailed = kw
            .get("detailed")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        let has_rich_kw = kw.contains_key("roof")
            || kw.contains_key("balconies")
            || kw.contains_key("rooftop_props")
            || kw.contains_key("lit_ratio")
            || kw.contains_key("storefront");
        let rich = kw
            .get("rich")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false)
            || has_rich_kw;
        if rich {
            let mut opts = DetailedBuildingOpts::default();
            if let Some(rv) = kw.get("roof") {
                opts.roof_style = Self::parse_roof_style(rv.as_str(ctx)?, ctx)?;
            }
            if let Some(v) = kw.get("balconies") {
                opts.balconies = v.as_bool(ctx)?;
            }
            if let Some(v) = kw.get("rooftop_props") {
                opts.rooftop_props = v.as_bool(ctx)?;
            }
            if let Some(v) = kw.get("lit_ratio") {
                let r = v.as_num(ctx)?;
                if !r.is_finite() || !(0.0..=1.0).contains(&r) {
                    return Err(format!("{ctx}: lit_ratio must be in 0..=1 (got {r})"));
                }
                opts.lit_window_ratio = r as f32;
            }
            if let Some(v) = kw.get("storefront") {
                opts.storefront = v.as_bool(ctx)?;
            }
            for (tag, mut mesh) in sculta_core::env::building_rich_meshes(&spec, &opts, 1) {
                if mesh.faces.is_empty() {
                    continue;
                }
                mesh.translate(at);
                mesh.assign_material(Self::building_bucket_material(tag), None);
                self.scene
                    .set_part_certified(format!("{bname}_{tag}"), mesh, None)
                    .map_err(|e| self.map_scene_err(ctx, e))?;
            }
        } else if !detailed {
            self.register_building_parts(&bname, &spec, at, ctx)?;
        } else {
            for (tag, mut mesh) in sculta_core::env::building_detailed_meshes(&spec, 1) {
                if mesh.faces.is_empty() {
                    continue;
                }
                mesh.translate(at);
                mesh.assign_material(Self::building_bucket_material(tag), None);
                self.scene
                    .set_part_certified(format!("{bname}_{tag}"), mesh, None)
                    .map_err(|e| self.map_scene_err(ctx, e))?;
            }
        }
        Ok(Val::Str(bname))
    }

    #[inline(never)]
    fn call_city(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::env::{generate_city, BuildingSpec, DetailedBuildingOpts, RoofStyle};
        let cname = kw
            .get("name")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("c")
            .to_string();
        if cname.is_empty() {
            return Err(format!("{ctx}: name must not be empty"));
        }
        let instanced = kw
            .get("instanced")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        let detailed = kw
            .get("detailed")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        let rich = kw
            .get("rich")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        let use_rich = rich || detailed;
        let max_blocks = if instanced { 32 } else { 8 };
        let bx_f = kw_num(kw, &["blocks_x"], 3.0, ctx)?;
        let blocks_x = whole_count_named(bx_f, "blocks_x", ctx)?;
        if !(1..=max_blocks).contains(&blocks_x) {
            return Err(format!(
                "{ctx}: blocks_x must be an integer in 1..={max_blocks} (got {blocks_x})"
            ));
        }
        let by_f = kw_num(kw, &["blocks_y"], 3.0, ctx)?;
        let blocks_y = whole_count_named(by_f, "blocks_y", ctx)?;
        if !(1..=max_blocks).contains(&blocks_y) {
            return Err(format!(
                "{ctx}: blocks_y must be an integer in 1..={max_blocks} (got {blocks_y})"
            ));
        }
        let street = kw_num(kw, &["street"], 12.0, ctx)?;
        if !street.is_finite() || street < 0.0 {
            return Err(format!("{ctx}: street must be finite and >= 0 (got {street})"));
        }
        let seed_f = kw_num(kw, &["seed"], 1.0, ctx)?;
        if !seed_f.is_finite() || seed_f < 0.0 || seed_f.fract() != 0.0 || seed_f > u32::MAX as f64 {
            return Err(format!("{ctx}: seed must be an integer in 0..={} (got {seed_f})", u32::MAX));
        }
        let seed_u32 = seed_f as u32;
        let at = kw_vec3(kw, &["at"], Vec3::ZERO, ctx)?;
        if !at.x.is_finite() || !at.y.is_finite() || !at.z.is_finite() {
            return Err(format!("{ctx}: at must be finite"));
        }
        let mut rich_opts = DetailedBuildingOpts::default();
        if let Some(v) = kw.get("lit_ratio") {
            let r = v.as_num(ctx)?;
            if !r.is_finite() || !(0.0..=1.0).contains(&r) {
                return Err(format!("{ctx}: lit_ratio must be in 0..=1 (got {r})"));
            }
            rich_opts.lit_window_ratio = r as f32;
        }
        if let Some(v) = kw.get("balconies") {
            rich_opts.balconies = v.as_bool(ctx)?;
        }
        if let Some(v) = kw.get("rooftop_props") {
            rich_opts.rooftop_props = v.as_bool(ctx)?;
        }
        let buildings = generate_city(blocks_x as u32, blocks_y as u32, street as f32, seed_u32);
        if instanced {
            let arch_f = kw_num(kw, &["archetypes"], 5.0, ctx)?;
            let arch_count = whole_count_named(arch_f, "archetypes", ctx)?.clamp(1, 8);
            let roof_cycle = [RoofStyle::Parapet, RoofStyle::Stepped, RoofStyle::Gable];
            let mut arch_transforms: Vec<Vec<sculta_core::instancing::Trs>> =
                vec![Vec::new(); arch_count];
            for (idx, (_spec, origin)) in buildings.iter().enumerate() {
                let ai = (idx.wrapping_mul(2_654_435_761) ^ seed_u32 as usize) % arch_count;
                let offset = Vec3::new(
                    at.x + f64::from(origin[0]),
                    at.y + f64::from(origin[1]),
                    at.z + f64::from(origin[2]),
                );
                let yaw = ((idx.wrapping_mul(7) + seed_u32 as usize) % 4) as f64 * 90.0;
                let scale = 0.92 + ((idx.wrapping_mul(13) + seed_u32 as usize) % 17) as f64 * 0.01;
                arch_transforms[ai].push(
                    sculta_core::instancing::Trs::from_translation_rot_deg_scale(
                        offset,
                        Vec3::new(0.0, 0.0, yaw),
                        Vec3::splat(scale),
                    ),
                );
            }
            for (ai, transforms) in arch_transforms.into_iter().enumerate() {
                if transforms.is_empty() {
                    continue;
                }
                let aseed = seed_u32.wrapping_add((ai as u32).wrapping_mul(1013));
                let spec = BuildingSpec {
                    width: 8.0 + ((ai * 3) % 5) as f32,
                    depth: 8.0 + ((ai * 5) % 5) as f32,
                    floors: 3 + ((ai * 3 + 1) % 7) as u32,
                    floor_height: 3.0,
                    window_cols: 3 + (ai % 3) as u32,
                    window_w: 1.2,
                    window_h: 1.4,
                    wall_t: 0.3,
                    door: true,
                    seed: aseed,
                };
                let buckets = if use_rich {
                    let mut opts = rich_opts;
                    opts.roof_style = roof_cycle[ai % roof_cycle.len()];
                    sculta_core::env::building_rich_meshes(&spec, &opts, 1)
                } else {
                    Self::building_box_archetype_meshes(&spec)
                };
                for (tag, mut proto_mesh) in buckets {
                    if proto_mesh.faces.is_empty() {
                        continue;
                    }
                    proto_mesh.assign_material(Self::building_bucket_material(tag), None);
                    self.scene
                        .add_instances_indexed(
                            format!("{cname}_a{ai}_{tag}"),
                            proto_mesh,
                            transforms.clone(),
                            Some(cname.clone()),
                        )
                        .map_err(|e| self.map_scene_err(ctx, e))?;
                }
            }
        } else {
            for (idx, (spec, origin)) in buildings.iter().enumerate() {
                let i = idx % blocks_x;
                let j = idx / blocks_x;
                let prefix = format!("{cname}_{i}_{j}");
                let offset = Vec3::new(
                    at.x + f64::from(origin[0]),
                    at.y + f64::from(origin[1]),
                    at.z + f64::from(origin[2]),
                );
                if rich {
                    let roof_cycle = [RoofStyle::Parapet, RoofStyle::Stepped, RoofStyle::Gable];
                    let mut opts = rich_opts;
                    opts.roof_style = roof_cycle[idx % roof_cycle.len()];
                    for (tag, mut mesh) in sculta_core::env::building_rich_meshes(spec, &opts, 1) {
                        if mesh.faces.is_empty() {
                            continue;
                        }
                        mesh.translate(offset);
                        mesh.assign_material(Self::building_bucket_material(tag), None);
                        self.scene
                            .set_part_certified(format!("{prefix}_{tag}"), mesh, None)
                            .map_err(|e| self.map_scene_err(ctx, e))?;
                    }
                } else if detailed {
                    for (tag, mut mesh) in sculta_core::env::building_detailed_meshes(spec, 1) {
                        if mesh.faces.is_empty() {
                            continue;
                        }
                        mesh.translate(offset);
                        mesh.assign_material(Self::building_bucket_material(tag), None);
                        self.scene
                            .set_part_certified(format!("{prefix}_{tag}"), mesh, None)
                            .map_err(|e| self.map_scene_err(ctx, e))?;
                    }
                } else {
                    self.register_building_parts(&prefix, spec, offset, ctx)?;
                }
            }
        }
        Ok(Val::Str(cname))
    }

    #[inline(never)]
    fn call_cloud_vol(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        use sculta_core::env::NoiseCloudSpec;
        let name = kw
            .get("name")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("cloud")
            .to_string();
        if name.is_empty() {
            return Err(format!("{ctx}: name must not be empty"));
        }
        let (min, max) = if kw.contains_key("min") || kw.contains_key("max") {
            let mn = kw_vec3(kw, &["min"], Vec3::new(-10.0, -10.0, 2.0), ctx)?;
            let mx = kw_vec3(kw, &["max"], Vec3::new(10.0, 10.0, 6.0), ctx)?;
            ([mn.x, mn.y, mn.z], [mx.x, mx.y, mx.z])
        } else if kw.contains_key("at") || kw.contains_key("size") {
            let at = kw_vec3(kw, &["at"], Vec3::new(0.0, 0.0, 4.0), ctx)?;
            let sz = match kw.get("size") {
                Some(Val::Num(n)) => {
                    let s = *n;
                    Vec3::splat(s)
                }
                Some(v) => v.as_vec3(ctx)?,
                None => Vec3::new(20.0, 20.0, 4.0),
            };
            let h = sz * 0.5;
            (
                [at.x - h.x, at.y - h.y, at.z - h.z],
                [at.x + h.x, at.y + h.y, at.z + h.z],
            )
        } else {
            ([-10.0, -10.0, 2.0], [10.0, 10.0, 6.0])
        };
        let is_sphere = kw
            .get("sphere")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        let density = kw_num(kw, &["density"], 0.6, ctx)?;
        let noise_scale = kw_num(kw, &["scale"], 0.25, ctx)?;
        let octaves = whole_count_named(kw_num(kw, &["octaves"], 4.0, ctx)?, "octaves", ctx)?
            .clamp(1, 8) as u32;
        let coverage = kw_num(kw, &["coverage"], 0.45, ctx)?;
        let height_falloff = kw_num(kw, &["height_falloff"], 0.5, ctx)?;
        let anisotropy = kw_num(kw, &["anisotropy"], 0.3, ctx)?;
        let albedo_v = kw_vec3(kw, &["albedo", "color"], Vec3::new(0.95, 0.96, 0.98), ctx)?;
        let emission_v = kw_vec3(kw, &["emission"], Vec3::ZERO, ctx)?;
        let step_size = kw_num(kw, &["step_size"], 0.5, ctx)?;
        let max_steps =
            whole_count_named(kw_num(kw, &["max_steps"], 64.0, ctx)?, "max_steps", ctx)?
                .clamp(1, 1024);
        let seed_f = kw_num(kw, &["seed"], 1.0, ctx)?;
        if !seed_f.is_finite() || seed_f < 0.0 || seed_f.fract() != 0.0 || seed_f > u32::MAX as f64 {
            return Err(format!("{ctx}: seed must be an integer in 0..={}", u32::MAX));
        }
        let spec = NoiseCloudSpec {
            name: name.clone(),
            min,
            max,
            is_sphere,
            density,
            noise_scale,
            octaves,
            coverage,
            height_falloff,
            anisotropy,
            albedo: [albedo_v.x, albedo_v.y, albedo_v.z],
            emission: [emission_v.x, emission_v.y, emission_v.z],
            step_size,
            max_steps,
            seed: seed_f as u32,
        };
        if let Some(existing) = self.scene.env.clouds.iter_mut().find(|c| c.name == name) {
            *existing = spec;
        } else {
            self.scene.env.clouds.push(spec);
        }
        Ok(Val::Str(name))
    }

    #[inline(never)]
    fn call_inst_group(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let prefix = kw
            .get("prefix")
            .or_else(|| pos.first())
            .ok_or_else(|| format!("{ctx}: missing prefix"))?
            .as_str(ctx)?
            .to_string();
        if prefix.is_empty() {
            return Err(format!("{ctx}: prefix must not be empty"));
        }
        let iname = kw
            .get("name")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or(&prefix)
            .to_string();
        let at_val = kw
            .get("at")
            .ok_or_else(|| format!("{ctx}: missing at=[(x,y,z), ...]"))?;
        let positions = at_val.as_vec3_list(ctx)?;
        let n = positions.len();
        if n == 0 {
            return Err(format!("{ctx}: at list must not be empty"));
        }
        let rots: Vec<Vec3> = if let Some(rv) = kw.get("rot") {
            if let Ok(v) = rv.as_vec3(ctx) {
                vec![v; n]
            } else {
                let list = rv.as_vec3_list(ctx)?;
                if list.len() == 1 {
                    vec![list[0]; n]
                } else if list.len() == n {
                    list
                } else {
                    return Err(format!(
                        "{ctx}: rot list length ({}) must match at length ({n})",
                        list.len()
                    ));
                }
            }
        } else {
            vec![Vec3::ZERO; n]
        };
        let parse_scale_item = |v: &Val| -> Result<Vec3, String> {
            if let Ok(s) = v.as_num(ctx) {
                if !s.is_finite() || s <= 1e-9 {
                    return Err(format!("{ctx}: scale must be positive (got {s})"));
                }
                Ok(Vec3::splat(s))
            } else {
                let sv = v.as_vec3(ctx)?;
                if sv.x <= 1e-9 || sv.y <= 1e-9 || sv.z <= 1e-9 {
                    return Err(format!("{ctx}: scale components must be positive"));
                }
                Ok(sv)
            }
        };
        let scales: Vec<Vec3> = if let Some(sv) = kw.get("scale") {
            if let Ok(one) = parse_scale_item(sv) {
                vec![one; n]
            } else if let Val::List(items) = sv {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(parse_scale_item(it)?);
                }
                if out.len() == 1 {
                    vec![out[0]; n]
                } else if out.len() == n {
                    out
                } else {
                    return Err(format!(
                        "{ctx}: scale list length ({}) must match at length ({n})",
                        out.len()
                    ));
                }
            } else {
                return Err(format!("{ctx}: scale must be a number, vec3, or list"));
            }
        } else {
            vec![Vec3::splat(1.0); n]
        };
        let group = kw
            .get("group")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .filter(|s| !s.is_empty())
            .map(String::from);
        let transforms: Vec<sculta_core::instancing::Trs> = (0..n)
            .map(|i| {
                sculta_core::instancing::Trs::from_translation_rot_deg_scale(
                    positions[i],
                    rots[i],
                    scales[i],
                )
            })
            .collect();
        let count = self
            .scene
            .inst_group_by_prefix(&prefix, &iname, transforms, group)
            .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Num(count as f64))
    }

    #[inline(never)]
    fn call_road(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let name = kw
            .get("name")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("road")
            .to_string();
        if name.is_empty() {
            return Err(format!("{ctx}: name must not be empty"));
        }
        let path_val = kw
            .get("path")
            .or_else(|| pos.first())
            .ok_or_else(|| format!("{ctx}: missing path=[(x,y,z), ...]"))?;
        let pts_v3 = path_val.as_vec3_list(ctx)?;
        let pts: Vec<[f64; 3]> = pts_v3.iter().map(|p| [p.x, p.y, p.z]).collect();
        let mut spec = sculta_core::env::road::RoadSpec::default();
        if kw.contains_key("width") {
            spec.width = kw_num(kw, &["width"], f64::from(spec.width), ctx)? as f32;
        }
        if kw.contains_key("sidewalk") {
            spec.sidewalk_width =
                kw_num(kw, &["sidewalk"], f64::from(spec.sidewalk_width), ctx)? as f32;
        }
        if kw.contains_key("curb_height") {
            spec.curb_height =
                kw_num(kw, &["curb_height"], f64::from(spec.curb_height), ctx)? as f32;
        }
        if kw.contains_key("thickness") {
            spec.thickness = kw_num(kw, &["thickness"], f64::from(spec.thickness), ctx)? as f32;
        }
        if kw.contains_key("z_offset") {
            spec.z_offset = kw_num(kw, &["z_offset"], f64::from(spec.z_offset), ctx)? as f32;
        }
        let buckets = sculta_core::env::road_meshes(&pts, &spec, 1)
            .map_err(|e| format!("{ctx}: {e}"))?;
        for (tag, mut mesh) in buckets {
            if mesh.faces.is_empty() {
                continue;
            }
            let mat = match tag {
                "asphalt" => sculta_core::Material {
                    name: "asphalt".to_string(),
                    color: [0.14, 0.14, 0.15, 1.0],
                    roughness: 0.86,
                    ..sculta_core::Material::default()
                },
                "curb" => sculta_core::Material {
                    name: "curb".to_string(),
                    color: [0.52, 0.51, 0.49, 1.0],
                    roughness: 0.82,
                    ..sculta_core::Material::default()
                },
                "sidewalk" => sculta_core::Material {
                    name: "sidewalk".to_string(),
                    color: [0.58, 0.57, 0.54, 1.0],
                    roughness: 0.84,
                    ..sculta_core::Material::default()
                },
                other => sculta_core::Material {
                    name: other.to_string(),
                    color: [0.5, 0.5, 0.5, 1.0],
                    roughness: 0.85,
                    ..sculta_core::Material::default()
                },
            };
            mesh.assign_material(mat, None);
            self.scene
                .set_part_certified(format!("{name}_{tag}"), mesh, None)
                .map_err(|e| self.map_scene_err(ctx, e))?;
        }
        Ok(Val::Str(name))
    }

    #[inline(never)]
    fn call_dressing(&mut self, kw:&HashMap<String,Val>, ctx:&str)->Result<Val,String>{
        use sculta_core::dressing::{DressingOpts, place};
        let on = kw.get("on").ok_or_else(||format!("{ctx}: missing on"))?.as_str(ctx)?;
        let part = kw.get("part").ok_or_else(||format!("{ctx}: missing part"))?.as_str(ctx)?;
        let name = kw.get("name").map(|v|v.as_str(ctx)).transpose()?.unwrap_or(part);
        if name.is_empty(){return Err(format!("{ctx}: instance name must not be empty"))}
        let count=whole_count_named(kw_num(kw,&["count"],200.,ctx)?,"count",ctx)?;
        let attempts=whole_count_named(kw_num(kw,&["attempts"],count.saturating_mul(32).clamp(1024,128000) as f64,ctx)?,"attempts",ctx)?;
        let seed=kw_num(kw,&["seed"],1.,ctx)?;
        if !(0.0..=u32::MAX as f64).contains(&seed)||seed.fract()!=0. {return Err(format!("{ctx}: invalid seed"))}
        let mut avoid=Vec::new();
        if let Some(v)=kw.get("avoid"){
            match v{
                Val::Str(s)=>avoid.push(s.clone()),
                Val::List(items)=>{for item in items{avoid.push(item.as_str(ctx)?.to_string());}}
                _=>return Err(format!("{ctx}: avoid expects a name or list of names")),
            }
        }
        let mut keepout=Vec::new();
        if let Some(v)=kw.get("keepout"){
            let pts=v.as_vec3_list(ctx)?;
            if pts.len()%2!=0 {return Err(format!("{ctx}: keepout expects ordered min/max corner pairs"))}
            for pair in pts.chunks_exact(2){keepout.push(Aabb{min:pair[0],max:pair[1]})}
        }
        let opts=DressingOpts {
            count, attempts, seed:seed as u32, avoid, keepout,
            density:kw_num(kw,&["density"],1.,ctx)?,
            min_dist:kw_num(kw,&["min_dist"],0.,ctx)?,
            clearance:kw_num(kw,&["clearance"],0.,ctx)?,
            normal_align:kw_num(kw,&["normal_align"],1.,ctx)?,
            tilt:kw_num(kw,&["tilt"],0.,ctx)?,
            scale_min:kw_num(kw,&["scale_min"],1.,ctx)?,
            scale_max:kw_num(kw,&["scale_max"],1.,ctx)?,
            z_offset:kw_num(kw,&["z_offset"],0.,ctx)?,
            max_slope:kw_num(kw,&["max_slope"],45.,ctx)?,
            plant:kw.get("plant").map(|v|v.as_bool(ctx)).transpose()?.unwrap_or(true),
        };
        let group=kw.get("group").map(|v|v.as_str(ctx)).transpose()?.filter(|s|!s.is_empty()).map(str::to_string);
        let result=place(self.scene,on,part,&opts).map_err(|e|format!("{ctx}: {e}"))?;
        let accepted=result.transforms.len();
        if accepted==0{
            return Err(format!("{ctx}: E_DRESSING_NO_FIT: no admissible placements after {} attempts (target {}); existing sets untouched",result.attempted,result.target));
        }
        let added=self.scene.inst_group_by_prefix(part,name,result.transforms,group).map_err(|e|format!("{ctx}: {e}"))?;
        if accepted<result.target{
            self.scene.eval_warnings.push(format!("Dressing placed {accepted}/{} props in {} attempts ({} instance nodes); clearance and planting constraints retained",result.target,result.attempted,added));
        }
        Ok(Val::Num(added as f64))
    }

    #[inline(never)]
    fn call_scatter_mesh(&mut self, kw: &HashMap<String, Val>, ctx: &str) -> Result<Val, String> {
        // Leave the original random sequence and placement path untouched
        // unless a new collision-aware control was explicitly requested.
        let collision = kw.get("collision").map(|v| v.as_bool(ctx)).transpose()?.unwrap_or(false);
        let has_new = ["plant", "clearance", "keepout", "avoid", "max_slope", "attempts"].iter().any(|k|kw.contains_key(*k));
        if collision || has_new {
            if kw.contains_key("collision") && !collision {
                return Err(format!("{ctx}: collision=false conflicts with collision-aware dressing controls"));
            }
            return self.call_dressing(kw,ctx);
        }
        let on = kw
            .get("on")
            .ok_or_else(|| format!("{ctx}: missing on=\"mesh_name\""))?
            .as_str(ctx)?
            .to_string();
        let part = kw
            .get("part")
            .ok_or_else(|| format!("{ctx}: missing part=\"part_name\""))?
            .as_str(ctx)?
            .to_string();
        let iname = kw
            .get("name")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or(&part)
            .to_string();
        let count_f = kw_num(kw, &["count"], 200.0, ctx)?;
        let max_instances = whole_count_named(count_f, "count", ctx)?.clamp(1, 4000);
        let density_per_m2 = kw_num(kw, &["density"], 1.0, ctx)? as f32;
        let min_dist = kw_num(kw, &["min_dist"], 0.0, ctx)? as f32;
        let normal_up_blend = kw_num(kw, &["normal_align"], 1.0, ctx)? as f32;
        let tilt_deg = kw_num(kw, &["tilt"], 5.0, ctx)? as f32;
        let scale_min = kw_num(kw, &["scale_min"], 1.0, ctx)? as f32;
        let scale_max = kw_num(kw, &["scale_max"], 1.0, ctx)? as f32;
        let z_offset = kw_num(kw, &["z_offset"], 0.0, ctx)? as f32;
        let seed_f = kw_num(kw, &["seed"], 1.0, ctx)?;
        if !seed_f.is_finite() || seed_f < 0.0 || seed_f.fract() != 0.0 || seed_f > u32::MAX as f64 {
            return Err(format!("{ctx}: seed must be an integer in 0..={}", u32::MAX));
        }
        let group = kw
            .get("group")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .filter(|s| !s.is_empty())
            .map(String::from);
        let on_mesh = match self.scene.get_part(&on) {
            Ok(m) => Arc::clone(m),
            Err(e) => return Err(self.map_scene_err(ctx, e)),
        };
        let cfg = sculta_core::env::mesh_scatter::MeshScatterCfg {
            density_per_m2,
            min_dist,
            normal_up_blend,
            tilt_deg,
            scale_min,
            scale_max,
            z_offset,
            seed: seed_f as u32,
            max_instances,
            ..Default::default()
        };
        let transforms = sculta_core::env::scatter_mesh_transforms(&on_mesh, &cfg)
            .map_err(|e| format!("{ctx}: {e}"))?;
        if transforms.is_empty() {
            return Ok(Val::Num(0.0));
        }
        let count = self
            .scene
            .inst_group_by_prefix(&part, &iname, transforms, group)
            .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(Val::Num(count as f64))
    }

    #[inline(never)]
    fn call_voxel_remesh(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        op_id: u32,
        ctx: &str,
    ) -> Result<PolyMesh, String> {
        let parts_val = kw
            .get("parts")
            .or_else(|| kw.get("meshes"))
            .or_else(|| pos.first())
            .ok_or_else(|| format!("{ctx}: voxel_remesh requires parts=[mesh, ...] or a mesh"))?;
        let owned: Vec<Arc<PolyMesh>> = match parts_val {
            Val::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    match it {
                        Val::Mesh(m) => out.push(Arc::clone(m)),
                        other => out.push(Arc::new(other.as_mesh(ctx)?)),
                    }
                }
                out
            }
            Val::Mesh(m) => vec![Arc::clone(m)],
            other => vec![Arc::new(other.as_mesh(ctx)?)],
        };
        let voxel = kw_num(kw, &["voxel", "voxel_size", "res"], 0.0, ctx)?;
        let smooth = whole_count_named(kw_num(kw, &["smooth"], 0.0, ctx)?, "smooth", ctx)? as u32;
        let refs: Vec<&PolyMesh> = owned.iter().map(|m| m.as_ref()).collect();
        sculta_core::remesh::remesh_voxel_multi(&refs, voxel, smooth, op_id)
            .map_err(|e| format!("{ctx}: {e}"))
    }

    #[inline(never)]
    fn op_displace_tex(
        &mut self,
        mesh: PolyMesh,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<PolyMesh, String> {
        let key = kw
            .get("tex")
            .or_else(|| kw.get("path"))
            .or_else(|| pos.first())
            .ok_or_else(|| format!("{ctx}: displace_tex requires tex=\"asset_or_path\""))?
            .as_str(ctx)?;
        let bytes: Vec<u8> = if let Some(b) = self.scene.assets.get(key) {
            b.clone()
        } else if self.scene.allow_fs_import {
            let path = self.resolve_fs_import_path(key, ctx)?;
            std::fs::read(&path)
                .map_err(|e| format!("{ctx}: failed to read heightmap '{key}': {e}"))?
        } else {
            return Err(format!(
                "{ctx}: unknown texture asset '{key}' (and filesystem import is disabled)"
            ));
        };
        let strength = kw
            .get("strength")
            .or_else(|| pos.get(1))
            .map(|v| v.as_num(ctx))
            .transpose()?
            .unwrap_or(0.1);
        let mid = kw_num(kw, &["mid", "mid_level"], 0.5, ctx)?;
        let spherical = kw
            .get("spherical")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        let z_only = kw
            .get("z_only")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        let weight_name = kw.get("weight").map(|v| v.as_str(ctx)).transpose()?;
        let weight_mask = weight_name.and_then(|w| mesh.vertex_weight(w));
        let op_id = self.scene.next_op();
        sculta_core::deform::displace_heightmap_bytes(
            &mesh,
            &bytes,
            strength,
            mid,
            spherical,
            z_only,
            weight_mask,
            op_id,
        )
        .map_err(|e| format!("{ctx}: {e}"))
    }

    #[inline(never)]
    fn op_weight_mask(
        &mut self,
        mut mesh: PolyMesh,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<PolyMesh, String> {
        let name = kw
            .get("name")
            .or_else(|| pos.first())
            .ok_or_else(|| format!("{ctx}: weight_mask requires name=\"mask_name\""))?
            .as_str(ctx)?
            .to_string();
        if name.is_empty() {
            return Err(format!("{ctx}: weight_mask name must not be empty"));
        }
        let mode = kw
            .get("mode")
            .or_else(|| pos.get(1))
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("axis");
        let axis_str = kw
            .get("axis")
            .map(|v| v.as_str(ctx))
            .transpose()?
            .unwrap_or("z");
        let mut chars = axis_str.chars();
        let axis = match (chars.next(), chars.next()) {
            (Some(c), None) => c,
            _ => {
                return Err(format!(
                    "{ctx}: weight_mask axis must be a single character 'x', 'y', or 'z' (got '{axis_str}')"
                ));
            }
        };
        let min_val = kw_num(kw, &["min"], 0.0, ctx)?;
        let max_val = kw_num(kw, &["max"], 1.0, ctx)?;
        let invert = kw
            .get("invert")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        let w = mesh
            .compute_vertex_weight_mask(mode, axis, min_val, max_val, invert)
            .map_err(|e| format!("{ctx}: {e}"))?;
        mesh.set_vertex_weight(name, w);
        Ok(mesh)
    }

    /// A mesh, or a list of meshes taken as their boolean union, so
    /// `[cyl(...) for i in range(n)] | flat()` and `add([a, b])` work.
    fn mesh_or_union(&mut self, v: Val, ctx: &str) -> Result<Arc<PolyMesh>, String> {
        match v {
            Val::List(items) => {
                let mut meshes = mesh_list(items, ctx)?;
                let first = meshes.remove(0);
                if meshes.is_empty() {
                    return Ok(Arc::new(first));
                }
                let op_id = self.scene.next_op();
                sculta_core::boolean::boolean_batch(&first, &meshes, BoolOp::Union, None, op_id)
                    .map(Arc::new)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            Val::Mesh(m) => Ok(m),
            other => other.as_mesh(ctx).map(Arc::new),
        }
    }

    #[inline(never)]
    fn call_scatter_strands(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let scalp_val = kw
            .get("scalp")
            .or_else(|| pos.first())
            .cloned()
            .ok_or_else(|| format!("{ctx}: scatter_strands requires scalp=mesh"))?;
        let scalp = self.mesh_or_union(scalp_val, ctx)?;
        let strands = self.scatter_strands_from_kw(&scalp, pos, kw, 1, ctx)?;
        Ok(Val::List(
            strands
                .into_iter()
                .map(|s| {
                    Val::List(
                        s.into_iter()
                            .map(|p| Val::List(vec![Val::Num(p[0]), Val::Num(p[1]), Val::Num(p[2])]))
                            .collect(),
                    )
                })
                .collect(),
        ))
    }

    #[inline(never)]
    fn call_mat_def(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<Val, String> {
        let mname = kw
            .get("name")
            .or_else(|| pos.first())
            .ok_or_else(|| format!("{ctx}: mat_def requires a non-empty name"))?
            .as_str(ctx)?;
        if mname.trim().is_empty() {
            return Err(format!("{ctx}: mat_def name must not be empty"));
        }
        let mat = self.build_material_val(pos, kw, None, ctx)?;
        self.mat_defs.insert(mat.name.clone(), mat);
        Ok(Val::Bool(true))
    }

    #[inline(never)]
    fn call_hair_cards(
        &mut self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        op_id: u32,
        ctx: &str,
    ) -> Result<PolyMesh, String> {
        let has_curves_kw = kw.contains_key("curves");
        let has_scalp_kw = kw.contains_key("scalp");
        if has_curves_kw && has_scalp_kw {
            return Err(format!(
                "{ctx}: hair_cards accepts either curves= or scalp=, not both"
            ));
        }
        let mut curves: Vec<Vec<[f64; 3]>> = if let Some(cv) = kw.get("curves") {
            match cv {
                Val::List(items) => {
                    let mut out = Vec::with_capacity(items.len());
                    for item in items {
                        let pts = item.as_vec3_list(ctx)?;
                        out.push(pts.into_iter().map(|p| [p.x, p.y, p.z]).collect());
                    }
                    out
                }
                _ => {
                    return Err(format!(
                        "{ctx}: hair_cards curves must be a list of polylines"
                    ));
                }
            }
        } else if let Some(sv) = kw.get("scalp") {
            let scalp = self.mesh_or_union(sv.clone(), ctx)?;
            self.scatter_strands_from_kw(&scalp, pos, kw, 0, ctx)?
        } else if let Some(first) = pos.first() {
            match first {
                Val::List(items) => {
                    let mut out = Vec::with_capacity(items.len());
                    for item in items {
                        let pts = item.as_vec3_list(ctx)?;
                        out.push(pts.into_iter().map(|p| [p.x, p.y, p.z]).collect());
                    }
                    out
                }
                Val::Mesh(scalp) => {
                    let scalp = Arc::clone(scalp);
                    self.scatter_strands_from_kw(&scalp, pos, kw, 1, ctx)?
                }
                _ => {
                    return Err(format!(
                        "{ctx}: hair_cards requires curves=[[...], ...] or scalp=mesh"
                    ));
                }
            }
        } else {
            return Err(format!(
                "{ctx}: hair_cards requires curves=[[...], ...] or scalp=mesh"
            ));
        };
        let width = kw_num(kw, &["width"], 0.02, ctx)?;
        let tip_scale = kw_num(kw, &["tip_scale"], 0.1, ctx)?;
        let segments_per_curve = whole_count(
            kw_num(kw, &["segments", "segments_per_curve"], 6.0, ctx)?,
            ctx,
        )?;
        let twist_rad = kw_num(kw, &["twist", "twist_deg"], 0.0, ctx)?.to_radians();
        let normal_hint = match kw.get("normal_hint") {
            Some(v) => {
                let n = v.as_vec3(ctx)?;
                [n.x, n.y, n.z]
            }
            None => [0.0, 0.0, 1.0],
        };
        let opts = sculta_core::hair::HairCardOpts {
            width,
            tip_scale,
            segments_per_curve,
            twist_rad,
            normal_hint,
            op_id,
        };
        if let (Some(pr_val), Some(pc_val)) = (kw.get("push_radius"), kw.get("push_center")) {
            let push_radius = pr_val.as_num(ctx)?;
            if push_radius > 0.0 {
                let pc = pc_val.as_vec3(ctx)?;
                sculta_core::hair::push_strands_outside_sphere(
                    &mut curves,
                    [pc.x, pc.y, pc.z],
                    push_radius,
                );
            }
        }
        let strand_tex = kw
            .get("strand_tex")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        let seed_f = kw_num(kw, &["seed"], 1.0, ctx)?;
        let seed = if seed_f.is_finite() && seed_f >= 0.0 && seed_f <= u32::MAX as f64 {
            seed_f as u32
        } else {
            1
        };
        let mut mesh =
            sculta_core::hair::hair_cards(&curves, &opts).map_err(|e| format!("{ctx}: {e}"))?;
        if strand_tex {
            let c = kw_vec3(kw, &["color"], Vec3::new(0.18, 0.12, 0.08), ctx)?;
            let color = [
                c.x.clamp(0.0, 1.0) as f32,
                c.y.clamp(0.0, 1.0) as f32,
                c.z.clamp(0.0, 1.0) as f32,
                1.0,
            ];
            let png = sculta_core::hair::default_hair_strand_texture_png(128, seed)
                .map_err(|e| format!("{ctx}: {e}"))?;
            let tex = sculta_core::Texture {
                name: "__sculta_hair.png".into(),
                mime: "image/png",
                data: Arc::from(png.as_slice()),
                sampler: [0; 4],
            };
            mesh.assign_material(
                sculta_core::Material {
                    name: "hair_strands".to_string(),
                    color,
                    roughness: 0.45,
                    double_sided: true,
                    alpha_cutoff: Some(0.35),
                    base_color_tex: Some(tex),
                    sheen_color: [0.35, 0.28, 0.22],
                    sheen_roughness: 0.4,
                    ..sculta_core::Material::default()
                },
                None,
            );
        } else if kw.contains_key("color") {
            let c = kw_vec3(kw, &["color"], Vec3::new(0.18, 0.12, 0.08), ctx)?;
            let color = [
                c.x.clamp(0.0, 1.0) as f32,
                c.y.clamp(0.0, 1.0) as f32,
                c.z.clamp(0.0, 1.0) as f32,
                1.0,
            ];
            mesh.assign_material(
                sculta_core::Material {
                    name: "hair".to_string(),
                    color,
                    roughness: 0.45,
                    double_sided: true,
                    sheen_color: [0.35, 0.28, 0.22],
                    sheen_roughness: 0.4,
                    ..sculta_core::Material::default()
                },
                None,
            );
        }
        Ok(mesh)
    }

    #[inline(never)]
    fn op_shrinkwrap(
        &mut self,
        mut mesh: PolyMesh,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        ctx: &str,
    ) -> Result<PolyMesh, String> {
        let target_val = kw
            .get("target")
            .or_else(|| pos.first())
            .cloned()
            .ok_or_else(|| format!("{ctx}: shrinkwrap requires target mesh"))?;
        let target = self.mesh_or_union(target_val, ctx)?;
        let offset = kw
            .get("offset")
            .map(|v| v.as_num(ctx))
            .transpose()?
            .unwrap_or(0.0);
        let max_dist = kw
            .get("max_dist")
            .map(|v| v.as_num(ctx))
            .transpose()?
            .unwrap_or(f64::INFINITY);
        let keep_above = kw
            .get("keep_above")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or(false);
        let smooth_iters = kw
            .get("smooth_iters")
            .or_else(|| kw.get("smooth"))
            .map(|v| Ok::<u32, String>(whole_count(v.as_num(ctx)?, ctx)? as u32))
            .transpose()?
            .unwrap_or(0);
        let opts = sculta_core::organic::ShrinkwrapOpts {
            offset,
            max_dist,
            keep_above,
            smooth_iters,
        };
        sculta_core::organic::shrinkwrap(&mut mesh, &target, &opts)
            .map_err(|e| format!("{ctx}: {e}"))?;
        Ok(mesh)
    }

    #[inline(never)]
    fn scatter_strands_from_kw(
        &self,
        scalp: &PolyMesh,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        count_pos_idx: usize,
        ctx: &str,
    ) -> Result<Vec<Vec<[f64; 3]>>, String> {
        let count_f = if let Some(v) = kw.get("count").or_else(|| pos.get(count_pos_idx)) {
            v.as_num(ctx)?
        } else {
            16.0
        };
        let count = whole_count(count_f, ctx)?;
        let points = whole_count(kw_num(kw, &["points"], 6.0, ctx)?, ctx)?;
        let length = kw_num(kw, &["length"], 0.25, ctx)?;
        let length_jitter = kw_num(kw, &["length_jitter"], 0.15, ctx)?;
        let gravity_dir = match kw.get("gravity_dir") {
            Some(v) => {
                let d = v.as_vec3(ctx)?;
                [d.x, d.y, d.z]
            }
            None => [0.0, 0.0, -1.0],
        };
        let gravity = kw_num(kw, &["gravity"], 0.5, ctx)?;
        let curl = kw_num(kw, &["curl"], 0.0, ctx)?;
        let seed_f = kw_num(kw, &["seed"], 1.0, ctx)?;
        if !seed_f.is_finite() || seed_f < 0.0 || seed_f.fract() != 0.0 || seed_f > u32::MAX as f64 {
            return Err(format!(
                "{ctx}: seed must be an integer in 0..={} (got {seed_f})",
                u32::MAX
            ));
        }
        let seed = seed_f as u32;
        sculta_core::hair::scatter_strands(
            scalp,
            count,
            points,
            length,
            length_jitter,
            gravity_dir,
            gravity,
            curl,
            seed,
        )
        .map_err(|e| format!("{ctx}: {e}"))
    }

    #[inline(never)]
    fn build_material_val(
        &self,
        pos: &[Val],
        kw: &HashMap<String, Val>,
        base: Option<&sculta_core::Material>,
        ctx: &str,
    ) -> Result<sculta_core::Material, String> {
        let mname = kw
            .get("name")
            .or_else(|| pos.first())
            .map(|v| v.as_str(ctx))
            .transpose()?
            .or_else(|| base.map(|b| b.name.as_str()))
            .unwrap_or("mat")
            .to_string();
        let mut rgba = if let Some(cv) = kw.get("color").or_else(|| pos.get(1)) {
            cv.as_rgba(ctx)?
        } else if let Some(b) = base {
            b.color
        } else {
            [0.78, 0.80, 0.84, 1.0]
        };
        let metallic = kw
            .get("metallic")
            .or_else(|| kw.get("m"))
            .or_else(|| pos.get(2))
            .map(|v| v.as_num(ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(0.0, |b| b.metallic as f64)) as f32;
        let roughness = kw
            .get("roughness")
            .or_else(|| kw.get("r"))
            .or_else(|| pos.get(3))
            .map(|v| v.as_num(ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(0.5, |b| b.roughness as f64)) as f32;
        if let Some(av) = kw
            .get("alpha")
            .or_else(|| kw.get("opacity"))
            .or_else(|| kw.get("a"))
            .or_else(|| pos.get(4))
        {
            rgba[3] = av.as_num(ctx)? as f32;
        }
        rgba = [
            rgba[0].clamp(0.0, 1.0),
            rgba[1].clamp(0.0, 1.0),
            rgba[2].clamp(0.0, 1.0),
            rgba[3].clamp(0.0, 1.0),
        ];
        let emissive = kw
            .get("emissive")
            .map(|v| parse_rgb_tuple(v, ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or([0.0, 0.0, 0.0], |b| b.emissive));
        let emissive_strength = kw
            .get("emissive_strength")
            .map(|v| v.as_num(ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(1.0, |b| b.emissive_strength as f64)) as f32;
        let transmission = kw
            .get("transmission")
            .map(|v| v.as_num(ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(0.0, |b| b.transmission as f64)) as f32;
        let ior = kw
            .get("ior")
            .map(|v| v.as_num(ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(1.5, |b| b.ior as f64)) as f32;
        let double_sided = kw
            .get("double_sided")
            .map(|v| v.as_bool(ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(false, |b| b.double_sided));
        let clearcoat = kw
            .get("clearcoat")
            .map(|v| parse_unit_scalar(v, "clearcoat", ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(0.0, |b| b.clearcoat));
        let clearcoat_roughness = kw
            .get("clearcoat_roughness")
            .map(|v| parse_unit_scalar(v, "clearcoat_roughness", ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(0.0, |b| b.clearcoat_roughness));
        let sheen_color = kw
            .get("sheen")
            .map(|v| parse_rgb_tuple(v, ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or([0.0, 0.0, 0.0], |b| b.sheen_color));
        let sheen_roughness = kw
            .get("sheen_roughness")
            .map(|v| parse_unit_scalar(v, "sheen_roughness", ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(0.5, |b| b.sheen_roughness));
        let translucency = kw
            .get("translucency")
            .map(|v| parse_unit_scalar(v, "translucency", ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(0.0, |b| b.translucency));
        let sss = kw
            .get("sss")
            .map(|v| parse_unit_scalar(v, "sss", ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(0.0, |b| b.sss));
        let anisotropy = match kw.get("anisotropy") {
            Some(v) => {
                let n = v.as_num(ctx)?;
                if !n.is_finite() {
                    return Err(format!(
                        "{ctx}: anisotropy must be finite in [-1, 1] (got {n})"
                    ));
                }
                (n as f32).clamp(-1.0, 1.0)
            }
            None => base.map_or(0.0, |b| b.anisotropy),
        };
        let absorption = match kw.get("absorption") {
            Some(v) => {
                let c = v.as_vec3(ctx)?;
                let vals = [c.x as f32, c.y as f32, c.z as f32];
                if vals.iter().any(|x| !x.is_finite() || *x < 0.0) {
                    return Err(format!(
                        "{ctx}: absorption must have finite components >= 0 (got {}, {}, {})",
                        c.x, c.y, c.z
                    ));
                }
                vals
            }
            None => base.map_or([0.0, 0.0, 0.0], |b| b.absorption),
        };
        let alpha_cutoff = match kw.get("alpha_cutoff") {
            Some(v) => Some(parse_unit_scalar(v, "alpha_cutoff", ctx)?),
            None => base.and_then(|b| b.alpha_cutoff),
        };
        let parse_tex =
            |key: &str, fallback: Option<&sculta_core::Texture>| -> Result<Option<sculta_core::Texture>, String> {
                let Some(v) = kw.get(key) else {
                    return Ok(fallback.cloned());
                };
                let asset_key = v.as_str(ctx)?;
                match self.scene.texture_from_asset(asset_key) {
                    Ok(tex) => Ok(Some(tex)),
                    Err(asset_err) => {
                        // A present but invalid attached asset has an authoritative
                        // error. Only an absent key is eligible for path fallback.
                        if self.scene.assets.contains_key(asset_key) || !self.scene.allow_fs_import {
                            return Err(format!("{ctx}: {asset_err}"));
                        }
                        let path = self.resolve_fs_import_path(asset_key, ctx)?;
                        let bytes = std::fs::read(&path).map_err(|e| {
                            format!("{ctx}: cannot read texture '{}': {e}", path.display())
                        })?;
                        const MAX_TEX_BYTES: usize = 64 * 1024 * 1024;
                        if bytes.is_empty() || bytes.len() > MAX_TEX_BYTES {
                            return Err(format!(
                                "{ctx}: texture '{}' size {} bytes out of allowed range (1..={MAX_TEX_BYTES})",
                                path.display(),
                                bytes.len()
                            ));
                        }
                        let ext = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.to_ascii_lowercase());
                        let mime = match ext.as_deref() {
                            Some("jpg" | "jpeg") => "image/jpeg",
                            _ => "image/png",
                        };
                        Ok(Some(sculta_core::Texture {
                            name: asset_key.to_string(),
                            mime,
                            data: Arc::from(bytes.as_slice()),
                            sampler: [0; 4],
                        }))
                    }
                }
            };
        let base_color_tex = parse_tex("base_color_tex", base.and_then(|b| b.base_color_tex.as_ref()))?;
        let emissive_tex = parse_tex("emissive_tex", base.and_then(|b| b.emissive_tex.as_ref()))?;
        let normal_tex = parse_tex("normal_tex", base.and_then(|b| b.normal_tex.as_ref()))?;
        let orm_tex = parse_tex("orm_tex", base.and_then(|b| b.orm_tex.as_ref()))?;
        let orm_tex = if let Some(gray) = parse_tex("roughness_tex", None)? {
            Some(gray.pack_roughness(orm_tex.as_ref()).map_err(|e| format!("{ctx}: {e}"))?)
        } else { orm_tex };
        let normal_scale = match kw.get("normal_scale") {
            Some(v) => {
                let n = v.as_num(ctx)?;
                if !(0.0..=8.0).contains(&n) {
                    return Err(format!(
                        "{ctx}: normal_scale must be finite in [0, 8] (got {n})"
                    ));
                }
                n as f32
            }
            None => base.map_or(1.0, |b| b.normal_scale),
        };
        let occlusion_strength = kw
            .get("occlusion_strength")
            .map(|v| parse_unit_scalar(v, "occlusion_strength", ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or(1.0, |b| b.occlusion_strength));
        let sss_color = kw
            .get("sss_color")
            .map(|v| parse_rgb_tuple(v, ctx))
            .transpose()?
            .unwrap_or_else(|| base.map_or([1.0, 0.38, 0.22], |b| b.sss_color));
        let mut surface_mods = base.map_or_else(Vec::new, |b| b.surface_mods.clone());
        if kw.contains_key("atmo_rim") {
            let color = parse_rgb_tuple(&kw["atmo_rim"], ctx)?;
            let strength = kw_num(kw, &["atmo_strength"], 1.5, ctx)? as f32;
            let power = kw_num(kw, &["atmo_power"], 3.0, ctx)? as f32;
            surface_mods.retain(|m| !matches!(m, sculta_core::mesh::MaterialMod::AtmoRim { .. }));
            surface_mods.push(sculta_core::mesh::MaterialMod::AtmoRim {
                color,
                strength,
                power,
            });
        }
        if kw.contains_key("slope_top") || kw.contains_key("slope_side") {
            let parse_pair = |key: &str, def: (f32, f32)| -> Result<(f32, f32), String> {
                let Some(val) = kw.get(key) else {
                    return Ok(def);
                };
                match val {
                    Val::List(items) if items.len() == 2 => {
                        let a = items[0].as_num(ctx)? as f32;
                        let b = items[1].as_num(ctx)? as f32;
                        Ok((a, b))
                    }
                    _ => Err(format!("{ctx}: {key} must be a 2-tuple (a, b)")),
                }
            };
            let top_color = kw
                .get("slope_top")
                .map(|v| parse_rgb_tuple(v, ctx))
                .transpose()?
                .unwrap_or([0.92, 0.94, 0.96]);
            let side_color = kw
                .get("slope_side")
                .map(|v| parse_rgb_tuple(v, ctx))
                .transpose()?
                .unwrap_or([0.32, 0.30, 0.28]);
            let top_roughness = kw_num(kw, &["slope_top_rough"], 0.65, ctx)? as f32;
            let side_roughness = kw_num(kw, &["slope_side_rough"], 0.88, ctx)? as f32;
            let (slope_start, slope_end) = parse_pair("slope_range", (0.55, 0.85))?;
            let (height_start, height_end) = parse_pair("height_range", (0.0, 0.0))?;
            let (noise_scale, noise_amp) = parse_pair("slope_noise", (0.35, 0.15))?;
            surface_mods.retain(|m| !matches!(m, sculta_core::mesh::MaterialMod::SlopeTriplanar { .. }));
            surface_mods.push(sculta_core::mesh::MaterialMod::SlopeTriplanar {
                top_color,
                side_color,
                top_roughness,
                side_roughness,
                slope_start,
                slope_end,
                height_start,
                height_end,
                noise_scale,
                noise_amp,
            });
        }
        if kw.contains_key("skin_pores") {
            let pore_strength = kw["skin_pores"].as_num(ctx)? as f32;
            if pore_strength > 0.0 {
                let pore_scale = kw_num(kw, &["pore_scale"], 140.0, ctx)? as f32;
                let warmth_variation = kw_num(kw, &["skin_warmth"], 0.12, ctx)? as f32;
                let oiliness = kw_num(kw, &["skin_oil"], 0.15, ctx)? as f32;
                surface_mods.retain(|m| !matches!(m, sculta_core::mesh::MaterialMod::SkinPores { .. }));
                surface_mods.push(sculta_core::mesh::MaterialMod::SkinPores {
                    pore_scale,
                    pore_strength,
                    warmth_variation,
                    oiliness,
                });
            }
        }
        edit_world_noise(kw, &mut surface_mods, ctx)?;
        edit_weathering(kw, &mut surface_mods, ctx)?;
        Ok(sculta_core::Material {
            name: mname,
            color: rgba,
            metallic: metallic.clamp(0.0, 1.0),
            roughness: roughness.clamp(0.0, 1.0),
            emissive,
            emissive_strength: emissive_strength.max(0.0),
            transmission: transmission.clamp(0.0, 1.0),
            ior: ior.clamp(1.0, 3.0),
            double_sided,
            clearcoat,
            clearcoat_roughness,
            sheen_color,
            sheen_roughness,
            alpha_cutoff,
            base_color_tex,
            emissive_tex,
            normal_tex,
            normal_scale,
            orm_tex,
            occlusion_tex: base.and_then(|b| b.occlusion_tex.clone()),
            occlusion_strength,
            translucency,
            sss,
            anisotropy,
            absorption,
            sss_color,
            surface_mods,
        })
    }

    fn apply_pipe_op(
        &mut self,
        mesh: Arc<PolyMesh>,
        op_name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        line: usize,
    ) -> Result<PolyMesh, String> {
        let (mut out, certs) = self.apply_pipe_op_certified(mesh, None, op_name, pos, kw, line)?;
        if let Some((si, mf)) = certs {
            out.add_certificates(si, mf);
        }
        Ok(out)
    }

    fn apply_pipe_op_certified(
        &mut self,
        mesh: Arc<PolyMesh>,
        known_certs: Option<(bool, bool)>,
        op_name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        line: usize,
    ) -> Result<(PolyMesh, Option<(bool, bool)>), String> {
        let (res, events) = sculta_core::boolean::with_tool_nudge_report(|| {
            if is_boolean_op(op_name) {
                self.apply_boolean_op_certified(mesh, known_certs, op_name, pos, kw, line)
                    .map(|(m, certs)| (m, Some(certs)))
            } else {
                self.apply_pipe_op_inner(Arc::unwrap_or_clone(mesh), op_name, pos, kw, line)
                    .map(|m| (m, None))
            }
        })
        .map_err(|err| attach_topic_usage_hint(op_name, err))?;
        if !events.is_empty() {
            let context = format!("line {line}: | {op_name}()");
            let target = self.current_target.as_deref().unwrap_or("result");
            if let Err(err) = self.scene.accept_boolean_nudges(&context, target, &events) {
                return Err(self.map_scene_err(&context, err));
            }
        }
        Ok(res)
    }

    fn apply_boolean_op_certified(
        &mut self,
        mesh: Arc<PolyMesh>,
        known_certs: Option<(bool, bool)>,
        op_name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        line: usize,
    ) -> Result<(PolyMesh, (bool, bool)), String> {
        let ctx = format!("line {line}: | {op_name}()");
        if let Some(allowed) = allowed_pipe_kwargs(op_name) {
            check_allowed_kwargs(&kw, allowed, &ctx)?;
        }
        check_positional_count(pos.len(), max_pipe_positional(op_name), allowed_pipe_kwargs(op_name), &ctx)?;
        let op_id = self.scene.next_op();
        let kind = match op_name {
            "add" | "union" => BoolOp::Union,
            "intersect" => BoolOp::Intersect,
            _ => BoolOp::Difference,
        };
        let operand = pos.first().or_else(|| kw.get("other")).ok_or(format!("{ctx}: missing operand"))?;
        // A list operand stands for its union: add/cut take every mesh as a tool;
        // intersect keeps what lies inside any of them.
        let mut others: Vec<PolyMesh> = match operand {
            Val::List(items) => mesh_list(items.clone(), &ctx)?,
            v => vec![v.as_mesh(&ctx)?],
        };
        if kind == BoolOp::Intersect && others.len() > 1 {
            let first = others.remove(0);
            let (u, _) = sculta_core::boolean::boolean_batch_owned_certified(
                first,
                None,
                &others,
                BoolOp::Union,
                None,
                op_id,
            )
            .map_err(|e| format!("{ctx}: {e}"))?;
            others = vec![u];
        }
        let placements = if let Some(at) = kw.get("at") {
            let pts = at.as_vec3_list(&ctx)?;
            // Lists of tools are nonempty. Each placement uses every tool in the batch.
            let max_points = MAX_BATCH_POINTS / others.len();
            if pts.len() > max_points {
                let count = if others.len() == 1 {
                    format!("at=[...] count {}", pts.len())
                } else {
                    format!("{} tools x {} placements", others.len(), pts.len())
                };
                return Err(format!(
                    "{ctx}: {count} exceeds limit ({MAX_BATCH_POINTS}). \
                     Split into batches of {max_points} or fewer placements, one call each"
                ));
            }
            pts
        } else {
            vec![Vec3::ZERO]
        };
        if placements.len() * others.len() > 1 {
            let tools: Vec<PolyMesh> = placements
                .iter()
                .flat_map(|&p| {
                    others.iter().map(move |o| {
                        let mut inst = o.clone();
                        if p.len_sq() > 1e-12 {
                            inst.translate(p);
                        }
                        inst
                    })
                })
                .collect();
            match Arc::try_unwrap(mesh) {
                Ok(owned) => sculta_core::boolean::boolean_batch_owned_certified(
                    owned,
                    known_certs,
                    &tools,
                    kind,
                    None,
                    op_id,
                )
                .map_err(|e| format!("{ctx}: {e}")),
                Err(shared) => sculta_core::boolean::boolean_batch_certified(
                    &shared,
                    known_certs,
                    &tools,
                    kind,
                    None,
                    op_id,
                )
                .map_err(|e| format!("{ctx}: {e}")),
            }
        } else if let (Some(&p), Some(o)) = (placements.first(), others.pop()) {
            let mut inst = o;
            if p.len_sq() > 1e-12 {
                inst.translate(p);
            }
            match Arc::try_unwrap(mesh) {
                Ok(owned) => sculta_core::boolean::boolean_op_owned_certified(
                    owned,
                    known_certs,
                    &inst,
                    kind,
                    None,
                    op_id,
                )
                .map_err(|e| format!("{ctx}: {e}")),
                Err(shared) => sculta_core::boolean::boolean_op_certified(
                    &shared,
                    known_certs,
                    &inst,
                    kind,
                    None,
                    op_id,
                )
                .map_err(|e| format!("{ctx}: {e}")),
            }
        } else {
            let out = Arc::unwrap_or_clone(mesh);
            let certs = known_certs.unwrap_or((false, false));
            Ok((out, certs))
        }
    }

    fn apply_pipe_op_inner(
        &mut self,
        mut mesh: PolyMesh,
        op_name: &str,
        pos: Vec<Val>,
        kw: HashMap<String, Val>,
        line: usize,
    ) -> Result<PolyMesh, String> {
        let ctx = format!("line {line}: | {op_name}()");
        if let Some(allowed) = allowed_pipe_kwargs(op_name) {
            check_allowed_kwargs(&kw, allowed, &ctx)?;
        }
        check_positional_count(
            pos.len(),
            max_pipe_positional(op_name),
            allowed_pipe_kwargs(op_name),
            &ctx,
        )?;
        let op_id = self.scene.next_op();
        match op_name {
            "bevel" => {
                let sel_s = kw
                    .get("edges")
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing edges selector"))?
                    .as_str(&ctx)?;
                let sel = EdgeSelector::parse_simple(sel_s).map_err(|e| format!("{ctx}: {e}"))?;
                let w = kw
                    .get("w")
                    .or_else(|| kw.get("width"))
                    .or_else(|| kw.get("r"))
                    .or_else(|| kw.get("radius"))
                    .or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: missing width"))?
                    .as_num(&ctx)?;
                let segs = whole_count(
                    kw.get("segs")
                        .or_else(|| kw.get("segments"))
                        .or_else(|| pos.get(2))
                        .map(|v| v.as_num(&ctx))
                        .transpose()?
                        .unwrap_or(1.0),
                    &ctx,
                )?;
                let (out, warn) =
                    sculta_core::ops::bevel_edges_with_warning(&mesh, &sel, w, segs, op_id)
                        .map_err(|e| format!("{ctx}: {e}"))?;
                if let Some(msg) = warn {
                    let loc = match self.current_target.as_deref() {
                        Some(part) => format!("line {line} ('{part}'): {msg}"),
                        None => format!("line {line}: {msg}"),
                    };
                    self.scene.push_warning(loc);
                }
                Ok(out)
            }
            "shell" => {
                let t = kw
                    .get("t")
                    .or_else(|| kw.get("thickness"))
                    .or_else(|| kw.get("wall"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing thickness"))?
                    .as_num(&ctx)?;
                let open_top = kw
                    .get("open_top")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(true);
                sculta_core::ops::shell_solid(&mesh, t, open_top, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            "extrude" => {
                let sel_s = kw
                    .get("faces")
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing faces selector"))?
                    .as_str(&ctx)?;
                let sel = FaceSelector::parse_simple(sel_s).map_err(|e| format!("{ctx}: {e}"))?;
                let dist = kw
                    .get("dist")
                    .or_else(|| kw.get("d"))
                    .or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: missing dist"))?
                    .as_num(&ctx)?;
                sculta_core::ops::extrude_faces(&mesh, &sel, dist, None, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            "inset" => {
                let sel_s = kw
                    .get("faces")
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing faces selector"))?
                    .as_str(&ctx)?;
                let sel = FaceSelector::parse_simple(sel_s).map_err(|e| format!("{ctx}: {e}"))?;
                let amt = kw
                    .get("amt")
                    .or_else(|| kw.get("amount"))
                    .or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: missing amount"))?
                    .as_num(&ctx)?;
                let depth = kw
                    .get("depth")
                    .or_else(|| pos.get(2))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                sculta_core::ops::inset_faces(&mesh, &sel, amt, depth, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            "subsurf" | "subdiv" => {
                let lv = kw
                    .get("levels")
                    .or_else(|| kw.get("level"))
                    .or_else(|| kw.get("n"))
                    .or_else(|| pos.first())
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(1.0);
                let lv = whole_count(lv, &ctx)?;
                warn_if_clamped(self.scene, "subsurf", "levels", lv, 0, 4);
                let crease_deg = if let Some(cv) = kw.get("crease").or_else(|| pos.get(1)) {
                    match cv {
                        Val::Bool(true) => Some(55.0),
                        Val::Bool(false) => None,
                        Val::Num(deg) if deg.is_finite() && *deg > 0.0 => Some(*deg),
                        Val::Num(deg) if deg.is_finite() && *deg <= 0.0 => None,
                        _ => {
                            return Err(format!(
                                "{ctx}: invalid crease value (expected bool or finite angle in degrees)"
                            ))
                        }
                    }
                } else {
                    None
                };
                let eff_lv = lv.min(4);
                if self.scene.max_faces_per_part > 0 && eff_lv > 0 {
                    let corners: usize = mesh.faces.iter().map(|f| f.verts.len()).sum();
                    let est_faces =
                        corners.saturating_mul(4usize.saturating_pow((eff_lv - 1) as u32));
                    if est_faces > self.scene.max_faces_per_part {
                        return Err(format!(
                            "{ctx}: subsurf({lv}) would produce ~{est_faces} faces, exceeding max_faces_per_part ({})",
                            self.scene.max_faces_per_part
                        ));
                    }
                }
                Ok(sculta_core::ops::subsurf_catmull_clark_creased(
                    &mesh, lv, crease_deg, op_id,
                ))
            }
            "move" | "translate" => {
                let v = if pos.len() == 1 {
                    pos[0].as_vec3(&ctx)?
                } else {
                    Vec3::new(
                        pos.first()
                            .map(|v| v.as_num(&ctx))
                            .transpose()?
                            .unwrap_or(0.0),
                        pos.get(1)
                            .map(|v| v.as_num(&ctx))
                            .transpose()?
                            .unwrap_or(0.0),
                        pos.get(2)
                            .map(|v| v.as_num(&ctx))
                            .transpose()?
                            .unwrap_or(0.0),
                    )
                };
                mesh.translate(v);
                Ok(mesh)
            }
            "rot" | "rotate" => {
                let rx = pos
                    .first()
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                let ry = pos
                    .get(1)
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                let rz = pos
                    .get(2)
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                mesh.rotate_deg(rx, ry, rz);
                Ok(mesh)
            }
            "scale" => {
                let sx = pos
                    .first()
                    .ok_or(format!("{ctx}: missing scale"))?
                    .as_num(&ctx)?;
                let sy = pos
                    .get(1)
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(sx);
                let sz = pos
                    .get(2)
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(sy);
                if !sx.is_finite()
                    || !sy.is_finite()
                    || !sz.is_finite()
                    || sx.abs() <= 1e-9
                    || sy.abs() <= 1e-9
                    || sz.abs() <= 1e-9
                {
                    return Err(format!(
                        "{ctx}: scale requires non-zero finite axes (sx={sx}, sy={sy}, sz={sz})"
                    ));
                }
                mesh.scale(Vec3::new(sx, sy, sz));
                Ok(mesh)
            }
            "align_z0" => {
                let z = pos
                    .first()
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                let bb = mesh.aabb();
                if bb.is_valid() {
                    mesh.translate(Vec3::new(0.0, 0.0, z - bb.min.z));
                }
                Ok(mesh)
            }
            "align" => {
                let ax = kw
                    .get("axis")
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing axis"))?
                    .as_str(&ctx)?
                    .chars()
                    .next()
                    .ok_or_else(|| format!("{ctx}: invalid axis '' (use x, y, z)"))?;
                let mode = kw
                    .get("mode")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_str(&ctx))
                    .transpose()?
                    .unwrap_or("min");
                let val = kw
                    .get("val")
                    .or_else(|| kw.get("to"))
                    .or_else(|| pos.get(2))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                sculta_core::spatial::align_mesh(&mut mesh, ax, mode, val)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                Ok(mesh)
            }
            "on" | "place_on" => {
                let base = pos
                    .first()
                    .or_else(|| kw.get("base"))
                    .ok_or(format!("{ctx}: missing base part"))?
                    .as_mesh(&ctx)?;
                let gap = kw
                    .get("gap")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                sculta_core::spatial::place_on_mesh(&mut mesh, &base, gap);
                Ok(mesh)
            }
            "mat" | "material" => {
                let mname = kw
                    .get("name")
                    .or_else(|| pos.first())
                    .map(|v| v.as_str(&ctx))
                    .transpose()?
                    .unwrap_or("mat")
                    .to_string();
                let preset = self.mat_defs.get(&mname).cloned();
                let mat = self.build_material_val(&pos, &kw, preset.as_ref(), &ctx)?;
                let tag_filter = kw
                    .get("faces")
                    .or_else(|| kw.get("tag"))
                    .map(|v| v.as_str(&ctx))
                    .transpose()?;
                if preset.is_none()
                    && (pos.len() == 1 || (pos.is_empty() && kw.contains_key("name")))
                    && kw
                        .keys()
                        .all(|k| matches!(k.as_str(), "name" | "faces" | "tag"))
                {
                    self.name_only_mats
                        .entry(mat.name.clone())
                        .or_insert_with(|| NameOnlyMaterial {
                            line,
                            material: mat.clone(),
                            used: false,
                            other_owner: None,
                        });
                }
                mesh.assign_material(mat, tag_filter);
                Ok(mesh)
            }
            "color" => {
                let mut rgba = if pos.len() == 1 {
                    pos[0].as_rgba(&ctx)?
                } else {
                    let r = pos
                        .first()
                        .ok_or(format!("{ctx}: missing r"))?
                        .as_num(&ctx)? as f32;
                    let g = pos
                        .get(1)
                        .ok_or(format!("{ctx}: missing g"))?
                        .as_num(&ctx)? as f32;
                    let b = pos
                        .get(2)
                        .ok_or(format!("{ctx}: missing b"))?
                        .as_num(&ctx)? as f32;
                    let a = pos
                        .get(3)
                        .map(|v| v.as_num(&ctx))
                        .transpose()?
                        .unwrap_or(1.0) as f32;
                    [r, g, b, a]
                };
                if let Some(av) = kw
                    .get("alpha")
                    .or_else(|| kw.get("opacity"))
                    .or_else(|| kw.get("a"))
                {
                    rgba[3] = av.as_num(&ctx)? as f32;
                }
                rgba = [
                    rgba[0].clamp(0.0, 1.0),
                    rgba[1].clamp(0.0, 1.0),
                    rgba[2].clamp(0.0, 1.0),
                    rgba[3].clamp(0.0, 1.0),
                ];
                let tag_filter = kw
                    .get("faces")
                    .or_else(|| kw.get("tag"))
                    .map(|v| v.as_str(&ctx))
                    .transpose()?;
                let name = if rgba[3] < 1.0 - 1e-4 {
                    format!(
                        "rgba_{:.2}_{:.2}_{:.2}_{:.2}",
                        rgba[0], rgba[1], rgba[2], rgba[3]
                    )
                } else {
                    format!("rgb_{:.2}_{:.2}_{:.2}", rgba[0], rgba[1], rgba[2])
                };
                let mat = sculta_core::Material {
                    name,
                    color: rgba,
                    metallic: 0.0,
                    roughness: 0.5,
                    ..Default::default()
                };
                mesh.assign_material(mat, tag_filter);
                Ok(mesh)
            }
            "mirror" => {
                let ax = pos
                    .first()
                    .or_else(|| kw.get("axis"))
                    .ok_or(format!("{ctx}: missing axis"))?
                    .as_str(&ctx)?
                    .chars()
                    .next()
                    .ok_or_else(|| format!("{ctx}: invalid axis '' (use x, y, z)"))?;
                let u = kw
                    .get("union")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(true);
                sculta_core::ops::mirror_mesh(&mesh, ax, u, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            "pattern_linear" | "array" => {
                let cnt = whole_count(
                    kw.get("count")
                        .or_else(|| kw.get("n"))
                        .or_else(|| pos.first())
                        .ok_or(format!("{ctx}: missing count"))?
                        .as_num(&ctx)?,
                    &ctx,
                )?;
                let step = kw
                    .get("step")
                    .or_else(|| pos.get(1))
                    .ok_or(format!("{ctx}: missing step (dx,dy,dz)"))?
                    .as_vec3(&ctx)?;
                let u = kw
                    .get("union")
                    .or_else(|| pos.get(2))
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(true);
                sculta_core::ops::array_linear_bounded(
                    &mesh,
                    cnt,
                    step,
                    u,
                    self.scene.max_faces_per_part,
                    op_id,
                )
                .map_err(|e| format!("{ctx}: {e}"))
            }
            "pattern_radial" | "radial" => {
                let cnt = whole_count(
                    kw.get("count")
                        .or_else(|| kw.get("n"))
                        .or_else(|| pos.first())
                        .ok_or(format!("{ctx}: missing count"))?
                        .as_num(&ctx)?,
                    &ctx,
                )?;
                let (pos_r, pos_u) = match pos.get(1) {
                    Some(Val::Bool(_)) => (None, pos.get(1)),
                    Some(_) => (pos.get(1), pos.get(2)),
                    None => (None, None),
                };
                let radius = kw
                    .get("r")
                    .or_else(|| kw.get("radius"))
                    .or(pos_r)
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                let axis = axis_letter(kw.get("axis"), &ctx)?;
                let u = kw
                    .get("union")
                    .or(pos_u)
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(true);
                sculta_core::ops::array_radial_ex_bounded(
                    &mesh,
                    cnt,
                    radius,
                    axis,
                    u,
                    self.scene.max_faces_per_part,
                    op_id,
                )
                .map_err(|e| format!("{ctx}: {e}"))
            }
            "decimate" | "lod" => {
                let ratio = kw
                    .get("ratio")
                    .or_else(|| pos.first())
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.5);
                let target_faces = kw
                    .get("faces")
                    .or_else(|| kw.get("target_faces"))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .map(|x| x.max(4.0) as usize);
                sculta_core::ops::decimate_mesh(&mesh, ratio, target_faces, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            "smooth" => {
                let angle = kw
                    .get("angle")
                    .or_else(|| pos.first())
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(35.0);
                let weighted = kw
                    .get("weighted")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(true);
                mesh.smooth_angle_deg = Some(angle.clamp(0.0, 180.0));
                mesh.weighted_normals = weighted;
                Ok(mesh)
            }
            "flat" => {
                mesh.smooth_angle_deg = None;
                mesh.weighted_normals = false;
                Ok(mesh)
            }
            "pivot" => {
                let v = kw
                    .get("at")
                    .or_else(|| kw.get("mode"))
                    .or_else(|| pos.first())
                    .ok_or(format!(
                        "{ctx}: missing pivot (\"origin\", \"center\", \"base\" or (x, y, z))"
                    ))?;
                mesh.pivot = Some(v.as_pivot(&ctx)?);
                Ok(mesh)
            }
            "solidify" => {
                let t = kw
                    .get("t")
                    .or_else(|| kw.get("thickness"))
                    .or_else(|| pos.first())
                    .ok_or(format!("{ctx}: missing thickness"))?
                    .as_num(&ctx)?;
                let offset = kw
                    .get("offset")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(-1.0);
                let open_top = kw
                    .get("open_top")
                    .or_else(|| pos.get(2))
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(false);
                sculta_core::deform::solidify_mesh(&mesh, t, offset, open_top, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            "deform" => {
                let mode = kw
                    .get("mode")
                    .or_else(|| pos.first())
                    .ok_or(format!(
                        "{ctx}: missing deform mode (bend|twist|taper|curve|lattice)"
                    ))?
                    .as_str(&ctx)?;
                // The parameter each positional argument fills, as the arms below read them: the 3rd is
                // the angle for bend and twist and the factor for taper. Any other mode is left unchecked
                // so that deform_simple reports it as unknown.
                let slots: Option<&[&str]> = match mode.to_lowercase().as_str() {
                    "curve" => Some(&["mode", "path", "axis"]),
                    "lattice" => Some(&["mode", "corners"]),
                    "bend" | "twist" => Some(&["mode", "axis", "angle"]),
                    "taper" => Some(&["mode", "axis", "factor"]),
                    _ => None,
                };
                if let Some(slots) = slots {
                    check_positional_slots(pos.len(), slots, &kw, &ctx)?;
                }
                match mode.to_lowercase().as_str() {
                    "curve" => {
                        let path = kw
                            .get("path")
                            .or_else(|| pos.get(1))
                            .ok_or(format!("{ctx}: deform('curve') missing path=[(x,y,z),...]"))?
                            .as_vec3_list(&ctx)?;
                        let axis = axis_letter(kw.get("axis").or_else(|| pos.get(2)), &ctx)?;
                        sculta_core::deform::deform_curve(&mesh, &path, axis, op_id)
                            .map_err(|e| format!("{ctx}: {e}"))
                    }
                    "lattice" => {
                        let pts = kw
                            .get("corners")
                            .or_else(|| pos.get(1))
                            .ok_or(format!("{ctx}: deform('lattice') missing 8 corner points"))?
                            .as_vec3_list(&ctx)?;
                        let corners: [Vec3; 8] = pts.try_into().map_err(|pts: Vec<Vec3>| {
                            format!(
                                "{ctx}: deform('lattice') requires exactly 8 corner points, got {}",
                                pts.len()
                            )
                        })?;
                        sculta_core::deform::deform_lattice(&mesh, &corners, op_id)
                            .map_err(|e| format!("{ctx}: {e}"))
                    }
                    _ => {
                        let axis = axis_letter(kw.get("axis").or_else(|| pos.get(1)), &ctx)?;
                        let angle = kw
                            .get("angle")
                            .or_else(|| pos.get(2))
                            .map(|v| v.as_num(&ctx))
                            .transpose()?
                            .unwrap_or(45.0);
                        let factor = kw
                            .get("factor")
                            .or_else(|| pos.get(2))
                            .map(|v| v.as_num(&ctx))
                            .transpose()?
                            .unwrap_or(0.5);
                        let subdivs = whole_count(
                            kw.get("subdivs")
                                .map(|v| v.as_num(&ctx))
                                .transpose()?
                                .unwrap_or(0.0),
                            &ctx,
                        )?;
                        sculta_core::deform::deform_simple(
                            &mesh, mode, axis, angle, factor, subdivs, op_id,
                        )
                        .map_err(|e| format!("{ctx}: {e}"))
                    }
                }
            }
            "displace" => {
                check_positional_slots(
                    pos.len(),
                    &["scale", "strength", "octaves", "seed", "z_only"],
                    &kw,
                    &ctx,
                )?;
                let scale = kw
                    .get("scale")
                    .or_else(|| pos.first())
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(1.0);
                if !scale.is_finite() {
                    return Err(format!("{ctx}: scale must be finite (got {scale})"));
                }
                let strength = kw
                    .get("strength")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.1);
                if !strength.is_finite() {
                    return Err(format!("{ctx}: strength must be finite (got {strength})"));
                }
                let octaves_f = kw
                    .get("octaves")
                    .or_else(|| pos.get(2))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(4.0);
                let octaves = whole_count_named(octaves_f, "octaves", &ctx)?.clamp(1, 8) as u32;
                let seed_f = kw
                    .get("seed")
                    .or_else(|| pos.get(3))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                if !seed_f.is_finite()
                    || seed_f < 0.0
                    || seed_f.fract() != 0.0
                    || seed_f > u32::MAX as f64
                {
                    return Err(format!(
                        "{ctx}: seed must be an integer in 0..={} (got {seed_f})",
                        u32::MAX
                    ));
                }
                let seed = seed_f as u32;
                let z_only = kw
                    .get("z_only")
                    .or_else(|| pos.get(4))
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(false);
                Ok(sculta_core::deform::displace_noise(
                    &mesh, scale, strength, octaves, seed, z_only,
                ))
            }
            "displace_tex" => self.op_displace_tex(mesh, &pos, &kw, &ctx),
            "weight_mask" => self.op_weight_mask(mesh, &pos, &kw, &ctx),
            "unwrap" | "uv" => {
                let angle = kw
                    .get("angle")
                    .or_else(|| pos.first())
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(45.0);
                let margin = kw
                    .get("margin")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.01) as f32;
                let stats = sculta_core::uv::unwrap_lscm(&mut mesh, angle, margin)
                    .map_err(|e| format!("{ctx}: {e}"))?;
                self.scene.push_note(format!(
                    "uv: charts={} util={:.1}% stretch={:.3} inv={}",
                    stats.charts,
                    stats.utilization * 100.0,
                    stats.mean_stretch,
                    stats.inverted_tris
                ));
                Ok(mesh)
            }
            "shrinkwrap" => self.op_shrinkwrap(mesh, &pos, &kw, &ctx),
            "bridge" => op_bridge(mesh, &pos, &kw, op_id, &ctx),
            "lattice" => op_lattice(mesh, &pos, &kw, &ctx),
            "uv_project" => op_uv_project(mesh, &pos, &kw, &ctx),
            "bake_ao" => op_bake_ao(mesh, &pos, &kw, &ctx),
            "bake_curvature" => op_bake_curvature(mesh, &ctx),
            "edge_wear" => op_edge_wear(mesh, &pos, &kw, &ctx),
            "tangents" => {
                let mode_s = kw
                    .get("mode")
                    .or_else(|| pos.first())
                    .map(|v| v.as_str(&ctx))
                    .transpose()?
                    .unwrap_or("mikk");
                match mode_s.trim().to_ascii_lowercase().as_str() {
                    "mikk" | "uv" | "auto" => {
                        if kw.contains_key("origin")
                            || kw.contains_key("at")
                            || kw.contains_key("axis")
                            || pos.len() > 1
                        {
                            return Err(format!(
                                "{ctx}: origin=/axis= apply only to tangents(\"radial\", origin=, axis=)"
                            ));
                        }
                        mesh.set_tangent_mode(Some(sculta_core::TangentMode::Mikk));
                    }
                    "radial" | "spun" | "aniso_radial" => {
                        let (def_orig, def_axis) = mesh.infer_radial_axis();
                        let origin = kw
                            .get("origin")
                            .or_else(|| kw.get("at"))
                            .or_else(|| pos.get(1))
                            .map(|v| v.as_vec3(&ctx))
                            .transpose()?
                            .unwrap_or(def_orig);
                        let axis = if let Some(av) = kw.get("axis").or_else(|| pos.get(2)) {
                            parse_dir_vec(av, &ctx)?
                        } else {
                            def_axis
                        };
                        if axis.len_sq() <= 1e-18 {
                            return Err(format!("{ctx}: axis vector must be non-zero"));
                        }
                        mesh.set_tangent_mode(Some(sculta_core::TangentMode::Radial {
                            origin,
                            axis: axis.normalized(),
                        }));
                    }
                    other => {
                        return Err(format!(
                            "{ctx}: unknown tangent mode '{other}' (expected \"mikk\" or \"radial\")"
                        ));
                    }
                }
                Ok(mesh)
            }
            "decal_anchor" | "anchor" => {
                let anchor = parse_decal_anchor_val(&pos, &kw, Some(&mesh), &ctx)?;
                mesh.add_decal_anchor(anchor);
                Ok(mesh)
            }
            "vcolor" | "bake_color" => {
                let mut params = sculta_core::ops::VColorParams::default();
                if let Some(cv) = kw.get("color").or_else(|| pos.first()) {
                    params.color = Some(cv.as_rgba(&ctx)?);
                }
                if let Some(lv) = kw.get("low") {
                    params.low = Some(lv.as_rgba(&ctx)?);
                }
                if let Some(hv) = kw.get("high") {
                    params.high = Some(hv.as_rgba(&ctx)?);
                }
                if params.low.is_some() != params.high.is_some() {
                    return Err(format!(
                        "{ctx}: gradient requires both low= and high= colors"
                    ));
                }
                if let Some(axv) = kw.get("axis") {
                    let s = axv.as_str(&ctx)?;
                    params.axis = match s.to_ascii_lowercase().as_str() {
                        "x" => 0,
                        "y" => 1,
                        "z" => 2,
                        _ => return Err(format!("{ctx}: axis must be x, y, or z (got '{s}')")),
                    };
                }
                if let Some(sv) = kw.get("sun") {
                    params.sun = Some(sv.as_vec3(&ctx)?);
                }
                if let Some(shv) = kw.get("shadow") {
                    params.shadow = Some(shv.as_rgba(&ctx)?);
                }
                if let Some(av) = kw.get("ambient") {
                    params.ambient = av.as_num(&ctx)? as f32;
                }
                if let Some(stv) = kw.get("steps") {
                    params.steps = whole_count(stv.as_num(&ctx)?, &ctx)? as u32;
                }
                if let Some(aov) = kw.get("ao") {
                    params.ao = aov.as_num(&ctx)? as f32;
                }
                if let Some(fv) = kw.get("faces") {
                    let sel_s = fv.as_str(&ctx)?;
                    params.selector =
                        Some(FaceSelector::parse_simple(sel_s).map_err(|e| format!("{ctx}: {e}"))?);
                }
                if let Some(mv) = kw.get("multiply") {
                    params.multiply = mv.as_bool(&ctx)?;
                }
                sculta_core::ops::op_vcolor(&mesh, &params).map_err(|e| format!("{ctx}: {e}"))
            }
            "remesh" => {
                let vs = kw
                    .get("voxel_size")
                    .or_else(|| kw.get("size"))
                    .or_else(|| pos.first())
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                sculta_core::remesh::remesh_voxel(&mesh, vs, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            "bisect" => {
                let n = kw
                    .get("normal")
                    .or_else(|| pos.first())
                    .map(|v| v.as_vec3(&ctx))
                    .transpose()?
                    .unwrap_or(Vec3::Z);
                let offset = kw
                    .get("offset")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_num(&ctx))
                    .transpose()?
                    .unwrap_or(0.0);
                let clear_inner = kw
                    .get("clear_inner")
                    .or_else(|| pos.get(2))
                    .map(|v| v.as_bool(&ctx))
                    .transpose()?
                    .unwrap_or(false);
                sculta_core::remesh::bisect_mesh(&mesh, n, offset, clear_inner, op_id)
                    .map_err(|e| format!("{ctx}: {e}"))
            }
            "group" => {
                let path = kw
                    .get("path")
                    .or_else(|| kw.get("name"))
                    .or_else(|| pos.first())
                    .ok_or(format!(
                        "{ctx}: missing group path (e.g. | group(\"pavilion/drum\"))"
                    ))?
                    .as_str(&ctx)?;
                let pivot = kw.get("pivot").map(|v| v.as_pivot(&ctx)).transpose()?;
                self.pending_group = Some((path.to_string(), pivot));
                Ok(mesh)
            }
            _ => Err(format!(
                "{ctx}: unknown pipeline op '{op_name}'{}",
                unknown_name_hint(op_name, PIPE_OP_NAMES)
            )),
        }
    }
}

pub fn eval_pipe(scene: &mut Scene, src: &str) -> Result<(), String> {
    eval_pipe_typed(scene, src).map_err(|e| e.to_string())
}

fn parse_dir_vec(v: &Val, ctx: &str) -> Result<Vec3, String> {
    if let Ok(vec) = v.as_vec3(ctx) {
        return Ok(vec);
    }
    let s = v.as_str(ctx)?;
    match s.trim().to_ascii_lowercase().as_str() {
        "x" | "+x" | "right" => Ok(Vec3::X),
        "-x" | "left" => Ok(-Vec3::X),
        "y" | "+y" | "back" => Ok(Vec3::Y),
        "-y" | "front" => Ok(-Vec3::Y),
        "z" | "+z" | "top" => Ok(Vec3::Z),
        "-z" | "bottom" => Ok(-Vec3::Z),
        _ => Err(format!(
            "{ctx}: expected direction vector (x,y,z) or axis/face name (x, y, z, top, bottom, front, back, left, right), got '{s}'"
        )),
    }
}

fn parse_decal_anchor_val(
    pos: &[Val],
    kw: &HashMap<String, Val>,
    target_mesh: Option<&PolyMesh>,
    ctx: &str,
) -> Result<sculta_core::DecalAnchor, String> {
    let name = kw
        .get("name")
        .or_else(|| pos.first())
        .ok_or_else(|| format!("{ctx}: missing anchor name"))?
        .as_str(ctx)?
        .to_string();
    let size_val = kw
        .get("size")
        .or_else(|| pos.get(1))
        .ok_or_else(|| format!("{ctx}: missing size=(width, height[, depth])"))?;
    let size: [f64; 3] = match size_val {
        Val::List(items) if items.len() == 2 => {
            let w = items[0].as_num(ctx)?;
            let h = items[1].as_num(ctx)?;
            let d = (0.25 * w.min(h)).max(1e-3);
            [w, h, d]
        }
        _ => {
            let v = size_val.as_vec3(ctx)?;
            [v.x, v.y, v.z]
        }
    };
    let normal = if let Some(nv) = kw.get("normal").or_else(|| pos.get(3)) {
        parse_dir_vec(nv, ctx)?
    } else {
        Vec3::Z
    };
    let origin = if let Some(av) = kw
        .get("at")
        .or_else(|| kw.get("origin"))
        .or_else(|| pos.get(2))
    {
        av.as_vec3(ctx)?
    } else if let Some(m) = target_mesh.filter(|m| !m.verts.is_empty()) {
        let bb = m.aabb();
        let c = bb.center();
        let n_unit = if normal.len_sq() > 1e-18 {
            normal.normalized()
        } else {
            Vec3::Z
        };
        let half = bb.size() * 0.5;
        let reach = n_unit.x.abs() * half.x + n_unit.y.abs() * half.y + n_unit.z.abs() * half.z;
        c + n_unit * reach
    } else {
        return Err(format!("{ctx}: missing at=(x,y,z) anchor position"));
    };
    let up = kw
        .get("up")
        .or_else(|| pos.get(4))
        .map(|uv| parse_dir_vec(uv, ctx))
        .transpose()?;
    let mode = kw
        .get("mode")
        .or_else(|| pos.get(5))
        .map(|mv| mv.as_str(ctx).map(str::to_string))
        .transpose()?;
    sculta_core::DecalAnchor::try_new(name, origin, normal, up, size, mode)
        .map_err(|e| format!("{ctx}: {e}"))
}

pub fn eval_pipe_typed(scene: &mut Scene, src: &str) -> Result<(), crate::LangError> {
    crate::eval_script_typed(scene, crate::Dialect::Pipe, src).map(|_| ())
}

pub(crate) fn eval_pipe_inner(scene: &mut Scene, src: &str) -> Result<(), crate::LangError> {
    #[cfg(not(target_arch = "wasm32"))]
    let expanded_src;
    #[cfg(not(target_arch = "wasm32"))]
    let src = if src.contains("include") {
        let mut roots: Vec<std::path::PathBuf> = Vec::new();
        if let Some(r) = &scene.fs_import_root {
            roots.push(r.clone());
        }
        roots.extend_from_slice(scene.fs_import_roots());
        let base_dir = scene
            .fs_import_root
            .clone()
            .or_else(|| scene.fs_import_roots().first().cloned())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        expanded_src =
            crate::include::expand_includes(src, &base_dir, &roots, scene.allow_fs_import)
                .map_err(crate::LangError::Message)?;
        expanded_src.as_str()
    } else {
        src
    };
    let toks = tokenize(src).map_err(crate::LangError::Message)?;
    let mut vars = HashMap::new();
    for (k, &v) in scene.scalars() {
        vars.insert(k.clone(), Val::Num(v));
    }
    let mut p = Parser {
        toks,
        pos: 0,
        depth: 0,
        stmts: 0,
        comp_steps: 0,
        join_bytes_left: MAX_JOIN_BYTES,
        macro_depth: 0,
        macro_calls: 0,
        scene,
        vars,
        macros: HashMap::new(),
        last_stmt_bare_selector: None,
        current_target: None,
        pending_group: None,
        bool_read_depth: 0,
        consumed_reads: Vec::new(),
        refined_reads: Vec::new(),
        invariant_err: None,
        name_only_mats: HashMap::new(),
        mat_defs: HashMap::new(),
    };
    p.run().map_err(|msg| {
        p.invariant_err
            .take()
            .unwrap_or(crate::LangError::Message(msg))
    })
}
