use crate::shared::geometry::{Quat, Vec3};
use crate::shared::smoothing::OneEuro;

use super::camera_tilt_algorithm::level_floor;
use super::hand_track_algorithm::clean_hands;
use super::joint_limits_policy::{clamp_rotation, joint_limit};
use super::lift_depth_algorithm::Lifted;
use super::motion_contract::Motion;
use super::points_model::{point as p, POINTS};
use super::self_collision_algorithm::SelfCollision;
use super::skeleton_model::{body, hand_landmark, skeleton, JointSpec, FINGERS};

/// The direction of a bone in one picture and the direction its twist is measured by, in the
/// world (Y up).
#[derive(Debug, Clone, Copy, Default)]
struct Aim {
    primary: Option<Vec3>,
    secondary: Option<Vec3>,
}

/// The shape of a hand in one picture: its 21 landmarks in metres around the hand, in the camera
/// frame (x right, y down, z away), as the hand model gives them.
pub type HandShape = [Vec3; 21];

/// Turns the lifted points of a person into the rotations of the skeleton's joints and the path of
/// the hips.
///
/// Each bone is aimed at the next keypoint, and turned about itself so that its hinge or its front
/// faces the way the body shows: the knee bends forwards in the plane of the thigh and the shin,
/// the elbow in the plane of the arm, the hips and the chest face the way the hips and the
/// shoulders do, the head the way the nose does. A finger follows the hand model's landmarks,
/// once a hand read against its forearm is left out, short gaps are filled and the landmarks are
/// smoothed.
/// The path of the hips keeps the lower foot still on the floor (the camera may move, so the
/// picture cannot tell where the person is). The floor is levelled first, so that a person who
/// stands straight is upright on it even when the phone pointed up or down.
///
/// What a body cannot do is taken out on the way: the arms are kept out of the torso and the legs
/// out of each other (moved in depth only), and each joint's turn against its parent is brought
/// within its range (a knee or an elbow bends one way only, and no joint twists too far).
///
/// # Parameters
///
/// - `person`: the number of the person in this run.
/// - `times_ms`: when each picture is shown.
/// - `lifted`: the 3D points of each picture (camera frame).
/// - `hands`: the left and the right hand of each picture, when the hands were read.
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// The animation; with `hands` given, the skeleton has the finger joints.
pub fn pose_motion(
    person: usize,
    times_ms: &[u64],
    lifted: &Lifted,
    hands: Option<&[[Option<HandShape>; 2]]>,
    height: f64,
) -> Motion {
    let joints = skeleton(hands.is_some());
    let hands = hands.map(|all| clean_hands(times_ms, &lifted.points, all));
    let hands = hands.as_deref();
    let mut world = smooth_world(times_ms, &lifted.points);
    level_floor(&mut world, height);
    let mut collision = SelfCollision::new();
    for frame in world.iter_mut() {
        collision.separate(frame, height);
    }
    let mut global = Vec::with_capacity(world.len());
    let mut local = Vec::with_capacity(world.len());
    let mut held: Vec<Quat> = vec![Quat::IDENTITY; joints.len()];
    for (t, points) in world.iter().enumerate() {
        let hand_now = hands.map(|all| &all[t]);
        let aims = aims_of(points, hand_now, joints.len());
        let mut rotations = vec![Quat::IDENTITY; joints.len()];
        for (at, joint) in joints.iter().enumerate() {
            let parent = joint.parent.map_or(Quat::IDENTITY, |p| rotations[p]);
            let aim = aims[at];
            rotations[at] = match aim.primary {
                Some(primary) => {
                    let aimed = Quat::between_frames(
                        joint.primary,
                        joint.secondary,
                        primary,
                        aim.secondary
                            .unwrap_or_else(|| parent.rotate(joint.secondary)),
                        parent.rotate(joint.secondary),
                    );
                    let local = (parent.conjugate() * aimed).normalized();
                    parent * clamp_rotation(local, joint.primary, joint_limit(at))
                }
                // A bone with nothing to aim at keeps its last rotation relative to its parent.
                None => parent * held[at],
            };
            held[at] = parent.conjugate() * rotations[at];
        }
        // The spine and the neck lie between the hips, the chest and the head.
        rotations[body::SPINE] = rotations[body::HIPS].slerp(rotations[body::CHEST], 0.5);
        rotations[body::NECK] = rotations[body::CHEST].slerp(rotations[body::HEAD], 0.5);
        rotations[body::HEAD_TOP] = rotations[body::HEAD];
        let locals = joints
            .iter()
            .enumerate()
            .map(|(at, joint)| match joint.parent {
                Some(parent) => (rotations[parent].conjugate() * rotations[at]).normalized(),
                None => rotations[at],
            })
            .collect();
        global.push(rotations);
        local.push(locals);
    }
    // The skeleton's bones keep table lengths, which differ from the lengths measured in the
    // video: the floor and the planted foot come from the skeleton's own feet.
    let feet: Vec<[Option<Vec3>; POINTS]> = global
        .iter()
        .map(|rotations| skeleton_feet(&joints, rotations, height))
        .collect();
    let root = root_path(&feet, height);
    Motion {
        person,
        joints,
        height,
        times_ms: times_ms.to_vec(),
        local,
        global,
        root,
    }
}

