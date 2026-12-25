use crate::shared::geometry::{Quat, Vec3};
use crate::shared::smoothing::OneEuro;

use super::camera_tilt_algorithm::{level_floor, levelled};
use super::fit_picture_algorithm::{fit_picture, LimbBones, Shown};
use super::fit_video_algorithm::fit_video;
use super::hand_track_algorithm::{clean_hands, confirmed_reads, steady_turns};
use super::joint_limits_policy::{clamp_rotation, joint_limit};
use super::lift_depth_algorithm::Lifted;
use super::motion_contract::Motion;
use super::person_size_algorithm::size_skeleton;
use super::points_model::{point as p, Points, POINTS};
use super::self_collision_algorithm::SelfCollision;
use super::skeleton_model::{body, hand_landmark, skeleton, JointSpec, BODY, FINGERS};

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
/// The path of the hips keeps the lower foot still on the floor when nothing tells where the
/// person is. With `seen` given (one camera), the path is where the picture shows the hips once
/// the camera's own turn is taken out, and the body turns back by as much, so that a walk
/// covers its true ground and a jump leaves the floor. The floor is levelled first, so that a
/// person who stands straight is upright on it even when the phone pointed up or down. When the
/// camera was carried and the floor followed ([`Seen::floor`]), the place of the hips is levelled
/// with the camera's tilt in its picture, turned, and moved with the camera.
///
/// The skeleton gets the proportions of the person first (see [`size_skeleton`]). With `seen` given,
/// the arms and the legs are fitted to the picture after that (see [`fit_picture`]), because the
/// steps before each move a joint a little away from where the camera shows it. From there, one fit
/// over the whole video brings the picture, the depth, the bones, the torso and a steady motion
/// together (see [`fit_video`]).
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
/// - `seen`: what the camera shows of where the person is (see [`seen_place`]), when one camera
///   took the video; `None` otherwise.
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
    seen: Option<&Seen>,
) -> Motion {
    let mut joints = skeleton(hands.is_some());
    size_skeleton(&mut joints, &lifted.points, height);
    let mut hands = hands.map(|all| clean_hands(times_ms, &lifted.points, all));
    let mut shown = around_hips(&lifted.points);
    let mut world = smooth_world(times_ms, &shown);
    // The places of the hips in the frame of the first picture: the camera's turn is taken out.
    let seen = seen.map(|seen| {
        let hips = smooth_seen(times_ms, &seen.hips)
            .iter()
            .zip(&seen.turn)
            .enumerate()
            .map(|(t, (v, turn))| {
                // With the floor tracked, the camera's own tilt levels the place first, and the
                // camera's place over the floor is added after its turn.
                let v = match &seen.floor {
                    Some(floor) => {
                        let (sin, cos) = floor.tilt[t].sin_cos();
                        Vec3::new(v.x, v.y * cos + v.z * sin, v.z * cos - v.y * sin)
                    }
                    None => *v,
                };
                let (sin, cos) = turn.sin_cos();
                let turned = Vec3::new(v.x * cos + v.z * sin, v.y, v.z * cos - v.x * sin);
                match &seen.floor {
                    Some(floor) => Vec3::new(
                        turned.x + floor.place[t].0,
                        turned.y,
                        turned.z + floor.place[t].1,
                    ),
                    None => turned,
                }
            })
            .collect::<Vec<Vec3>>();
        (hips, seen)
    });
    let tilt = level_floor(&mut world, height);
    // The body turns back by as much as the camera turned.
    if let Some((_, seen)) = &seen {
        for (frame, turn) in world.iter_mut().zip(&seen.turn) {
            for v in frame.iter_mut().flatten() {
                *v = turned_back(*v, *turn);
            }
        }
    }
    // The hands turn with the body: into the world frame, levelled and turned back as it is.
    if let Some(all) = hands.as_mut() {
        let (tilt_sin, tilt_cos) = tilt.sin_cos();
        for (t, both) in all.iter_mut().enumerate() {
            let (sin, cos) = seen
                .as_ref()
                .map_or((0.0, 1.0), |(_, seen)| seen.turn[t].sin_cos());
            for v in both.iter_mut().flatten().flatten() {
                let w = Vec3::new(
                    v.x,
                    -v.y * tilt_cos - v.z * tilt_sin,
                    v.y * tilt_sin - v.z * tilt_cos,
                );
                *v = Vec3::new(w.x * cos - w.z * sin, w.y, w.z * cos + w.x * sin);
            }
        }
    }
    let hands = hands.as_deref();
    let mut collision = SelfCollision::new();
    for (t, frame) in world.iter_mut().enumerate() {
        let sure = seen
            .as_ref()
            .map_or([false; POINTS], |(_, seen)| seen.sure[t]);
        collision.separate(frame, &sure, height);
    }
    if let Some((_, seen)) = &seen {
        let to_world = |v: Vec3, turn: f64| turned_back(levelled(v, tilt), turn);
        for (frame, turn) in shown.iter_mut().zip(&seen.turn) {
            for v in frame.iter_mut().flatten() {
                *v = to_world(*v, *turn);
            }
        }
        let to_camera: Vec<Vec3> = seen
            .turn
            .iter()
            .map(|turn| to_world(Vec3::new(0.0, 0.0, 1.0), *turn))
            .collect();
        let first = joint_turns(times_ms, &world, hands, &joints, height);
        let roots: Vec<[Vec3; 4]> = first
            .global
            .iter()
            .map(|turns| {
                let places = joint_places(&joints, turns, height);
                LIMB_JOINTS.map(|limb| places[limb[0]])
            })
            .collect();
        let long = |from: usize, to: usize| (joints[to].rest - joints[from].rest).length() * height;
        let mut limbs = BENT_LIMBS.map(|keypoints| LimbBones {
            keypoints,
            lengths: [0.0; 2],
            quick: keypoints[0] == p::LEFT_SHOULDER || keypoints[0] == p::RIGHT_SHOULDER,
        });
        for (limb, [top, middle, end]) in limbs.iter_mut().zip(LIMB_JOINTS) {
            limb.lengths = [long(top, middle), long(middle, end)];
        }
        let shown = Shown {
            points: &shown,
            sure: &seen.sure,
            to_camera: &to_camera,
        };
        fit_picture(&mut world, &roots, &limbs, &shown);
        fit_video(times_ms, &mut world, &roots, &limbs, &shown, height);
    }
    let JointTurns {
        mut global,
        mut local,
        strain,
    } = joint_turns(times_ms, &world, hands, &joints, height);
    // The hands and the fingers keep their turns between the reads of the hand model.
    if let Some(all) = hands {
        for (side, hand) in HANDS.into_iter().enumerate() {
            // A hand that had to be brought far back into its range was read wrong.
            let known: Vec<bool> = all
                .iter()
                .zip(&strain)
                .map(|(both, strain)| both[side].is_some() && strain[side] <= STRAINED)
                .collect();
            let turns: Vec<Quat> = local.iter().map(|frame: &Vec<Quat>| frame[hand]).collect();
            let known = confirmed_reads(times_ms, &known, &turns);
            let fingers = 22 + side * 20..22 + (side + 1) * 20;
            for at in std::iter::once(hand).chain(fingers) {
                let mut turns: Vec<Quat> =
                    local.iter().map(|frame: &Vec<Quat>| frame[at]).collect();
                steady_turns(times_ms, &known, &mut turns);
                for ((frame, whole), turn) in local.iter_mut().zip(global.iter_mut()).zip(turns) {
                    // The mean of turns within an oval range can leave it a little.
                    let turn = clamp_rotation(turn, joints[at].primary, joint_limit(at));
                    frame[at] = turn;
                    let parent = joints[at].parent.map_or(Quat::IDENTITY, |p| whole[p]);
                    whole[at] = parent * turn;
                }
            }
        }
    }
    // The skeleton's feet are not quite where the keypoints of the feet are: the floor and the
    // planted foot come from the skeleton's own feet.
    let feet: Vec<[Option<Vec3>; POINTS]> = global
        .iter()
        .map(|rotations| skeleton_feet(&joints, rotations, height))
        .collect();
    let root = match seen {
        Some((hips, seen)) => {
            // A tracked floor levelled the places already.
            let tilt = if seen.floor.is_some() { 0.0 } else { tilt };
            seen_path(times_ms, (&hips, seen), tilt, &feet, height)
        }
        None => root_path(&feet, height),
    };
    Motion {
        person,
        joints,
        height,
        times_ms: times_ms.to_vec(),
        local,
        global,
        root,
        tilt,
    }
}

