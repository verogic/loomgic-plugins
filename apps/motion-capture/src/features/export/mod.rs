//! The animation as files: BVH for animation tools and GLB (glTF 2.0) for viewers and engines.

mod bvh_mapper;
mod glb_mapper;

pub use bvh_mapper::to_bvh;
pub use glb_mapper::to_glb;
