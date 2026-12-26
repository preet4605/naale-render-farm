//! Single-view photographic depth-of-field for the native raster beauty pass.
//! A small fixed set of signed-CoC layers splats finite disks/polygons into HDR.
//! Row-span difference accumulation makes cost linear in radius rather than area.
//! This is a screen-space approximation: unseen geometry is not reconstructed.

use super::CamBasis;

/// Physical lens parameters in the raster camera's metre/24-mm-sensor convention.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DofOpts {
    /// Exact axial eye-to-focus-plane distance (metres).
    pub focus_m: f32,
    /// Aperture f-stop, zero disables.
    pub fstop: f32,
    /// Artist/performance cap in final-output pixels, zero disables.
    pub max_radius_px: f32,
    /// 0 for circle; 3..=9 for regular aperture polygon.
    pub blades: u32,
}
impl DofOpts {
    pub fn validate(self) -> Result<(), &'static str> {
        if !(0.05..=100_000.).contains(&self.focus_m)
            || !(self.fstop == 0. || (0.35..=64.).contains(&self.fstop))
            || !(0.0..=24.).contains(&self.max_radius_px)
            || !(self.blades == 0 || (3..=9).contains(&self.blades))
        { return Err("E_OPTICS_DOF: focus_m 0.05..100000; fstop 0 or 0.35..64; max_radius_px 0..24; blades 0 or 3..9"); }
        Ok(())
    }
    pub fn active(self) -> bool { self.fstop > 0. && self.max_radius_px > 0. }
    /// Row-span kernel budget, independent of supersampling and content.
    pub fn validate_budget(self, w:usize,h:usize) -> Result<(), &'static str> {
        if self.active() {
            let n = w.saturating_mul(h);
            let rows = (self.max_radius_px.ceil() as usize)*2+1;
            if n > 2_097_152 || n.saturating_mul(rows)>64_000_000 {
                return Err("E_OPTICS_CAPACITY: DOF at most 2,097,152 output pixels and 64M pixel x aperture rows; lower radius or resolution");
            }
        }
        Ok(())
    }
}

// Exactly the perspective geometry convention used by PtCamera (sensor
// height 24 mm, focal length = sensor_h / (2*tan(fov)). Offsetting the
// aperture yields a signed projected radius proportional to (1/focus - 1/z).
fn signed_coc(o:&DofOpts, height:usize, tan:f32, z:f32) -> f32 {
    let f = 0.012 / tan;
    let aperture_radius = f/(2.*o.fstop);
    (height as f32/(2.*tan)*aperture_radius*(1./o.focus_m - 1./z))
        .clamp(-o.max_radius_px,o.max_radius_px)
}

// RASTER's depth is perspective [0,1], not Euclidean distance or a linear ramp.
// Background is optically at infinity.
fn eye_z(near:f32,far:f32,d:f32) -> f32 {
    if !d.is_finite() || d>=1. { f32::INFINITY }
    else {
        let (n,f,t)=(near as f64,far as f64,d.max(0.) as f64);
        (f*n/(f*(1.-t)+n*t)) as f32
    }
}

#[derive(Clone,Copy)]
struct Span{ y:isize, lo:isize,hi:isize,left:f64,right:f64,mid:f64 }

struct Kernel{ spans:Vec<Span> }

