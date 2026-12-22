use crate::shared::geometry::{Quat, Vec3};

/// How far a joint may turn against its parent, measured from the rest pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JointLimit {
    /// No limit: the hips (the root), and the joints that follow others.
    Free,
    /// A ball joint: the bone may point anywhere within `swing` radians of its rest direction,
    /// and turn about itself up to `twist` radians either way.
    Cone { swing: f64, twist: f64 },
    /// A hinge: the bone turns about `axis` (in the rest frame) from straight (0) to `bend`
    /// radians, never past straight, and about itself up to `twist` radians either way.
    Hinge { axis: Vec3, bend: f64, twist: f64 },
    /// A joint that reaches another angle each way (a wrist bends far up and down, and little to
    /// the sides). The bone bends about `axis` (in the rest frame) within `bend` radians and
    /// leans towards `axis` within `side` radians, each from its least (below 0) to its most. A
    /// joint that does both at once reaches less of each: the reach is an oval. It turns about
    /// itself up to `twist` radians either way; with `rolls`, that turn is made above the
    /// joint (the forearm rolls the wrist), and the bend is measured after it.
    Oval {
        axis: Vec3,
        bend: (f64, f64),
        side: (f64, f64),
        twist: f64,
        rolls: bool,
    },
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

/// What a flexible person reaches past the clinical range each way, in degrees.
const STRETCH: f64 = 10.0;

/// An oval joint from its clinical range in degrees; the stretch is added here.
const fn oval(axis: Vec3, bend: (f64, f64), side: (f64, f64), twist: f64) -> JointLimit {
    const RADIANS: f64 = std::f64::consts::PI / 180.0;
    JointLimit::Oval {
        axis,
        bend: ((bend.0 - STRETCH) * RADIANS, (bend.1 + STRETCH) * RADIANS),
        side: ((side.0 - STRETCH) * RADIANS, (side.1 + STRETCH) * RADIANS),
        twist: twist * RADIANS,
        rolls: false,
    }
}

/// An oval joint whose own turn is made above it.
const fn rolled(limit: JointLimit) -> JointLimit {
    match limit {
        JointLimit::Oval {
            axis,
            bend,
            side,
            twist,
            ..
        } => JointLimit::Oval {
            axis,
            bend,
            side,
            twist,
            rolls: true,
        },
        other => other,
    }
}

/// The axis about which a left hand and its fingers close (the palm faces down in the rest pose);
/// it points to the side of the little finger.
const LEFT_CLOSE: Vec3 = Vec3::new(0.0, 0.0, -1.0);
/// The same for a right hand; it points to the side of the thumb.
const RIGHT_CLOSE: Vec3 = Vec3::new(0.0, 0.0, 1.0);
/// The axis about which a thigh lifts to the front and the toes lift. It points to the right.
const LIFT: Vec3 = Vec3::new(-1.0, 0.0, 0.0);

/// A thigh reaches far to the front and the sides, and little to the back. The sides stay wide,
/// because the knees go out when a person squats: 60° to the side took the legs of a deep squat
/// away from the markers (1 cm).
const THIGH: JointLimit = oval(LIFT, (-25.0, 125.0), (-125.0, 125.0), 50.0);

/// The limits of the joints of the body (`BODY`), in its order, in degrees from the active ranges of
/// motion in clinical tables, a little wider so that only impossible poses are caught. The ranges
/// were checked against Luttgens and Hamilton (1997), the joint study of the CDC (hips) and a study of
/// 100 thumbs (PMC3653006).
///
/// The elbow bends towards the front of the upper arm (its secondary axis), so its hinge turns
/// the forearm from the arm's line towards that front. The knee bends the other way: the shin goes
/// back from the thigh's secondary axis. The chest is measured against the hips and the head
/// against the chest, because the spine and the neck follow them half way. A wrist, a hip and an
/// ankle reach another angle each way.
const LIMITS: [JointLimit; 22] = [
    JointLimit::Free,                                              // Hips
    JointLimit::Free,                                              // Spine (half way)
    cone(70.0, 60.0),                                              // Chest, against the hips
    JointLimit::Free,                                              // Neck (half way)
    cone(80.0, 85.0),                                              // Head, against the chest
    JointLimit::Free,                                              // HeadTop_End
    cone(30.0, 30.0),                                              // LeftShoulder
    cone(170.0, 100.0),                                            // LeftArm
    hinge(Vec3::new(0.0, -1.0, 0.0), 150.0, 30.0),                 // LeftForeArm
    rolled(oval(LEFT_CLOSE, (-70.0, 80.0), (-20.0, 30.0), 90.0)),  // LeftHand
    cone(30.0, 30.0),                                              // RightShoulder
    cone(170.0, 100.0),                                            // RightArm
    hinge(Vec3::new(0.0, 1.0, 0.0), 150.0, 30.0),                  // RightForeArm
    rolled(oval(RIGHT_CLOSE, (-70.0, 80.0), (-30.0, 20.0), 90.0)), // RightHand
    THIGH,                                                         // LeftUpLeg
    hinge(Vec3::new(1.0, 0.0, 0.0), 155.0, 30.0),                  // LeftLeg
    oval(LIFT, (-50.0, 25.0), (-30.0, 30.0), 35.0),                // LeftFoot
    cone(45.0, 10.0),                                              // LeftToeBase
    THIGH,                                                         // RightUpLeg
    hinge(Vec3::new(1.0, 0.0, 0.0), 155.0, 30.0),                  // RightLeg
    oval(LIFT, (-50.0, 25.0), (-30.0, 30.0), 35.0),                // RightFoot
    cone(45.0, 10.0),                                              // RightToeBase
];

