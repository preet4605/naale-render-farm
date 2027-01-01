//! Film files: JSON plus `//` comments and trailing commas. Every mistake stops with the place it was made.
use reelcore::m::*;
use std::cell::RefCell;

#[derive(Clone, Debug, PartialEq)]
pub enum J { Null, Bool(bool), Num(f64), Str(String), Arr(Vec<J>), Obj(Vec<(String, J)>) }

/// Cast entries that came from a library file: (start of the path, file, keys the film itself wrote).
static FROM_FILE: std::sync::Mutex<Vec<(String, String, Vec<String>)>> = std::sync::Mutex::new(Vec::new());
pub fn from_file(at: &str, file: &str, own: Vec<String>) { if let Ok(mut l) = FROM_FILE.lock() { l.push((at.to_string(), file.to_string(), own)) } }
/// The place of a mistake, naming the library file when the wrong word is written there and not in the film.
fn place(path: &str) -> String {
    if let Ok(l) = FROM_FILE.lock() {
        for (at, file, own) in l.iter() {
            let Some(rest) = path.strip_prefix(at.as_str()).and_then(|r| r.strip_prefix('.')) else { continue };
            let key = rest.split(['.', '[']).next().unwrap_or("");
            if !own.iter().any(|k| k == key) { return format!("{file} -> {rest} (used by {at})") }
        }
    }
    path.to_string()
}
pub fn fail(path: &str, msg: &str) -> ! {
    eprintln!("ERROR at {}: {msg}", place(path));
    std::process::exit(2)
}
thread_local! { static NOTES: RefCell<Vec<String>> = const { RefCell::new(vec![]) } }

