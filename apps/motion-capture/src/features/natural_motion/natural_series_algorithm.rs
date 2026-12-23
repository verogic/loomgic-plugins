use crate::features::skeleton::{point as p, Lifted, Points};
use crate::shared::geometry::Vec3;

/// The time between two pictures that the network reads, in milliseconds: 30 pictures a second,
/// the rate of the motions it was trained on.
const STEP_MS: f64 = 1000.0 / 30.0;

/// How many times the first and the last picture are given again before and after the series: the
/// network was trained on windows out of longer motions, and reads an edge badly.
const PAD: usize = 40;

/// The joints that the network reads: three for each limb, from the body out.
pub const LIMB_JOINTS: usize = 12;

/// The keypoints at the joints, in the order of the network.
const KEYPOINTS: [usize; LIMB_JOINTS] = [
    p::RIGHT_HIP,
    p::RIGHT_KNEE,
    p::RIGHT_ANKLE,
    p::LEFT_HIP,
    p::LEFT_KNEE,
    p::LEFT_ANKLE,
    p::LEFT_SHOULDER,
    p::LEFT_ELBOW,
    p::LEFT_WRIST,
    p::RIGHT_SHOULDER,
    p::RIGHT_ELBOW,
    p::RIGHT_WRIST,
];

/// The keypoints that move with a joint of the network: those of each foot with its ankle.
const FEET: [(usize, [usize; 3]); 2] = [
    (2, [p::RIGHT_HEEL, p::RIGHT_BIG_TOE, p::RIGHT_SMALL_TOE]),
    (5, [p::LEFT_HEEL, p::LEFT_BIG_TOE, p::LEFT_SMALL_TOE]),
];

/// The keypoints that move with the middle of the shoulders.
const HEAD: [usize; 7] = [
    p::NOSE,
    p::LEFT_EYE,
    p::RIGHT_EYE,
    p::LEFT_EAR,
    p::RIGHT_EAR,
    p::HEAD_TOP,
    p::NECK,
];

/// The numbers the network reads for one picture: the place of each joint, then how sure it is.
pub const CHANNELS: usize = LIMB_JOINTS * 4;

/// The joints of one picture around the hips, in metres: x to the right of the picture, y up from
/// the floor, z towards the camera.
pub type Limbs = [Vec3; LIMB_JOINTS];

/// The joints of a movement as the network reads them: 30 pictures a second, in body heights.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown, rising.
/// - `limbs`: the joints of each picture.
/// - `frames`: the cleaned keypoints of each picture, which say how sure each joint is.
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// The numbers, a row of pictures for each of the [`CHANNELS`], and how many pictures a row holds
/// (0 for an empty movement).
pub fn model_input(
    times_ms: &[u64],
    limbs: &[Limbs],
    frames: &[Points],
    height: f64,
) -> (Vec<f32>, usize) {
    let (Some(&first), Some(&last)) = (times_ms.first(), times_ms.last()) else {
        return (Vec::new(), 0);
    };
    let shown = ((last - first) as f64 / STEP_MS).floor() as usize + 1;
    let count = shown + 2 * PAD;
    let mut input = vec![0.0_f32; CHANNELS * count];
    let mut at = 0;
    for i in 0..count {
        let step = i.saturating_sub(PAD).min(shown - 1);
        let time = first as f64 + step as f64 * STEP_MS;
        while at + 2 < times_ms.len() && times_ms[at + 1] as f64 <= time {
            at += 1;
        }
        let next = (at + 1).min(times_ms.len() - 1);
        let span = (times_ms[next] - times_ms[at]).max(1) as f64;
        let share = ((time - times_ms[at] as f64) / span).clamp(0.0, 1.0);
        for joint in 0..LIMB_JOINTS {
            let place = limbs[at][joint].lerp(limbs[next][joint], share) * (1.0 / height);
            for (axis, value) in [place.x, place.y, place.z].into_iter().enumerate() {
                input[(joint * 3 + axis) * count + i] = value as f32;
            }
            let sure = |t: usize| frames[t][KEYPOINTS[joint]].score;
            let value = sure(at) + (sure(next) - sure(at)) * share;
            input[(LIMB_JOINTS * 3 + joint) * count + i] = value as f32;
        }
    }
    (input, count)
}

/// The joints of each picture of a movement, from the answer of the network.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown, rising.
/// - `answer`: for each axis of each joint a row of `count` numbers, as [`model_input`] has them.
/// - `count`: how many pictures a row holds.
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// One entry per picture.
pub fn limbs_at(times_ms: &[u64], answer: &[f32], count: usize, height: f64) -> Vec<Limbs> {
    let Some(&first) = times_ms.first() else {
        return Vec::new();
    };
    times_ms
        .iter()
        .map(|&time| {
            let place = PAD as f64 + (time - first) as f64 / STEP_MS;
            let a = (place.floor() as usize).min(count - 1);
            let b = (a + 1).min(count - 1);
            let share = place - a as f64;
            std::array::from_fn(|joint| {
                let axis = |axis: usize| {
                    let row = (joint * 3 + axis) * count;
                    let (from, to) = (f64::from(answer[row + a]), f64::from(answer[row + b]));
                    (from + (to - from) * share) * height
                };
                Vec3::new(axis(0), axis(1), axis(2))
            })
        })
        .collect()
}