fn make_kernel(radius:f32,blades:u32)->Kernel{
    let mut spans=Vec::new();
    let r=radius as f64;
    let vertices:Vec<_>=(0..blades).map(|i|{
        let a=std::f64::consts::TAU*i as f64/blades as f64 - std::f64::consts::FRAC_PI_2;
        (r*a.cos(),r*a.sin())
    }).collect();
    let mut total=0.;
    for y in -(radius.ceil() as isize)..=radius.ceil() as isize{
        // Slice regular aperture(s) at true pixel-row centres. The horizontal
        // pixel intersection provides edge antialiasing and normalized flux.
        let yy=y as f64;
        let (l,h)=if blades==0{
            if yy.abs()>=r {continue;}
            let x=(r*r-yy*yy).sqrt();
            (-x,x)
        }else{
            let(mut l,mut h)=(f64::INFINITY,f64::NEG_INFINITY);
            for i in 0..vertices.len(){
                let (a,b)=(vertices[i],vertices[(i+1)%vertices.len()]);
                if (a.1-b.1).abs()<1e-10{
                    if (a.1-yy).abs()<1e-10 {l=l.min(a.0.min(b.0));h=h.max(a.0.max(b.0));}
                }else if yy>=a.1.min(b.1)&&yy<=a.1.max(b.1){
                    let x=a.0+(b.0-a.0)*(yy-a.1)/(b.1-a.1);
                    l=l.min(x);h=h.max(x);
                }
            }
            (l,h)
        };
        if !l.is_finite()||!h.is_finite()||h<=l {continue;}
        let lo=(l+0.5).floor() as isize;
        let hi=(h-0.5).ceil() as isize;
        if lo>hi {continue;}
        let left=(lo as f64+0.5).min(h)-l;
        let right=if lo==hi {0.}else{h-(hi as f64-0.5).max(l)};
        let interior=(hi-lo-1).max(0) as f64;
        total+=left+right+interior;
        spans.push(Span{y,lo,hi,left,right,mid:1.});
    }
    if spans.is_empty() || total < 1e-8 {
        spans.push(Span{y:0,lo:0,hi:0,left:1.,right:0.,mid:0.});total=1.;
    }
    for s in &mut spans{s.left/=total;s.right/=total;s.mid/=total;}
    Kernel{spans}
}

// Five strictly ordered depth bands. Focused imagery is exact: it is never
// gathered from defocused pixels behind the focus plane. Near circles are
// composited over farther layers (large/closer near CoCs last).
fn band(coc:f32)->usize{
    if coc>=3. {0}
    else if coc>=0.5 {1}
    else if coc>-0.5 {2}
    else if coc>-3. {3}
    else {4}
}

type Acc=[f64;5]; // premult RGB, alpha, geometric coverage
fn add_range(row:&mut[Acc],lo:isize,hi:isize,k:f64,v:Acc){
    let w=(row.len()-1) as isize;
    let l=lo.max(0);let r=hi.min(w-1);
    if l>r||k<=0. {return;}
    for c in 0..5{let q=k*v[c];row[l as usize][c]+=q;row[r as usize+1][c]-=q;}
}

