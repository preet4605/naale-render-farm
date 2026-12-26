//! Typed opt-in renderer controls. Material IDs must resolve to actual scene geometry in the caller.
pub use super::optics_air::FogOpts;
pub use super::optics_lens::DofOpts;
pub use super::optics_indirect::IndirectOpts;
pub use super::optics_light::{LightOpts, RimOpts, ScatterOpts};
pub use super::optics_water::WaterOpts;
#[derive(Debug, Default)]
pub struct OpticsOptions {
    /// Optional tier-controlled sun/spot edge; point cubemap faces use half this.
    pub shadow_edge: Option<usize>,
    pub light: Option<LightOpts>,
    pub indirect: Option<IndirectOpts>,
    pub water: Option<WaterOpts>,
    pub fog: Option<FogOpts>,
    pub dof: Option<DofOpts>,
    /// (strength, linear pre-exposure threshold). Unlike ordinary bloom only emitted radiance seeds it.
    pub emissive_bloom: Option<(f32, f32)>,
}
impl OpticsOptions {
    pub fn is_empty(&self) -> bool {
        self.shadow_edge.is_none()
            && self.light.is_none()
            && self.indirect.is_none()
            && self.water.is_none()
            && self.fog.is_none()
            && self.dof.is_none()
            && self.emissive_bloom.is_none()
    }
}
