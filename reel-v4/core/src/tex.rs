//! 8-bit grey pictures (PGM) used as textures.
use crate::m::mix;
pub struct Tex { pub w: usize, pub h: usize, pub d: Vec<u8> }
impl Tex {
    pub fn load(path: &str) -> Result<Tex, String> {
        let b = std::fs::read(path).map_err(|e| format!("texture {path}: {e}"))?;
        let mut i = 0;
        let mut tok: Vec<String> = vec![];
        while tok.len() < 4 {
            while i < b.len() && b[i].is_ascii_whitespace() { i += 1 }
            let s = i;
            while i < b.len() && !b[i].is_ascii_whitespace() { i += 1 }
            if s == i { return Err(format!("texture {path}: not a P5 PGM file")) }
            tok.push(String::from_utf8_lossy(&b[s..i]).to_string())
        }
        let n = |i: usize| tok[i].parse::<usize>().map_err(|_| format!("texture {path}: bad header"));
        let (w, h) = (n(1)?, n(2)?);
        if tok[0] != "P5" || b.len() < i + 1 + w * h { return Err(format!("texture {path}: not a whole 8-bit P5 PGM file")) }
        Ok(Tex { w, h, d: b[i + 1..].to_vec() })
    }
    /// Smooth sample, 0 outside. `u` right, `w` down, both 0..1.
    pub fn s(&self, u: f32, w: f32) -> f32 {
        if !(0. ..1.).contains(&u) || !(0. ..1.).contains(&w) { return 0. }
        let (x, y) = ((u * self.w as f32 - 0.5).max(0.), (w * self.h as f32 - 0.5).max(0.));
        let (i, j) = (x as usize, y as usize);
        let (a, b) = (x - i as f32, y - j as f32);
        let g = |i: usize, j: usize| self.d[j.min(self.h - 1) * self.w + i.min(self.w - 1)] as f32 / 255.;
        mix(mix(g(i, j), g(i + 1, j), a), mix(g(i, j + 1), g(i + 1, j + 1), a), b)
    }
}
