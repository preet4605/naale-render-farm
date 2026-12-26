//! Anatomy generators for two herbaceous forms.
//! Both use a physical rooted Z-up plan, independent of render tessellation/LOD.
use super::*;

const TAU: f32 = std::f32::consts::TAU;
const GOLDEN: f32 = 2.399_963_1;

fn yaw_frame(a: f32) -> (V, V) {
    let (s,c)=a.sin_cos();
    ([c,s,0.],[-s,c,0.])
}

// Fit a leaf's full conservative lamina envelope without moving its socket.
// This scales the petiole, outline and camber together, preserving the
// silhouette and attachment even for unusually narrow/wide plant specs.
fn fit_blade(b:&mut Blade, spec:&PlantSpec) {
    let chord=sub(b.tip,b.base);
    let n=norm(cross(chord,b.across));
    let rad=|p:V| (p[0]*p[0]+p[1]*p[1]).sqrt();
    let radial_limit=spec.width*0.5;
    let support_xy=(b.width*0.5)*rad(b.across)+b.bow.abs()*rad(n);
    let support_z=(b.width*0.5)*b.across[2].abs()+b.bow.abs()*n[2].abs();
    let fits=|q:f32| {
        let a=add(b.socket,scale(sub(b.base,b.socket),q));
        let c=add(b.socket,scale(sub(b.tip,b.socket),q));
        rad(a).max(rad(c))+support_xy*q<=radial_limit
            && a[2].max(c[2])+support_z*q<=spec.height
            // Lamina's actual width/camber goes to zero at the base and tip.
            // Grass grows from z=0 and has a horizontal width axis and
            // positive camber, hence this conservative lower test is not needed.
            && a[2].min(c[2])>=0.
            && (b.parent.is_none() || a[2].min(c[2])-support_z*q>=0.)
    };
    if !fits(1.) {
        let (mut lo,mut hi)=(0.,1.);
        for _ in 0..16 {
            let m=(lo+hi)*0.5;
            if fits(m){lo=m;}else{hi=m;}
        }
        // Valid spec and selected socket leave nonzero room.
        let q=lo;
        b.base=add(b.socket,scale(sub(b.base,b.socket),q));
        b.tip=add(b.socket,scale(sub(b.tip,b.socket),q));
        b.width*=q;
        b.bow*=q;
    }
}

fn fern(spec:&PlantSpec)->PlantPlan{
    let mut rng=Rng::new(u64::from(spec.seed)^0x0b4f_22e1_6c72_01ad);
    let mut plan=PlantPlan::default();
    // A fern is a ground rosette, not a tree with terminal leafy pom-poms.
    // Outer mature fronds splay lower; inner newer fronds rise higher.
    let n=18+(spec.seed%5) as usize;
    let phase=rng.range(0.,TAU);
    for frond in 0..n {
        let maturity=frond as f32/(n-1) as f32;
        let az=phase+GOLDEN*frond as f32+rng.range(-0.16,0.16);
        let (radial,side)=yaw_frame(az);
        let root=scale(radial,spec.width*rng.range(0.023,0.065));
        let reach=spec.width*(0.20+0.226*maturity)*rng.range(0.91,1.0);
        let stature=spec.height*(0.96-0.24*maturity)*rng.range(0.94,1.0);
        let theta=1.58+1.27*maturity+rng.range(-0.08,0.08);
        let twist=rng.range(-0.055,0.055)*reach;
        const SEGMENTS:usize=20;
        let mut points=Vec::with_capacity(SEGMENTS+1);
        let mut radii=Vec::with_capacity(SEGMENTS+1);
        let base_radius=(spec.height*0.0045).min(spec.width*0.010);
        for j in 0..=SEGMENTS{
            let t=j as f32/SEGMENTS as f32;
            // Root and first rachis segment are plumb so the first tube ring
            // can be in the soil plane; no angled tube pokes below z=0.
            let u=((t-1./SEGMENTS as f32)/(1.-1./SEGMENTS as f32)).max(0.);
            let arc=add(scale(radial,reach*u.powf(1.12)),
                        scale(side,twist*(std::f32::consts::PI*u).sin()));
            let z=stature*(theta*t).sin();
            points.push(add(add(root,arc),[0.,0.,z]));
            radii.push(base_radius*(0.15+0.85*(1.-t).powf(0.68)));
        }
        let sid=plan.stems.len();
        // Individual pinnae start along the actual rachis, not floating at a
        // tip. Alternating very small station offsets avoid mirror-perfect pairs.
        for j in 3..SEGMENTS{
            let u=j as f32/SEGMENTS as f32;
            // The individual pinnae are longest in lower/mid rachis and
            // taper into an almost pointed apex.
            let taper=(std::f32::consts::PI*((u-0.10)/0.90)).sin().max(0.).powf(0.82)
                *(1.-0.25*u);
            let tangent=norm(sub(points[j+1],points[j-1]));
            let plane_n=norm(cross(tangent,side));
            for (k,sign) in [(0,-1.0),(1,1.0)] {
                let a=if k==0 { -0.23 } else { 0.23 };
                let socket=if a<0. {lerp(points[j],points[j-1],-a)}else{lerp(points[j],points[j+1],a)};
                let pinna_dir=norm(add(scale(side,sign),scale(tangent,rng.range(0.13,0.32)+0.12*u)));
                let length=(spec.width*0.195).min(spec.height*0.32)*taper*rng.range(0.88,1.10);
                let across=norm(cross(plane_n,pinna_dir));
                let mut blade=Blade{
                    socket,base:add(socket,scale(pinna_dir,length*0.045)),
                    tip:add(socket,scale(pinna_dir,length)),
                    across,width:length*rng.range(0.27,0.39),
                    bow:length*rng.range(-0.010,0.055),
                    parent:Some(sid)
                };
                fit_blade(&mut blade,spec);
                plan.blades.push(blade);
            }
        }
        // The terminal pinna continues the rachis instead of ending in a
        // rectangular patch. Its root is exactly the last rachis station.
        let socket=points[SEGMENTS];
        let axis=norm(sub(points[SEGMENTS],points[SEGMENTS-1]));
        let length=(spec.width*0.038).min(spec.height*0.065)*rng.range(0.86,1.12);
        let mut blade=Blade{
            socket,base:socket,tip:add(socket,scale(axis,length)),
            across:norm(sub(side,scale(axis,dot(side,axis)))),width:length*0.27,bow:length*0.03,parent:Some(sid),
        };
        fit_blade(&mut blade,spec);
        plan.blades.push(blade);
        plan.stems.push(Stem{points,radii,parent:None});
    }
    plan
}

