use crate::shared::geometry::Vec3;
use crate::shared::linear_algebra::BandedSquares;

use super::fit_picture_algorithm::{LimbBones, Shown};
use super::points_model::POINTS;
use super::self_collision_algorithm::{LegPart, Torso};

/// The unknowns of one picture: the middle and the end joint of a limb, three axes each.
const BLOCK: usize = 6;

/// How many times the fit is solved, each time from the poses found before: the bones and the
/// torso are not linear. More rounds change nothing against markers.
const ROUNDS: usize = 12;

/// How far each wish of the fit may be missed, in metres (or m/s²): a wish with half the slack
/// counts four times as much. Set on 80 clips of one person with markers and checked on 128 clips
/// of four others.
struct Slack {
    /// Across the picture, from the keypoint.
    picture: f64,
    /// In depth, from the lifted point.
    depth: f64,
    /// The acceleration of a joint around the hips.
    force: f64,
}

/// An arm moves faster than a leg, and its depth is known better: the depth map reads it.
const ARM: Slack = Slack {
    picture: 0.02,
    depth: 0.05,
    force: 14.0,
};
const LEG: Slack = Slack {
    picture: 0.025,
    depth: 0.08,
    force: 7.0,
};
/// Across the picture, for a joint the pose model was not sure of.
const UNSURE: f64 = 0.1;
/// The length of a bone.
const BONE: f64 = 0.01;
/// The way out of the torso or of a leg.
const TORSO: f64 = 0.01;
/// How far a joint moves freely in one round.
const ROUND: f64 = 0.2;
/// Past this many times the slack of the force, a move counts as a real strike or kick, and is
/// smoothed less and less.
const STRIKE: f64 = 3.0;

/// The places along an arm that stay out of the torso, as the shares of the elbow and of the
/// wrist (the shoulder has the rest).
const ALONG_ARM: [(f64, f64); 7] = [
    (0.5, 0.0),
    (0.75, 0.0),
    (1.0, 0.0),
    (0.75, 0.25),
    (0.5, 0.5),
    (0.25, 0.75),
    (0.0, 1.0),
];
/// The palm, on the line of the forearm past the wrist: with the places of [`ALONG_ARM`] it stays
/// out of the legs.
const PALM: (f64, f64) = (-0.35, 1.35);
/// The legs are fitted before the arms, which stay out of them.
const ORDER: [usize; 4] = [2, 3, 0, 1];

