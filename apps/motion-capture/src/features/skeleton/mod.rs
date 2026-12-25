//! The skeleton of a person in 3D, from the keypoints of a track: the depth of each point, the
//! rotation of each joint, and the path of the body over the floor.
//!
//! Exception to the slice size (12 files): the slice has 15. The depth step and the rotation step
//! share the points and the tilt, and a split moves files that other work is based on. Owner: the
//! motion-capture plugin. Temporary: it ends when the depth step gets a slice of its own.

mod balance_algorithm;
mod bone_lengths_algorithm;
mod camera_tilt_algorithm;
mod fit_picture_algorithm;
mod fit_video_algorithm;
mod hand_track_algorithm;
mod join_views_algorithm;
mod joint_limits_policy;
mod lift_depth_algorithm;
mod motion_contract;
mod person_size_algorithm;
mod points_model;
mod pose_motion_algorithm;
mod self_collision_algorithm;
mod skeleton_model;

pub use join_views_algorithm::join_views;
pub use lift_depth_algorithm::{lift_depth, picture_scale, Lifted};
pub use motion_contract::Motion;
pub use points_model::{point, Point2, Points, POINTS, SEEN};
pub use pose_motion_algorithm::{
    joint_places, pose_motion, seen_from_camera, seen_place, FloorSeen, HandShape,
};
#[cfg(test)]
pub use skeleton_model::skeleton;
pub use skeleton_model::{body, JointSpec};
