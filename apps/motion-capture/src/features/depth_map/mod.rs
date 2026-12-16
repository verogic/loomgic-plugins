//! How near each keypoint is to the camera, read from a depth map of the picture (Depth Anything
//! V2 Small), as extra evidence for which way a bone points.

mod depth_crop_algorithm;
mod read_nearness_use_case;

pub use read_nearness_use_case::{locate_depth_model, read_nearness, Nearness};