/// Applies HDR depth of field after solid G-buffer resolve. Alpha is treated
/// as coverage, using premultiplied source contributions, then converted back
/// to straight output. Depth/ID/normal/material AOVs are not changed.
pub(super) fn apply_dof(o:&DofOpts,basis:&CamBasis,w:usize,h:usize,depth:&[f32],
    rgb:&mut[[f32;3]],alpha:&mut[f32],transparent:bool)
{
    if !o.active() || o.validate().is_err() || o.validate_budget(w,h).is_err()
        || w==0||h==0||w.checked_mul(h)!=Some(rgb.len())||depth.len()!=rgb.len()||alpha.len()!=rgb.len(){return;}
    let n=w*h;
    let mut groups=[false;5];
    // Half-pixel quantization bounds kernel count at 49, independent of scene.
    let mut key=Vec::with_capacity(n);
    for &d in depth{
        let c=signed_coc(o,h,basis.tan_half_fov,eye_z(basis.near,basis.far,d));
        let g=band(c);
        let k=(c.abs()*2.).round().min((o.max_radius_px*2.).floor()) as usize;
        let g=if k==0 {2}else{g};
        key.push((g as u8,k as u8));
        groups[g]=true;
    }
    if groups==[false,false,true,false,false]{return;}
    let kernels:Vec<_>=(0..=(o.max_radius_px*2.).ceil() as usize).map(|k|make_kernel(k as f32*0.5,o.blades)).collect();
    let mut diff=vec![[0.;5];(w+1)*h];
    // Keep the exact unblurred inputs until all layers have been composed.
    let mut out=vec![[0f32;4];n]; // premult HDR + alpha
    for g in 0..5{
        if !groups[g] {continue;}
        // Focused layer overwrites all farther contributions at its exact
        // original owned samples. Near layers may still blur over its edges.
        if g==2{
            for (i,&(group,_)) in key.iter().enumerate(){
                if group!=2 {continue;}
                let a=if transparent{alpha[i].clamp(0.,1.)}else{1.};
                // For partial coverage, preserve underlying far radiance.
                for c in 0..3{out[i][c]=rgb[i][c]*a+out[i][c]*(1.-a);}
                out[i][3]=a+out[i][3]*(1.-a);
            }
            continue;
        }
        diff.fill([0.;5]);
        for (i,&(group,k)) in key.iter().enumerate(){
            if group as usize!=g {continue;}
            let (x,y)=((i%w) as isize,(i/w) as isize);
            let a=if transparent {alpha[i].clamp(0.,1.) as f64}else{1.};
            let p=rgb[i];
            let v=[p[0] as f64*a,p[1] as f64*a,p[2] as f64*a,a,1.];
            for span in &kernels[k as usize].spans{
                let yy=y+span.y;if yy<0||yy>=h as isize{continue;}
                let row=&mut diff[(yy as usize)*(w+1)..(yy as usize+1)*(w+1)];
                let (l,r)=(x+span.lo,x+span.hi);
                add_range(row,l,l,span.left,v);
                if l!=r{
                    add_range(row,l+1,r-1,span.mid,v);
                    add_range(row,r,r,span.right,v);
                }
            }
        }
        for y in 0..h{
            let mut a=[0.;5];
            for x in 0..w{
                let i=y*w+x;
                for c in 0..5{ a[c]+=diff[y*(w+1)+x][c];}
                let weight=a[4];
                if weight<=1e-10 {continue;}
                // When no deeper layer is visible in an opaque plate, its
                // boundary colour is unknown: extend the nearest sampled
                // layer rather than invent a black seam/hidden geometry.
                let norm=if !transparent && out[i][3]<=1e-6 {weight}else{weight.max(1.)};
                let cover=(a[3]/norm).clamp(0.,1.) as f32;
                for c in 0..3{out[i][c]=(a[c]/norm).max(0.) as f32+out[i][c]*(1.-cover);}
                out[i][3]=cover+out[i][3]*(1.-cover);
            }
        }
    }
    for i in 0..n{
        let a=out[i][3].clamp(0.,1.);
        if transparent{
            alpha[i]=a;
            rgb[i]=if a>1e-10{[out[i][0]/a,out[i][1]/a,out[i][2]/a]}else{[0.;3]};
        }else if a>1e-10 {
            rgb[i]=[out[i][0]/a,out[i][1]/a,out[i][2]/a];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::CameraIn;
    fn setup() -> (DofOpts,CamBasis) {
        let c=CameraIn{eye:[0.,0.,0.],target:[0.,0.,-1.],up:[0.,1.,0.],fov_y_deg:18.,near:0.05,far:100.};
        (DofOpts{focus_m:1.,fstop:0.7,max_radius_px:16.,blades:0},CamBasis::from_camera(&c,101,101))
    }
    fn depth(b:&CamBasis,z:f32)->f32 { b.far*(z-b.near)/(z*(b.far-b.near)) }
    fn close(a:f32,b:f32,t:f32) {assert!((a-b).abs()<t,"{a} != {b}");}

    #[test]
    fn real_coc_focal_plane_aperture_and_depth_sign() {
        let (o,b)=setup();
        let c=|z|signed_coc(&o,101,b.tan_half_fov,z);
        assert_eq!(c(1.),0.);
        assert!(c(0.5)< -8.);
        assert!(c(3.)>8. && c(f32::INFINITY)>c(3.));
        close(c(0.5).abs(),c(f32::INFINITY),1e-5);
        close(signed_coc(&DofOpts{fstop:1.4,..o},101,b.tan_half_fov,3.),0.5*c(3.),1e-5);
        close(eye_z(b.near,b.far,depth(&b,0.5)),0.5,1e-6);
        assert!(eye_z(b.near,b.far,1.).is_infinite());
    }
    #[test]
    fn circles_and_blade_flux_and_polygon_form(){
        let circ=make_kernel(8.,0);
        let tri=make_kernel(8.,3);
        let total=|k:&Kernel|k.spans.iter().map(|s|s.left+s.right+(s.hi-s.lo-1).max(0) as f64*s.mid).sum::<f64>();
        assert!((total(&circ)-1.).abs()<1e-12);
        assert!((total(&tri)-1.).abs()<1e-12);
        assert!(circ.spans.iter().any(|s|s.y==7));assert!(!tri.spans.iter().any(|s|s.y==7));
        assert!(tri.spans.iter().any(|s|s.y== -7));
    }
    #[test]
    fn isolated_hdr_dot_blurs_in_focus_control_stays_exact_and_shape_changes(){
        let(o,b)=setup();let n=101;
        let center=50*n+50;
        let mut raw=vec![[0.;3];n*n];raw[center]=[100.,5.,0.];
        let run=|o:&DofOpts,z|{let mut c=raw.clone();let mut a=vec![1.;n*n];
            apply_dof(o,&b,n,n,&vec![depth(&b,z);n*n],&mut c,&mut a,false);c};
        assert_eq!(run(&o,1.),raw);
        assert_eq!(run(&DofOpts{fstop:0.,..o},3.),raw);
        let c=run(&o,3.);
        assert!(c[center][0]<1. && c[center+4][0]>0.01);
        assert_eq!(c[center+20],[0.;3]);
        let e=c.iter().map(|x|x[0]).sum::<f32>();close(e,100.,0.01);
        let tri=run(&DofOpts{blades:3,..o},3.);
        assert_ne!(tri,c);
        assert_eq!(c,run(&o,3.));
    }
    #[test]
    fn far_highlights_do_not_leak_through_sharp_foreground_but_near_blur_overlaps(){
        let(o,b)=setup();let n=101;
        let mut original=vec![[0.,0.,10.];n*n];
        let mut z=vec![depth(&b,3.);n*n];
        for y in 0..n{for x in 45..56{original[y*n+x]=[1.,0.,0.];z[y*n+x]=depth(&b,1.);}}
        let mut c=original.clone();let mut a=vec![1.;n*n];
        apply_dof(&o,&b,n,n,&z,&mut c,&mut a,false);
        for y in 0..n{for x in 45..56{assert_eq!(c[y*n+x],original[y*n+x]);}}
        // Same foreground now inside nearer plane: can bleed red on adjacent
        // background and show the actual adjacent blue through the edge.
        for y in 0..n{for x in 45..56{z[y*n+x]=depth(&b,0.5);}}
        c=original.clone();
        apply_dof(&o,&b,n,n,&z,&mut c,&mut a,false);
        assert!(c[50*n+40][0]>0.05 && c[50*n+44][2]<10.);
        assert!(c[50*n+45][2]>0.);
        assert_eq!(c[50*n+20],original[50*n+20]);
    }
    #[test]
    fn transparent_edge_composites_without_black_contamination_and_budget_is_bounded(){
        let(o,b)=setup();let n=101;
        let mut c=vec![[0.;3];n*n];let mut a=vec![0.;n*n];let mut z=vec![1.;n*n];
        for y in 42..59{for x in 42..59{let i=y*n+x;c[i]=[1.,0.25,0.];a[i]=1.;z[i]=depth(&b,0.5);}}
        apply_dof(&o,&b,n,n,&z,&mut c,&mut a,true);
        let i=50*n+38;
        assert!(a[i]>0. && a[i]<1.);close(c[i][0],1.,1e-5);close(c[i][1],0.25,1e-5);
        assert_eq!(a[0],0.);assert_eq!(c[0],[0.;3]);
        assert!(o.validate_budget(2048,2048).is_err());
        assert!(DofOpts{max_radius_px:24.,..o}.validate_budget(1920,1080).is_err());
        assert!(DofOpts{max_radius_px:8.,..o}.validate_budget(720,1280).is_ok());
        assert!(DofOpts{focus_m:f32::NAN,..o}.validate().is_err());
    }
}
