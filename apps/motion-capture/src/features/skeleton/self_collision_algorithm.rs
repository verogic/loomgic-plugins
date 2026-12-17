use crate::shared::geometry::Vec3;

use super::points_model::{point as p, POINTS};

/// A keypoint that must stay out of a body part: the point, the points below it on its limb that
/// move with it, and the part as a capsule from `from` to `to` with a radius (a share of the
/// body height) that holds both the part and the limb around the point.
struct Contact {
    point: usize,
    carries: &'static [usize],
    from: usize,
    to: usize,
    radius: f64,
}

const LEFT_FOOT: [usize; 4] = [
    p::LEFT_ANKLE,
    p::LEFT_HEEL,
    p::LEFT_BIG_TOE,
    p::LEFT_SMALL_TOE,
];
const LEFT_FOOT_ONLY: [usize; 3] = [p::LEFT_HEEL, p::LEFT_BIG_TOE, p::LEFT_SMALL_TOE];
const RIGHT_FOOT_ONLY: [usize; 3] = [p::RIGHT_HEEL, p::RIGHT_BIG_TOE, p::RIGHT_SMALL_TOE];

/// The torso is a capsule along the spine 0.06 of the height thick; an arm at the elbow or the
/// wrist adds 0.03. A thigh or a shin and the other knee or ankle add up to 0.06 and 0.05. The
/// elbows go before the wrists and the knees before the ankles, so that a limb is moved from the
/// body out. Only the left leg is moved against the right, so that the two never push each other
/// back and forth.
const CONTACTS: [Contact; 8] = [
    Contact {
        point: p::LEFT_ELBOW,
        carries: &[p::LEFT_WRIST],
        from: p::MID_HIP,
        to: p::NECK,
        radius: 0.09,
    },
    Contact {
        point: p::RIGHT_ELBOW,
        carries: &[p::RIGHT_WRIST],
        from: p::MID_HIP,
        to: p::NECK,
        radius: 0.09,
    },
    Contact {
        point: p::LEFT_WRIST,
        carries: &[],
        from: p::MID_HIP,
        to: p::NECK,
        radius: 0.09,
    },
    Contact {
        point: p::RIGHT_WRIST,
        carries: &[],
        from: p::MID_HIP,
        to: p::NECK,
        radius: 0.09,
    },
    Contact {
        point: p::LEFT_KNEE,
        carries: &LEFT_FOOT,
        from: p::RIGHT_HIP,
        to: p::RIGHT_KNEE,
        radius: 0.06,
    },
    Contact {
        point: p::LEFT_ANKLE,
        carries: &LEFT_FOOT_ONLY,
        from: p::RIGHT_KNEE,
        to: p::RIGHT_ANKLE,
        radius: 0.05,
    },
    Contact {
        point: p::LEFT_ANKLE,
        carries: &LEFT_FOOT_ONLY,
        from: p::RIGHT_HIP,
        to: p::RIGHT_KNEE,
        radius: 0.06,
    },
    Contact {
        point: p::RIGHT_ANKLE,
        carries: &RIGHT_FOOT_ONLY,
        from: p::LEFT_KNEE,
        to: p::LEFT_ANKLE,
        radius: 0.05,
    },
];

/// Keeps the arms out of the torso and the legs out of each other, picture by picture, and
/// remembers which side of a body part each limb passed on.
///
/// A limb is moved along the depth only (the world Z, the camera's line of sight), so that the
/// pose still matches the picture from the camera.
#[derive(Debug, Clone, Default)]
pub struct SelfCollision {
    sides: [Option<f64>; CONTACTS.len()],
}

impl SelfCollision {
    /// A run with no picture seen yet.
    pub fn new() -> SelfCollision {
        SelfCollision::default()
    }

    /// Moves the limbs of one picture out of the body parts they go into.
    ///
    /// A point inside a capsule goes in front of it or behind it, on the side where it already
    /// is. While the point stays over the part in the picture, it keeps the side it had in the
    /// picture before, even when the depth found for it jumps to the other side: a limb passes
    /// from the front of a part to its back only around it, never through it.
    ///
    /// # Parameters
    ///
    /// - `points`: the 3D points of one picture in the world frame (Y up, Z towards the camera),
    ///   changed in place.
    /// - `height`: the height of the person in metres.
    pub fn separate(&mut self, points: &mut [Option<Vec3>; POINTS], height: f64) {
        for (contact, side) in CONTACTS.iter().zip(self.sides.iter_mut()) {
            let (Some(point), Some(a), Some(b)) = (
                points[contact.point],
                points[contact.from],
                points[contact.to],
            ) else {
                *side = None;
                continue;
            };
            let reach = contact.radius * height;
            let mut moved = point;
            // The nearest point of the capsule moves a little when the point moves in depth
            // and the capsule leans towards the camera: a second pass settles it.
            for _ in 0..2 {
                let near = nearest_on(a, b, moved);
                let flat = (moved.x - near.x).powi(2) + (moved.y - near.y).powi(2);
                if flat >= reach * reach {
                    // Clear of the part in the picture: the limb may pass to its other side.
                    *side = None;
                    break;
                }
                let gap = (reach * reach - flat).sqrt();
                let here = moved.z - near.z;
                let chosen = *side.get_or_insert(if here < 0.0 { -1.0 } else { 1.0 });
                if here * chosen >= gap - 1e-12 {
                    break;
                }
                moved.z = near.z + chosen * gap;
            }
            if moved.z == point.z {
                continue;
            }
            let shift = moved.z - point.z;
            points[contact.point] = Some(moved);
            for &below in contact.carries {
                if let Some(v) = points[below].as_mut() {
                    v.z += shift;
                }
            }
        }
    }
}

