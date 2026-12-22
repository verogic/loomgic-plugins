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

/// A thigh or a shin and the other knee or ankle add up to 0.06 and 0.05 of the height. The
/// knees go before the ankles, so that a limb is moved from the body out. Only the left leg is
/// moved against the right, so that the two never push each other back and forth.
const CONTACTS: [Contact; 4] = [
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

/// The shoulder, the elbow and the wrist of the left and of the right arm.
const ARMS: [(usize, usize, usize); 2] = [
    (p::LEFT_SHOULDER, p::LEFT_ELBOW, p::LEFT_WRIST),
    (p::RIGHT_SHOULDER, p::RIGHT_ELBOW, p::RIGHT_WRIST),
];
/// Half the width of the torso across the shoulders, as a share of the body height. An arm that
/// hangs at the side (its joints 0.13 from the spine) is clear of it.
const TORSO_WIDE: f64 = 0.125;
/// Half the depth of the torso from front to back (0.065), with half the thickness of an arm
/// (0.03), as a share of the body height.
const TORSO_DEEP: f64 = 0.095;
/// How far the rounded ends of the torso reach below the hips and above the neck, as a share of
/// the body height.
const TORSO_END: f64 = 0.06;

/// The torso of one picture: an oval column from the hips to the neck, wider than deep, with
/// rounded ends.
pub struct Torso {
    hips: Vec3,
    /// The unit directions up the spine, to the body's left and to its front.
    up: Vec3,
    left: Vec3,
    front: Vec3,
    /// The length of the spine in metres.
    length: f64,
}

impl Torso {
    /// The torso of a pose; `None` without the hips, the neck or a line across the body.
    pub fn of(points: &[Option<Vec3>; POINTS]) -> Option<Torso> {
        let hips = points[p::MID_HIP]?;
        let spine = points[p::NECK]? - hips;
        let up = spine.normalized()?;
        let across = |l: usize, r: usize| Some(points[l]? - points[r]?);
        let line = match (
            across(p::LEFT_HIP, p::RIGHT_HIP),
            across(p::LEFT_SHOULDER, p::RIGHT_SHOULDER),
        ) {
            (Some(a), Some(b)) => a + b,
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => return None,
        };
        let left = line.without(up).normalized()?;
        Some(Torso {
            hips,
            up,
            left,
            front: left.cross(up),
            length: spine.length(),
        })
    }

    /// The direction in which `point` leaves the torso soonest and how far that is, in metres (to
    /// the first order), for a person `height` metres tall; `None` for a point outside.
    pub fn way_out(&self, point: Vec3, height: f64) -> Option<(Vec3, f64)> {
        let from = point - self.hips;
        let along = from.dot(self.up);
        let past = (-along).max(along - self.length).max(0.0) / (TORSO_END * height);
        if past >= 1.0 {
            return None;
        }
        let narrow = (1.0 - past * past).sqrt();
        let (wide, deep) = (TORSO_WIDE * height * narrow, TORSO_DEEP * height * narrow);
        let (x, z) = (from.dot(self.left) / wide, from.dot(self.front) / deep);
        let share = x.hypot(z);
        if share >= 1.0 {
            return None;
        }
        let slope = self.left * (x / wide) + self.front * (z / deep);
        let steep = slope.length() / share.max(1e-6);
        Some((slope.normalized()?, (1.0 - share) / steep.max(1e-6)))
    }

    /// How far `point` must move along the depth (the world Z) to be clear of the torso on the
    /// side it keeps: 0 when it already is. `side` is the side the point had in the picture
    /// before (+1 in front along Z, -1 behind); it is set when the point comes over the torso
    /// in the picture and cleared when it leaves.
    fn shift(&self, point: Vec3, height: f64, side: &mut Option<f64>) -> f64 {
        let from = point - self.hips;
        let along = from.dot(self.up);
        // Past the hips or the neck the column closes like half an egg.
        let past = (-along).max(along - self.length).max(0.0) / (TORSO_END * height);
        if past >= 1.0 {
            *side = None;
            return 0.0;
        }
        let narrow = (1.0 - past * past).sqrt();
        let (wide, deep) = (TORSO_WIDE * height * narrow, TORSO_DEEP * height * narrow);
        // The point moved by s along Z is at (x + s * lz, z + s * fz) across the column: where
        // that line meets the oval.
        let (x, z) = (from.dot(self.left) / wide, from.dot(self.front) / deep);
        let (lz, fz) = (self.left.z / wide, self.front.z / deep);
        let a = lz * lz + fz * fz;
        let b = 2.0 * (x * lz + z * fz);
        let c = x * x + z * z - 1.0;
        let inside = b * b - 4.0 * a * c;
        if a < 1e-12 || inside <= 0.0 {
            // Clear of the torso in the picture: the limb may pass to its other side.
            *side = None;
            return 0.0;
        }
        let root = inside.sqrt();
        let (back, fore) = ((-b - root) / (2.0 * a), (-b + root) / (2.0 * a));
        let chosen = *side.get_or_insert(if back + fore < 0.0 { 1.0 } else { -1.0 });
        if chosen > 0.0 {
            fore.max(0.0)
        } else {
            back.min(0.0)
        }
    }
}

/// Keeps the arms out of the torso and the legs out of each other, picture by picture, and
/// remembers which side of a body part each limb passed on.
///
/// A limb is moved along the depth only (the world Z, the camera's line of sight), so that the
/// pose still matches the picture from the camera.
#[derive(Debug, Clone, Default)]
pub struct SelfCollision {
    sides: [Option<f64>; CONTACTS.len()],
    /// For each arm: the sides of its elbow and of its wrist.
    arms: [[Option<f64>; 2]; 2],
}

impl SelfCollision {
    /// A run with no picture seen yet.
    pub fn new() -> SelfCollision {
        SelfCollision::default()
    }

    /// Moves the limbs of one picture out of the body parts they go into.
    ///
    /// The torso is an oval column from the hips to the neck, as wide as the chest and as deep
    /// as a chest with half an arm. An elbow, a wrist or the middle of an upper arm or of a
    /// forearm inside it goes in front of it or behind it (for a middle, the joint below it
    /// moves by as much as the middle is inside). The legs
    /// are capsules. A point inside a part goes to the side where it already is. While the point stays over the part in the picture, it keeps the side it had in the
    /// picture before, even when the depth found for it jumps to the other side: a limb passes
    /// from the front of a part to its back only around it, never through it.
    ///
    /// # Parameters
    ///
    /// - `points`: the 3D points of one picture in the world frame (Y up, Z towards the camera),
    ///   changed in place.
    /// - `height`: the height of the person in metres.
    pub fn separate(&mut self, points: &mut [Option<Vec3>; POINTS], height: f64) {
        match Torso::of(points) {
            Some(torso) => {
                for (&(shoulder, elbow, wrist), sides) in ARMS.iter().zip(self.arms.iter_mut()) {
                    // The elbow carries the wrist, and moves on by as much as the middle of the
                    // upper arm is inside; then the wrist; then the forearm between.
                    if let Some(at) = points[elbow] {
                        let mut shift = torso.shift(at, height, &mut sides[0]);
                        if let Some(top) = points[shoulder] {
                            let mut side = sides[0];
                            let middle = (top + at) * 0.5 + Vec3::new(0.0, 0.0, shift * 0.5);
                            shift += torso.shift(middle, height, &mut side);
                        }
                        for moved in [elbow, wrist] {
                            if let Some(v) = points[moved].as_mut() {
                                v.z += shift;
                            }
                        }
                    }
                    if let Some(at) = points[wrist].as_mut() {
                        at.z += torso.shift(*at, height, &mut sides[1]);
                    }
                    if let (Some(from), Some(to)) = (points[elbow], points[wrist]) {
                        // The middle passes on the side of its wrist, or of its elbow. The
                        // wrist moves by as much as the middle is inside, which takes the
                        // middle half of the way out: against markers, the whole way puts
                        // the arm further from where it is.
                        let mut side = sides[1].or(sides[0]);
                        let shift = torso.shift((from + to) * 0.5, height, &mut side);
                        if let Some(v) = points[wrist].as_mut() {
                            v.z += shift;
                        }
                    }
                }
            }
            None => self.arms = Default::default(),
        }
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
        // Out of the oval of the torso (0.125 of the height wide and 0.095 deep, either way),
        // and so is the middle of the forearm, which is the part that touches it.
        let oval = |v: Vec3| (v.x / (0.125 * H)).powi(2) + (v.z / (0.095 * H)).powi(2);
        assert!(after.z > 0.0 && oval(after) > 1.0, "{after:?}");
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
    fn a_wrist_over_the_side_of_the_chest_goes_out_of_it() {
        // 0.11 of the height from the spine: past the old round torso, inside the chest.
        let mut points = standing();
        points[p::LEFT_WRIST] = Some(Vec3::new(0.11 * H, 0.2 * H, 0.01 * H));
        SelfCollision::new().separate(&mut points, H);
        let wrist = points[p::LEFT_WRIST].unwrap();
        assert!(wrist.z > 0.04 * H, "{wrist:?}");
        assert_eq!((wrist.x, wrist.y), (0.11 * H, 0.2 * H));
    }

    #[test]
    fn a_forearm_that_crosses_the_chest_passes_in_front_of_it() {
        // The elbow at the left side, the wrist at the right side, both clear of the torso:
        // the forearm between them would go through the chest.
        let mut points = standing();
        points[p::LEFT_ELBOW] = Some(Vec3::new(0.15 * H, 0.15 * H, 0.02 * H));
        points[p::LEFT_WRIST] = Some(Vec3::new(-0.13 * H, 0.15 * H, 0.02 * H));
        SelfCollision::new().separate(&mut points, H);
        let (elbow, wrist) = (
            points[p::LEFT_ELBOW].unwrap(),
            points[p::LEFT_WRIST].unwrap(),
        );
        let middle = (elbow + wrist) * 0.5;
        // The wrist moves by as much as the middle was inside the oval.
        let surface = 0.095 * H * (1.0 - (0.01_f64 / 0.125).powi(2)).sqrt();
        assert!((wrist.z - surface).abs() < 1e-9, "{wrist:?}");
        assert!(middle.z > 0.05 * H, "the middle is at {middle:?}");
        assert_eq!(elbow, Vec3::new(0.15 * H, 0.15 * H, 0.02 * H));
    }

    #[test]
    fn a_torso_seen_from_the_side_keeps_an_arm_that_hangs_beside_it() {
        // The body faces +X: its left side is towards the camera (+Z).
        let mut points = standing();
        points[p::LEFT_HIP] = Some(Vec3::new(0.0, 0.0, 0.085 * H));
        points[p::RIGHT_HIP] = Some(Vec3::new(0.0, 0.0, -0.085 * H));
        points[p::LEFT_ELBOW] = Some(Vec3::new(0.0, 0.11 * H, 0.15 * H));
        points[p::LEFT_WRIST] = Some(Vec3::new(0.0, 0.0, 0.15 * H));
        let before = points;
        SelfCollision::new().separate(&mut points, H);
        assert_eq!(points, before);
    }

    #[test]
    fn a_pose_with_no_contact_is_left_alone() {
        let mut points = standing();
        let mut collision = SelfCollision::new();
        collision.separate(&mut points, H);
        assert_eq!(points, standing());
    }
}
