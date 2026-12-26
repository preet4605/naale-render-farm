//! Exact Euclidean nearest point on filled triangles. The first pass finds a strict
//! minimum; the second detects every tied closest feature. Never select the first
//! visited layer, or report ambiguity before discovering a still closer triangle.
use super::{mix, unit, Tree, R, V};
#[derive(Clone, Copy)]
struct Closest {
    id: u32,
    w: [f64; 3],
    q: V,
    dist: f64,
}
fn bary(p: V, a: V, b: V, c: V) -> [f64; 3] {
    // Voronoi face/edge/vertex regions (Ericson). Input triangles are nondegenerate.
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0. && d2 <= 0. {
        return [1., 0., 0.];
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0. && d4 <= d3 {
        return [0., 1., 0.];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        let v = d1 / (d1 - d3);
        return [1. - v, v, 0.];
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0. && d5 <= d6 {
        return [0., 0., 1.];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        let w = d2 / (d2 - d6);
        return [1. - w, 0., w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0., 1. - w, w];
    }
    let denom = 1. / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    [1. - v - w, v, w]
}
fn point(mesh: &super::Mesh, id: u32, p: V) -> R<Closest> {
    let xyz = mesh.tri[id as usize].map(|i| mesh.p[i as usize]);
    let w = bary(p, xyz[0], xyz[1], xyz[2]);
    let q = mix(xyz, w);
    let dist = (q - p).len();
    if !dist.is_finite() || w.iter().any(|v| !v.is_finite()) {
        return Err("unstable closest point on proxy triangle; simplify/recenter mesh".into());
    }
    Ok(Closest { id, w, q, dist })
}
fn aabb_d2(p: V, min: V, max: V) -> f64 {
    (min - p).max(p - max).max(V::ZERO).len_sq()
}
impl Tree<'_> {
    /// Near-child-first traversal. Count even immediately pruned nodes and triangle tests.
    fn near_walk<F>(&self, p: V, mut limit: f64, work: &mut u64, mut sample: F) -> R<()>
    where
        F: FnMut(Closest, f64) -> R<f64>,
    {
        let mut stack = [0usize; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let node = &self.nodes[stack[top]];
            *work += 1;
            if *work > 45_000_000 {
                return Err("closest-surface search exceeded bounded work; isolate the part or simplify the proxy".into());
            }
            // Numeric slack permits an exact face touch at the search boundary;
            // the final distance must still satisfy the original metric limit.
            if aabb_d2(p, node.min, node.max) > limit * limit + 1e-20 {
                continue;
            }
            if node.count == 0 {
                if top + 2 > stack.len() {
                    return Err("proxy search depth exceeded".into());
                }
                let a = &self.nodes[node.left];
                let b = &self.nodes[node.right];
                let (near, far) = if aabb_d2(p, a.min, a.max) <= aabb_d2(p, b.min, b.max) {
                    (node.left, node.right)
                } else {
                    (node.right, node.left)
                };
                stack[top] = far;
                stack[top + 1] = near;
                top += 2;
            } else {
                for &id in &self.ids[node.first..node.first + node.count] {
                    *work += 1;
                    if *work > 45_000_000 {
                        return Err("closest-surface leaf search exceeds bounded work".into());
                    }
                    let hit = point(self.mesh, id, p)?;
                    if hit.dist <= limit {
                        limit = sample(hit, limit)?
                    }
                }
            }
        }
        Ok(())
    }
    pub(in crate::roundtrip::projection) fn closest_normal(
        &self,
        p: V,
        ref_n: V,
        cap: f64,
        work: &mut u64,
    ) -> R<(V, f64, u32)> {
        let mut best = None;
        self.near_walk(p, cap, work, |h, _| {
            best = Some(h);
            Ok(h.dist)
        })?;
        let min = best.ok_or("no proxy surface inside explicit max-distance")?;
        let get_n = |h: Closest| {
            unit(mix(
                self.mesh.tri[h.id as usize].map(|i| self.mesh.n[i as usize]),
                h.w,
            ))
        };
        let n = get_n(min)?;
        let mut chosen = min;
        let eps = (min.dist * 1e-9).max(1e-10);
        // Collect only actual closest-feature ties. Points sharing an edge must have
        // opposite face winding. A three-sided edge and two separate fans meeting
        // only at a point are not valid UV splits. Check all pairs, not just the
        // first two triangles visited. Valence and total work are both bounded.
        let mut ties = Vec::<Closest>::new();
        self.near_walk(p, min.dist + eps, work, |h, lim| {
            if self.geometric_normal(h.id)?.dot(ref_n) <= 1e-5 {
                return Err("nearest proxy is back-facing or grazing".into());
            }
            if (h.q - min.q).len() > eps || n.dot(get_n(h)?) < 1. - 1e-7 {
                return Err("ambiguous nearest proxy layer or discontinuous split normals".into());
            }
            if ties.len() >= 64 {
                return Err("ambiguous or excessively high-valence nearest proxy feature".into());
            }
            ties.push(h);
            if h.dist < chosen.dist || (h.dist == chosen.dist && h.id < chosen.id) {
                chosen = h;
            }
            Ok(lim)
        })?;
        // For a genuine tied edge or vertex the coincident active corners are
        // identical even when the donor stores independent UV-chart records.
        let mut links = [0_u64; 64];
        for (i, a) in ties.iter().enumerate() {
            let va = self.mesh.tri[a.id as usize].map(|j| self.mesh.p[j as usize]);
            for (j,b) in ties[..i].iter().enumerate() {
                *work += 1;
                if *work > 45_000_000 {
                    return Err("closest-feature equivalence exceeds bounded work".into());
                }
                let vb = self.mesh.tri[b.id as usize].map(|j| self.mesh.p[j as usize]);
                // Zero-area/duplicate-position triangles already fail read_mesh.
                let eq = |k:usize,l:usize| va[k] == vb[l];
                let common = (0..3).filter(|&k| (0..3).any(|l| eq(k,l))).count();
                let active = |w:f64| w > 1e-7;
                let sa = a.w.iter().filter(|&&w|active(w)).count();
                let sb = b.w.iter().filter(|&&w|active(w)).count();
                if common==3 || sa>2 || sa!=sb || !(0..3).all(|k| !active(a.w[k])
                    || (0..3).any(|l| active(b.w[l]) && eq(k,l))) {
                    return Err("ambiguous nearest proxy triangles; isolate the intended surface".into());
                }
                if common==2 {
                    let opposite=(0..3).any(|k|(0..3).any(|l|eq(k,l)&&eq((k+1)%3,(l+2)%3)));
                    if !opposite {
                        return Err("ambiguous same-oriented shared proxy edge".into());
                    }
                    links[i] |= 1_u64<<j;
                    links[j] |= 1_u64<<i;
                }
            }
        }
        if ties.len()>1 {
            let mut seen=1_u64;
            loop {
                let mut next=seen;
                for (j,&adj) in links.iter().take(ties.len()).enumerate() {
                    if seen & (1_u64<<j)!=0 { next |= adj; }
                }
                if next==seen { break; }
                seen=next;
            }
            if seen.count_ones() as usize != ties.len() {
                return Err("ambiguous disconnected proxy fans at nearest feature".into());
            }
        }
        Ok((get_n(chosen)?, chosen.dist, chosen.id))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::roundtrip::projection::Mesh;
    fn mesh() -> Mesh {
        Mesh {
            p: vec![V::ZERO, V::X, V::Y],
            n: vec![
                V::Z,
                V::new(0.3, 0., 1.).normalized(),
                V::new(0., 0.4, 1.).normalized(),
            ],
            tri: vec![[0, 1, 2]],
            ..Default::default()
        }
    }
    #[test]
    fn interior_edge_vertex_voronoi_regions() {
        let m = mesh();
        let t = Tree::new(&m);
        for (p, w, d) in [
            (V::new(0.3, 0.4, 0.1), [0.3, 0.3, 0.4], 0.1),
            (V::new(0.6, 0.8, 0.), [0., 0.4, 0.6], 0.2 * 2f64.sqrt()),
            (V::new(-0.3, -0.4, 0.), [1., 0., 0.], 0.5),
        ] {
            let (n, dist, _) = t.closest_normal(p, V::Z, 1., &mut 0).unwrap();
            assert!((dist - d).abs() < 1e-12);
            assert!((n - mix([m.n[0], m.n[1], m.n[2]], w).normalized()).len() < 1e-12);
        }
        assert!(t.closest_normal(V::Z, V::Z, 0.9, &mut 0).is_err());
        assert!(t.closest_normal(V::ZERO, -V::Z, 0.1, &mut 0).is_err());
    }
    #[test]
    fn ties_are_rejected_unless_same_smooth_shared_feature() {
        let mut m = mesh();
        m.p.push(V::X + V::Y);
        m.n.push(V::Z);
        m.tri.push([1, 3, 2]);
        let p = V::new(0.5, 0.5, 0.05);
        assert!(Tree::new(&m).closest_normal(p, V::Z, 0.1, &mut 0).is_ok());
        m.p.extend([V::X, V::Y]);
        m.n.extend([V::Z, V::Z]);
        m.tri[1] = [4, 3, 5];
        assert!(Tree::new(&m).closest_normal(p, V::Z, 0.1, &mut 0).is_err());
        m.tri = vec![[0, 1, 2], [0, 1, 2]];
        for p in [V::new(0.3, 0.4, 0.), V::ZERO, V::new(0.5, 0., 0.)] {
            assert!(Tree::new(&m).closest_normal(p, V::Z, 0.1, &mut 0).is_err());
        }
    }
    #[test]
    fn shared_directed_edge_rejects_even_with_equal_normals() {
        let mut m=mesh();
        // Second face is inside the first. Both face normals and the interpolated
        // normals along A→B agree; coincident samples do not make this a valid seam.
        m.p.extend([V::ZERO,V::X,V::new(0.25,0.4,0.)]);
        m.n.extend([m.n[0],m.n[1],V::Z]);
        m.tri.push([3,4,5]);
        for p in [V::new(0.25,-0.04,0.03), V::new(-0.1,-0.02,0.02)] {
            assert!(Tree::new(&m).closest_normal(p,V::Z,0.2,&mut 0).is_err());
        }
        // Move second face across edge and reverse winding: genuine smooth UV split.
        m.p[5]=V::new(0.25,-0.4,0.); m.tri[1]=[4,3,5];
        for p in [V::new(0.25,0.,0.03), V::new(-0.1,0.,0.02)] {
            assert!(Tree::new(&m).closest_normal(p,V::Z,0.2,&mut 0).is_ok());
        }
        m.p.extend([V::ZERO,V::X,V::new(0.3,-0.7,0.04)]);
        m.n.extend([m.n[0],m.n[1],V::Z]);m.tri.push([7,6,8]);
        assert!(Tree::new(&m).closest_normal(V::new(0.25,0.,0.), V::Z,0.2,&mut 0).is_err());
    }
    #[test]
    fn vertex_touch_requires_single_connected_fan() {
        let mut m=mesh();m.n=vec![V::Z;3];
        m.p.extend([-V::X,-V::Y]);m.n.extend([V::Z,V::Z]);m.tri.push([0,3,4]);
        assert!(Tree::new(&m).closest_normal(V::ZERO,V::Z,0.1,&mut 0).is_err());
        m.tri.push([0,2,3]);
        assert!(Tree::new(&m).closest_normal(V::ZERO,V::Z,0.1,&mut 0).is_ok());
    }
    #[test]
    fn closer_unique_layer_beats_far_ambiguous_layers() {
        let mut m = mesh();
        m.tri.push([0, 1, 2]);
        m.p.extend([V::Z, V::X + V::Z, V::Y + V::Z]);
        m.n.extend([V::Z; 3]);
        m.tri.push([3, 4, 5]);
        let t = Tree::new(&m);
        assert_eq!(
            t.closest_normal(V::new(0.2, 0.4, 0.9), V::Z, 1., &mut 0)
                .unwrap()
                .2,
            2
        );
        assert!(t
            .closest_normal(V::new(0.2, 0.4, 0.5), V::Z, 1., &mut 0)
            .is_err());
    }
}