/// The point of the line from `a` to `b` nearest to `point`.
fn nearest_on(a: Vec3, b: Vec3, point: Vec3) -> Vec3 {
    let line = b - a;
    let length = line.dot(line);
    if length < 1e-12 {
        return a;
    }
    a + line * ((point - a).dot(line) / length).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: f64 = 1.7;

    fn standing() -> [Option<Vec3>; POINTS] {
        let mut at = [None; POINTS];
        let put = |x: f64, y: f64, z: f64| Some(Vec3::new(x * H, y * H, z * H));
        at[p::MID_HIP] = put(0.0, 0.0, 0.0);
        at[p::NECK] = put(0.0, 0.288, 0.0);
        at[p::LEFT_HIP] = put(0.085, 0.0, 0.0);
        at[p::RIGHT_HIP] = put(-0.085, 0.0, 0.0);
        at[p::LEFT_KNEE] = put(0.085, -0.245, 0.0);
        at[p::RIGHT_KNEE] = put(-0.085, -0.245, 0.0);
        at[p::LEFT_ANKLE] = put(0.085, -0.49, 0.0);
        at[p::RIGHT_ANKLE] = put(-0.085, -0.49, 0.0);
        at[p::LEFT_ELBOW] = put(0.15, 0.11, 0.0);
        at[p::RIGHT_ELBOW] = put(-0.15, 0.11, 0.0);
        at[p::LEFT_WRIST] = put(0.15, 0.0, 0.0);
        at[p::RIGHT_WRIST] = put(-0.15, 0.0, 0.0);
        at
    }

    #[test]
    fn a_hand_inside_the_chest_goes_out_in_front_in_depth_only() {
        let mut points = standing();
        points[p::LEFT_WRIST] = Some(Vec3::new(0.02 * H, 0.15 * H, 0.03 * H));
        let before = points[p::LEFT_WRIST].unwrap();
        let mut collision = SelfCollision::new();
        collision.separate(&mut points, H);
        let after = points[p::LEFT_WRIST].unwrap();
        assert_eq!((after.x, after.y), (before.x, before.y));
        let reach = 0.09 * H;
        let flat = after.x * after.x;
        assert!(
            (after.z - (reach * reach - flat).sqrt()).abs() < 1e-9,
            "{after:?}"
        );
        // Nothing else moved.
        assert_eq!(points[p::RIGHT_WRIST], standing()[p::RIGHT_WRIST]);
        assert_eq!(points[p::LEFT_ELBOW], standing()[p::LEFT_ELBOW]);
    }

    #[test]
    fn a_hand_sliding_through_the_chest_keeps_its_side() {
        let mut collision = SelfCollision::new();
        let mut depths = Vec::new();
        for z in [0.05, 0.01, -0.01, -0.05] {
            let mut points = standing();
            points[p::RIGHT_WRIST] = Some(Vec3::new(0.0, 0.15 * H, z * H));
            collision.separate(&mut points, H);
            depths.push(points[p::RIGHT_WRIST].unwrap().z);
        }
        assert!(depths.iter().all(|&z| z > 0.0), "{depths:?}");
    }

    #[test]
    fn a_hand_over_the_chest_cannot_jump_behind_it_until_it_clears_the_body() {
        let mut collision = SelfCollision::new();
        let mut depths = Vec::new();
        // In front, then a depth far behind while still over the chest, then out to the side
        // in the picture, then behind.
        for (x, z) in [(0.0, 0.2), (0.0, -0.2), (0.3, -0.2), (0.0, -0.2)] {
            let mut points = standing();
            points[p::RIGHT_WRIST] = Some(Vec3::new(x * H, 0.15 * H, z * H));
            collision.separate(&mut points, H);
            depths.push(points[p::RIGHT_WRIST].unwrap().z);
        }
        assert!(depths[1] > 0.0, "it went through the chest: {depths:?}");
        assert!(depths[3] < 0.0, "it could not go round: {depths:?}");
    }

    #[test]
    fn crossed_knees_pass_in_front_and_carry_the_foot() {
        let mut points = standing();
        points[p::LEFT_KNEE] = Some(Vec3::new(-0.07 * H, -0.2 * H, 0.01 * H));
        let ankle = points[p::LEFT_ANKLE].unwrap();
        let mut collision = SelfCollision::new();
        collision.separate(&mut points, H);
        let knee = points[p::LEFT_KNEE].unwrap();
        assert!(knee.z > 0.01 * H);
        let shift = knee.z - 0.01 * H;
        assert!((points[p::LEFT_ANKLE].unwrap().z - (ankle.z + shift)).abs() < 1e-9);
    }

    #[test]
    fn a_pose_with_no_contact_is_left_alone() {
        let mut points = standing();
        let mut collision = SelfCollision::new();
        collision.separate(&mut points, H);
        assert_eq!(points, standing());
    }
}
