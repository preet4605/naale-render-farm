//! Native pose-space correctives. A sculpted rest-space shape follows a joint's actual
//! composed local orientation, not a screen-space mask or a scheduled morph key.
use std::sync::{Arc, Weak};
use std::collections::{HashMap,HashSet};
use crate::{instancing::Trs, math::Vec3, mesh::PolyMesh, rig::{WeightMethod,SkinMode,SkinSpec,BoneSpec,VertexSkin}, shape::{ShapeSpec,ShapeKind}, Scene};

/// The mesh identity is deliberately session-local. Reopening an authored scene registers it
/// afresh; replacing or editing the bound mesh in memory requires rebinding the corrective.
#[derive(Clone, Debug)]
struct MeshId(Weak<PolyMesh>);
impl PartialEq for MeshId {
    fn eq(&self, rhs: &Self) -> bool { self.0.ptr_eq(&rhs.0) }
}

/// One immutable, exact snapshot per driven part. Deliberately don't hash weights: if the
/// author changes a binding, fail closed. The render-time check is one linear row comparison
/// per *driven part*, never per pixel; unchanged scenes allocate none of this.
#[derive(Clone,Debug,PartialEq)]
struct BindState {
    spec: SkinSpec,
    raw: Vec<VertexSkin>,
    bones: Vec<BoneSpec>,
    axes: HashMap<String,[f64;4]>,
}
fn same_shape(a:&ShapeSpec,b:&ShapeSpec)->bool {
    a.name==b.name && a.part==b.part && a.amount.to_bits()==b.amount.to_bits() &&
    match (&a.kind,&b.kind) {
        (ShapeKind::Deltas(a),ShapeKind::Deltas(b))=>Arc::ptr_eq(a,b),
        _=>a.kind==b.kind,
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct PoseShape {
    pub(crate) part: String,
    pub(crate) shape: String,
    bone: String,
    target: [f64; 4],
    inner: f64,
    outer: f64,
    strength: f64,
    mesh: MeshId,
    sculpt: ShapeSpec,
    bind: Arc<BindState>,
}

const MAX_DRIVERS: usize = 64;

fn unit(q: [f64; 4]) -> Result<[f64; 4], String> {
    let n = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    if !n.is_finite() || n <= 1e-12 { return Err("pose_shape: invalid joint orientation".into()); }
    Ok(q.map(|x| x / n))
}

impl PoseShape {
    pub fn weight_at(&self, anim: &crate::anim::SceneAnim, t: f64) -> Result<f64, String> {
        if !t.is_finite() || t < 0.0 { return Err("pose_shape: invalid sample time".into()); }
        let q = unit(anim.keyed_pose_at(&self.bone, t).rot)?;
        // q and -q are the same orientation. atan2 is stable even next to identity.
        let sign = if q.iter().zip(self.target).map(|(a,b)| a*b).sum::<f64>() < 0.0 { -1.0 } else { 1.0 };
        let (mut dif, mut sum) = (0.0, 0.0);
        for i in 0..4 {
            dif += (q[i] - sign*self.target[i]).powi(2);
            sum += (q[i] + sign*self.target[i]).powi(2);
        }
        let angle = 4.0 * dif.sqrt().atan2(sum.sqrt()).to_degrees();
        let u = ((self.outer-angle)/(self.outer-self.inner)).clamp(0.0,1.0);
        Ok(self.strength*u*u*(3.0-2.0*u))
    }
}

pub fn bind(scene: &mut Scene, part: &str, shape: &str, bone: &str, pose: Vec3,
            inner: f64, outer: f64, strength: f64) -> Result<(), String> {
    if ![pose.x,pose.y,pose.z,inner,outer,strength].iter().all(|v|v.is_finite())
        || inner < 0.0 || inner >= outer || outer > 180.0 || !(0.0..=1.0).contains(&strength) {
        return Err("pose_shape: require finite XYZ degrees, 0 <= inner_deg < outer_deg <= 180 and strength in 0..1".into());
    }
    if scene.shapes.drivers.len() >= MAX_DRIVERS { return Err("pose_shape: 64 drivers per scene maximum".into()); }
    if scene.shapes.drivers.iter().any(|d| d.part == part && d.shape == shape) {
        return Err("pose_shape: target already has a pose driver".into());
    }
    if scene.shapes.weights.iter().any(|k| k.part == part && k.shape == shape) {
        return Err("pose_shape: keyed shape weight and driver cannot own the same target".into());
    }
    if scene.shapes.unsafe_for_driver.iter().any(|(p,n)| p == part && n == shape) {
        return Err("pose_shape: imported target has unsupported POSITION data or conflicting deltas at a welded seam".into());
    }
    if !scene.rig.has_bone(bone) { return Err(format!("pose_shape: unknown bone '{bone}'")); }
    let anchor = scene.placed_nodes().find(|p| p.name == part)
        .ok_or_else(|| format!("pose_shape: unknown part '{part}'"))?;
    let key = scene.shapes.keys.iter().find(|k| k.part == part && k.name == shape)
        .ok_or_else(|| format!("pose_shape: unknown target '{part}.{shape}'"))?;
    if let ShapeKind::Deltas(d) = &key.kind {
        if d.len() != anchor.mesh.verts.len() || !d.iter().flatten().any(|v| *v != 0.0) {
            return Err("pose_shape: sculpt requires a nonempty, matching vertex-delta field".into());
        }
    }
    let target = unit(Trs::from_translation_rot_deg_scale(Vec3::ZERO, pose, Vec3::new(1.0,1.0,1.0)).rotation)?;
    // Immutable LBS proof: keep the author's non-smoothed, four-slot rows in the same source
    // topology as the sculpt. DQS, recomputed weights and changing bindings are other modes.
    let spec=scene.rig.skins.iter().find(|s|s.part==part).ok_or_else(||format!("pose_shape: missing skin for {part}"))?;
    if spec.skinning!=SkinMode::Lbs || spec.method!=WeightMethod::Imported ||
       spec.smooth!=0 || spec.max_influences!=4 || !spec.bones.is_empty() {
        return Err("pose_shape: requires a fixed, unsmoothed imported four-slot LBS binding (not DQS or procedural weights)".into());
    }
    let raw=scene.rig.imported_weights.get(part).ok_or("pose_shape: missing imported weights")?;
    let bind=if let Some(other)=scene.shapes.drivers.iter().find(|d|d.part==part) {
        validate_one(scene,other,true)?;
        Arc::clone(&other.bind)
    } else {
        crate::rig::portable_mesh_weights(scene,spec).map_err(|e|format!("pose_shape: invalid original LBS binding: {e}"))?;
        Arc::new(BindState{spec:spec.clone(),raw:raw.clone(),bones:scene.rig.bones.clone(),axes:scene.rig.imported_rest_rot.clone()})
    };
    let driver = PoseShape {part:part.into(),shape:shape.into(),bone:bone.into(),target,
                           inner,outer,strength,mesh:MeshId(Arc::downgrade(anchor.mesh)),sculpt:key.clone(),bind};
    validate_one(scene, &driver,true)?;
    scene.shapes.drivers.push(driver);
    Ok(())
}

fn validate_one(scene: &Scene, d: &PoseShape, inspect_bind:bool) -> Result<(), String> {
    let node = scene.placed_nodes().find(|p|p.name == d.part)
        .ok_or_else(|| format!("pose_shape: missing bound part '{}'",d.part))?;
    if !d.mesh.0.ptr_eq(&Arc::downgrade(node.mesh)) || !node.trs.is_identity() {
        return Err("pose_shape: part changed since binding or has nonidentity placement; reopen and rebind".into());
    }
    let mut keys=scene.shapes.keys.iter().filter(|k|k.part==d.part && k.name==d.shape);
    if keys.next().is_none_or(|key|!same_shape(key,&d.sculpt)) || keys.next().is_some() ||
       scene.shapes.weights.iter().any(|k|k.part==d.part && k.shape==d.shape) ||
       scene.shapes.unsafe_for_driver.iter().any(|(p,n)| *p==d.part && *n==d.shape) {
        return Err("pose_shape: bound target was removed, replaced, keyed or no longer has unambiguous welded deltas; reopen and rebind".into());
    }
    if inspect_bind && (scene.vertex_cache.has_part(&d.part) || !scene.rig.has_bone(&d.bone) ||
        scene.rig.skins.iter().find(|s|s.part==d.part)!=Some(&d.bind.spec) ||
        scene.rig.imported_weights.get(&d.part)!=Some(&d.bind.raw) ||
        scene.rig.bones!=d.bind.bones || scene.rig.imported_rest_rot!=d.bind.axes) {
        return Err("pose_shape: fixed LBS binding, weights or rest rig changed, or conflicting vertex cache; reopen and rebind".into());
    }
    Ok(())
}

/// Called before sampling any lit view. Missing/deleted binds cannot silently disappear.
pub fn validate(scene: &Scene) -> Result<(), String> {
    if scene.shapes.drivers.len()>MAX_DRIVERS { return Err("pose_shape: driver count exceeds native bound".into()); }
    let mut seen=HashSet::new();let mut targets=HashSet::new();
    for d in &scene.shapes.drivers {
        if !targets.insert((d.part.as_str(),d.shape.as_str())) { return Err("pose_shape: duplicate driver ownership".into()); }
        validate_one(scene,d,seen.insert(d.part.as_str()))?;
    }
    Ok(())
}

pub fn weight(scene:&Scene, part:&str, shape:&str, t:f64) -> Result<f64,String> {
    if let Some(d) = scene.shapes.drivers.iter().find(|d| d.part == part && d.shape == shape) {
        d.weight_at(&scene.anim,t)
    } else {
        Ok(scene.shapes.eval_weight(part,shape,t))
    }
}

/// This is the same pre-skin position field consumed by both native lit backends.
/// All ordinary unowned shapes retain their original keyed weights.
pub fn morphed_basis(scene: &Scene, part: &str, vertices: &[Vec3],
                    shapes: &[&crate::shape::ShapeSpec], t:f64) -> Result<Option<Vec<[f32;3]>>,String> {
    let w = shapes.iter().map(|s|weight(scene,part,&s.name,t).map(|w|w as f32))
        .collect::<Result<Vec<_>,_>>()?;
    if !w.iter().any(|&w|w.is_finite() && w!=0.0) { return Ok(None); }
    let basis:Vec<_>=vertices.iter().map(|v|v.to_array()).collect();
    let b32:Vec<_>=basis.iter().map(|v|v.map(|x|x as f32)).collect();
    let keys:Vec<_>=shapes.iter().map(|s|sculta_anim::morph::ShapeKey {
        name:s.name.clone(), deltas:crate::shape::shape_deltas(&basis,s)
    }).collect();
    Ok(Some(sculta_anim::morph::apply_shape_keys(&b32,&keys,&w)))
}
