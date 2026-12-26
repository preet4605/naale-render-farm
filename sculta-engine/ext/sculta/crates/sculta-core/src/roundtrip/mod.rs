//! Source-detached GLB interchange. Distinct from CAD import: logical streams and
//! all supported scenes, skins and animations keep their glTF-facing identities.
mod document;
mod edit;
mod panel;

pub use document::Document;
pub use edit::{Edit, NodeId, PrimitiveId};

mod projection;
pub use projection::{bake_normal, bake_surface, BakeSettings, BakeResult, OcclusionSettings, Selection};
pub use projection::{bake_relief,apply_relief,ReliefOutput};

pub use projection::{transfer_normals, BrushMask, NormalTransfer, TransferSettings};
