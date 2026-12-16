use crate::shared::geometry::Vec3;

use super::bone_lengths_algorithm::upright;
use super::points_model::{point as p, Points, POINTS};

/// The fewest pictures of the person standing straight that the tilt is measured from.
const ENOUGH: usize = 10;

/// Turns the points of every picture about the left–right axis so that a person standing straight
/// is upright: the floor then lies level under the body even when the phone pointed up or down.
///
/// The depth step takes "up" from the picture, as if the phone was held level. A phone that
/// points down makes the person lean in depth against the floor. The lean is measured in the
/// pictures where the person stands straight (each leg straight within 15° and the spine within
/// 20° of vertical, across the picture), from the middle of the ankles to the neck, and the
/// median of it is taken out of every picture. Nothing is turned with fewer than 10 such pictures.
///
/// # Parameters
///
/// - `world`: the points of each picture with x to the right, y up and z towards the camera;
///   turned in place.
///
/// # Returns
///
/// The tilt taken out, in radians (positive when the person leaned towards the camera).
pub fn level_floor(world: &mut [[Option<Vec3>; POINTS]]) -> f64 {
    let mut leans: Vec<f64> = world.iter().filter_map(standing_lean).collect();
    if leans.len() < ENOUGH {
        return 0.0;
    }
    leans.sort_by(f64::total_cmp);
    let tilt = leans[leans.len() / 2];
    let (sin, cos) = tilt.sin_cos();
    for frame in world.iter_mut() {
        for v in frame.iter_mut().flatten() {
            *v = Vec3::new(v.x, v.y * cos + v.z * sin, v.z * cos - v.y * sin);
        }
    }
    tilt
}

/// The direction away from the floor in the camera frame (x right, y down, z away), from the
/// spine of the pictures where the person stands upright (each leg straight and the spine within
/// 20° of vertical in the picture): the median lean of the spine in depth is the tilt of the
/// phone. Straight up the picture (`(0, -1, 0)`) with fewer than 10 such pictures.
///
/// # Parameters
///
/// - `frames`: the keypoints of each picture, in pixels.
/// - `points`: the 3D points of each picture in the camera frame; the torso is enough.
///
/// # Returns
///
/// The unit direction away from the floor.
pub fn camera_up(frames: &[Points], points: &[[Option<Vec3>; POINTS]]) -> Vec3 {
    let mut leans: Vec<f64> = frames
        .iter()
        .zip(points)
        .filter(|(frame, _)| upright(frame))
        .filter_map(|(_, at)| {
            let spine = at[p::NECK]? - at[p::MID_HIP]?;
            Some(spine.z.atan2(-spine.y))
        })
        .collect();
    if leans.len() < ENOUGH {
        return Vec3::new(0.0, -1.0, 0.0);
    }
    leans.sort_by(f64::total_cmp);
    let (sin, cos) = leans[leans.len() / 2].sin_cos();
    Vec3::new(0.0, -cos, sin)
}

/// The lean in depth of a person standing straight in one picture, in radians: `None` when the
/// person does not stand straight or a point is missing.
fn standing_lean(frame: &[Option<Vec3>; POINTS]) -> Option<f64> {
    let at = |i: usize| frame[i];
    let across = |a: Vec3, b: Vec3| (b.x - a.x, b.y - a.y);
    let angle = |u: (f64, f64), v: (f64, f64)| {
        let cos = (u.0 * v.0 + u.1 * v.1) / (u.0.hypot(u.1) * v.0.hypot(v.1));
        cos.clamp(-1.0, 1.0).acos().to_degrees()
    };
    let straight = |hip: usize, knee: usize, ankle: usize| -> Option<bool> {
        let (h, k, a) = (at(hip)?, at(knee)?, at(ankle)?);
        Some(angle(across(h, k), across(k, a)) <= 15.0)
    };
    let (hip, neck) = (at(p::MID_HIP)?, at(p::NECK)?);
    let upright = angle(across(hip, neck), (0.0, 1.0)) <= 20.0
        && straight(p::LEFT_HIP, p::LEFT_KNEE, p::LEFT_ANKLE)?
        && straight(p::RIGHT_HIP, p::RIGHT_KNEE, p::RIGHT_ANKLE)?;
    let feet = (at(p::LEFT_ANKLE)? + at(p::RIGHT_ANKLE)?) * 0.5;
    let body = neck - feet;
    upright.then(|| body.z.atan2(body.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A person standing straight, leaning `lean` radians towards the camera.
    fn standing(lean: f64) -> [Option<Vec3>; POINTS] {
        let mut at = [None; POINTS];
        let (sin, cos) = lean.sin_cos();
        let mut put = |i: usize, x: f64, up: f64| {
            let up = up - 0.9;
            at[i] = Some(Vec3::new(x, up * cos, up * sin));
        };
        put(p::NECK, 0.0, 1.45);
        put(p::MID_HIP, 0.0, 0.9);
        put(p::LEFT_HIP, 0.1, 0.9);
        put(p::RIGHT_HIP, -0.1, 0.9);
        put(p::LEFT_KNEE, 0.1, 0.5);
        put(p::RIGHT_KNEE, -0.1, 0.5);
        put(p::LEFT_ANKLE, 0.1, 0.07);
        put(p::RIGHT_ANKLE, -0.1, 0.07);
        at
    }

    #[test]
    fn a_tilted_camera_is_levelled_so_that_standing_is_upright() {
        let mut world: Vec<_> = (0..12).map(|_| standing(-0.25)).collect();
        let tilt = level_floor(&mut world);
        assert!((tilt + 0.25).abs() < 1e-9, "{tilt}");
        let lean = standing_lean(&world[0]).unwrap();
        assert!(lean.abs() < 1e-9, "{lean}");
    }

    #[test]
    fn too_few_standing_pictures_turn_nothing() {
        let mut world: Vec<_> = (0..5).map(|_| standing(-0.25)).collect();
        assert_eq!(level_floor(&mut world), 0.0);
        assert!((standing_lean(&world[0]).unwrap() + 0.25).abs() < 1e-9);
    }
}