/// The limit of a joint of a finger: `finger` from 0 (the thumb) to 4 and `segment` from 1 (the
/// knuckle) to 3; the tip (4) follows. A finger closes to the palm and hardly opens past flat,
/// and only its knuckle moves to the sides. The thumb stands away from the palm and bends across it.
fn finger_limit(left: bool, finger: usize, segment: usize) -> JointLimit {
    // `side` is written for a left hand: below 0 to the thumb's side.
    let (bend, side, twist) = match (finger, segment) {
        (0, 1) => ((-20.0, 60.0), (-70.0, 20.0), 40.0),
        (0, 2) => ((-20.0, 40.0), (-10.0, 60.0), 30.0),
        (0, 3) => ((-20.0, 40.0), (-15.0, 80.0), 30.0),
        (_, 1) => ((-30.0, 90.0), (-20.0, 20.0), 15.0),
        (_, 2) => ((0.0, 105.0), (0.0, 0.0), 10.0),
        (_, 3) => ((0.0, 80.0), (0.0, 0.0), 10.0),
        _ => return JointLimit::Free,
    };
    if left {
        oval(LEFT_CLOSE, bend, side, twist)
    } else {
        oval(RIGHT_CLOSE, bend, (-side.1, -side.0), twist)
    }
}

/// The limit of joint `at` of the skeleton: a joint of the body, then the twenty finger joints of
/// the left hand and those of the right one (see `skeleton`).
pub fn joint_limit(at: usize) -> JointLimit {
    match at.checked_sub(LIMITS.len()) {
        None => LIMITS[at],
        Some(at) => finger_limit(at < 20, at % 20 / 4, at % 4 + 1),
    }
}

/// Brings a joint's rotation against its parent within its limit, changing it as little as the
/// limit allows.
///
/// The rotation is split into a twist about the bone's rest direction and a swing of that
/// direction. A cone shortens the swing and the twist to their largest angles. A hinge keeps only
/// the part of the swing about its axis, between straight and its largest bend: a knee bent
/// forwards becomes straight, and a sideways bend is taken out. An oval brings a bend that is too far
/// back to its edge, in the same direction.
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
        JointLimit::Oval {
            axis,
            bend,
            side,
            twist: most_twist,
            rolls,
        } => {
            let roll = Quat::from_axis_angle(primary, twist);
            let swing = if rolls {
                roll.conjugate() * swing * roll
            } else {
                swing
            };
            let (angle, about) = swing.angle_axis();
            let share = |turn: f64, (least, most): (f64, f64)| {
                turn / if turn < 0.0 { -least } else { most }
            };
            let reach = share(angle * about.dot(axis), bend)
                .hypot(share(angle * about.dot(primary.cross(axis)), side));
            if reach <= 1.0 && twist.abs() <= most_twist {
                return local;
            }
            let swing = Quat::from_axis_angle(about, angle / reach.max(1.0));
            let roll = Quat::from_axis_angle(primary, twist.clamp(-most_twist, most_twist));
            if rolls {
                roll * swing
            } else {
                swing * roll
            }
        }
    }
}

