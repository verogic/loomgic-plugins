use crate::shared::geometry::{Quat, Vec3};

/// How far a joint of the body (`BODY`) may turn against its parent, measured from the rest pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JointLimit {
    /// No limit: the hips (the root), the joints that follow others, and the fingers.
    Free,
    /// A ball joint: the bone may point anywhere within `swing` radians of its rest direction,
    /// and turn about itself up to `twist` radians either way.
    Cone { swing: f64, twist: f64 },
    /// A hinge: the bone turns about `axis` (in the rest frame) from straight (0) to `bend`
    /// radians, never past straight, and about itself up to `twist` radians either way.
    Hinge { axis: Vec3, bend: f64, twist: f64 },
}

const fn cone(swing: f64, twist: f64) -> JointLimit {
    JointLimit::Cone {
        swing: swing * std::f64::consts::PI / 180.0,
        twist: twist * std::f64::consts::PI / 180.0,
    }
}

const fn hinge(axis: Vec3, bend: f64, twist: f64) -> JointLimit {
    JointLimit::Hinge {
        axis,
        bend: bend * std::f64::consts::PI / 180.0,
        twist: twist * std::f64::consts::PI / 180.0,
    }
}

/// The limits of the joints of the body (`BODY`), in its order, in degrees from the active ranges of
/// motion in clinical tables (AAOS), a little wider so that only impossible poses are caught.
///
/// The elbow bends towards the front of the upper arm (its secondary axis), so its hinge turns
/// the forearm from the arm's line towards that front. The knee bends the other way: the shin goes
/// back from the thigh's secondary axis. The chest is measured against the hips and the head
/// against the chest, because the spine and the neck follow them half way.
const LIMITS: [JointLimit; 22] = [
    JointLimit::Free,                              // Hips
    JointLimit::Free,                              // Spine (half way)
    cone(70.0, 60.0),                              // Chest, against the hips
    JointLimit::Free,                              // Neck (half way)
    cone(80.0, 85.0),                              // Head, against the chest
    JointLimit::Free,                              // HeadTop_End
    cone(30.0, 30.0),                              // LeftShoulder
    cone(170.0, 100.0),                            // LeftArm
    hinge(Vec3::new(0.0, -1.0, 0.0), 150.0, 30.0), // LeftForeArm
    cone(85.0, 90.0),                              // LeftHand
    cone(30.0, 30.0),                              // RightShoulder
    cone(170.0, 100.0),                            // RightArm
    hinge(Vec3::new(0.0, 1.0, 0.0), 150.0, 30.0),  // RightForeArm
    cone(85.0, 90.0),                              // RightHand
    cone(135.0, 50.0),                             // LeftUpLeg
    hinge(Vec3::new(1.0, 0.0, 0.0), 155.0, 30.0),  // LeftLeg
    cone(55.0, 35.0),                              // LeftFoot
    cone(45.0, 10.0),                              // LeftToeBase
    cone(135.0, 50.0),                             // RightUpLeg
    hinge(Vec3::new(1.0, 0.0, 0.0), 155.0, 30.0),  // RightLeg
    cone(55.0, 35.0),                              // RightFoot
    cone(45.0, 10.0),                              // RightToeBase
];

/// The limit of joint `at` of the skeleton (a finger joint has none).
pub fn joint_limit(at: usize) -> JointLimit {
    LIMITS.get(at).copied().unwrap_or(JointLimit::Free)
}