/// Moves the elbows, the wrists, the knees and the ankles of the whole video at once to where
/// everything known about them agrees best.
///
/// The steps before run one after the other, and each can undo a part of the one before: an arm
/// that goes back to its keypoint can go back into the torso. Here one least-squares fit holds all
/// of it together: each joint is near its keypoint across the picture and near its lifted point
/// in depth, the bones keep their lengths, no part of an arm is in the torso or in a leg, and no
/// joint speeds up without a reason. An arm that the camera sees over the middle of a leg comes out
/// of it on the camera's side. The poses given are where the fit starts, so an arm in front of the torso
/// stays in front. A limb with a joint missing in a picture is left as it is.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown.
/// - `world`: the points of each picture in the world; the limbs are changed in place.
/// - `roots`: for each picture, where the skeleton has the first joint of each limb.
/// - `limbs`: the limbs, in the order of `roots`: the arms, then the legs.
/// - `shown`: what the camera shows, in the same frame as `world`.
/// - `height`: the height of the person in metres.
pub fn fit_video(
    times_ms: &[u64],
    world: &mut [[Option<Vec3>; POINTS]],
    roots: &[[Vec3; 4]],
    limbs: &[LimbBones; 4],
    shown: &Shown,
    height: f64,
) {
    let torsos: Vec<Option<Torso>> = world.iter().map(Torso::of).collect();
    let mut legs: Vec<Vec<LegPart>> = world.iter().map(|_| Vec::new()).collect();
    for at in ORDER {
        let limb = &limbs[at];
        let [top, middle, end] = limb.keypoints;
        let roots: Vec<Vec3> = roots.iter().map(|four| four[at]).collect();
        let start: Option<Vec<[Vec3; 2]>> = world
            .iter()
            .zip(&roots)
            .map(|(frame, root)| {
                let off = *root - frame[top]?;
                Some([frame[middle]? + off, frame[end]? + off])
            })
            .collect();
        let seen: Option<Vec<[Vec3; 2]>> = shown
            .points
            .iter()
            .map(|frame| Some([frame[middle]?, frame[end]?]))
            .collect();
        let (Some(mut joints), Some(seen)) = (start, seen) else {
            continue;
        };
        for _ in 0..ROUNDS {
            let mut fit = BandedSquares::new(joints.len() * BLOCK, 2 * BLOCK);
            for (t, now) in joints.iter().enumerate() {
                let sure = [middle, end].map(|joint| shown.sure[t][joint]);
                hold_to_picture(&mut fit, t, now, &seen[t], sure, shown.to_camera[t], limb);
                hold_bones(&mut fit, t, now, roots[t], limb.lengths);
                if let (true, Some(torso)) = (limb.quick, &torsos[t]) {
                    hold_out_of_torso(&mut fit, t, now, roots[t], torso, height);
                }
                if limb.quick {
                    let camera = sure[1].then_some(shown.to_camera[t]);
                    hold_out_of_legs(&mut fit, t, now, roots[t], &legs[t], camera);
                }
            }
            hold_steady(&mut fit, times_ms, &joints, limb);
            let found = fit.solve();
            for (now, found) in joints.iter_mut().zip(found.as_chunks::<BLOCK>().0) {
                let [a, b, c, d, e, f] = *found;
                *now = [Vec3::new(a, b, c), Vec3::new(d, e, f)];
            }
        }
        if !limb.quick {
            for ((parts, root), found) in legs.iter_mut().zip(&roots).zip(&joints) {
                parts.extend(LegPart::of([*root, found[0], found[1]], height));
            }
        }
        // The bones are aimed from the keypoints: only their directions count.
        for ((frame, root), found) in world.iter_mut().zip(&roots).zip(joints) {
            let off = frame[top].unwrap_or_default() - *root;
            frame[middle] = Some(found[0] + off);
            frame[end] = Some(found[1] + off);
        }
    }
}

/// How far the joints of `limb` may miss.
fn slack(limb: &LimbBones) -> &'static Slack {
    if limb.quick {
        &ARM
    } else {
        &LEG
    }
}

/// The weight of a term that may miss by `slack`.
fn weight(slack: f64) -> f64 {
    1.0 / (slack * slack)
}

/// Adds the wish that the places of the joints of picture `t`, each along its own direction in
/// `along`, add up to `value`.
fn add_along(fit: &mut BandedSquares, t: usize, along: [Vec3; 2], value: f64, slack: f64) {
    let at = t * BLOCK;
    let [m, e] = along;
    let row = [
        (at, m.x),
        (at + 1, m.y),
        (at + 2, m.z),
        (at + 3, e.x),
        (at + 4, e.y),
        (at + 5, e.z),
    ];
    fit.add(&row, value, weight(slack));
}

/// Each joint is on its keypoint across the picture, near its lifted point in depth, and not far
/// from where the round before had it.
fn hold_to_picture(
    fit: &mut BandedSquares,
    t: usize,
    now: &[Vec3; 2],
    seen: &[Vec3; 2],
    sure: [bool; 2],
    camera: Vec3,
    limb: &LimbBones,
) {
    let slack = slack(limb);
    // Two directions across the picture (any, for a camera that looks straight down).
    let side = Vec3::new(0.0, 1.0, 0.0)
        .cross(camera)
        .normalized()
        .unwrap_or(Vec3::new(1.0, 0.0, 0.0));
    let up = camera.cross(side);
    for joint in 0..2 {
        let across = if sure[joint] { slack.picture } else { UNSURE };
        for (axis, slack) in [(side, across), (up, across), (camera, slack.depth)] {
            for (target, slack) in [(seen[joint], slack), (now[joint], ROUND)] {
                let mut along = [Vec3::default(); 2];
                along[joint] = axis;
                add_along(fit, t, along, target.dot(axis), slack);
            }
        }
    }
}

