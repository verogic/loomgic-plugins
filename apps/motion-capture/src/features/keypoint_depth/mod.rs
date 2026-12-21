//! How far each keypoint is from the camera against the middle of the hips, read by a small
//! network from the keypoints of the pictures around it, as extra evidence for which way a bone
//! points. The network is trained on the CMU motion capture database only.

mod depth_series_algorithm;
mod read_keypoint_depths_use_case;

pub use read_keypoint_depths_use_case::{locate_keypoint_depth_model, read_keypoint_depths};
