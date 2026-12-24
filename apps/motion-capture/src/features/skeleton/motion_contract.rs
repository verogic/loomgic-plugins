use crate::shared::geometry::{Quat, Vec3};

use super::skeleton_model::JointSpec;

/// The animation of one person: the skeleton, and for each picture the rotation of every joint
/// and the place of the hips.
#[derive(Debug, Clone)]
pub struct Motion {
    /// The number of the person in this run (never an identity).
    pub person: usize,
    /// The joints, every parent before its children.
    pub joints: Vec<JointSpec>,
    /// The height of the person in metres; the rest pose is scaled by it.
    pub height: f64,
    /// When each picture is shown, in milliseconds from the start of the source.
    pub times_ms: Vec<u64>,
    /// For each picture, the rotation of each joint in the frame of its parent (the hips: in the
    /// world). The rest pose has no rotation.
    pub local: Vec<Vec<Quat>>,
    /// For each picture, the rotation of each joint in the world.
    pub global: Vec<Vec<Quat>>,
    /// For each picture, where the hips are in the world, in metres (Y up, the floor at 0).
    pub root: Vec<Vec3>,
    /// How far the world was turned about the left–right axis of the camera to make the floor
    /// level, in radians.
    pub tilt: f64,
}

impl Motion {
    /// The rest place of joint `at` relative to its parent, in metres (for the hips: from the
    /// floor's origin).
    pub fn offset(&self, at: usize) -> Vec3 {
        let joint = &self.joints[at];
        let parent = joint.parent.map_or(Vec3::default(), |p| self.joints[p].rest);
        (joint.rest - parent) * self.height
    }
}
