//! Mouth shapes from the words someone says (Hindi script, Hinglish or English letters).

/// (how open 0..1, how rounded -1 wide .. 1 pursed, how long it lasts)
type Shape = (f32, f32, f32);
const A: Shape = (0.95, 0.0, 1.4);
const E: Shape = (0.55, -0.6, 1.2);
const I: Shape = (0.36, -0.8, 1.1);
const O: Shape = (0.72, 0.7, 1.3);
const U: Shape = (0.36, 1.0, 1.2);
/// lips together: m b p
const SHUT: Shape = (0.0, 0.0, 0.6);
/// lip on teeth: f v
const TEETH: Shape = (0.12, 0.0, 0.6);
const CONS: Shape = (0.22, 0.0, 0.45);
const GAP: Shape = (0.04, 0.0, 0.7);
const STOP: Shape = (0.0, 0.0, 1.8);

fn shapes(text: &str) -> Vec<Shape> {
    let c: Vec<char> = text.to_lowercase().chars().collect();
    let mut out: Vec<Shape> = vec![];
    for (i, &x) in c.iter().enumerate() {
        let next = c.get(i + 1).copied().unwrap_or(' ');
        let s = match x {
            'a' | 'अ' | 'आ' | '\u{93e}' => Some(A),
            'e' | 'ए' | 'ऐ' | '\u{947}' | '\u{948}' => Some(E),
            'i' | 'y' | 'इ' | 'ई' | 'ऋ' | '\u{93f}' | '\u{940}' | '\u{943}' => Some(I),
            'o' | 'ओ' | 'औ' | '\u{94b}' | '\u{94c}' => Some(O),
            'u' | 'w' | 'उ' | 'ऊ' | '\u{941}' | '\u{942}' => Some(U),
            'm' | 'b' | 'p' => Some(SHUT),
            'f' | 'v' => Some(TEETH),
            // Devanagari consonants carry an "a" unless a vowel sign or virama follows; the last one of a word drops it
            '\u{915}'..='\u{939}' | '\u{958}'..='\u{95f}' => {
                let first = match x { 'प' | 'फ' | 'ब' | 'भ' | 'म' => SHUT, 'व' => TEETH, _ => CONS };
                out.push(first);
                let next = if next == '\u{93c}' { c.get(i + 2).copied().unwrap_or(' ') } else { next };
                let marked = ('\u{93e}'..='\u{94d}').contains(&next);
                let inside = ('\u{900}'..='\u{97f}').contains(&next) && next != '।' && next != '॥';
                if !marked && inside { Some((0.6, 0.0, 1.0)) } else { None }
            }
            ' ' | '-' => Some(GAP),
            '.' | ',' | '?' | '!' | '…' | '।' | '॥' => Some(STOP),
            _ if x.is_ascii_alphabetic() => Some(CONS),
            _ => None,
        };
        if let Some(s) = s {
            // "aa", "oo": one longer shape, not two
            match out.last_mut() { Some(l) if l.0 == s.0 && l.1 == s.1 => l.2 += s.2 * 0.5, _ => out.push(s) }
        }
    }
    out
}

/// A line of speech laid over its time span.
#[derive(Clone, Debug, Default)]
pub struct Line { from: f32, till: f32, keys: Vec<(f32, f32, f32)> }
impl Line {
    pub fn new(from: f32, till: f32, text: &str) -> Line {
        let s = shapes(text);
        let all: f32 = s.iter().map(|x| x.2).sum::<f32>().max(1e-3);
        let mut at = 0.;
        let mut keys = vec![(from, 0., 0.)];
        for x in &s { keys.push((from + (till - from) * (at + x.2 * 0.5) / all, x.0, x.1)); at += x.2 }
        keys.push((till, 0., 0.));
        Line { from, till, keys }
    }
    /// (open, round) at `t`, or None outside the line.
    pub fn at(&self, t: f32) -> Option<(f32, f32)> {
        if t < self.from || t >= self.till { return None }
        let i = self.keys.iter().position(|k| k.0 > t).unwrap_or(self.keys.len() - 1).max(1);
        let (a, b) = (self.keys[i - 1], self.keys[i]);
        let u = ((t - a.0) / (b.0 - a.0).max(1e-4)).clamp(0., 1.);
        let u = u * u * (3. - 2. * u);
        Some((a.1 + (b.1 - a.1) * u, a.2 + (b.2 - a.2) * u))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hindi_and_hinglish() {
        // म closes the lips, ा opens wide, a final consonant is not followed by "a"
        let s = shapes("माँ घर");
        assert_eq!(s[0].0, 0.0);
        assert_eq!(s[1].0, 0.95);
        assert_eq!(s.last().unwrap().0, CONS.0);
        assert!(shapes("tum kaun").iter().any(|x| x.1 > 0.9));
    }
}