/// The two bones keep their lengths, along the way they point now.
fn hold_bones(fit: &mut BandedSquares, t: usize, now: &[Vec3; 2], root: Vec3, lengths: [f64; 2]) {
    if let Some(way) = (now[0] - root).normalized() {
        let value = lengths[0] + root.dot(way);
        add_along(fit, t, [way, Vec3::default()], value, BONE);
    }
    if let Some(way) = (now[1] - now[0]).normalized() {
        add_along(fit, t, [-way, way], lengths[1], BONE);
    }
}

/// The places along an arm that are in the torso go out of it the shortest way.
fn hold_out_of_torso(
    fit: &mut BandedSquares,
    t: usize,
    now: &[Vec3; 2],
    root: Vec3,
    torso: &Torso,
    height: f64,
) {
    for (elbow, wrist) in ALONG_ARM {
        let shoulder = root * (1.0 - elbow - wrist);
        let place = now[0] * elbow + now[1] * wrist;
        if let Some((out, depth)) = torso.way_out(shoulder + place, height) {
            let value = place.dot(out) + depth;
            add_along(fit, t, [out * elbow, out * wrist], value, TORSO);
        }
    }
}

/// The places along an arm, and its palm, that are in a leg go out of it: the shortest way,
/// or to the `camera` when it sees the arm over the middle of the leg.
fn hold_out_of_legs(
    fit: &mut BandedSquares,
    t: usize,
    now: &[Vec3; 2],
    root: Vec3,
    legs: &[LegPart],
    camera: Option<Vec3>,
) {
    for (elbow, wrist) in ALONG_ARM.into_iter().chain([PALM]) {
        let shoulder = root * (1.0 - elbow - wrist);
        let place = now[0] * elbow + now[1] * wrist;
        for part in legs {
            if let Some((out, depth)) = part.way_out(shoulder + place, camera) {
                let value = place.dot(out) + depth;
                add_along(fit, t, [out * elbow, out * wrist], value, TORSO);
            }
        }
    }
}