/// Brings a joint's rotation against its parent within its limit, changing it as little as the
/// limit allows.
///
/// The rotation is split into a twist about the bone's rest direction and a swing of that
/// direction. A cone shortens the swing and the twist to their largest angles. A hinge keeps only
/// the part of the swing about its axis, between straight and its largest bend: a knee bent
/// forwards becomes straight, and a sideways bend is taken out.
///
/// # Parameters
///
/// - `local`: the rotation of the joint against its parent, from the rest pose.
/// - `primary`: the rest direction of the joint's bone.
/// - `limit`: the joint's limit.
///
/// # Returns
///
/// The rotation within the limit (the same rotation when it already was).
pub fn clamp_rotation(local: Quat, primary: Vec3, limit: JointLimit) -> Quat {
    let (swing, twist) = local.swing_twist(primary);
    match limit {
        JointLimit::Free => local,
        JointLimit::Cone {
            swing: most,
            twist: most_twist,
        } => {
            let (angle, axis) = swing.angle_axis();
            if angle <= most && twist.abs() <= most_twist {
                return local;
            }
            Quat::from_axis_angle(axis, angle.min(most))
                * Quat::from_axis_angle(primary, twist.clamp(-most_twist, most_twist))
        }
        JointLimit::Hinge {
            axis,
            bend,
            twist: most_twist,
        } => {
            let pointing = swing.rotate(primary);
            let towards = axis.cross(primary);
            let angle = pointing.dot(towards).atan2(pointing.dot(primary));
            Quat::from_axis_angle(axis, angle.clamp(0.0, bend))
                * Quat::from_axis_angle(primary, twist.clamp(-most_twist, most_twist))
        }
    }
}

/// Whether every joint of the body keeps to its limit in a pose (for tests).
#[cfg(test)]
pub fn within_limits(local: &[Quat]) -> bool {
    use super::skeleton_model::BODY;
    local
        .iter()
        .zip(BODY.iter())
        .enumerate()
        .all(|(at, (&q, joint))| {
            let clamped = clamp_rotation(q, joint.primary, joint_limit(at));
            let probe = Vec3::new(0.3, -0.4, 0.5);
            (clamped.rotate(probe) - q.rotate(probe)).length() < 1e-6
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::skeleton_model::BODY;

    const LEFT_LEG: usize = 15;
    const LEFT_FOREARM: usize = 8;
    const LEFT_UP_LEG: usize = 14;

    fn degrees(d: f64) -> f64 {
        d.to_radians()
    }

    #[test]
    fn a_knee_bent_forwards_becomes_straight_and_a_bent_one_is_kept() {
        let down = BODY[LEFT_LEG].primary;
        let limit = joint_limit(LEFT_LEG);
        let wrong = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), degrees(-40.0));
        let fixed = clamp_rotation(wrong, down, limit);
        assert!((fixed.rotate(down) - down).length() < 1e-9);
        let right = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), degrees(70.0));
        let kept = clamp_rotation(right, down, limit);
        assert!((kept.rotate(down) - right.rotate(down)).length() < 1e-9);
        // The shin goes back.
        assert!(kept.rotate(down).z < 0.0);
    }

    #[test]
    fn an_elbow_stops_at_its_largest_bend_and_loses_a_sideways_bend() {
        let along = BODY[LEFT_FOREARM].primary;
        let limit = joint_limit(LEFT_FOREARM);
        let folded = Quat::from_axis_angle(Vec3::new(0.0, -1.0, 0.0), degrees(175.0));
        let (angle, _) = clamp_rotation(folded, along, limit).angle_axis();
        assert!(
            (angle - degrees(150.0)).abs() < 1e-9,
            "{}",
            angle.to_degrees()
        );
        let sideways = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), degrees(40.0));
        let fixed = clamp_rotation(sideways, along, limit);
        assert!((fixed.rotate(along) - along).length() < 1e-9);
    }

    #[test]
    fn a_thigh_twisted_too_far_turns_back_to_its_limit() {
        let down = BODY[LEFT_UP_LEG].primary;
        let limit = joint_limit(LEFT_UP_LEG);
        let lift = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), degrees(-60.0));
        let twisted = lift * Quat::from_axis_angle(down, degrees(170.0));
        let fixed = clamp_rotation(twisted, down, limit);
        let (_, twist) = fixed.swing_twist(down);
        assert!(
            (twist - degrees(50.0)).abs() < 1e-9,
            "{}",
            twist.to_degrees()
        );
        assert!((fixed.rotate(down) - lift.rotate(down)).length() < 1e-9);
        let fine = lift * Quat::from_axis_angle(down, degrees(20.0));
        assert_eq!(clamp_rotation(fine, down, limit), fine);
    }
}
