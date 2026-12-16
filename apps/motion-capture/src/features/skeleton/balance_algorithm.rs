use crate::shared::geometry::Vec3;

use super::points_model::{point as p, POINTS};

/// The parts of the body as shares of its mass (Dempster's tables, rounded), each at the middle
/// of the keypoints that bound it.
const PARTS: [(usize, usize, f64); 14] = [
    (p::MID_HIP, p::NECK, 0.50),
    (p::NOSE, p::NOSE, 0.08),
    (p::LEFT_SHOULDER, p::LEFT_ELBOW, 0.028),
    (p::RIGHT_SHOULDER, p::RIGHT_ELBOW, 0.028),
    (p::LEFT_ELBOW, p::LEFT_WRIST, 0.022),
    (p::RIGHT_ELBOW, p::RIGHT_WRIST, 0.022),
    (p::LEFT_HIP, p::LEFT_KNEE, 0.10),
    (p::RIGHT_HIP, p::RIGHT_KNEE, 0.10),
    (p::LEFT_KNEE, p::LEFT_ANKLE, 0.0465),
    (p::RIGHT_KNEE, p::RIGHT_ANKLE, 0.0465),
    (p::LEFT_ANKLE, p::LEFT_ANKLE, 0.0145),
    (p::RIGHT_ANKLE, p::RIGHT_ANKLE, 0.0145),
    (p::NECK, p::NECK, 0.0),
    (p::MID_HIP, p::MID_HIP, 0.0),
];

/// How far a foot reaches either side of the ankle along the line of sight, as a share of the
/// body height (half a foot length): a centre of mass this close to an ankle is over the foot.
const FOOT_REACH: f64 = 0.06;
/// Two ankles this close in height (a share of the body height) both carry the weight.
const BOTH_FEET: f64 = 0.06;

/// How far the centre of mass of a pose lies beyond the feet that carry it, along the camera's
/// line of sight: a pose like a falling plank, which no one can hold.
///
/// Only the depth is judged, because the picture fixes where each point is across. The lower
/// ankle along `up` carries the weight; both do when they are within 6% of the height of each
/// other, and then the weight may lie anywhere between them. A foot reaches 6% of the height
/// either side of its ankle.
///
/// # Parameters
///
/// - `points`: the 3D points of one picture in the camera frame (x right, y down, z away).
/// - `height`: the height of the person in metres.
/// - `up`: the unit direction away from the floor in the camera frame (`(0, -1, 0)` for a phone
///   held level).
///
/// # Returns
///
/// The distance in metres (0 when the pose is balanced), or `None` without the torso or an ankle.
pub fn off_balance(points: &[Option<Vec3>; POINTS], height: f64, up: Vec3) -> Option<f64> {
    let depth_axis = Vec3::new(0.0, 0.0, 1.0)
        .without(up)
        .normalized()
        .unwrap_or(Vec3::new(0.0, 0.0, 1.0));
    points[p::MID_HIP]?;
    points[p::NECK]?;
    let (mut mass, mut depth) = (0.0, 0.0);
    for &(a, b, share) in &PARTS {
        if let (Some(a), Some(b)) = (points[a], points[b]) {
            mass += share;
            depth += share * (a + b).dot(depth_axis) / 2.0;
        }
    }
    if mass <= 0.0 {
        return None;
    }
    let centre = depth / mass;
    let ankles: Vec<Vec3> = [p::LEFT_ANKLE, p::RIGHT_ANKLE]
        .iter()
        .filter_map(|&i| points[i])
        .collect();
    let lowest = ankles.iter().map(|a| a.dot(up)).fold(f64::MAX, f64::min);
    let carrying: Vec<f64> = ankles
        .iter()
        .filter(|a| a.dot(up) - lowest <= BOTH_FEET * height)
        .map(|a| a.dot(depth_axis))
        .collect();
    if carrying.is_empty() {
        return None;
    }
    let near = carrying.iter().copied().fold(f64::MAX, f64::min) - FOOT_REACH * height;
    let far = carrying.iter().copied().fold(f64::MIN, f64::max) + FOOT_REACH * height;
    Some((near - centre).max(centre - far).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: f64 = 1.7;
    const LEVEL: Vec3 = Vec3 {
        x: 0.0,
        y: -1.0,
        z: 0.0,
    };

    /// A person standing upright facing the camera, the hips at depth 0, both ankles at `feet`.
    fn standing(feet: f64) -> [Option<Vec3>; POINTS] {
        let mut at = [None; POINTS];
        let put = |x: f64, up: f64, z: f64| Some(Vec3::new(x * H, -up * H, z));
        at[p::MID_HIP] = put(0.0, 0.0, 0.0);
        at[p::NECK] = put(0.0, 0.33, 0.0);
        at[p::NOSE] = put(0.0, 0.4, -0.1);
        at[p::LEFT_HIP] = put(0.06, 0.0, 0.0);
        at[p::RIGHT_HIP] = put(-0.06, 0.0, 0.0);
        at[p::LEFT_KNEE] = put(0.06, -0.24, feet / 2.0);
        at[p::RIGHT_KNEE] = put(-0.06, -0.24, feet / 2.0);
        at[p::LEFT_ANKLE] = put(0.06, -0.47, feet);
        at[p::RIGHT_ANKLE] = put(-0.06, -0.47, feet);
        at
    }

    #[test]
    fn feet_under_the_body_are_balanced_and_feet_far_behind_are_not() {
        assert_eq!(off_balance(&standing(0.0), H, LEVEL), Some(0.0));
        let off = off_balance(&standing(0.6), H, LEVEL).unwrap();
        // The centre of mass is near the hips, the feet 0.6 m behind and reaching 0.1 m forward.
        assert!(off > 0.3 && off < 0.5, "{off}");
    }

    #[test]
    fn with_one_foot_raised_only_the_other_carries_the_weight() {
        let mut points = standing(0.0);
        points[p::RIGHT_ANKLE] = Some(Vec3::new(-0.1, -0.2 * H, 0.5));
        assert_eq!(off_balance(&points, H, LEVEL), Some(0.0));
        points[p::LEFT_ANKLE] = Some(Vec3::new(0.1, 0.47 * H, 0.5));
        assert!(off_balance(&points, H, LEVEL).unwrap() > 0.2);
    }
}
