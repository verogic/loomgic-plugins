//! Several cameras filming the same person at the same time: the clips lined up in time, the
//! cameras placed from the person alone, and each keypoint placed in 3D where the views agree.

mod adjust_bundle_algorithm;
mod calibrate_cameras_algorithm;
mod camera_model;
mod resample_track_algorithm;
mod see_in_3d_algorithm;
mod sync_clips_algorithm;
mod triangulate_algorithm;

pub use calibrate_cameras_algorithm::Clip;
pub use see_in_3d_algorithm::see_in_3d;