struct P<'a> { b: &'a [u8], i: usize }
impl P<'_> {
    fn at(&self) -> String { let l = self.b[..self.i.min(self.b.len())].iter().filter(|c| **c == b'\n').count() + 1; format!("line {l}") }
    fn ws(&mut self) {
        loop {
            while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() { self.i += 1 }
            if self.b[self.i..].starts_with(b"//") { while self.i < self.b.len() && self.b[self.i] != b'\n' { self.i += 1 } } else { return }
        }
    }
    fn val(&mut self) -> Result<J, String> {
        self.ws();
        let Some(&c) = self.b.get(self.i) else { return Err(format!("{}: the file ends too early (a bracket is not closed)", self.at())) };
        match c {
            b'{' => {
                self.i += 1;
                let mut o: Vec<(String, J)> = vec![];
                loop {
                    self.ws();
                    if self.b.get(self.i) == Some(&b'}') { self.i += 1; return Ok(J::Obj(o)) }
                    if self.b.get(self.i) != Some(&b'"') { return Err(format!("{}: expected a \"key\" or a closing brace", self.at())) }
                    let k = self.string()?;
                    if o.iter().any(|(q, _)| *q == k) { return Err(format!("{}: \"{k}\" is given twice", self.at())) }
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') { return Err(format!("{}: expected : after \"{k}\"", self.at())) }
                    self.i += 1;
                    let v = self.val()?;
                    o.push((k, v));
                    self.ws();
                    match self.b.get(self.i) { Some(b',') => self.i += 1, Some(b'}') => {}, _ => return Err(format!("{}: expected , or a closing brace", self.at())) }
                }
            }
            b'[' => {
                self.i += 1;
                let mut a = vec![];
                loop {
                    self.ws();
                    if self.b.get(self.i) == Some(&b']') { self.i += 1; return Ok(J::Arr(a)) }
                    a.push(self.val()?);
                    self.ws();
                    match self.b.get(self.i) { Some(b',') => self.i += 1, Some(b']') => {}, _ => return Err(format!("{}: expected , or ]", self.at())) }
                }
            }
            b'"' => Ok(J::Str(self.string()?)),
            _ => {
                let s = self.i;
                while self.i < self.b.len() && !b",]}: \t\r\n/".contains(&self.b[self.i]) { self.i += 1 }
                let w = String::from_utf8_lossy(&self.b[s..self.i]).to_string();
                match w.as_str() { "true" => Ok(J::Bool(true)), "false" => Ok(J::Bool(false)), "null" => Ok(J::Null), _ => w.parse::<f64>().ok().filter(|x| x.is_finite()).map(J::Num).ok_or(format!("{}: can't read '{w}' (words need \"quotes\")", self.at())) }
            }
        }
    }
    fn string(&mut self) -> Result<String, String> {
        self.i += 1;
        let mut o = vec![];
        while let Some(&c) = self.b.get(self.i) {
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(o).map_err(|_| "text is not UTF-8".into()),
                b'\\' => {
                    let e = *self.b.get(self.i).unwrap_or(&b'"');
                    self.i += 1;
                    match e { b'n' => o.push(b'\n'), b't' => o.push(b'\t'), b'u' => {
                        let h = |i: usize| self.b.get(i..i + 4).and_then(|h| u32::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
                        let Some(mut x) = h(self.i) else { return Err(format!("{}: bad \\u code", self.at())) };
                        self.i += 4;
                        if (0xD800..0xDC00).contains(&x) && self.b.get(self.i) == Some(&b'\\') { if let Some(y) = h(self.i + 2) { x = 0x10000 + ((x - 0xD800) << 10) + y.wrapping_sub(0xDC00); self.i += 6 } }
                        let ch = char::from_u32(x).unwrap_or('?');
                        o.extend(ch.to_string().bytes())
                    }, _ => o.push(e) }
                }
                b'\n' => return Err(format!("{}: a \"text\" is not closed on its line", self.at())),
                _ => o.push(c),
            }
        }
        Err("a \"text\" is never closed".into())
    }
}
pub fn parse(s: &str) -> Result<J, String> {
    let mut p = P { b: s.as_bytes(), i: 0 };
    let v = p.val()?;
    p.ws();
    if p.i < s.len() { return Err(format!("{}: extra text after the end", p.at())) }
    Ok(v)
}
impl J {
    pub fn dump(&self) -> String {
        match self {
            J::Null => "null".into(), J::Bool(b) => b.to_string(), J::Num(x) => format!("{x}"),
            J::Str(s) => { let mut o = String::from("\""); for c in s.chars() { match c { '"' => o += "\\\"", '\\' => o += "\\\\", '\n' => o += "\\n", '\t' => o += "\\t", c => o.push(c) } } o + "\"" }
            J::Arr(a) => format!("[{}]", a.iter().map(|x| x.dump()).collect::<Vec<_>>().join(",")),
            J::Obj(o) => format!("{{{}}}", o.iter().map(|(k, x)| format!("{}:{}", J::Str(k.clone()).dump(), x.dump())).collect::<Vec<_>>().join(",")),
        }
    }
}
/// Nearest known word, for "did you mean".
pub fn nearest<'a>(w: &str, all: &[&'a str]) -> Option<&'a str> {
    let dist = |a: &str, b: &str| {
        let b: Vec<char> = b.chars().collect();
        let mut r: Vec<usize> = (0..=b.len()).collect();
        for (i, x) in a.chars().enumerate() { let mut d = r[0]; r[0] = i + 1; for j in 0..b.len() { let t = r[j + 1]; r[j + 1] = (d + (x != b[j]) as usize).min(r[j] + 1).min(t + 1); d = t } }
        r[b.len()]
    };
    all.iter().map(|k| (dist(w, k), *k)).min().filter(|(d, k)| *d <= 1 + k.len() / 3).map(|(_, k)| k)
}
/// A place in the film file.
#[derive(Clone)]
pub struct N<'a> { pub j: &'a J, pub path: String }
static NULL: J = J::Null;
impl<'a> N<'a> {
    pub fn root(j: &'a J) -> N<'a> { N { j, path: "film".into() } }
    pub fn bad(&self, msg: &str) -> ! { fail(&self.path, msg) }
    pub fn note(&self, m: &str) { NOTES.with(|n| n.borrow_mut().push(format!("{}: {m}", self.path))) }
    pub fn get(&self, k: &str) -> N<'a> {
        let j = match self.j { J::Obj(o) => o.iter().find(|(q, _)| q == k).map(|(_, x)| x).unwrap_or(&NULL), _ => &NULL };
        N { j, path: format!("{}.{k}", self.path) }
    }
    pub fn has(&self, k: &str) -> bool { *self.get(k).j != J::Null }
    pub fn none(&self) -> bool { *self.j == J::Null }
    pub fn is_obj(&self) -> bool { matches!(self.j, J::Obj(_)) }
    pub fn items(&self) -> Vec<N<'a>> {
        match self.j { J::Null => vec![], J::Arr(a) => a.iter().enumerate().map(|(i, j)| N { j, path: format!("{}[{i}]", self.path) }).collect(), _ => self.bad("expected a list [...]") }
    }
    pub fn pairs(&self) -> Vec<(&'a str, N<'a>)> {
        match self.j { J::Null => vec![], J::Obj(o) => o.iter().map(|(k, j)| (k.as_str(), N { j, path: format!("{}.{k}", self.path) })).collect(), _ => self.bad("expected { ... }") }
    }
    /// Stops at any key that is not in the list, so a typing slip is never silently ignored.
    pub fn bad_unless(&self, ok: bool, say: &str) { if !ok { self.bad(say) } }
    pub fn only(&self, known: &[&str]) {
        if let J::Obj(o) = self.j { for (k, _) in o { if !known.contains(&k.as_str()) && k != "note" {
            let hint = nearest(k, known).map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default();
            self.bad(&format!("\"{k}\" is not known here.{hint} Known: {}", known.join(", ")))
        } } } else if !self.none() { self.bad("expected { ... }") }
    }
    pub fn num(&self) -> f32 { match self.j { J::Num(x) => *x as f32, _ => self.bad("expected a number") } }
    pub fn f(&self, k: &str, d: f32) -> f32 { let n = self.get(k); if n.none() { d } else { n.num() } }
    pub fn b(&self, k: &str, d: bool) -> bool { let n = self.get(k); match n.j { J::Null => d, J::Bool(b) => *b, _ => n.bad("expected true or false") } }
    pub fn str(&self) -> &'a str { match self.j { J::Str(s) => s, _ => self.bad("expected \"text\"") } }
    pub fn s(&self, k: &str, d: &'a str) -> &'a str { let n = self.get(k); if n.none() { d } else { n.str() } }
    pub fn nums(&self) -> Vec<f32> { self.items().iter().map(|x| x.num()).collect() }
    /// [x, y, z], or [x, z] on the ground.
    pub fn v3(&self) -> V { let a = self.nums(); match a.len() { 3 => v(a[0], a[1], a[2]), 2 => v(a[0], 0., a[1]), _ => self.bad("expected [x, y, z] (or [x, z] on the ground)") } }
    pub fn v(&self, k: &str, d: V) -> V { let n = self.get(k); if n.none() { d } else { n.v3() } }
    pub fn pick(&self, word: &str, all: &[&str]) -> usize {
        all.iter().position(|a| *a == word).unwrap_or_else(|| self.bad(&format!("\"{word}\" is not known.{} Choose from: {}", nearest(word, all).map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default(), all.join(", "))))
    }
}
/// "#rrggbb" to linear light.
pub fn hex(s: &str) -> Option<V> {
    let s = s.strip_prefix('#')?;
    let x = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6)?;
    let g = |x: u32| ((x & 255) as f32 / 255.).powf(2.2);
    Some(v(g(x >> 16), g(x >> 8), g(x)))
}
pub const COLORS: [(&str, &str); 34] = [("black", "#15151a"), ("white", "#eeece6"), ("grey", "#83858a"), ("red", "#b8262a"), ("maroon", "#6b1f28"), ("orange", "#dd7422"), ("saffron", "#e88a1c"), ("yellow", "#e3b32b"), ("mustard", "#c58a2b"), ("green", "#3c8a45"), ("olive", "#6b7036"), ("teal", "#1f7f80"), ("blue", "#2c5fae"), ("navy", "#1d2b4d"), ("sky", "#7fb8de"), ("purple", "#6a3f94"), ("pink", "#e07f9f"), ("magenta", "#b32d74"), ("brown", "#6b4428"), ("tan", "#b58c5e"), ("cream", "#e9dec6"), ("khaki", "#a3946a"), ("silver", "#b9bcc2"), ("gold", "#c99a35"), ("charcoal", "#2d2f36"), ("mint", "#93d2b4"), ("lavender", "#aa9bd4"), ("peach", "#efb08e"), ("rust", "#8d4423"), ("beige", "#cbb692"), ("cyan", "#36c3dd"), ("lime", "#a4cf3c"), ("ivory", "#efe8d6"), ("denim", "#3a5073")];
pub fn color(n: &N) -> V { color_word(n.str()).unwrap_or_else(|| { let all: Vec<&str> = COLORS.iter().map(|c| c.0).collect(); n.bad(&format!("\"{}\" is no colour. Use \"#rrggbb\" or one of: {}", n.str(), all.join(", "))) }) }
pub fn color_word(s: &str) -> Option<V> { hex(s).or_else(|| COLORS.iter().find(|c| c.0 == s).and_then(|c| hex(c.1))) }

