//! Enlarges a finished frame (Lanczos 3, then a light unsharp mask). Runs on all cores.
fn weights(n: usize, m: usize) -> Vec<(usize, Vec<f32>)> {
    let s = n as f32 / m as f32;
    let w = s.max(1.);
    (0..m).map(|i| {
        let c = (i as f32 + 0.5) * s - 0.5;
        let (a, b) = ((c - 3. * w).ceil().max(0.) as usize, ((c + 3. * w).floor() as usize).min(n - 1));
        let mut k: Vec<f32> = (a..=b).map(|j| { let x = (j as f32 - c) / w * std::f32::consts::PI; if x.abs() < 1e-5 { 1. } else { 3. * x.sin() * (x / 3.).sin() / (x * x) } }).collect();
        let t: f32 = k.iter().sum();
        k.iter_mut().for_each(|x| *x /= t);
        (a, k)
    }).collect()
}
fn rows(out: &mut [f32], w: usize, f: impl Fn(usize, &mut [f32]) + Sync) {
    let nt = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4);
    let h = out.len() / w;
    let c = h.div_ceil(nt);
    std::thread::scope(|s| for (k, part) in out.chunks_mut(c * w).enumerate() { let f = &f; s.spawn(move || for (j, r) in part.chunks_mut(w).enumerate() { f(k * c + j, r) }); });
}
pub fn resize(src: &[u8], w: usize, h: usize, ow: usize, oh: usize, sharp: f32) -> Vec<u8> {
    if (w, h) == (ow, oh) && sharp <= 0. { return src.to_vec() }
    let (kx, ky) = (weights(w, ow), weights(h, oh));
    let mut a = vec![0f32; ow * h * 3];
    rows(&mut a, ow * 3, |y, r| for (x, (s, k)) in kx.iter().enumerate() { for c in 0..3 { let mut t = 0.; for (i, q) in k.iter().enumerate() { t += q * src[(y * w + s + i) * 3 + c] as f32 } r[x * 3 + c] = t } });
    let mut b = vec![0f32; ow * oh * 3];
    rows(&mut b, ow * 3, |y, r| { let (s, k) = &ky[y]; for (i, q) in k.iter().enumerate() { for (o, v) in r.iter_mut().zip(&a[(s + i) * ow * 3..(s + i + 1) * ow * 3]) { *o += q * v } } });
    if sharp > 0. {
        let g: Vec<f32> = (-3i32..=3).map(|i| (-(i * i) as f32 / (2. * 1.6 * 1.6)).exp()).collect();
        let t: f32 = g.iter().sum();
        let mut p = vec![0f32; b.len()];
        rows(&mut p, ow * 3, |y, r| for (i, q) in g.iter().enumerate() { let j = (y as i32 + i as i32 - 3).clamp(0, oh as i32 - 1) as usize; for (o, v) in r.iter_mut().zip(&b[j * ow * 3..(j + 1) * ow * 3]) { *o += q / t * v } });
        let mut z = vec![0f32; b.len()];
        rows(&mut z, ow * 3, |y, r| for x in 0..ow { for c in 0..3 { let mut s = 0.; for (i, q) in g.iter().enumerate() { let j = (x as i32 + i as i32 - 3).clamp(0, ow as i32 - 1) as usize; s += q / t * p[(y * ow + j) * 3 + c] } let e = b[(y * ow + x) * 3 + c]; r[x * 3 + c] = e + (e - s) * sharp } });
        b = z;
    }
    b.iter().map(|x| (x + 0.5).clamp(0., 255.) as u8).collect()
}
