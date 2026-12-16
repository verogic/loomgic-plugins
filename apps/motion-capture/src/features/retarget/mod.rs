//! A provided model animated with the motion: its bones matched to ours (Mixamo names, VRM or a
//! mapping) and turned to point where ours point.

mod bone_names_policy;
mod retarget_algorithm;

pub use retarget_algorithm::retarget;