/// A value that changes over a shot. Written as `5`, or as `[[0, 5], [1.5, 8], [2, 8, "in"]]`: time in seconds, value, how it gets there.
#[derive(Clone, Debug)]
pub struct Key<T> { pub k: Vec<(f32, T, Ease)> }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease { Flow, Lin, In, Out, InOut, Hold, Back, Bounce }
pub const EASES: [&str; 8] = ["flow", "linear", "in", "out", "inout", "hold", "back", "bounce"];
pub fn ease(n: &N) -> Ease { [Ease::Flow, Ease::Lin, Ease::In, Ease::Out, Ease::InOut, Ease::Hold, Ease::Back, Ease::Bounce][n.pick(n.str(), &EASES)] }
pub fn curve(e: Ease, t: f32) -> f32 {
    match e {
        Ease::Lin => t, Ease::In => t * t * t, Ease::Out => 1. - (1. - t).powi(3), Ease::Hold => if t >= 1. { 1. } else { 0. },
        Ease::Back => { let u = t - 1.; 1. + 2.4 * u * u * u + 1.4 * u * u }
        Ease::Bounce => { let q = |x: f32| 7.5625 * x * x; if t < 0.3636 { q(t) } else if t < 0.7273 { q(t - 0.5455) + 0.75 } else if t < 0.9091 { q(t - 0.8182) + 0.9375 } else { q(t - 0.9546) + 0.9844 } }
        _ => t * t * (3. - 2. * t),
    }
}
pub trait Mixes: Clone { fn parts(&self) -> [f32; 3]; fn from(p: [f32; 3]) -> Self; }
impl Mixes for f32 { fn parts(&self) -> [f32; 3] { [*self, 0., 0.] } fn from(p: [f32; 3]) -> f32 { p[0] } }
impl Mixes for V { fn parts(&self) -> [f32; 3] { [self.0, self.1, self.2] } fn from(p: [f32; 3]) -> V { v(p[0], p[1], p[2]) } }
impl<T: Mixes> Key<T> {
    pub fn still(x: T) -> Key<T> { Key { k: vec![(0., x, Ease::Flow)] } }
    pub fn moves(&self) -> bool { self.k.len() > 1 }
    pub fn at(&self, t: f32) -> T {
        let k = &self.k;
        if t <= k[0].0 { return k[0].1.clone() }
        let n = k.len();
        if t >= k[n - 1].0 { return k[n - 1].1.clone() }
        let i = k.iter().position(|q| q.0 > t).unwrap() - 1;
        let (t0, t1) = (k[i].0, k[i + 1].0);
        let u = (t - t0) / (t1 - t0);
        let (a, b) = (k[i].1.parts(), k[i + 1].1.parts());
        let mut o = [0f32; 3];
        for c in 0..3 {
            o[c] = if k[i + 1].2 != Ease::Flow { mix(a[c], b[c], curve(k[i + 1].2, u)) } else {
                // passes through every key without stopping and without overshooting
                let sl = |j: usize| (k[j + 1].1.parts()[c] - k[j].1.parts()[c]) / (k[j + 1].0 - k[j].0);
                let tan = |j: usize| if j == 0 || j == n - 1 { 0. } else { let (l, r) = (sl(j - 1), sl(j)); if l * r <= 0. || k[j].2 != Ease::Flow { 0. } else { 2. * l * r / (l + r) } };
                let (h, u2, u3) = (t1 - t0, u * u, u * u * u);
                (2. * u3 - 3. * u2 + 1.) * a[c] + (u3 - 2. * u2 + u) * h * tan(i) + (3. * u2 - 2. * u3) * b[c] + (u3 - u2) * h * tan(i + 1)
            }
        }
        T::from(o)
    }
}
/// Reads a changing value; `one` reads a single one. A list of lists whose first entry is a number is a list of keys.
pub fn keys<T: Clone>(n: &N, one: impl Fn(&N) -> T) -> Key<T> {
    let keyed = matches!(n.j, J::Arr(a) if !a.is_empty() && a.iter().all(|q| matches!(q, J::Arr(b) if b.len() >= 2 && matches!(b[0], J::Num(_)))));
    if !keyed { return Key { k: vec![(0., one(n), Ease::Flow)] } }
    let mut k: Vec<(f32, T, Ease)> = vec![];
    for q in n.items() {
        let a = q.items();
        let t = a[0].num();
        if let Some(l) = k.last() { if t <= l.0 { q.bad("times must go up") } }
        let e = match a.get(2) { Some(x) if matches!(x.j, J::Str(_)) => ease(x), Some(x) => x.bad("the third entry is how it gets there, like \"out\""), None => Ease::Flow };
        k.push((t, one(&a[1]), e));
    }
    Key { k }
}
pub fn kf(n: &N, k: &str, d: f32) -> Key<f32> { let q = n.get(k); if q.none() { Key::still(d) } else { keys(&q, |x| x.num()) } }
pub fn kv(n: &N, k: &str, d: V) -> Key<V> { let q = n.get(k); if q.none() { Key::still(d) } else { keys(&q, |x| x.v3()) } }