/// Whether every joint, the fingers too, keeps to its limit in a pose (for tests).
#[cfg(test)]
pub fn within_limits(local: &[Quat]) -> bool {
    use super::skeleton_model::skeleton;
    local
        .iter()
        .zip(skeleton(true))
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
    use crate::features::skeleton::skeleton_model::{skeleton, BODY};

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

    /// The limit and the rest direction of a joint, by its name.
    fn joint(name: &str) -> (JointLimit, Vec3) {
        let joints = skeleton(true);
        let at = joints.iter().position(|joint| joint.name == name).unwrap();
        (joint_limit(at), joints[at].primary)
    }

    /// The direction of the bone of joint `name`, turned by `degrees` about `axis` and brought
    /// within its limit.
    fn pointing(name: &str, axis: Vec3, by: f64) -> Vec3 {
        let (limit, primary) = joint(name);
        clamp_rotation(Quat::from_axis_angle(axis, degrees(by)), primary, limit).rotate(primary)
    }

    /// The angle between two directions, in degrees.
    fn apart(a: Vec3, b: Vec3) -> f64 {
        a.dot(b).clamp(-1.0, 1.0).acos().to_degrees()
    }

    #[test]
    fn a_wrist_bends_far_to_the_palm_and_little_to_the_sides() {
        for (name, close) in [("LeftHand", LEFT_CLOSE), ("RightHand", RIGHT_CLOSE)] {
            let (_, rest) = joint(name);
            let palm = pointing(name, close, 85.0);
            assert!(apart(palm, rest) > 84.9 && palm.y < 0.0, "{palm:?}");
            // About the vertical the hand goes to the side of the thumb (forwards) or away.
            let to_thumb = rest.cross(Vec3::new(0.0, 0.0, 1.0)).normalized().unwrap();
            let side = pointing(name, to_thumb, 60.0);
            assert!((apart(side, rest) - 30.0).abs() < 1e-6 && side.z > 0.0);
            let other = pointing(name, -to_thumb, 60.0);
            assert!((apart(other, rest) - 40.0).abs() < 1e-6 && other.z < 0.0);
        }
    }

    #[test]
    fn a_wrist_bent_back_and_sideways_at_once_is_brought_to_the_edge_of_its_reach() {
        // Seen in a video: 58° back and 46° to the side of the little finger.
        let (limit, rest) = joint("LeftHand");
        let seen = Vec3::new(0.37, 0.58, -0.72).normalized().unwrap();
        let turn = Quat::from_axis_angle(
            rest.cross(seen).normalized().unwrap(),
            degrees(apart(rest, seen)),
        );
        let fixed = clamp_rotation(turn, rest, limit).rotate(rest);
        assert!(fixed.y > 0.2 && fixed.z < -0.2, "{fixed:?}");
        assert!(apart(fixed, rest) < 55.0, "{}", apart(fixed, rest));
    }

    #[test]
    fn a_rolled_forearm_carries_the_way_the_wrist_bends() {
        // The palm faces forwards or back: up and down are now to the sides of the hand.
        let (limit, rest) = joint("LeftHand");
        let up = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), degrees(70.0));
        let roll = Quat::from_axis_angle(rest, degrees(90.0));
        let flat = clamp_rotation(up, rest, limit).rotate(rest);
        let rolled = clamp_rotation(up * roll, rest, limit).rotate(rest);
        assert!(apart(flat, rest) > 69.9);
        assert!(apart(rolled, rest) < 41.0, "{}", apart(rolled, rest));
    }

    #[test]
    fn a_finger_closes_and_does_not_bend_back_or_sideways() {
        for (hand, close) in [("Left", LEFT_CLOSE), ("Right", RIGHT_CLOSE)] {
            for finger in ["Index", "Middle", "Ring", "Pinky"] {
                for segment in ["2", "3"] {
                    let name = format!("{hand}Hand{finger}{segment}");
                    let (_, rest) = joint(&name);
                    let closed = pointing(&name, close, 80.0);
                    assert!(apart(closed, rest) > 79.9 && closed.y < 0.0, "{name}");
                    assert!(apart(pointing(&name, close, -60.0), rest) < 10.1, "{name}");
                    let up = Vec3::new(0.0, 1.0, 0.0);
                    assert!(apart(pointing(&name, up, 60.0), rest) < 10.1, "{name}");
                }
                let knuckle = format!("{hand}Hand{finger}1");
                let (_, rest) = joint(&knuckle);
                let aside = pointing(&knuckle, Vec3::new(0.0, 1.0, 0.0), 60.0);
                assert!((apart(aside, rest) - 30.0).abs() < 1e-6, "{knuckle}");
            }
        }
    }

    #[test]
    fn a_thigh_lifts_high_to_the_front_and_little_to_the_back() {
        let front = pointing("LeftUpLeg", LIFT, 120.0);
        assert!(front.z > 0.8 && front.y > 0.4, "{front:?}");
        let down = Vec3::new(0.0, -1.0, 0.0);
        let back = pointing("LeftUpLeg", LIFT, -80.0);
        assert!((apart(back, down) - 35.0).abs() < 1e-6 && back.z < 0.0);
        let aside = pointing("LeftUpLeg", Vec3::new(0.0, 0.0, 1.0), 100.0);
        assert!((apart(aside, down) - 100.0).abs() < 1e-6 && aside.x > 0.0);
    }

    #[test]
    fn a_turn_brought_within_a_limit_stays_there() {
        let joints = skeleton(true);
        for (at, joint) in joints.iter().enumerate() {
            for step in 0..200 {
                let s = step as f64;
                let axis = Vec3::new((s * 1.3).sin(), (s * 2.1).cos(), (s * 0.7).sin());
                let turn = Quat::from_axis_angle(axis.normalized().unwrap(), s * 0.015);
                let once = clamp_rotation(turn, joint.primary, joint_limit(at));
                let twice = clamp_rotation(once, joint.primary, joint_limit(at));
                let probe = Vec3::new(0.3, -0.4, 0.5);
                let moved = (once.rotate(probe) - twice.rotate(probe)).length();
                assert!(moved < 1e-6, "{} {step}: {moved}", joint.name);
            }
        }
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