fn grass(spec:&PlantSpec)->PlantPlan{
    let mut rng=Rng::new(u64::from(spec.seed)^0x6c65_2d31_8b57_302a);
    let mut plan=PlantPlan::default();
    let n=88+(spec.seed%15) as usize;
    let phase=rng.range(0.,TAU);
    // Linear blades emerge individually from a dense basal clump. No crown
    // ball, trunk, or suspended rectangular cards; each socket is on soil.
    for i in 0..n{
        let age=i as f32/(n-1) as f32;
        let az=phase+i as f32*GOLDEN+rng.range(-0.25,0.25);
        let (radial,across)=yaw_frame(az);
        let root=scale(radial,spec.width*(0.04+0.11*age)*rng.range(0.45,1.0));
        // Tall central blades, intermediate blades and outward arching older
        // ones share a tapered form but not the same pitch, length or curvature.
        let spread=spec.width*(0.15+0.31*age.powf(0.85))*rng.range(0.83,1.0);
        let tip_h=spec.height*(0.965-0.82*age.powf(1.15))*rng.range(0.72,1.0);
        let tip=add(scale(radial,spread),[0.,0.,tip_h]);
        let axis=sub(tip,root);
        let normal=norm(cross(axis,across));
        let len=dot(axis,axis).sqrt();
        let lateral=spread-(root[0]*radial[0]+root[1]*radial[1]);
        // Positive camber here is upward and inward relative to the chord:
        // establishes a vertical emergence and a descending, outward tip.
        // Limit inward offset so a slender cultivar does not curl backwards.
        let bow=(spec.height*(0.08+0.43*age)*rng.range(0.90,1.12))
            .min(len*0.64)
            .min(lateral*0.65/(normal[0]*normal[0]+normal[1]*normal[1]).sqrt().max(1e-5));
        let width=(spec.width*rng.range(0.034,0.057)).min(len*rng.range(0.053,0.087));
        let mut blade=Blade{
            socket:root,base:root,tip,across,width,bow,parent:None,
        };
        fit_blade(&mut blade,spec);
        plan.blades.push(blade);
    }
    plan
}

pub(super) fn plan(spec:&PlantSpec)->Result<PlantPlan,String>{
    match spec.species{
        Species::Fern => Ok(fern(spec)),
        Species::Grass => Ok(grass(spec)),
        _ => Err("E_BOTANICAL_SPECIES: herbaceous planner supports fern and grass".into()),
    }
}
