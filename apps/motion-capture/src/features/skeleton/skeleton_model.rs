use crate::shared::geometry::Vec3;

/// A joint of the skeleton that the plugin writes: its name (the Mixamo name without a prefix, so
/// that tools that know Mixamo map it at once), its parent, where it sits in the rest pose, and the
/// axes that its rotation is measured by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JointSpec {
    pub name: &'static str,
    pub parent: Option<usize>,
    /// The place in the rest pose, in shares of the body height: Y up, the person facing +Z, the
    /// left side at +X (the glTF convention). Multiply by the height for metres.
    pub rest: Vec3,
    /// The rest direction of the bone that starts at this joint (towards its first child).
    pub primary: Vec3,
    /// The rest direction that the bone's twist is measured by (at right angles to `primary`).
    pub secondary: Vec3,
}

const UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);
const DOWN: Vec3 = Vec3::new(0.0, -1.0, 0.0);
const LEFT: Vec3 = Vec3::new(1.0, 0.0, 0.0);
const RIGHT: Vec3 = Vec3::new(-1.0, 0.0, 0.0);
const FORWARD: Vec3 = Vec3::new(0.0, 0.0, 1.0);

/// The joints of the body, in an order where every parent comes before its children. The
/// heights are body-height shares from anthropometric tables (Drillis and Contini): hip joints at
/// 0.53, knees at 0.285, ankles at 0.039, shoulders at 0.818, the top of the head at 1.
pub const BODY: [JointSpec; 22] = [
    joint("Hips", None, Vec3::new(0.0, 0.53, 0.0), UP, FORWARD),
    joint("Spine", Some(0), Vec3::new(0.0, 0.60, 0.0), UP, FORWARD),
    joint("Chest", Some(1), Vec3::new(0.0, 0.70, 0.0), UP, FORWARD),
    joint("Neck", Some(2), Vec3::new(0.0, 0.818, 0.0), UP, FORWARD),
    joint("Head", Some(3), Vec3::new(0.0, 0.87, 0.0), UP, FORWARD),
    joint("HeadTop_End", Some(4), Vec3::new(0.0, 1.0, 0.0), UP, FORWARD),
    joint("LeftShoulder", Some(2), Vec3::new(0.02, 0.80, 0.0), LEFT, FORWARD),
    joint("LeftArm", Some(6), Vec3::new(0.13, 0.818, 0.0), LEFT, FORWARD),
    joint("LeftForeArm", Some(7), Vec3::new(0.316, 0.818, 0.0), LEFT, FORWARD),
    joint("LeftHand", Some(8), Vec3::new(0.462, 0.818, 0.0), LEFT, FORWARD),
    joint("RightShoulder", Some(2), Vec3::new(-0.02, 0.80, 0.0), RIGHT, FORWARD),
    joint("RightArm", Some(10), Vec3::new(-0.13, 0.818, 0.0), RIGHT, FORWARD),
    joint("RightForeArm", Some(11), Vec3::new(-0.316, 0.818, 0.0), RIGHT, FORWARD),
    joint("RightHand", Some(12), Vec3::new(-0.462, 0.818, 0.0), RIGHT, FORWARD),
    joint("LeftUpLeg", Some(0), Vec3::new(0.085, 0.53, 0.0), DOWN, FORWARD),
    joint("LeftLeg", Some(14), Vec3::new(0.085, 0.285, 0.0), DOWN, FORWARD),
    joint("LeftFoot", Some(15), Vec3::new(0.085, 0.039, 0.0), FORWARD, UP),
    joint("LeftToeBase", Some(16), Vec3::new(0.085, 0.0, 0.11), FORWARD, UP),
    joint("RightUpLeg", Some(0), Vec3::new(-0.085, 0.53, 0.0), DOWN, FORWARD),
    joint("RightLeg", Some(18), Vec3::new(-0.085, 0.285, 0.0), DOWN, FORWARD),
    joint("RightFoot", Some(19), Vec3::new(-0.085, 0.039, 0.0), FORWARD, UP),
    joint("RightToeBase", Some(20), Vec3::new(-0.085, 0.0, 0.11), FORWARD, UP),
];

/// The places of some joints in [`BODY`].
pub mod body {
    pub const HIPS: usize = 0;
    pub const SPINE: usize = 1;
    pub const CHEST: usize = 2;
    pub const NECK: usize = 3;
    pub const HEAD: usize = 4;
    pub const HEAD_TOP: usize = 5;
    pub const LEFT_HAND: usize = 9;
    pub const RIGHT_HAND: usize = 13;
}