/// The points in the world frame (Y up, the person's front towards the camera is +Z), relative to
/// the middle of the hips, smoothed over time.
fn smooth_world(
    times_ms: &[u64],
    points: &[[Option<Vec3>; POINTS]],
) -> Vec<[Option<Vec3>; POINTS]> {
    let to_world = |v: Vec3| Vec3::new(v.x, -v.y, -v.z);
    let mut world: Vec<[Option<Vec3>; POINTS]> = points
        .iter()
        .map(|frame| {
            let middle = frame[p::MID_HIP].unwrap_or_default();
            frame.map(|point| point.map(|v| to_world(v - middle)))
        })
        .collect();
    let times: Vec<f64> = times_ms.iter().map(|&t| t as f64 / 1000.0).collect();
    let filter = OneEuro {
        min_cutoff: 3.0,
        beta: 1.0,
        d_cutoff: 1.0,
    };
    for joint in 0..POINTS {
        if world.iter().any(|frame| frame[joint].is_none()) {
            continue;
        }
        let axis = |get: fn(Vec3) -> f64| -> Vec<f64> {
            world
                .iter()
                .map(|frame| frame[joint].map_or(0.0, get))
                .collect()
        };
        let xs = filter.filter_both_ways(&axis(|v| v.x), &times);
        let ys = filter.filter_both_ways(&axis(|v| v.y), &times);
        let zs = filter.filter_both_ways(&axis(|v| v.z), &times);
        for (t, frame) in world.iter_mut().enumerate() {
            frame[joint] = Some(Vec3::new(xs[t], ys[t], zs[t]));
        }
    }
    world
}

