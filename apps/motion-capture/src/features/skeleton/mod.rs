//! The skeleton of a person in 3D, from the keypoints of a track: the depth of each point, the
//! rotation of each joint, and the path of the body over the floor.

mod balance_algorithm;
mod bone_lengths_algorithm;
mod camera_tilt_algorithm;
mod hand_track_algorithm;
mod join_views_algorithm;
mod joint_limits_policy;
mod lift_depth_algorithm;
mod motion_contract;
mod points_model;
mod pose_motion_algorithm;
mod self_collision_algorithm;
mod skeleton_model;

pub use join_views_algorithm::join_views;
pub use lift_depth_algorithm::{lift_depth, picture_scale, Lifted};
pub use motion_contract::Motion;
pub use points_model::{point, Point2, Points, POINTS, SEEN};
pub use pose_motion_algorithm::{pose_motion, seen_place, FloorSeen, HandShape};
#[cfg(test)]
pub use skeleton_model::skeleton;
pub use skeleton_model::{body, JointSpec};
