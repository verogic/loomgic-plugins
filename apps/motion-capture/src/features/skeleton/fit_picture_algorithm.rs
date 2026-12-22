use crate::shared::geometry::Vec3;
use crate::shared::smoothing::fill_gaps;

use super::points_model::POINTS;

/// How much a move in depth costs against the same move across the picture (of the squares).
/// Less brings the joints nearer to the picture and lets their depth jump more: measured against
/// markers, 0.05 gives 1.6 times as many jumps as 0.4 and no better pose.
const DEPTH: f64 = 0.4;

/// A limb to fit: its three keypoints (the shoulder, the elbow and the wrist, or the hip, the
/// knee and the ankle) and the lengths of the skeleton's two bones between them, in metres.
#[derive(Debug, Clone, Copy)]
pub struct LimbBones {
    pub keypoints: [usize; 3],
    pub lengths: [f64; 2],
    /// Whether the limb goes to where the picture shows it before any smoothing. An arm does: a
    /// strike lasts three pictures. A leg does not: the shake of its keypoints would slide a foot
    /// that stands.
    pub quick: bool,
}

/// What the camera shows of the joints of a person: the target of [`fit_picture`].
pub struct Shown<'a> {
    /// The points of each picture as they were lifted, before any smoothing: across the picture
    /// they lie on the keypoints.
    pub points: &'a [[Option<Vec3>; POINTS]],
    /// Whether the pose model was sure of each keypoint in each picture.
    pub sure: &'a [[bool; POINTS]],
    /// The unit direction from the person to the camera in each picture.
    pub to_camera: &'a [Vec3],
}

/// Brings the elbows, the wrists, the knees and the ankles back onto the places where the picture
/// shows them, with the bones of the skeleton.
///
/// The steps before (bones of another length, smoothing) each move a joint a little away from its
/// keypoint, and the moves add up along a limb. This step goes down each limb from where the
/// skeleton has its shoulder or hip. The joint goes to the place on the sphere of its bone length
/// that is nearest to the keypoint, where a move in depth costs little and a move across the
/// picture costs much. A joint of a quick limb that the pose model was not sure of has no place of
/// its own in the picture: it keeps the correction of the sure pictures before and after it.
///
/// # Parameters
///
/// - `world`: the points of each picture in the world, smoothed; the limbs are changed in place.
/// - `roots`: for each picture, where the skeleton has the first joint of each limb.
/// - `limbs`: the limbs, in the order of `roots`.
/// - `shown`: what the camera shows, in the same frame as `world`.
pub fn fit_picture(
    world: &mut [[Option<Vec3>; POINTS]],
    roots: &[[Vec3; 4]],
    limbs: &[LimbBones; 4],
    shown: &Shown,
) {
    for (limb, bones) in limbs.iter().enumerate() {
        let ([top, middle, end], lengths) = (bones.keypoints, bones.lengths);
        let targets = [middle, end].map(|joint| match bones.quick {
            true => targets(world, shown, joint),
            false => world.iter().map(|frame| frame[joint]).collect(),
        });
        for (t, frame) in world.iter_mut().enumerate() {
            let (Some(shoulder), Some(elbow), Some(wrist)) =
                (frame[top], targets[0][t], targets[1][t])
            else {
                continue;
            };
            let root = roots[t][limb];
            let camera = shown.to_camera[t];
            let upper = nearest_on_sphere(elbow - root, lengths[0], camera);
            let lower = nearest_on_sphere(wrist - root - upper, lengths[1], camera);
            // The bones are aimed from the keypoints: only their directions count.
            frame[middle] = Some(shoulder + upper);
            frame[end] = Some(shoulder + upper + lower);
        }
    }
}

/// Where a joint should be in each picture: across the picture on its keypoint, in depth where the
/// smoothed point is.
fn targets(world: &[[Option<Vec3>; POINTS]], shown: &Shown, joint: usize) -> Vec<Option<Vec3>> {
    let off: Vec<Option<Vec3>> = (0..world.len())
        .map(|t| {
            let off = shown.points[t][joint]? - world[t][joint]?;
            let camera = shown.to_camera[t];
            shown.sure[t][joint].then(|| off - camera * off.dot(camera))
        })
        .collect();
    if off.iter().all(Option::is_none) {
        return world.iter().map(|frame| frame[joint]).collect();
    }
    let axis =
        |get: fn(Vec3) -> f64| fill_gaps(&off.iter().map(|v| v.map(get)).collect::<Vec<_>>());
    let (xs, ys, zs) = (axis(|v| v.x), axis(|v| v.y), axis(|v| v.z));
    (0..world.len())
        .map(|t| Some(world[t][joint]? + Vec3::new(xs[t], ys[t], zs[t])))
        .collect()
}