/// The aim of every joint in one picture.
fn aims_of(
    points: &[Option<Vec3>; POINTS],
    hands: Option<&[Option<HandShape>; 2]>,
    count: usize,
) -> Vec<Aim> {
    let mut aims = vec![Aim::default(); count];
    let at = |i: usize| points[i];
    let between = |a: usize, b: usize| Some(at(b)? - at(a)?);
    let up = Vec3::new(0.0, 1.0, 0.0);
    // The hips and the chest: up the spine, facing the way the hip line and the shoulder line
    // say (left × up is forward).
    let spine = between(p::MID_HIP, p::NECK);
    let hip_front = between(p::RIGHT_HIP, p::LEFT_HIP)
        .zip(spine)
        .map(|(left, spine)| left.cross(spine));
    let chest_front = between(p::RIGHT_SHOULDER, p::LEFT_SHOULDER)
        .zip(spine)
        .map(|(left, spine)| left.cross(spine));
    aims[body::HIPS] = Aim {
        primary: spine,
        secondary: hip_front,
    };
    aims[body::CHEST] = Aim {
        primary: spine,
        secondary: chest_front,
    };
    // The head: up to the head top (or the nose's height), facing the nose.
    let head_up = between(p::NECK, p::HEAD_TOP).or(spine);
    let nose = between(p::NECK, p::NOSE);
    aims[body::HEAD] = Aim {
        primary: head_up,
        secondary: nose,
    };
    // The collar bones, the arms and the legs.
    for (side, offset) in [(0usize, 6usize), (1, 10)] {
        let (shoulder, elbow, wrist) = if side == 0 {
            (p::LEFT_SHOULDER, p::LEFT_ELBOW, p::LEFT_WRIST)
        } else {
            (p::RIGHT_SHOULDER, p::RIGHT_ELBOW, p::RIGHT_WRIST)
        };
        let upper = between(shoulder, elbow);
        let fore = between(elbow, wrist);
        aims[offset] = Aim {
            primary: between(p::NECK, shoulder),
            secondary: chest_front,
        };
        // The elbow bends towards the front of the upper arm: the forearm shows where that is.
        aims[offset + 1] = Aim {
            primary: upper,
            secondary: fore.or(chest_front),
        };
        aims[offset + 2] = Aim {
            primary: fore,
            secondary: upper.map(|u| -u),
        };
        let hand = hands.and_then(|both| both[side].as_ref());
        aims[offset + 3] = hand_aim(hand, fore);
    }
    for (side, offset) in [(0usize, 14usize), (1, 18)] {
        let (hip, knee, ankle, heel, big, small) = if side == 0 {
            (
                p::LEFT_HIP,
                p::LEFT_KNEE,
                p::LEFT_ANKLE,
                p::LEFT_HEEL,
                p::LEFT_BIG_TOE,
                p::LEFT_SMALL_TOE,
            )
        } else {
            (
                p::RIGHT_HIP,
                p::RIGHT_KNEE,
                p::RIGHT_ANKLE,
                p::RIGHT_HEEL,
                p::RIGHT_BIG_TOE,
                p::RIGHT_SMALL_TOE,
            )
        };
        let thigh = between(hip, knee);
        let shin = between(knee, ankle);
        // The knee bends forwards: the shin goes back from it.
        aims[offset] = Aim {
            primary: thigh,
            secondary: shin.map(|s| -s).or(hip_front),
        };
        aims[offset + 1] = Aim {
            primary: shin,
            secondary: thigh,
        };
        let toes = match (at(big), at(small)) {
            (Some(b), Some(s)) => Some(b.lerp(s, 0.5)),
            (Some(b), None) => Some(b),
            _ => None,
        };
        let foot = match (toes, at(heel), at(ankle)) {
            (Some(toes), Some(heel), _) => Some(toes - heel),
            (Some(toes), None, Some(ankle)) => Some(toes - ankle),
            _ => None,
        };
        aims[offset + 2] = Aim {
            primary: foot,
            secondary: shin.map(|s| -s).or(Some(up)),
        };
        aims[offset + 3] = Aim {
            primary: foot,
            secondary: shin.map(|s| -s).or(Some(up)),
        };
    }
    if count > 22 {
        let mut next = 22;
        for side in 0..2 {
            let hand = hands.and_then(|both| both[side].as_ref());
            let thumb_side = hand.map(|h| world_of(h[5] - h[17]));
            for finger in 0..FINGERS.len() {
                for segment in 1..=4 {
                    aims[next] = match (hand, segment) {
                        (Some(h), 1..=3) => Aim {
                            primary: Some(world_of(
                                h[hand_landmark(finger, segment + 1)]
                                    - h[hand_landmark(finger, segment)],
                            )),
                            secondary: thumb_side,
                        },
                        _ => Aim::default(),
                    };
                    next += 1;
                }
            }
        }
    }
    aims
}

/// A direction of the hand model (camera frame) in the world frame.
fn world_of(v: Vec3) -> Vec3 {
    Vec3::new(v.x, -v.y, -v.z)
}

/// The aim of the hand: from the wrist to the middle knuckle, the thumb side as its front; along
/// the forearm when the hand was not read.
fn hand_aim(hand: Option<&HandShape>, fore: Option<Vec3>) -> Aim {
    match hand {
        Some(h) => Aim {
            primary: Some(world_of(h[9] - h[0])),
            secondary: Some(world_of(h[5] - h[17])),
        },
        None => Aim {
            primary: fore,
            secondary: None,
        },
    }
}