/// The turns of the joints in each picture (see [`joint_turns`]).
struct JointTurns {
    /// The turn of every joint in the world.
    global: Vec<Vec<Quat>>,
    /// The turn of every joint against its parent.
    local: Vec<Vec<Quat>>,
    /// How far the left and the right hand were brought back into their range, in radians.
    strain: Vec<[f64; 2]>,
}

/// The turn of every joint in each picture that points its bone at the next keypoint, within the
/// range of the joint. A finger is turned against the hand as it was read, so that it keeps its
/// shape when the hand is brought back into its range.
fn joint_turns(
    times_ms: &[u64],
    world: &[[Option<Vec3>; POINTS]],
    hands: Option<&[[Option<HandShape>; 2]]>,
    joints: &[JointSpec],
    height: f64,
) -> JointTurns {
    let mut global: Vec<Vec<Quat>> = Vec::with_capacity(world.len());
    let mut local: Vec<Vec<Quat>> = Vec::with_capacity(world.len());
    let mut strain = Vec::with_capacity(world.len());
    let mut held: Vec<Quat> = vec![Quat::IDENTITY; joints.len()];
    let bends = bend_planes(times_ms, world);
    for (t, points) in world.iter().enumerate() {
        let hand_now = hands.map(|all| &all[t]);
        let aims = aims_of(points, hand_now, &bends[t], joints.len());
        let mut rotations = vec![Quat::IDENTITY; joints.len()];
        // The hands and the fingers as they were read.
        let mut read = rotations.clone();
        let mut strained = [0.0; 2];
        for (at, joint) in joints.iter().enumerate() {
            let parent = joint.parent.map_or(Quat::IDENTITY, |p| rotations[p]);
            // The parent that the aim is measured against: for a finger, the hand as it was read.
            let shown = match joint.parent {
                Some(above) if at >= BODY.len() => read[above],
                _ => parent,
            };
            let aim = aims[at];
            let mut joint = *joint;
            // The collar bone carries the shoulder to where it was seen from where the chest has it.
            let shoulder = [(6, p::LEFT_SHOULDER), (10, p::RIGHT_SHOULDER)]
                .into_iter()
                .find(|&(collar, _)| collar == at);
            let aim = match shoulder.and_then(|(_, seen)| points[seen]) {
                Some(seen) => {
                    joint.primary = (joints[at + 1].rest - joint.rest)
                        .normalized()
                        .unwrap_or(joint.primary);
                    let along = rotations[body::HIPS]
                        .rotate((joints[body::CHEST].rest - joints[body::HIPS].rest) * height);
                    let collar = along
                        + rotations[body::CHEST]
                            .rotate((joint.rest - joints[body::CHEST].rest) * height);
                    Aim {
                        primary: Some(seen - collar),
                        ..aim
                    }
                }
                None => aim,
            };
            rotations[at] = match aim.primary {
                Some(primary) => {
                    let aimed = Quat::between_frames(
                        joint.primary,
                        joint.secondary,
                        primary,
                        aim.secondary
                            .unwrap_or_else(|| shown.rotate(joint.secondary)),
                        shown.rotate(joint.secondary),
                    );
                    read[at] = aimed;
                    let local = (shown.conjugate() * aimed).normalized();
                    let kept = clamp_rotation(local, joint.primary, joint_limit(at));
                    for (hand, strained) in HANDS.into_iter().zip(&mut strained) {
                        if hand == at {
                            *strained = (local.conjugate() * kept).angle_axis().0;
                        }
                    }
                    parent * kept
                }
                // A bone with nothing to aim at keeps its last rotation relative to its parent.
                None => {
                    read[at] = shown * held[at];
                    parent * held[at]
                }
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
        strain.push(strained);
    }
    JointTurns {
        global,
        local,
        strain,
    }
}

/// Where the middle of the hips is in the camera frame in each picture (x right, y down, z away,
/// in metres), from where and how large the picture shows the person: at `scale` pixels per
/// metre, a person is `focal / scale` metres away, and a pixel is `1 / scale` metres there.
///
/// # Parameters
///
/// - `frames`: the cleaned keypoints of each picture, in pixels.
/// - `scale`: the pixels per metre of each picture (see [`Lifted::scale`]).
/// - `size`: the width and the height of the picture in pixels.
/// - `focal`: the focal length of the camera in pixels.
/// - `pan`: for each picture, how far the background moved in the picture since the first one,
///   in pixels (to the right, down); zeros for a camera that stands still. A shift sideways is
///   read as a camera that turns where it stands; a shift up or down is taken out of the height.
/// - `floor`: the camera's own motion over the floor, when the floor was followed; its turn
///   then stands in place of the one that `pan` gives.
///
/// # Returns
///
/// The places of the hips, the ankles in the picture and the scale, for each picture.
pub fn seen_place(
    frames: &[Points],
    scale: &[f64],
    size: (f64, f64),
    focal: f64,
    pan: &[(f64, f64)],
    floor: Option<FloorSeen>,
) -> Seen {
    // How far the camera's picture moved down over the background, in metres where the person is.
    let mut lowered = 0.0;
    let mut hips = Vec::with_capacity(frames.len());
    for (t, (frame, s)) in frames.iter().zip(scale).enumerate() {
        if t > 0 {
            lowered += (pan[t].1 - pan[t - 1].1) / s;
        }
        let at = frame[p::MID_HIP];
        hips.push(Vec3::new(
            (at.x - size.0 / 2.0) / s,
            (at.y - size.1 / 2.0) / s - lowered,
            focal / s,
        ));
    }
    let ankles = frames
        .iter()
        .zip(pan)
        .map(|(frame, pan)| {
            [p::LEFT_ANKLE, p::RIGHT_ANKLE]
                .map(|i| (frame[i].score >= SURE).then(|| (frame[i].x - pan.0, frame[i].y - pan.1)))
        })
        .collect();
    Seen {
        hips,
        turn: match &floor {
            Some(floor) => floor.turn.clone(),
            None => pan.iter().map(|pan| -pan.0 / focal).collect(),
        },
        ankles,
        sure: frames
            .iter()
            .map(|frame| frame.map(|point| point.score >= SURE))
            .collect(),
        scale: scale.to_vec(),
        floor,
    }
}

/// What one camera shows of where a person is, with the camera's own motion taken out (see [`seen_place`]).
pub struct Seen {
    /// For each picture, where the middle of the hips is in the frame of the camera as it points
    /// in that picture, in metres (x to the right, y down, z away from the camera).
    pub hips: Vec<Vec3>,
    /// For each picture, how far the camera turned to its right since the first picture, in
    /// radians.
    pub turn: Vec<f64>,
    /// For each picture, the left and the right ankle in pixels of a picture that does not move
    /// with the camera, when they were seen.
    pub ankles: Vec<[Option<(f64, f64)>; 2]>,
    /// For each picture, whether the pose model was sure of each keypoint.
    pub sure: Vec<[bool; POINTS]>,
    /// The pixels per metre of each picture.
    pub scale: Vec<f64>,
    /// The camera's own motion over the floor, when the floor was tracked.
    pub floor: Option<FloorSeen>,
}

/// The motion of a camera that is carried, from the floor it shows.
pub struct FloorSeen {
    /// For each picture, where the camera is over the floor since the first picture, in metres:
    /// to the right of the first picture, and away from it.
    pub place: Vec<(f64, f64)>,
    /// For each picture, how far the camera turned to its right since the first picture, in
    /// radians.
    pub turn: Vec<f64>,
    /// For each picture, how far the camera looks down, in radians.
    pub tilt: Vec<f64>,
    /// For each picture, where the left and the right foot are over the floor, in metres in the
    /// same frame, when they were seen.
    pub feet: Vec<[Option<(f64, f64)>; 2]>,
}

/// The places the camera sees the hips at, smoothed: the distance below 1 Hz, because the scale
/// of one picture is rough and a body does not shake in depth.
fn smooth_seen(times_ms: &[u64], seen: &[Vec3]) -> Vec<Vec3> {
    let times: Vec<f64> = times_ms.iter().map(|&t| t as f64 / 1000.0).collect();
    let quick = OneEuro {
        min_cutoff: 3.0,
        beta: 1.0,
        d_cutoff: 1.0,
    };
    let slow = OneEuro {
        min_cutoff: 1.0,
        beta: 0.0,
        d_cutoff: 1.0,
    };
    let axis = |get: fn(&Vec3) -> f64| -> Vec<f64> { seen.iter().map(get).collect() };
    let xs = quick.filter_both_ways(&axis(|v| v.x), &times);
    let ys = quick.filter_both_ways(&axis(|v| v.y), &times);
    let zs = slow.filter_both_ways(&axis(|v| v.z), &times);
    (0..seen.len())
        .map(|t| Vec3::new(xs[t], ys[t], zs[t]))
        .collect()
}

/// With a carried camera, a person is off the floor when they are higher than in the pictures this
/// long before and after, in milliseconds: a jump is over sooner.
const AROUND_MS: u64 = 1500;

/// The path of the hips from where the camera sees them (`seen`, smoothed, in the camera frame):
/// the places are turned into the world frame with the floor levelled by `tilt` and started at
/// the origin over the floor.
///
/// The height keeps the lowest foot point (`feet`, around the hips) on the floor, as long as the
/// picture agrees: where the picture shows the hips more than 4 cm higher than that (against
/// the middle of the video, or of the seconds around for a camera that is carried), the person is
/// off the floor (a jump, a step up) and the height
/// follows the picture, in full from 12 cm.
///
/// Across the floor the path follows the picture only while a foot moves: with both ankles
/// still for a second (a squat, a person who stands) the size of the body in the picture says
/// little, and the hips stay over the feet (see [`root_path`], for a person `height` metres
/// tall).
fn seen_path(
    times_ms: &[u64],
    (seen, shown): (&[Vec3], &Seen),
    tilt: f64,
    feet: &[[Option<Vec3>; POINTS]],
    height: f64,
) -> Vec<Vec3> {
    let (sin, cos) = tilt.sin_cos();
    let world: Vec<Vec3> = seen
        .iter()
        .map(|v| Vec3::new(v.x, -v.y * cos - v.z * sin, -v.z * cos + v.y * sin))
        .collect();
    // The height of the hips with the lowest foot point on the floor.
    let standing: Vec<Option<f64>> = feet
        .iter()
        .map(|frame| {
            frame
                .iter()
                .flatten()
                .map(|foot| -foot.y)
                .max_by(f64::total_cmp)
        })
        .collect();
    let apart: Vec<Option<f64>> = world
        .iter()
        .zip(&standing)
        .map(|(hips, on_floor)| on_floor.map(|h| hips.y - h))
        .collect();
    // Where the picture puts the floor: the middle of the video, or, with a carried camera, of
    // the seconds around, because its tilt is never known to the degree (6 cm at 3.5 m).
    let middle = |from: usize, to: usize| {
        let mut apart: Vec<f64> = apart[from..to].iter().flatten().copied().collect();
        apart.sort_by(f64::total_cmp);
        apart.get(apart.len() / 2).copied()
    };
    let whole = middle(0, apart.len()).unwrap_or(0.0);
    let floors: Vec<f64> = times_ms
        .iter()
        .map(|&time| {
            if shown.floor.is_none() {
                return whole;
            }
            let from = times_ms.partition_point(|&other| other + AROUND_MS < time);
            let to = times_ms.partition_point(|&other| other <= time + AROUND_MS);
            middle(from, to).unwrap_or(whole)
        })
        .collect();
    // The speed of the quicker ankle across the picture, over a fifth of a second.
    let n = world.len();
    let speed: Vec<f64> = (0..n)
        .map(|t| {
            let (mut a, mut b) = (t, t);
            while a > 0 && times_ms[t] - times_ms[a] < 100 {
                a -= 1;
            }
            while b + 1 < n && times_ms[b] - times_ms[t] < 100 {
                b += 1;
            }
            let dt = (times_ms[b] - times_ms[a]) as f64 / 1000.0;
            (0..2)
                .filter_map(|i| match &shown.floor {
                    Some(floor) => {
                        let (from, to) = (floor.feet[a][i]?, floor.feet[b][i]?);
                        (dt > 0.0).then(|| (to.0 - from.0).hypot(to.1 - from.1) / dt)
                    }
                    None => {
                        let (from, to) = (shown.ankles[a][i]?, shown.ankles[b][i]?);
                        (dt > 0.0)
                            .then(|| (to.0 - from.0).hypot(to.1 - from.1) / shown.scale[t] / dt)
                    }
                })
                .fold(0.0, f64::max)
        })
        .collect();
    let pinned = root_path(feet, height);
    let mut place = (0.0, 0.0);
    (0..n)
        .map(|t| {
            if t > 0 {
                let quickest = (0..n)
                    .filter(|&u| times_ms[u].abs_diff(times_ms[t]) <= 500)
                    .map(|u| speed[u])
                    .fold(0.0, f64::max);
                let walks = ((quickest - 0.2) / 0.4).clamp(0.0, 1.0);
                let step = |of: &[Vec3]| (of[t].x - of[t - 1].x, of[t].z - of[t - 1].z);
                let (shown, held) = (step(&world), step(&pinned));
                place.0 += walks * shown.0 + (1.0 - walks) * held.0;
                place.1 += walks * shown.1 + (1.0 - walks) * held.1;
            }
            let high = world[t].y - floors[t];
            let height = match standing[t] {
                Some(h) => h + ((high - h - 0.04) / 0.08).clamp(0.0, 1.0) * (high - h),
                None => high,
            };
            Vec3::new(place.0, height, place.1)
        })
        .collect()
}

/// The points with y up and z towards the camera, relative to the middle of the hips.
fn around_hips(points: &[[Option<Vec3>; POINTS]]) -> Vec<[Option<Vec3>; POINTS]> {
    let to_world = |v: Vec3| Vec3::new(v.x, -v.y, -v.z);
    points
        .iter()
        .map(|frame| {
            let middle = frame[p::MID_HIP].unwrap_or_default();
            frame.map(|point| point.map(|v| to_world(v - middle)))
        })
        .collect()
}

/// `v` turned back by the turn of the camera to its right, in radians.
fn turned_back(v: Vec3, turn: f64) -> Vec3 {
    let (sin, cos) = turn.sin_cos();
    Vec3::new(v.x * cos - v.z * sin, v.y, v.z * cos + v.x * sin)
}

/// A direction of the world of a [`Motion`] as the camera sees it: x to the right in the picture,
/// y up, z towards the camera.
///
/// # Parameters
///
/// - `v`: the direction in the world.
/// - `tilt`: [`Motion::tilt`].
/// - `turn`: how far the camera had turned to its right in this picture, in radians.
pub fn seen_from_camera(v: Vec3, tilt: f64, turn: f64) -> Vec3 {
    levelled(turned_back(v, -turn), -tilt)
}

/// The points of [`around_hips`], smoothed over time.
fn smooth_world(
    times_ms: &[u64],
    points: &[[Option<Vec3>; POINTS]],
) -> Vec<[Option<Vec3>; POINTS]> {
    let mut world = points.to_vec();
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

/// The joints of the left and the right hand.
const HANDS: [usize; 2] = [body::LEFT_HAND, body::RIGHT_HAND];
/// The furthest a hand is brought back into its range before its read counts as wrong, in radians (30°).
const STRAINED: f64 = std::f64::consts::FRAC_PI_6;
/// A keypoint is followed closely when the pose model is at least this sure of it.
const SURE: f64 = 0.5;
/// The spread, in milliseconds, of the weights that steady the plane in which a limb bends.
const BEND_MS: f64 = 100.0;
/// The weight of the body's own front in the plane in which a limb bends: the sine of the bend
/// below which the front counts for more than the bend itself (about 9°).
const STRAIGHT: f64 = 0.15;
/// The sine of the bend above which a limb starts to show its plane by itself (about 12°); from
/// twice this (about 24°) the pictures around it no longer count.
const BENT: f64 = 0.2;
/// The upper and the lower bone of each limb (the arms, then the legs), as keypoints.
const BENT_LIMBS: [[usize; 3]; 4] = [
    [p::LEFT_SHOULDER, p::LEFT_ELBOW, p::LEFT_WRIST],
    [p::RIGHT_SHOULDER, p::RIGHT_ELBOW, p::RIGHT_WRIST],
    [p::LEFT_HIP, p::LEFT_KNEE, p::LEFT_ANKLE],
    [p::RIGHT_HIP, p::RIGHT_KNEE, p::RIGHT_ANKLE],
];

/// The joints of the skeleton at the keypoints of [`BENT_LIMBS`].
const LIMB_JOINTS: [[usize; 3]; 4] = [[7, 8, 9], [11, 12, 13], [14, 15, 16], [18, 19, 20]];

/// The plane in which each limb bends in each picture, as the direction across it (the upper
/// bone × the lower bone): for the left arm, the right arm, the left leg and the right leg.
///
/// A limb that is nearly straight does not show its plane: a little noise then turns the limb
/// about its own line, and a hand or a foot with it. The direction is the mean over the pictures
/// around (weights with a spread of 0.1 s) of the cross product of the two unit bones, whose
/// length is the sine of the bend, so that a bent picture counts for more than a straight one.
/// A limb that is clearly bent uses the plane of its own picture.
/// The plane that the body's front gives (an elbow and a knee bend in the plane of the bone and
/// the front) is added with a small weight, and decides alone for a straight limb.
fn bend_planes(times_ms: &[u64], world: &[[Option<Vec3>; POINTS]]) -> Vec<[Option<Vec3>; 4]> {
    let mut planes = vec![[None; 4]; world.len()];
    for (limb, &[top, middle, end]) in BENT_LIMBS.iter().enumerate() {
        let shown: Vec<Option<Vec3>> = world
            .iter()
            .map(|at| {
                let upper = (at[middle]? - at[top]?).normalized()?;
                let lower = (at[end]? - at[middle]?).normalized()?;
                Some(upper.cross(lower))
            })
            .collect();
        let mut from = 0;
        for (t, at) in world.iter().enumerate() {
            let now = times_ms[t] as f64;
            while now - times_ms[from] as f64 > 3.0 * BEND_MS {
                from += 1;
            }
            let (mut sum, mut weights) = (Vec3::default(), 0.0);
            for (other, &time) in shown.iter().zip(times_ms).skip(from) {
                let apart = (time as f64 - now) / BEND_MS;
                if apart > 3.0 {
                    break;
                }
                if let Some(plane) = other {
                    let weight = (-0.5 * apart * apart).exp();
                    sum = sum + *plane * weight;
                    weights += weight;
                }
            }
            // An arm bends forwards from its upper bone, a leg backwards.
            let by_front = (|| {
                let spine = at[p::NECK]? - at[p::MID_HIP]?;
                let front = (at[p::LEFT_HIP]? - at[p::RIGHT_HIP]?)
                    .cross(spine)
                    .normalized()?;
                let upper = (at[middle]? - at[top]?).normalized()?;
                Some(if limb < 2 {
                    upper.cross(front)
                } else {
                    front.cross(upper)
                })
            })();
            let mean = if weights > 0.0 {
                sum * (1.0 / weights)
            } else {
                sum
            };
            // A limb that is clearly bent shows its plane by itself: in a strike the plane of the
            // pictures around is another one, and the hand would leave its place.
            let own = shown[t].unwrap_or_default();
            let sure = ((own.length() - BENT) / BENT).clamp(0.0, 1.0);
            let mean = mean * (1.0 - sure) + own * sure;
            planes[t][limb] = (mean + by_front.unwrap_or_default() * STRAIGHT).normalized();
        }
    }
    planes
}

/// The aim of every joint in one picture; `points` and `hands` are in the world frame, and
/// `bends` is the plane in which each limb bends (see [`bend_planes`]).
fn aims_of(
    points: &[Option<Vec3>; POINTS],
    hands: Option<&[Option<HandShape>; 2]>,
    bends: &[Option<Vec3>; 4],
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
        // The elbow bends towards the front of the upper arm: the plane of the bend shows
        // where that is.
        let across = bends[side];
        aims[offset + 1] = Aim {
            primary: upper,
            secondary: across
                .zip(upper)
                .map(|(n, u)| n.cross(u))
                .or(fore)
                .or(chest_front),
        };
        aims[offset + 2] = Aim {
            primary: fore,
            secondary: across
                .zip(fore)
                .map(|(n, f)| n.cross(f))
                .or(upper.map(|u| -u)),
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
        // The knee bends forwards: the shin goes back from it, in the plane of the bend.
        let across = bends[2 + side];
        aims[offset] = Aim {
            primary: thigh,
            secondary: across
                .zip(thigh)
                .map(|(n, t)| t.cross(n))
                .or(shin.map(|s| -s))
                .or(hip_front),
        };
        aims[offset + 1] = Aim {
            primary: shin,
            secondary: across.zip(shin).map(|(n, s)| s.cross(n)).or(thigh),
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
            // The knuckles lie on a slant across the hand. A finger bends about the line at right
            // angles to it: about the slant, a fist looks like a bend sideways, which the joints
            // do not allow.
            let thumb_side = hand.and_then(|h| {
                let along = (h[9] - h[0]).normalized()?;
                Some((h[5] - h[17]).without(along))
            });
            for finger in 0..FINGERS.len() {
                for segment in 1..=4 {
                    aims[next] = match (hand, segment) {
                        (Some(h), 1..=3) => Aim {
                            primary: Some(
                                h[hand_landmark(finger, segment + 1)]
                                    - h[hand_landmark(finger, segment)],
                            ),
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

/// The aim of the hand: from the wrist to the middle knuckle, the thumb side as its front; along
/// the forearm when the hand was not read.
fn hand_aim(hand: Option<&HandShape>, fore: Option<Vec3>) -> Aim {
    match hand {
        Some(h) => Aim {
            primary: Some(h[9] - h[0]),
            secondary: Some(h[5] - h[17]),
        },
        None => Aim {
            primary: fore,
            secondary: None,
        },
    }
}

/// The place of every joint of the skeleton relative to its hips, turned by `rotations` (each
/// joint's turn from the rest pose).
pub fn joint_places(joints: &[JointSpec], rotations: &[Quat], height: f64) -> Vec<Vec3> {
    let mut places = vec![Vec3::default(); joints.len()];
    for (at, joint) in joints.iter().enumerate() {
        if let Some(parent) = joint.parent {
            let bone = (joint.rest - joints[parent].rest) * height;
            places[at] = places[parent] + rotations[parent].rotate(bone);
        }
    }
    places
}

/// The places of the skeleton's feet relative to its hips, turned by `rotations` (each joint's
/// turn from the rest pose), as keypoints: the ankles, the heels and the toes.
fn skeleton_feet(joints: &[JointSpec], rotations: &[Quat], height: f64) -> [Option<Vec3>; POINTS] {
    let places = joint_places(joints, rotations, height);
    let mut out = [None; POINTS];
    // The heel is under the ankle and a little behind it; the toes end past the toe joint.
    let heel = Vec3::new(0.0, -0.039, -0.035) * height;
    let tip = Vec3::new(0.0, 0.0, 0.05) * height;
    for (foot, toe, ankle, heel_at, big, small) in [
        (
            16,
            17,
            p::LEFT_ANKLE,
            p::LEFT_HEEL,
            p::LEFT_BIG_TOE,
            p::LEFT_SMALL_TOE,
        ),
        (
            20,
            21,
            p::RIGHT_ANKLE,
            p::RIGHT_HEEL,
            p::RIGHT_BIG_TOE,
            p::RIGHT_SMALL_TOE,
        ),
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
    let lowest = |frame: &[Option<Vec3>; POINTS], foot: usize| -> Option<(f64, Vec3, usize)> {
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
                        i,
                    )
                })
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let mut path = Vec::with_capacity(world.len());
    let mut place = Vec3::default();
    // The foot that carries, its lowest point, and where that point was over the floor.
    let mut carrying: Option<(usize, usize, Vec3)> = None;
    for frame in world {
        let feet = [lowest(frame, 0), lowest(frame, 1)];
        let floor = feet
            .iter()
            .flatten()
            .map(|(y, _, _)| *y)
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
            (Some((foot, _, _)), Some(new)) if foot != new => {
                let (a, b) = (feet[foot].map(|f| f.0), feet[new].map(|f| f.0));
                match (a, b) {
                    (Some(a), Some(b)) if a - b < 0.02 * height => foot,
                    _ => new,
                }
            }
            (Some((foot, _, _)), _) => foot,
            (None, Some(new)) => new,
            (None, None) => 0,
        };
        if let Some((_, spot, lowest)) = feet[chosen] {
            let ground = Vec3::new(spot.x, 0.0, spot.z);
            if let Some((foot, point, before)) = carrying {
                if foot == chosen {
                    // The hips move as the point that stood moves; when another point of the
                    // foot is the lowest now (heel to toe), it carries from here on.
                    let same = frame[point].map_or(ground, |v| Vec3::new(v.x, 0.0, v.z));
                    place = place - (same - before);
                }
            }
            carrying = Some((chosen, lowest, ground));
        }
        path.push(Vec3::new(place.x, lift, place.z));
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::joint_limits_policy::within_limits;
    use crate::features::skeleton::points_model::Point2;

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
        let motion = pose_motion(1, &times, &lifted, None, h, None);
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

    /// A person who stands straight, as ten points of one picture, and the motion of 60 such
    /// pictures in two seconds while the picture shows them grow from 200 to 300 pixels per
    /// metre, with their ankles `step` pixels further down in each picture.
    fn grown(step: f64) -> Motion {
        let h = 1.7;
        let mut frame = [None; POINTS];
        let put = |x: f64, y: f64| Some(Vec3::new(x * h, -y * h, 0.0));
        frame[p::MID_HIP] = put(0.0, 0.53);
        frame[p::LEFT_HIP] = put(0.085, 0.53);
        frame[p::RIGHT_HIP] = put(-0.085, 0.53);
        frame[p::NECK] = put(0.0, 0.818);
        frame[p::LEFT_SHOULDER] = put(0.13, 0.818);
        frame[p::RIGHT_SHOULDER] = put(-0.13, 0.818);
        frame[p::LEFT_KNEE] = put(0.085, 0.285);
        frame[p::LEFT_ANKLE] = put(0.085, 0.039);
        frame[p::RIGHT_KNEE] = put(-0.085, 0.285);
        frame[p::RIGHT_ANKLE] = put(-0.085, 0.039);
        let scale: Vec<f64> = (0..60).map(|t| 200.0 + 100.0 * t as f64 / 59.0).collect();
        let seen = Seen {
            hips: scale
                .iter()
                .map(|s| Vec3::new(0.0, 0.0, 1000.0 / s))
                .collect(),
            turn: vec![0.0; 60],
            ankles: (0..60)
                .map(|t| [Some((300.0, 900.0 + step * t as f64)); 2])
                .collect(),
            sure: vec![[true; POINTS]; 60],
            scale: scale.clone(),
            floor: None,
        };
        let lifted = Lifted {
            points: vec![frame; 60],
            scale,
            off_balance: vec![0.0; 60],
        };
        let times: Vec<u64> = (0..60).map(|t| t * 33).collect();
        pose_motion(1, &times, &lifted, None, h, Some(&seen))
    }

    #[test]
    fn a_camera_that_turns_with_a_person_still_shows_them_move() {
        let mut frame = [Point2 {
            x: 300.0,
            y: 500.0,
            score: 1.0,
        }; POINTS];
        frame[p::MID_HIP].x = 240.0;
        // The background moves 300 pixels to the left.
        let pan: Vec<(f64, f64)> = (0..31).map(|t| (-10.0 * t as f64, 0.0)).collect();
        let seen = seen_place(
            &[frame; 31],
            &[300.0; 31],
            (480.0, 850.0),
            600.0,
            &pan,
            None,
        );
        // 300 pixels at a focal length of 600: half a radian to the right.
        assert!((seen.turn[30] - 0.5).abs() < 1e-9, "{}", seen.turn[30]);
        assert_eq!(seen.ankles[30][0], Some((600.0, 500.0)));
    }

    #[test]
    fn a_floor_that_was_followed_gives_the_turn_of_the_camera() {
        let frame = [Point2 {
            x: 300.0,
            y: 500.0,
            score: 1.0,
        }; POINTS];
        let floor = FloorSeen {
            place: vec![(0.0, 0.0); 3],
            turn: vec![0.0, 0.1, 0.2],
            tilt: vec![0.0; 3],
            feet: vec![[None; 2]; 3],
        };
        // The background says 0.5 rad; the floor is believed.
        let pan = [(0.0, 0.0), (-150.0, 0.0), (-300.0, 0.0)];
        let seen = seen_place(
            &[frame; 3],
            &[300.0; 3],
            (480.0, 850.0),
            600.0,
            &pan,
            Some(floor),
        );
        assert_eq!(seen.turn, vec![0.0, 0.1, 0.2]);
    }

    #[test]
    fn a_person_who_walks_beside_a_carried_camera_covers_the_ground_of_the_camera() {
        // The camera shows the person at one place, 5 m ahead, for two seconds, while it is
        // carried 2 m to its right; the floor shows the feet move with it.
        let h = 1.7;
        let mut frame = [None; POINTS];
        let put = |x: f64, y: f64| Some(Vec3::new(x * h, -y * h, 0.0));
        frame[p::MID_HIP] = put(0.0, 0.53);
        frame[p::LEFT_HIP] = put(0.085, 0.53);
        frame[p::RIGHT_HIP] = put(-0.085, 0.53);
        frame[p::NECK] = put(0.0, 0.818);
        frame[p::LEFT_SHOULDER] = put(0.13, 0.818);
        frame[p::RIGHT_SHOULDER] = put(-0.13, 0.818);
        frame[p::LEFT_KNEE] = put(0.085, 0.285);
        frame[p::LEFT_ANKLE] = put(0.085, 0.039);
        frame[p::RIGHT_KNEE] = put(-0.085, 0.285);
        frame[p::RIGHT_ANKLE] = put(-0.085, 0.039);
        let carried = |t: usize| 2.0 * t as f64 / 59.0;
        let seen = |floor: Option<FloorSeen>| Seen {
            hips: vec![Vec3::new(0.0, 0.0, 5.0); 60],
            turn: vec![0.0; 60],
            ankles: vec![[Some((300.0, 900.0)); 2]; 60],
            sure: vec![[true; POINTS]; 60],
            scale: vec![200.0; 60],
            floor,
        };
        let floor = FloorSeen {
            place: (0..60).map(|t| (carried(t), 0.0)).collect(),
            turn: vec![0.0; 60],
            tilt: vec![0.0; 60],
            feet: (0..60)
                .map(|t| {
                    [
                        Some((carried(t) + 0.14, 5.0)),
                        Some((carried(t) - 0.14, 5.0)),
                    ]
                })
                .collect(),
        };
        let lifted = Lifted {
            points: vec![frame; 60],
            scale: vec![200.0; 60],
            off_balance: vec![0.0; 60],
        };
        let times: Vec<u64> = (0..60).map(|t| t * 33).collect();
        let walked = pose_motion(1, &times, &lifted, None, h, Some(&seen(Some(floor)))).root[59];
        assert!(
            (walked.x - 2.0).abs() < 0.1 && walked.z.abs() < 0.1,
            "{walked:?}"
        );
        // With no floor to tell, the same pictures show a person who stands.
        let stood = pose_motion(1, &times, &lifted, None, h, Some(&seen(None))).root[59];
        assert!(stood.x.abs() < 0.05, "{stood:?}");
    }

    #[test]
    fn a_person_who_grows_in_the_picture_while_they_step_comes_closer() {
        // From 5 m to 3.33 m away.
        let root = grown(10.0).root[59];
        assert!(root.z > 1.3 && root.z < 1.8, "{root:?}");
        assert!((root.y - 0.53 * 1.7).abs() < 0.02, "{root:?}");
    }

    #[test]
    fn a_person_whose_feet_stay_still_in_the_picture_stays_in_place() {
        let root = grown(0.0).root[59];
        assert!(root.z.abs() < 0.01 && root.x.abs() < 0.01, "{root:?}");
    }

    #[test]
    fn a_hand_that_goes_over_the_shoulder_for_a_moment_gets_there() {
        // Long bones in the back put the shoulders higher than the table does; the right arm
        // hangs, goes up beside the head in three pictures, and hangs again.
        let h = 1.7;
        let mut frame = [None; POINTS];
        let put = |x: f64, y: f64, z: f64| Some(Vec3::new(x * h, -y * h, -z * h));
        frame[p::MID_HIP] = put(0.0, 0.53, 0.0);
        frame[p::LEFT_HIP] = put(0.07, 0.53, 0.0);
        frame[p::RIGHT_HIP] = put(-0.07, 0.53, 0.0);
        frame[p::NECK] = put(0.0, 0.87, 0.0);
        frame[p::LEFT_SHOULDER] = put(0.11, 0.85, 0.0);
        frame[p::RIGHT_SHOULDER] = put(-0.11, 0.85, 0.0);
        frame[p::RIGHT_ELBOW] = put(-0.13, 0.67, 0.0);
        frame[p::RIGHT_WRIST] = put(-0.13, 0.53, 0.02);
        for (hip, knee, ankle, x) in [
            (p::LEFT_HIP, p::LEFT_KNEE, p::LEFT_ANKLE, 0.07),
            (p::RIGHT_HIP, p::RIGHT_KNEE, p::RIGHT_ANKLE, -0.07),
        ] {
            assert!(frame[hip].is_some());
            frame[knee] = put(x, 0.285, 0.0);
            frame[ankle] = put(x, 0.039, 0.0);
        }
        let mut points = vec![frame; 40];
        for at in &mut points[20..23] {
            at[p::RIGHT_ELBOW] = put(-0.20, 0.87, 0.12);
            at[p::RIGHT_WRIST] = put(-0.16, 0.96, 0.03);
        }
        let seen = Seen {
            hips: vec![Vec3::new(0.0, 0.0, 5.0); 40],
            turn: vec![0.0; 40],
            ankles: vec![[Some((300.0, 900.0)); 2]; 40],
            sure: vec![[true; POINTS]; 40],
            scale: vec![200.0; 40],
            floor: None,
        };
        let lifted = Lifted {
            points,
            scale: vec![200.0; 40],
            off_balance: vec![0.0; 40],
        };
        let times: Vec<u64> = (0..40).map(|t| t * 33).collect();
        let motion = pose_motion(1, &times, &lifted, None, h, Some(&seen));
        let places = joint_places(&motion.joints, &motion.global[21], h);
        let off = |joint: usize, x: f64, y: f64| {
            (places[joint].x - x * h).hypot(places[joint].y - (y - 0.53) * h)
        };
        assert!(off(11, -0.11, 0.85) < 0.02, "{:?}", places[11]);
        assert!(off(13, -0.16, 0.96) < 0.03, "{:?}", places[13]);
    }

    #[test]
    fn a_fist_closes_every_joint_of_the_fingers() {
        // The left arm goes out to the side with the palm down; the knuckles lie on a slant, as
        // in a real hand, and the fingers bend by 80°, 95° and 60°.
        let h = 1.7;
        let mut frame = [None; POINTS];
        let put = |x: f64, y: f64, z: f64| Some(Vec3::new(x * h, -y * h, -z * h));
        frame[p::MID_HIP] = put(0.0, 0.53, 0.0);
        frame[p::LEFT_HIP] = put(0.085, 0.53, 0.0);
        frame[p::RIGHT_HIP] = put(-0.085, 0.53, 0.0);
        frame[p::NECK] = put(0.0, 0.818, 0.0);
        frame[p::LEFT_SHOULDER] = put(0.13, 0.818, 0.0);
        frame[p::RIGHT_SHOULDER] = put(-0.13, 0.818, 0.0);
        frame[p::LEFT_ELBOW] = put(0.29, 0.818, 0.0);
        frame[p::LEFT_WRIST] = put(0.43, 0.818, 0.0);
        let mut hand = [Vec3::default(); 21];
        for (finger, across) in [0.02, 0.0, -0.02, -0.04].into_iter().enumerate() {
            let knuckle = 5 + finger * 4;
            hand[knuckle] = Vec3::new(0.09 + across * 0.6, 0.0, -across);
            let mut bent = 0.0_f64;
            for (k, bend) in [80.0_f64, 95.0, 60.0].into_iter().enumerate() {
                bent += bend.to_radians();
                let bone = Vec3::new(bent.cos(), bent.sin(), 0.0) * 0.025;
                hand[knuckle + k + 1] = hand[knuckle + k] + bone;
            }
        }
        let lifted = Lifted {
            points: vec![frame; 10],
            scale: vec![200.0; 10],
            off_balance: vec![0.0; 10],
        };
        let times: Vec<u64> = (0..10).map(|t| t * 33).collect();
        let hands = vec![[Some(hand), None]; 10];
        let motion = pose_motion(1, &times, &lifted, Some(&hands), h, None);
        let turns = &motion.global[5];
        for finger in 1..5 {
            for (segment, bend) in [80.0, 95.0, 60.0].into_iter().enumerate() {
                let at = 22 + finger * 4 + segment;
                let above = motion.joints[at].parent.unwrap();
                let (angle, _) = (turns[above].conjugate() * turns[at]).angle_axis();
                assert!(
                    (angle.to_degrees().abs() - bend).abs() < 10.0,
                    "finger {finger}, joint {segment}: {}",
                    angle.to_degrees()
                );
            }
        }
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
        let motion = pose_motion(1, &times, &lifted, None, h, None);
        assert!(within_limits(&motion.local[5]));
        let shin = motion.global[5][15].rotate(Vec3::new(0.0, -1.0, 0.0));
        assert!(shin.z <= 1e-9, "the shin still goes forwards: {shin:?}");
    }
}