/// The lifted points with the depth of the joints taken from `limbs`; across the picture nothing
/// moves. The feet go with their ankles, and the neck and the head with the shoulders.
///
/// # Parameters
///
/// - `lifted`: the 3D points of each picture (camera frame: y down, z away).
/// - `limbs`: the joints of each picture.
/// - `tilt`: how far the floor of `limbs` is levelled against the camera, in radians.
pub fn with_depths_of(lifted: &Lifted, limbs: &[Limbs], tilt: f64) -> Lifted {
    let (sin, cos) = tilt.sin_cos();
    let mut out = lifted.clone();
    for (frame, limbs) in out.points.iter_mut().zip(limbs) {
        let Some(hips) = frame[p::MID_HIP] else {
            continue;
        };
        // How much farther from the camera each joint goes.
        let shift: [f64; LIMB_JOINTS] = std::array::from_fn(|joint| {
            let near = limbs[joint].z * cos + limbs[joint].y * sin;
            frame[KEYPOINTS[joint]].map_or(0.0, |v| hips.z - near - v.z)
        });
        let mut push = |keypoint: usize, shift: f64| {
            if let Some(v) = frame[keypoint].as_mut() {
                v.z += shift;
            }
        };
        for (keypoint, shift) in KEYPOINTS.into_iter().zip(shift) {
            push(keypoint, shift);
        }
        for (ankle, foot) in FEET {
            for keypoint in foot {
                push(keypoint, shift[ankle]);
            }
        }
        for keypoint in HEAD {
            push(keypoint, (shift[6] + shift[9]) / 2.0);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::{Point2, POINTS};

    fn places(x: f64) -> Limbs {
        std::array::from_fn(|joint| Vec3::new(x, joint as f64 * 0.1, -x))
    }

    #[test]
    fn a_movement_given_and_read_back_is_the_same() {
        let times: Vec<u64> = (0..40).map(|t| t * 17).collect();
        let limbs: Vec<Limbs> = (0..40).map(|t| places(t as f64 * 0.01)).collect();
        let frame = [Point2 {
            score: 0.7,
            ..Point2::default()
        }; POINTS];
        let (input, count) = model_input(&times, &limbs, &[frame; 40], 1.7);
        assert_eq!(input.len(), CHANNELS * count);
        assert!((input[LIMB_JOINTS * 3 * count] - 0.7).abs() < 1e-6);
        let back = limbs_at(&times, &input, count, 1.7);
        assert_eq!(back.len(), 40);
        for (a, b) in back.iter().zip(&limbs).take(38) {
            for (a, b) in a.iter().zip(b) {
                assert!((*a - *b).length() < 1e-6, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn no_pictures_give_nothing() {
        assert_eq!(model_input(&[], &[], &[], 1.7), (Vec::new(), 0));
        assert!(limbs_at(&[], &[], 0, 1.7).is_empty());
    }

    #[test]
    fn only_the_depth_moves_and_the_foot_goes_with_the_ankle() {
        let mut frame = [Some(Vec3::new(0.2, 0.3, 5.0)); POINTS];
        frame[p::LEFT_BIG_TOE] = Some(Vec3::new(0.2, 0.4, 4.8));
        let lifted = Lifted {
            points: vec![frame],
            scale: vec![200.0],
            off_balance: vec![0.0],
        };
        let mut limbs = [Vec3::default(); LIMB_JOINTS];
        // The left ankle is 0.3 m nearer to the camera than the hips.
        limbs[5] = Vec3::new(9.0, 0.0, 0.3);
        let out = with_depths_of(&lifted, &[limbs], 0.0).points[0];
        assert_eq!(out[p::LEFT_ANKLE], Some(Vec3::new(0.2, 0.3, 4.7)));
        assert_eq!(out[p::LEFT_BIG_TOE], Some(Vec3::new(0.2, 0.4, 4.5)));
        assert_eq!(out[p::RIGHT_ANKLE], Some(Vec3::new(0.2, 0.3, 5.0)));
        assert_eq!(out[p::MID_HIP], Some(Vec3::new(0.2, 0.3, 5.0)));
    }

    #[test]
    fn a_levelled_place_is_turned_back_to_the_camera() {
        let lifted = Lifted {
            points: vec![[Some(Vec3::default()); POINTS]],
            scale: vec![200.0],
            off_balance: vec![0.0],
        };
        // A camera that is levelled by 0.2 rad: a point straight ahead of it in its own frame.
        let (sin, cos) = 0.2_f64.sin_cos();
        let mut limbs = [Vec3::default(); LIMB_JOINTS];
        limbs[8] = Vec3::new(0.0, sin, cos);
        let out = with_depths_of(&lifted, &[limbs], 0.2).points[0];
        assert!((out[p::LEFT_WRIST].unwrap().z + 1.0).abs() < 1e-9);
    }
}