/// The point `length` away from the origin that is nearest to `target`, where the square of a move
/// along `camera` counts [`DEPTH`] times as much as one across it.
fn nearest_on_sphere(target: Vec3, length: f64, camera: Vec3) -> Vec3 {
    let across = target - camera * target.dot(camera);
    // A target with no depth at all cannot say which way the bone leans: towards the camera.
    let depth = match target.dot(camera) {
        flat if flat.abs() < 1e-9 => 1e-9,
        depth => depth,
    };
    // The nearest point is across / (1 + m) and depth * DEPTH / (DEPTH + m) for one m, and the
    // distance from the origin falls as m grows.
    let at = |m: f64| across * (1.0 / (1.0 + m)) + camera * (depth * DEPTH / (DEPTH + m));
    let (mut low, mut high) = (-DEPTH, target.length() / length + 1.0);
    for _ in 0..60 {
        let m = (low + high) / 2.0;
        if at(m).length() > length {
            low = m;
        } else {
            high = m;
        }
    }
    let found = at(high);
    found
        .normalized()
        .map_or(camera * length, |direction| direction * length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::points_model::point as p;

    const CAMERA: Vec3 = Vec3::new(0.0, 0.0, 1.0);
    const ARM: LimbBones = LimbBones {
        keypoints: [p::LEFT_SHOULDER, p::LEFT_ELBOW, p::LEFT_WRIST],
        lengths: [0.3, 0.25],
        quick: true,
    };

    const ARM_AT_REST: LimbBones = LimbBones {
        quick: false,
        ..ARM
    };

    /// Five pictures of an arm that hangs, where the keypoints show the elbow and the wrist 5 cm
    /// further out than the smoothed points have them.
    fn hanging() -> [Vec<[Option<Vec3>; POINTS]>; 2] {
        let mut smooth = [None; POINTS];
        smooth[p::LEFT_SHOULDER] = Some(Vec3::default());
        smooth[p::LEFT_ELBOW] = Some(Vec3::new(0.0, -0.28, 0.1));
        smooth[p::LEFT_WRIST] = Some(Vec3::new(0.0, -0.48, 0.2));
        let mut raw = smooth;
        for joint in [p::LEFT_ELBOW, p::LEFT_WRIST] {
            raw[joint] = smooth[joint].map(|v| v + Vec3::new(0.05, 0.0, 0.0));
        }
        [vec![smooth; 5], vec![raw; 5]]
    }

    fn fitted(arm: LimbBones, sure: &[[bool; POINTS]]) -> Vec<[Option<Vec3>; POINTS]> {
        let [mut world, raw] = hanging();
        fit_picture(
            &mut world,
            &[[Vec3::default(); 4]; 5],
            &[arm; 4],
            &Shown {
                points: &raw,
                sure,
                to_camera: &[CAMERA; 5],
            },
        );
        world
    }

    #[test]
    fn a_sure_joint_lands_on_its_keypoint_with_the_bones_of_the_skeleton() {
        let world = fitted(ARM, &[[true; POINTS]; 5]);
        let (elbow, wrist) = (
            world[2][p::LEFT_ELBOW].unwrap(),
            world[2][p::LEFT_WRIST].unwrap(),
        );
        assert!((elbow.length() - 0.3).abs() < 1e-9);
        assert!(((wrist - elbow).length() - 0.25).abs() < 1e-9);
        assert!((elbow.x - 0.05).hypot(elbow.y + 0.28) < 0.01, "{elbow:?}");
        assert!((wrist.x - 0.05).hypot(wrist.y + 0.48) < 0.02, "{wrist:?}");
        assert!(elbow.z > 0.0 && wrist.z > elbow.z, "{elbow:?} {wrist:?}");
    }

    #[test]
    fn a_hidden_joint_keeps_the_correction_of_the_pictures_around_it() {
        let mut sure = [[true; POINTS]; 5];
        sure[2] = [false; POINTS];
        let world = fitted(ARM, &sure);
        assert_eq!(world[2], fitted(ARM, &[[true; POINTS]; 5])[2]);
    }

    #[test]
    fn a_limb_that_is_not_quick_stays_with_the_smoothed_points() {
        let world = fitted(ARM_AT_REST, &[[true; POINTS]; 5]);
        assert!(world[2][p::LEFT_ELBOW].unwrap().x.abs() < 1e-9);
    }

    #[test]
    fn a_bone_seen_too_long_points_at_its_keypoint_and_a_short_one_leans_in_depth() {
        let long = nearest_on_sphere(Vec3::new(0.5, 0.0, 0.0), 0.3, CAMERA);
        assert!(
            (long - Vec3::new(0.3, 0.0, 0.0)).length() < 1e-6,
            "{long:?}"
        );
        // The bone is 0.3 long and looks 0.12 long: it stretches to 0.12 / (1 - DEPTH) across the
        // picture, and depth takes the rest.
        let short = nearest_on_sphere(Vec3::new(0.12, 0.0, 0.0), 0.3, CAMERA);
        let depth = (0.3_f64.powi(2) - 0.2_f64.powi(2)).sqrt();
        assert!(
            (short - Vec3::new(0.2, 0.0, depth)).length() < 1e-6,
            "{short:?}"
        );
    }
}
