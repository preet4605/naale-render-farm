use crate::person::UP;
use crate::json::*;
use reelcore::{m::*, scene::Screen};

#[derive(Clone,Copy)]
struct Style {
    head:f32, tint:f32, color:[f32;3], glow:f32, tail:f32,
}
pub struct Ghost {
    style:Style,
    solid: f32, edge: f32, gone: Key<f32>, head: bool, back: bool,
}
impl Ghost {
    pub fn read(n: &N) -> Option<Self> {
        let q = n.get("ghost");
        if !q.is_obj() && !n.b("ghost", false) { return None }
        if q.is_obj() { q.only(&["look","head","tint","color","glow","tail","solid","edge","gone","from","back"]); }
        let spirit=match q.s("look","") {
            "spirit"=>true, "" if !q.has("look")=>false,
            _=>q.bad("expected spirit"),
        };
        let opt=|key:&str,off:f32,on:f32| q.f(key,if spirit {on} else {off});
        let solid=opt("solid",0.82,0.62);
        let edge=opt("edge",0.45,0.35);
        let hex=q.s("color","#A9C9E6");
        if hex.len()!=7 || !hex.starts_with('#') || !hex[1..].bytes().all(|b|b.is_ascii_hexdigit()) {
            q.bad("expected #RRGGBB")
        }
        let style=Style {
            head:opt("head",0.94,0.81), tint:opt("tint",0.,0.95),
            glow:opt("glow",0.,0.78), tail:opt("tail",0.,0.46),
            color:[1,3,5].map(|i|u8::from_str_radix(&hex[i..i+2],16).unwrap() as f32),
        };
        if [style.head,style.tint,style.glow].iter().any(|x| !(0. ..=1.).contains(x))
            || !(0. ..=0.8).contains(&style.tail) {
            q.bad("head, tint and glow must be 0..1 and tail 0..0.8")
        }
        let gone = kf(&q,"gone",0.);
        if !(0. ..=1.).contains(&solid) || !(0. ..=1.).contains(&edge)
            || gone.k.iter().any(|x| !(0. ..=1.).contains(&x.1)) {
            q.bad("solid, edge and gone must be between 0 and 1")
        }
        let head = match q.s("from","feet") { "feet"=>false,"head"=>true,_=>q.bad("expected feet or head") };
        Some(Self { style,solid,edge,gone,head,back:q.b("back",false) })
    }
    pub fn sample(&self, t:f32, origin:V, side:V, height:f32, held:Span) -> Mask {
        let falling = self.gone.k.windows(2).rev()
            .find(|p| p[0].0<=t && p[1].1!=p[0].1)
            .is_some_and(|p| p[1].1<p[0].1);
        Mask { style:self.style,origin,side,height:height.max(0.01), held, body:([0;3],[0;3]),
            solid:self.solid,edge:self.edge,g:sat(self.gone.at(t))*1.4-0.2,
            flip:if self.back && falling {true} else {self.head} }
    }
}
type Span = ([usize;3],[usize;3]);
pub struct Mask {
    style:Style, pub body:Span, held:Span, origin:V, side:V, height:f32,
    solid:f32, edge:f32, g:f32, flip:bool,
}
impl Mask {
    fn owns(&self,k:usize,i:usize)->bool {
        [self.body,self.held].iter().any(|(a,b)| a[k]<=i && i<b[k])
    }
}
// Sliding sums of opacity and opacity-weighted depth.
fn blur(src:&[[f32;2]],dst:&mut [[f32;2]],w:usize,h:usize,vertical:bool) {
    let radius=(h/110).max(1);
    let (lines,len,step,start)=if vertical {(w,h,w,1)} else {(h,w,1,w)};
    for l in 0..lines {
        let idx=|x|l*start+x*step;
        let mut sum=[0.;2];
        let mut end=0;
        for x in 0..len {
            while end<len && end<=x+radius {
                for j in 0..2 { sum[j]+=src[idx(end)][j] as f64; }
                end+=1;
            }
            if x>radius {
                for j in 0..2 { sum[j]-=src[idx(x-radius-1)][j] as f64; }
            }
            dst[idx(x)]=sum.map(|v|(v/(end-x.saturating_sub(radius)) as f64) as f32);
        }
    }
}
fn luma(p:&[u8])->f32 {
    (0.2126*p[0] as f32+0.7152*p[1] as f32+0.0722*p[2] as f32)/255.
}
pub fn blend(img:&mut [u8],clean:&[u8],s:&Screen,masks:&[Mask],time:f32,ortho:f32) {
    let mut alpha=vec![0.;s.w*s.h];
    let halo=masks.iter().map(|m|m.style).filter(|v|v.glow>0.)
        .max_by(|a,b|a.glow.total_cmp(&b.glow));
    let active=halo.is_some() || masks.iter().any(|m|m.style.tint>0.);
    let mut hits=if active {vec![None;alpha.len()]} else {vec![]};
    for (i,a) in alpha.iter_mut().enumerate() {
        let Some(id)=s.owner(i).filter(|&x|x>=0) else {continue};
        let k=(id as usize/1000).min(2);
        let Some(m)=masks.iter().find(|m|m.owns(k,id as usize-k*1000)) else {continue};
        let x=(i%s.w) as f32+0.5;
        let y=(i/s.w) as f32+0.5;
        let (origin,ray)=if ortho>0. {
            let dx=(x/s.w as f32*2.-1.)*ortho*(s.w as f32/s.h as f32);
            let dy=(1.-y/s.h as f32*2.)*ortho;
            (s.cam+s.r*dx+s.u*dy,s.f)
        } else {(s.cam,s.ray(x,y))};
        let rim=ss(0.,0.55,s.n[i].dot(ray).abs());
        let thin=m.edge*(1.-rim);
        *a=m.solid*(1.-thin);
        if k==1 { *a=a.max(m.style.head*(1.-0.5*thin)); }
        let mut fade=1.;
        if m.style.tail>0. && k!=1 {
            let p=origin+ray*s.z[i]-m.origin;
            let h=sat(p.1/m.height);
            let local=v(p.dot(m.side),p.1-time*0.12,p.dot(m.side.cross(UP)));
            let noisy=h+0.22*(fbm(local*7.,3)-0.5)*(1.-h);
            fade=ss(0.04,m.style.tail.max(0.04001),noisy)*ss(0.,0.06,h);
            *a*=fade;
        }
        if m.g > -0.2 {
            let p=origin+ray*s.z[i]-m.origin;
            let h=sat(p.1/m.height);
            let local=v(p.dot(m.side),p.1-time*0.05,p.dot(m.side.cross(UP)));
            let h=if m.flip {1.-h} else {h};
            let dissolve=ss(m.g-0.1,m.g+0.1,h+0.14*(fbm(local*9.,3)-0.5));
            *a*=dissolve;
            fade*=dissolve;
        }
        if active { hits[i]=Some((m,k==1,(1.-rim).powi(2)*fade)); }
    }
    for (i,p) in img.chunks_exact_mut(3).enumerate() {
        let mut a=alpha[i];
        // Soften inward only. Keep foreground occluders and ground entirely clean.
        if a>0. && i>=s.w && i+s.w<alpha.len() && i%s.w>0 && i%s.w+1<s.w {
            let outside=[i-1,i+1,i-s.w,i+s.w].iter().filter(|&&j|alpha[j]==0.).count();
            a*=1.-outside as f32*0.125;
        }
        let bg=&clean[i*3..i*3+3];
        if let Some(&(m,head,light))=hits.get(i).and_then(Option::as_ref) {
            let Style{tint,color,glow,..}=m.style;
            let mut body=0.;
            let mut air=0.;
            let mut weight=0.;
            if tint>0. {
                let l=luma(p);
                body=if head {0.06+0.94*l} else {0.16+0.84*l.powf(0.85)};
                air=luma(bg);
                weight=0.55*tint*(a/m.solid.max(f32::MIN_POSITIVE)).min(1.);
            }
            let outline=glow*light*if head {0.3} else {0.6};
            for j in 0..3 {
                let front=mix(p[j] as f32,color[j]*body,tint);
                let back=mix(bg[j] as f32,color[j]*air,weight);
                p[j]=(mix(back,front,a)+color[j]*outline).round() as u8;
            }
        } else {
            for j in 0..3 { p[j]=mix(bg[j] as f32,p[j] as f32,a).round() as u8; }
        }
    }
    if let Some(style)=halo {
        let mut field:Vec<_>=alpha.iter().enumerate().map(|(i,&a)|
            if a>0. {[a,a*s.z[i]]} else {[0.;2]}).collect();
        let mut tmp=vec![[0.;2];field.len()];
        for _ in 0..2 {
            blur(&field,&mut tmp,s.w,s.h,false);
            blur(&tmp,&mut field,s.w,s.h,true);
        }
        for (i,[a,z]) in field.into_iter().enumerate() {
            if hits[i].is_none() && a>0. && (s.z[i]>z/a-0.05 || s.owner(i).is_none()) {
                for j in 0..3 {
                    let p=&mut img[3*i+j];
                    *p=(*p as f32+style.color[j]*style.glow*0.35*a).round() as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_hit_and_dissolve() {
        let data=parse(r#"{"ghost":{"gone":[[0,0],[1,1],[2,0]],"back":true}}"#).unwrap();
        let effect=Ghost::read(&N{j:&data,path:"actor".into()}).unwrap();
        let f=v(0.,0.,-1.);
        let s=Screen{w:1,h:4,cam:v(0.,0.5,1.),f,r:v(1.,0.,0.),u:UP,th:0.5,
            z:&[1.;4],id:&[1005<<8,6<<8,2005<<8,5<<8],n:&[f;4]};
        let sample=|t| {
            let mut mask=effect.sample(t,v(0.,0.,0.),s.r,1.,([0;3],[0,0,1]));
            mask.body=([0;3],[1,1,0]);
            let mut rgb=[100;12];
            blend(&mut rgb,&[0;12],&s,&[mask],t,0.5);
            [rgb[0],rgb[3],rgb[6],rgb[9]]
        };
        assert_eq!(sample(0.),[94,0,82,82]);
        assert_eq!(sample(0.5)[0],94);
        assert_eq!(sample(0.5)[3],0);
        assert_eq!(sample(1.),[0;4]);
        assert_eq!(sample(1.5)[0],0);
        assert_eq!(sample(1.5)[3],82);
    }
    #[test]
    fn spirit_body_ground_and_foreground() {
        let data=parse(r#"{"ghost":{"look":"spirit"}}"#).unwrap();
        let effect=Ghost::read(&N{j:&data,path:"actor".into()}).unwrap();
        let f=v(0.,0.,-1.);
        let s=Screen{w:1,h:3,cam:v(0.,0.5,1.),f,r:v(1.,0.,0.),u:UP,th:0.5,
            z:&[1.,0.2,1.],id:&[5<<8,6<<8,5<<8],n:&[f,f,f]};
        let mut mask=effect.sample(0.,v(0.,0.,0.),s.r,1.,([0;3],[0;3]));
        mask.body=([0;3],[1,0,0]);
        let mut rgb=[200,60,40,10,20,30,200,60,40];
        blend(&mut rgb,&[0,0,0,10,20,30,80,70,60],&s,&[mask],0.,0.75);
        assert!(rgb[2]>=rgb[0] && rgb[0]>0);
        assert_eq!(&rgb[3..],&[10,20,30,80,70,60]);
    }
}