/// The places of the skeleton's feet relative to its hips, turned by `rotations` (each joint's
/// turn from the rest pose), as keypoints: the ankles, the heels and the toes.
fn skeleton_feet(joints: &[JointSpec], rotations: &[Quat], height: f64) -> [Option<Vec3>; POINTS] {
    let mut places = vec![Vec3::default(); joints.len()];
    for (at, joint) in joints.iter().enumerate() {
        if let Some(parent) = joint.parent {
            let bone = (joint.rest - joints[parent].rest) * height;
            places[at] = places[parent] + rotations[parent].rotate(bone);
        }
    }
    let mut out = [None; POINTS];
    // The heel is under the ankle and a little behind it; the toes end past the toe joint.
    let heel = Vec3::new(0.0, -0.039, -0.035) * height;
    let tip = Vec3::new(0.0, 0.0, 0.05) * height;
    for (foot, toe, ankle, heel_at, big, small) in [
        (16, 17, p::LEFT_ANKLE, p::LEFT_HEEL, p::LEFT_BIG_TOE, p::LEFT_SMALL_TOE),
        (20, 21, p::RIGHT_ANKLE, p::RIGHT_HEEL, p::RIGHT_BIG_TOE, p::RIGHT_SMALL_TOE),
    ] {
        out[ankle] = Some(places[foot]);
        out[heel_at] = Some(places[foot] + rotations[foot].rotate(heel));
        let end = places[toe] + rotations[toe].rotate(tip);
        out[big] = Some(end);
        out[small] = Some(end);
    }
    out
}

