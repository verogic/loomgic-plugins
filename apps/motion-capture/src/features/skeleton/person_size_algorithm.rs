use crate::shared::geometry::Vec3;

use super::points_model::{point as p, POINTS};
use super::skeleton_model::{body, JointSpec};

/// The fewest pictures that a length is taken from; below this the table length is kept.
const ENOUGH: usize = 10;
/// The joints from the first spine joint to the head top, which rise with the length of the back.
const BACK: [usize; 5] = [
    body::SPINE,
    body::CHEST,
    body::NECK,
    body::HEAD,
    body::HEAD_TOP,
];
/// The collar, the arm, the forearm and the hand of the left and of the right side.
const ARMS: [[usize; 4]; 2] = [[6, 7, 8, 9], [10, 11, 12, 13]];
/// The thigh, the shin, the foot and the toes of the left and of the right side.
const LEGS: [[usize; 4]; 2] = [[14, 15, 16, 17], [18, 19, 20, 21]];

/// Gives the skeleton the proportions of the person in the video.
///
/// The rest pose comes from anatomy tables. A person whose back is longer than the table's has
/// shoulders that sit too low on it, and both arms with them, in every picture. So the length of
/// the back (the middle of the hips to the middle of the shoulders), the width of the hips and of
/// the shoulders, the thighs and the shins become the median length that the lifted points show.
/// The neck and the head keep their table lengths and rise with the back, and the feet stay at the
/// floor. The arms keep their table lengths too: the depth step uses the distance between the
/// keypoints of an arm, which is shorter than the bones, and a hand could not reach its place.
///
/// # Parameters
///
/// - `joints`: the skeleton with the table's rest pose; changed in place.
/// - `points`: the lifted points of each picture, in metres.
/// - `height`: the height of the person in metres.
pub fn size_skeleton(joints: &mut [JointSpec], points: &[[Option<Vec3>; POINTS]], height: f64) {
    let table: Vec<Vec3> = joints.iter().map(|joint| joint.rest).collect();
    let share = |length: &dyn Fn(&[Option<Vec3>; POINTS]) -> Option<f64>, usual: f64| -> f64 {
        let mut seen: Vec<f64> = points.iter().filter_map(length).collect();
        if seen.len() < ENOUGH {
            return usual;
        }
        seen.sort_by(f64::total_cmp);
        seen[seen.len() / 2] / height
    };
    let between =
        |a: usize, b: usize| move |at: &[Option<Vec3>; POINTS]| Some((at[b]? - at[a]?).length());
    // The two sides of a body are alike: the mean of the two medians.
    let both = |left: (usize, usize), right: (usize, usize), usual: f64| {
        (share(&between(left.0, left.1), usual) + share(&between(right.0, right.1), usual)) / 2.0
    };
    let [thigh, shin, foot, _] = LEGS[0].map(|at| table[at]);
    let long_thigh = both(
        (p::LEFT_HIP, p::LEFT_KNEE),
        (p::RIGHT_HIP, p::RIGHT_KNEE),
        thigh.y - shin.y,
    );
    let long_shin = both(
        (p::LEFT_KNEE, p::LEFT_ANKLE),
        (p::RIGHT_KNEE, p::RIGHT_ANKLE),
        shin.y - foot.y,
    );
    let half_hips = share(&between(p::LEFT_HIP, p::RIGHT_HIP), 2.0 * thigh.x) / 2.0;
    let arm = table[ARMS[0][1]];
    let half_shoulders = share(&between(p::LEFT_SHOULDER, p::RIGHT_SHOULDER), 2.0 * arm.x) / 2.0;
    let hips = table[body::HIPS].y;
    let back = share(
        &|at| {
            let shoulders = at[p::LEFT_SHOULDER]?.lerp(at[p::RIGHT_SHOULDER]?, 0.5);
            Some((shoulders - at[p::MID_HIP]?).length())
        },
        arm.y - hips,
    );
    let hips_now = foot.y + long_shin + long_thigh;
    let raised = |y: f64| hips_now + (y - hips) * back / (arm.y - hips);
    joints[body::HIPS].rest.y = hips_now;
    for at in BACK {
        // Above the neck the head keeps its size.
        let neck = table[body::NECK].y;
        joints[at].rest.y = raised(table[at].y.min(neck)) + (table[at].y - neck).max(0.0);
    }
    for (side, [collar, arm_at, ..]) in ARMS.into_iter().enumerate() {
        let sign = if side == 0 { 1.0 } else { -1.0 };
        joints[collar].rest.y = raised(table[collar].y);
        joints[arm_at].rest.y = raised(arm.y);
        joints[arm_at].rest.x = sign * half_shoulders;
        // The forearm, the hand and the fingers move with the arm.
        let moved = joints[arm_at].rest - table[arm_at];
        for at in arm_at + 1..arm_at + 3 {
            joints[at].rest = table[at] + moved;
        }
        let fingers = 22 + side * 20..22 + (side + 1) * 20;
        for at in fingers.filter(|&at| at < table.len()) {
            joints[at].rest = table[at] + moved;
        }
        let [thigh_at, shin_at, foot_at, toes_at] = LEGS[side];
        joints[thigh_at].rest = Vec3::new(sign * half_hips, hips_now, thigh.z);
        joints[shin_at].rest = Vec3::new(sign * half_hips, foot.y + long_shin, shin.z);
        joints[foot_at].rest.x = sign * half_hips;
        joints[toes_at].rest.x = sign * half_hips;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::skeleton_model::skeleton;

    const H: f64 = 1.7;

    /// A person with a longer back, narrower shoulders and shorter shins than the table's.
    fn person() -> [Option<Vec3>; POINTS] {
        let mut at = [None; POINTS];
        let mut put = |i: usize, x: f64, y: f64| at[i] = Some(Vec3::new(x * H, -y * H, 0.0));
        put(p::MID_HIP, 0.0, 0.0);
        for (sign, shoulder, hip, knee, ankle) in [
            (
                1.0,
                p::LEFT_SHOULDER,
                p::LEFT_HIP,
                p::LEFT_KNEE,
                p::LEFT_ANKLE,
            ),
            (
                -1.0,
                p::RIGHT_SHOULDER,
                p::RIGHT_HIP,
                p::RIGHT_KNEE,
                p::RIGHT_ANKLE,
            ),
        ] {
            put(shoulder, sign * 0.10, 0.32);
            put(hip, sign * 0.06, 0.0);
            put(knee, sign * 0.06, -0.245);
            put(ankle, sign * 0.06, -0.475);
        }
        at
    }

    #[test]
    fn the_skeleton_gets_the_back_the_shoulders_and_the_legs_of_the_person() {
        let mut joints = skeleton(true);
        let table = joints.clone();
        size_skeleton(&mut joints, &[person(); 12], H);
        let long = |a: usize, b: usize| (joints[a].rest - joints[b].rest).length();
        let usual = |a: usize, b: usize| (table[a].rest - table[b].rest).length();
        assert!((joints[7].rest.y - joints[body::HIPS].rest.y - 0.32).abs() < 1e-9);
        assert!((long(7, 11) - 0.20).abs() < 1e-9);
        assert!((long(14, 18) - 0.12).abs() < 1e-9);
        assert!((long(15, 16) - 0.23).abs() < 1e-9);
        // The feet stay at the floor; the arms, the fingers and the head keep their lengths.
        assert_eq!(joints[16].rest.y, table[16].rest.y);
        for (a, b) in [(7, 8), (8, 9), (12, 13), (9, 22), (13, 42), (3, 4), (4, 5)] {
            assert!((long(a, b) - usual(a, b)).abs() < 1e-9, "{a} {b}");
        }
    }

    #[test]
    fn a_few_pictures_keep_the_table() {
        let mut joints = skeleton(true);
        let table = joints.clone();
        size_skeleton(&mut joints, &[person(); 5], H);
        for (joint, usual) in joints.iter().zip(&table) {
            assert!((joint.rest - usual.rest).length() < 1e-9, "{}", joint.name);
        }
    }
}
