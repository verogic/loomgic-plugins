use crate::shared::geometry::Vec3;

use super::bone_lengths_algorithm::upright;
use super::points_model::{point as p, Points, POINTS};

/// The fewest pictures that the tilt is measured from.
const ENOUGH: usize = 10;
/// How far apart in depth (a share of the body height) the ankles must be for the line between
/// them to tell the slope of the floor.
const WIDE: f64 = 0.15;

/// Turns the points of every picture about the left–right axis so that the floor lies level
/// under the body even when the phone pointed up or down.
///
/// The depth step takes "up" from the picture, as if the phone was held level. A phone that
/// points down shows a foot further away higher in the picture, so the floor slopes in depth.
/// The lean of the person where they stand straight (each leg straight within 15° and the spine
/// within 20° of vertical, across the picture, the feet side by side), from the middle of the
/// ankles to the neck, is taken out: a person who stands straight is upright. Measured against
/// markers, that leaves about half of the lean that the slope leaves. Without 10 such pictures
/// the slope is used: the median, over the pictures where the ankles are at least 15% of the
/// height apart in depth (a wide stance, both feet on the floor), of the height difference of
/// the ankles over their depth difference. Nothing is turned without 10 of those either.
///
/// # Parameters
///
/// - `world`: the points of each picture with x to the right, y up and z towards the camera;
///   turned in place.
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// The tilt taken out, in radians.
pub fn level_floor(world: &mut [[Option<Vec3>; POINTS]], height: f64) -> f64 {
    let mut leans: Vec<f64> = world.iter().filter_map(standing_lean).collect();
    let tilt = if leans.len() >= ENOUGH {
        leans.sort_by(f64::total_cmp);
        leans[leans.len() / 2]
    } else {
        match floor_slope(world, height) {
            Some(slope) => (-slope).atan(),
            None => return 0.0,
        }
    };
    for frame in world.iter_mut() {
        for v in frame.iter_mut().flatten() {
            *v = levelled(*v, tilt);
        }
    }
    tilt
}

/// `v` (x to the right, y up, z towards the camera) turned about the left–right axis by `tilt`
/// radians, as [`level_floor`] turns every point.
pub(super) fn levelled(v: Vec3, tilt: f64) -> Vec3 {
    let (sin, cos) = tilt.sin_cos();
    Vec3::new(v.x, v.y * cos + v.z * sin, v.z * cos - v.y * sin)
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

/// The slope of the floor in depth: the median of the height difference of the ankles over their
/// depth difference, in the pictures where the ankles are at least [`WIDE`] of the height apart
/// in depth; `None` with fewer than [`ENOUGH`] such pictures. The same in the camera frame (y
/// down, z away) and in a frame with y up and z towards the camera, since both signs turn.
///
/// # Parameters
///
/// - `points`: the 3D points of each picture.
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// The height change of the floor for each metre of depth.
pub fn floor_slope(points: &[[Option<Vec3>; POINTS]], height: f64) -> Option<f64> {
    let mut slopes: Vec<f64> = points
        .iter()
        .filter_map(|at| {
            let line = at[p::LEFT_ANKLE]? - at[p::RIGHT_ANKLE]?;
            (line.z.abs() >= WIDE * height).then(|| line.y / line.z)
        })
        .collect();
    if slopes.len() < ENOUGH {
        return None;
    }
    slopes.sort_by(f64::total_cmp);
    Some(slopes[slopes.len() / 2])
}

/// The lean in depth of a person standing straight in one picture, in radians: `None` when the
/// person does not stand straight (also when the ankles are a stride apart in depth: more than
/// 15% of the height, with the ankles to the neck taken as 78% of it) or a point is missing.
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
    // A stride is not a stand: the feet are side by side in depth.
    let stride = (at(p::LEFT_ANKLE)?.z - at(p::RIGHT_ANKLE)?.z).abs();
    (upright && stride < WIDE * body.length() / 0.78).then(|| body.z.atan2(body.y))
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
        let tilt = level_floor(&mut world, 1.7);
        assert!((tilt + 0.25).abs() < 1e-9, "{tilt}");
        let lean = standing_lean(&world[0]).unwrap();
        assert!(lean.abs() < 1e-9, "{lean}");
    }

    #[test]
    fn too_few_standing_pictures_turn_nothing() {
        let mut world: Vec<_> = (0..5).map(|_| standing(-0.25)).collect();
        assert_eq!(level_floor(&mut world, 1.7), 0.0);
        assert!((standing_lean(&world[0]).unwrap() + 0.25).abs() < 1e-9);
    }

    #[test]
    fn a_wide_stance_on_a_sloping_floor_levels_the_floor() {
        // A camera pointing 17° down: the far foot shows higher, 0.31 m for each metre of depth.
        let slope = -(17.0_f64.to_radians().tan());
        let mut world: Vec<_> = (0..12)
            .map(|_| {
                let mut at = standing(0.0);
                at[p::LEFT_ANKLE] = Some(Vec3::new(0.1, -0.83, 0.3));
                at[p::RIGHT_ANKLE] = Some(Vec3::new(-0.1, -0.83 - 0.6 * slope, -0.3));
                at
            })
            .collect();
        assert!((floor_slope(&world, 1.7).unwrap() - slope).abs() < 1e-9);
        let tilt = level_floor(&mut world, 1.7);
        assert!((tilt - 17.0_f64.to_radians()).abs() < 1e-9, "{tilt}");
        let (left, right) = (
            world[0][p::LEFT_ANKLE].unwrap(),
            world[0][p::RIGHT_ANKLE].unwrap(),
        );
        assert!((left.y - right.y).abs() < 1e-9, "{} {}", left.y, right.y);
    }
}