/// No joint speeds up or slows down without a reason. A real strike has one: far above the slack,
/// the wish fades.
fn hold_steady(fit: &mut BandedSquares, times_ms: &[u64], joints: &[[Vec3; 2]], limb: &LimbBones) {
    let force = slack(limb).force;
    for t in 1..joints.len().saturating_sub(1) {
        let before = (times_ms[t] - times_ms[t - 1]) as f64 / 1000.0;
        let after = (times_ms[t + 1] - times_ms[t]) as f64 / 1000.0;
        if before <= 0.0 || after <= 0.0 {
            continue;
        }
        let share = 2.0 / (before + after);
        let (a, c) = (share / before, share / after);
        let around = joints[t - 1].iter().zip(&joints[t]).zip(&joints[t + 1]);
        for (joint, ((&last, &now), &next)) in around.enumerate() {
            let now = last * a - now * (a + c) + next * c;
            let strike = now.length() / (STRIKE * force);
            for axis in 0..3 {
                let at = t * BLOCK + joint * 3 + axis;
                fit.add(
                    &[(at - BLOCK, a), (at, -a - c), (at + BLOCK, c)],
                    0.0,
                    weight(force) / (1.0 + strike * strike),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::points_model::point as p;

    const CAMERA: Vec3 = Vec3::new(0.0, 0.0, 1.0);
    const SHOULDER: Vec3 = Vec3::new(0.2, 0.45, 0.0);
    const HEIGHT: f64 = 1.7;
    const COUNT: usize = 21;

    /// A person who stands still with the left arm down and a little out: the elbow and the
    /// wrist are changed by `pose` in each picture.
    fn video(pose: impl Fn(usize) -> [Vec3; 2]) -> Vec<[Option<Vec3>; POINTS]> {
        (0..COUNT)
            .map(|t| {
                let mut at = [None; POINTS];
                at[p::MID_HIP] = Some(Vec3::default());
                at[p::NECK] = Some(Vec3::new(0.0, 0.5, 0.0));
                at[p::LEFT_HIP] = Some(Vec3::new(0.12, 0.0, 0.0));
                at[p::RIGHT_HIP] = Some(Vec3::new(-0.12, 0.0, 0.0));
                at[p::LEFT_SHOULDER] = Some(SHOULDER);
                let [elbow, wrist] = pose(t);
                at[p::LEFT_ELBOW] = Some(elbow);
                at[p::LEFT_WRIST] = Some(wrist);
                at
            })
            .collect()
    }

    fn fitted(shown: &[[Option<Vec3>; POINTS]]) -> Vec<[Vec3; 2]> {
        let arm = LimbBones {
            keypoints: [p::LEFT_SHOULDER, p::LEFT_ELBOW, p::LEFT_WRIST],
            lengths: [0.28, 0.25],
            quick: true,
        };
        // The other limbs have no points, so the fit leaves them out.
        let none = LimbBones {
            keypoints: [p::RIGHT_SHOULDER, p::RIGHT_ELBOW, p::RIGHT_WRIST],
            ..arm
        };
        let times: Vec<u64> = (0..COUNT as u64).map(|t| t * 33).collect();
        let mut world = shown.to_vec();
        fit_video(
            &times,
            &mut world,
            &[[SHOULDER; 4]; COUNT],
            &[arm, none, none, none],
            &Shown {
                points: shown,
                sure: &[[true; POINTS]; COUNT],
                to_camera: &[CAMERA; COUNT],
            },
            HEIGHT,
        );
        assert!(world.iter().all(|frame| frame[p::RIGHT_ELBOW].is_none()));
        world
            .iter()
            .map(|frame| [frame[p::LEFT_ELBOW].unwrap(), frame[p::LEFT_WRIST].unwrap()])
            .collect()
    }

    /// The arm straight out to the side.
    fn out() -> [Vec3; 2] {
        [
            SHOULDER + Vec3::new(0.28, 0.0, 0.0),
            SHOULDER + Vec3::new(0.53, 0.0, 0.0),
        ]
    }

    #[test]
    fn a_pose_that_agrees_with_everything_stays() {
        for found in fitted(&video(|_| out())) {
            assert!((found[0] - out()[0]).length() < 1e-6, "{found:?}");
            assert!((found[1] - out()[1]).length() < 1e-6, "{found:?}");
        }
    }

    #[test]
    fn a_depth_that_jumps_for_one_picture_is_pulled_back() {
        let found = fitted(&video(|t| {
            let [elbow, wrist] = out();
            let jump = if t == 10 { 0.2 } else { 0.0 };
            [elbow, wrist + Vec3::new(0.0, 0.0, jump)]
        }));
        assert!(found[10][1].z.abs() < 0.05, "{:?}", found[10]);
    }

    #[test]
    fn a_strike_across_the_picture_keeps_its_reach() {
        // The hand goes from beside the shoulder to straight out in two pictures and back.
        let bent = [
            SHOULDER + Vec3::new(0.2, -0.196, 0.0),
            SHOULDER + Vec3::new(0.2, 0.054, 0.0),
        ];
        let shown = video(|t| match t {
            9..=11 => out(),
            8 | 12 => [bent[0].lerp(out()[0], 0.5), bent[1].lerp(out()[1], 0.5)],
            _ => bent,
        });
        let hand = fitted(&shown)[10][1];
        assert!((hand - out()[1]).length() < 0.04, "{hand:?}");
    }

    #[test]
    fn a_hand_in_the_torso_comes_out_on_its_side_and_stays_in_the_picture() {
        // The hand lies over the belly in the picture, a little in front of the spine.
        let elbow = Vec3::new(0.25, 0.18, 0.04);
        let wrist = Vec3::new(0.03, 0.2, 0.04);
        let shown = video(|_| [elbow, wrist]);
        let torso = Torso::of(&shown[0]).unwrap();
        assert!(torso.way_out(wrist, HEIGHT).is_some());
        let hand = fitted(&shown)[10][1];
        let left = torso.way_out(hand, HEIGHT).map_or(0.0, |(_, depth)| depth);
        assert!(left < 0.01, "{hand:?} is {left} m inside");
        assert!(hand.z > 0.1, "{hand:?}");
        assert!(
            (hand.x - wrist.x).hypot(hand.y - wrist.y) < 0.03,
            "{hand:?}"
        );
    }

    #[test]
    fn a_forearm_the_camera_sees_passes_in_front_of_the_thigh() {
        // A deep stance: the thigh goes out to the side, and the arm hangs through it.
        let hip = Vec3::new(0.12, 0.0, 0.0);
        let knee = hip + Vec3::new(0.35, -0.2, 0.1);
        let ankle = knee + Vec3::new(0.0, -0.4, 0.0);
        let elbow = SHOULDER + Vec3::new(0.05, -0.275, 0.0);
        let wrist = elbow + Vec3::new(0.02, -0.249, 0.0);
        let mut shown = video(|_| [elbow, wrist]);
        for frame in &mut shown {
            frame[p::LEFT_KNEE] = Some(knee);
            frame[p::LEFT_ANKLE] = Some(ankle);
        }
        let arm = LimbBones {
            keypoints: [p::LEFT_SHOULDER, p::LEFT_ELBOW, p::LEFT_WRIST],
            lengths: [0.28, 0.25],
            quick: true,
        };
        let leg = LimbBones {
            keypoints: [p::LEFT_HIP, p::LEFT_KNEE, p::LEFT_ANKLE],
            lengths: [(knee - hip).length(), (ankle - knee).length()],
            quick: false,
        };
        let none = LimbBones {
            keypoints: [p::RIGHT_SHOULDER, p::RIGHT_ELBOW, p::RIGHT_WRIST],
            ..arm
        };
        let times: Vec<u64> = (0..COUNT as u64).map(|t| t * 33).collect();
        let mut world = shown.clone();
        fit_video(
            &times,
            &mut world,
            &[[SHOULDER, SHOULDER, hip, hip]; COUNT],
            &[arm, none, leg, none],
            &Shown {
                points: &shown,
                sure: &[[true; POINTS]; COUNT],
                to_camera: &[CAMERA; COUNT],
            },
            HEIGHT,
        );
        let [thigh, _] = LegPart::of([hip, knee, ankle], HEIGHT);
        assert!(thigh.way_out(elbow.lerp(wrist, 0.75), None).is_some());
        let (elbow, wrist) = (
            world[10][p::LEFT_ELBOW].unwrap(),
            world[10][p::LEFT_WRIST].unwrap(),
        );
        for share in [0.25, 0.5, 0.75, 1.0] {
            let place = elbow.lerp(wrist, share);
            let left = thigh.way_out(place, None).map_or(0.0, |(_, depth)| depth);
            assert!(left < 0.015, "{place:?} is {left} m inside");
        }
        assert!(wrist.z > 0.05, "{wrist:?}");
    }

    #[test]
    fn a_video_of_one_picture_is_fitted_too() {
        let mut one = video(|_| out());
        one.truncate(1);
        let arm = LimbBones {
            keypoints: [p::LEFT_SHOULDER, p::LEFT_ELBOW, p::LEFT_WRIST],
            lengths: [0.28, 0.25],
            quick: true,
        };
        let shown = one.clone();
        fit_video(
            &[0],
            &mut one,
            &[[SHOULDER; 4]],
            &[arm; 4],
            &Shown {
                points: &shown,
                sure: &[[true; POINTS]],
                to_camera: &[CAMERA],
            },
            HEIGHT,
        );
        assert!((one[0][p::LEFT_WRIST].unwrap() - out()[1]).length() < 1e-6);
    }
}