/// The finger joints of one hand, in the order of the 21 landmarks of the hand model: for each
/// finger the three joints after the wrist and its tip.
pub const FINGERS: [&str; 5] = ["Thumb", "Index", "Middle", "Ring", "Pinky"];

/// The landmark of the hand model where finger `finger` (0 = thumb) joint `segment` (1 to 4, 4 is
/// the tip) is.
pub fn hand_landmark(finger: usize, segment: usize) -> usize {
    1 + finger * 4 + (segment - 1)
}

const fn joint(
    name: &'static str,
    parent: Option<usize>,
    rest: Vec3,
    primary: Vec3,
    secondary: Vec3,
) -> JointSpec {
    JointSpec {
        name,
        parent,
        rest,
        primary,
        secondary,
    }
}

/// The joints of the skeleton written for a detail level: the body, and with `hands` the 15
/// joints and 5 tips of each hand.
///
/// # Returns
///
/// The joints, every parent before its children. A hand's joints follow the body; their rest pose
/// is a flat hand in the line of the arm.
pub fn skeleton(hands: bool) -> Vec<JointSpec> {
    let mut joints = BODY.to_vec();
    if hands {
        for (hand, side) in [(body::LEFT_HAND, 1.0), (body::RIGHT_HAND, -1.0)] {
            for finger in 0..FINGERS.len() {
                let mut parent = hand;
                for segment in 1..=4 {
                    let spec = finger_joint(hand, side, finger, segment, parent);
                    joints.push(spec);
                    parent = joints.len() - 1;
                }
            }
        }
    }
    joints
}

/// The names of the finger joints, `LeftHandIndex1` to `LeftHandIndex4` (4 is the tip).
pub const FINGER_NAMES: [[[&str; 4]; 5]; 2] = [
    [
        ["LeftHandThumb1", "LeftHandThumb2", "LeftHandThumb3", "LeftHandThumb4"],
        ["LeftHandIndex1", "LeftHandIndex2", "LeftHandIndex3", "LeftHandIndex4"],
        ["LeftHandMiddle1", "LeftHandMiddle2", "LeftHandMiddle3", "LeftHandMiddle4"],
        ["LeftHandRing1", "LeftHandRing2", "LeftHandRing3", "LeftHandRing4"],
        ["LeftHandPinky1", "LeftHandPinky2", "LeftHandPinky3", "LeftHandPinky4"],
    ],
    [
        ["RightHandThumb1", "RightHandThumb2", "RightHandThumb3", "RightHandThumb4"],
        ["RightHandIndex1", "RightHandIndex2", "RightHandIndex3", "RightHandIndex4"],
        ["RightHandMiddle1", "RightHandMiddle2", "RightHandMiddle3", "RightHandMiddle4"],
        ["RightHandRing1", "RightHandRing2", "RightHandRing3", "RightHandRing4"],
        ["RightHandPinky1", "RightHandPinky2", "RightHandPinky3", "RightHandPinky4"],
    ],
];

/// A finger joint: the knuckles 0.045 of the body height out from the wrist, spread across the
/// palm, the thumb lower and in front, each finger bone shorter than the last.
fn finger_joint(
    hand: usize,
    side: f64,
    finger: usize,
    segment: usize,
    parent: usize,
) -> JointSpec {
    let wrist = Vec3::new(side * 0.462, 0.818, 0.0);
    let spread = [0.022, 0.012, 0.0, -0.011, -0.021][finger];
    let (base, lengths, drop) = if finger == 0 {
        (0.02, [0.0, 0.022, 0.018, 0.016], -0.01)
    } else {
        (0.045, [0.0, 0.025, 0.016, 0.013], 0.0)
    };
    let out: f64 = base + lengths[..segment].iter().sum::<f64>();
    JointSpec {
        name: FINGER_NAMES[usize::from(side < 0.0)][finger][segment - 1],
        parent: Some(if segment == 1 { hand } else { parent }),
        rest: wrist + Vec3::new(side * out, drop, spread),
        primary: if side > 0.0 { LEFT } else { RIGHT },
        secondary: FORWARD,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_parent_comes_first_and_the_names_are_unique() {
        let joints = skeleton(true);
        assert_eq!(joints.len(), 22 + 40);
        for (at, joint) in joints.iter().enumerate() {
            if let Some(parent) = joint.parent {
                assert!(parent < at, "{}", joint.name);
            }
            assert_eq!(
                joints.iter().filter(|other| other.name == joint.name).count(),
                1
            );
        }
        let index_tip = joints
            .iter()
            .find(|j| j.name == "LeftHandIndex4")
            .map(|j| j.rest)
            .unwrap();
        assert!(index_tip.x > 0.5);
        assert_eq!(hand_landmark(1, 4), 8);
    }
}