/// The path of the hips: their height keeps the lowest foot point on the floor, and their place
/// over the floor moves so that the foot that carries the weight (the lower one) stays where it
/// is.
fn root_path(world: &[[Option<Vec3>; POINTS]], height: f64) -> Vec<Vec3> {
    const FEET: [[usize; 4]; 2] = [
        [
            p::LEFT_ANKLE,
            p::LEFT_HEEL,
            p::LEFT_BIG_TOE,
            p::LEFT_SMALL_TOE,
        ],
        [
            p::RIGHT_ANKLE,
            p::RIGHT_HEEL,
            p::RIGHT_BIG_TOE,
            p::RIGHT_SMALL_TOE,
        ],
    ];
    let ankle_height = 0.039 * height;
    let lowest = |frame: &[Option<Vec3>; POINTS], foot: usize| -> Option<(f64, Vec3)> {
        FEET[foot]
            .iter()
            .filter_map(|&i| {
                frame[i].map(|v| {
                    (
                        if i == FEET[foot][0] {
                            v.y - ankle_height
                        } else {
                            v.y
                        },
                        v,
                    )
                })
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let mut path = Vec::with_capacity(world.len());
    let mut place = Vec3::default();
    let mut carrying: Option<(usize, Vec3)> = None;
    for frame in world {
        let feet = [lowest(frame, 0), lowest(frame, 1)];
        let floor = feet
            .iter()
            .flatten()
            .map(|(y, _)| *y)
            .fold(f64::INFINITY, f64::min);
        let lift = if floor.is_finite() {
            -floor
        } else {
            0.53 * height
        };
        // The carrying foot changes only when the other is clearly lower.
        let lower = match feet {
            [Some(a), Some(b)] => Some(if a.0 <= b.0 { 0 } else { 1 }),
            [Some(_), None] => Some(0),
            [None, Some(_)] => Some(1),
            [None, None] => None,
        };
        let chosen = match (carrying, lower) {
            (Some((foot, _)), Some(new)) if foot != new => {
                let (a, b) = (feet[foot].map(|f| f.0), feet[new].map(|f| f.0));
                match (a, b) {
                    (Some(a), Some(b)) if a - b < 0.02 * height => foot,
                    _ => new,
                }
            }
            (Some((foot, _)), _) => foot,
            (None, Some(new)) => new,
            (None, None) => 0,
        };
        if let Some((_, spot)) = feet[chosen] {
            let ground = Vec3::new(spot.x, 0.0, spot.z);
            if let Some((foot, before)) = carrying {
                if foot == chosen {
                    place = place - (ground - before);
                }
            }
            carrying = Some((chosen, ground));
        }
        path.push(Vec3::new(place.x, lift, place.z));
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::joint_limits_policy::within_limits;

    #[test]
    fn a_still_standing_person_has_upright_hips_and_stays_in_place() {
        let h = 1.7;
        let mut frame = [None; POINTS];
        // Camera frame: y down, z away; the person faces the camera.
        let put = |x: f64, y: f64, z: f64| Some(Vec3::new(x * h, -y * h, -z * h));
        frame[p::MID_HIP] = put(0.0, 0.53, 0.0);
        frame[p::LEFT_HIP] = put(0.085, 0.53, 0.0);
        frame[p::RIGHT_HIP] = put(-0.085, 0.53, 0.0);
        frame[p::NECK] = put(0.0, 0.818, 0.0);
        frame[p::LEFT_SHOULDER] = put(0.13, 0.818, 0.0);
        frame[p::RIGHT_SHOULDER] = put(-0.13, 0.818, 0.0);
        frame[p::LEFT_KNEE] = put(0.085, 0.285, 0.0);
        frame[p::LEFT_ANKLE] = put(0.085, 0.039, 0.0);
        frame[p::RIGHT_KNEE] = put(-0.085, 0.285, 0.0);
        frame[p::RIGHT_ANKLE] = put(-0.085, 0.039, 0.0);
        let lifted = Lifted {
            points: vec![frame; 10],
            scale: vec![200.0; 10],
            off_balance: vec![0.0; 10],
        };
        let times: Vec<u64> = (0..10).map(|t| t * 100).collect();
        let motion = pose_motion(1, &times, &lifted, None, h);
        let hips = motion.global[5][body::HIPS];
        let up = hips.rotate(Vec3::new(0.0, 1.0, 0.0));
        assert!((up - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-6, "{up:?}");
        let forward = hips.rotate(Vec3::new(0.0, 0.0, 1.0));
        assert!(
            (forward - Vec3::new(0.0, 0.0, 1.0)).length() < 1e-6,
            "{forward:?}"
        );
        let root = motion.root[9];
        assert!((root.y - 0.53 * h).abs() < 0.01, "{root:?}");
        assert!(root.x.abs() < 1e-9 && root.z.abs() < 1e-9);
        // The legs hang straight down: no rotation against the rest pose.
        let knee = motion.global[5][15].rotate(Vec3::new(0.0, -1.0, 0.0));
        assert!((knee - Vec3::new(0.0, -1.0, 0.0)).length() < 1e-6);
    }

    #[test]
    fn a_knee_seen_bending_forwards_is_kept_within_its_range() {
        let h = 1.7;
        let mut frame = [None; POINTS];
        let put = |x: f64, y: f64, z: f64| Some(Vec3::new(x * h, -y * h, -z * h));
        frame[p::MID_HIP] = put(0.0, 0.53, 0.0);
        frame[p::LEFT_HIP] = put(0.085, 0.53, 0.0);
        frame[p::RIGHT_HIP] = put(-0.085, 0.53, 0.0);
        frame[p::NECK] = put(0.0, 0.818, 0.0);
        frame[p::LEFT_SHOULDER] = put(0.13, 0.818, 0.0);
        frame[p::RIGHT_SHOULDER] = put(-0.13, 0.818, 0.0);
        frame[p::LEFT_KNEE] = put(0.085, 0.285, 0.0);
        // The shin goes forwards from the knee: a knee bent the wrong way.
        frame[p::LEFT_ANKLE] = put(0.085, 0.1, 0.16);
        frame[p::RIGHT_KNEE] = put(-0.085, 0.285, 0.0);
        frame[p::RIGHT_ANKLE] = put(-0.085, 0.039, 0.0);
        let lifted = Lifted {
            points: vec![frame; 10],
            scale: vec![200.0; 10],
            off_balance: vec![0.0; 10],
        };
        let times: Vec<u64> = (0..10).map(|t| t * 100).collect();
        let motion = pose_motion(1, &times, &lifted, None, h);
        assert!(within_limits(&motion.local[5]));
        let shin = motion.global[5][15].rotate(Vec3::new(0.0, -1.0, 0.0));
        assert!(shin.z <= 1e-9, "the shin still goes forwards: {shin:?}");
    }
}
