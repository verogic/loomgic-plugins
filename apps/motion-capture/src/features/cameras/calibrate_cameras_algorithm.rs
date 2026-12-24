use crate::features::skeleton::{point as p, Lifted, Points, SEEN};
use crate::shared::geometry::{Quat, Vec3};
use crate::shared::linear_algebra::symmetric_eigen;

use super::adjust_bundle_algorithm::{adjust_bundle, Track3};
use super::camera_model::Camera;
use super::triangulate_algorithm::triangulate;

/// The first guess of the focal length, in shares of the longer side of the picture: the main
/// camera of a phone sees about 70° across that side.
const FIRST_FOCAL: f64 = 0.75;

/// The points of the torso, which the lift from one view places best.
const TORSO: [usize; 6] = [
    p::LEFT_SHOULDER,
    p::RIGHT_SHOULDER,
    p::LEFT_HIP,
    p::RIGHT_HIP,
    p::NECK,
    p::MID_HIP,
];

/// How far apart two views of a torso may be, on average in metres, to count as one pose.
const SAME_POSE: f64 = 0.15;

/// The fewest moments a camera must share with the first one to be placed.
const LEAST_SHARED: usize = 15;

/// The most moments used to place the cameras (spread over the video).
const MOST_MOMENTS: usize = 400;

/// How many times the cameras and the points are placed in turn before they are adjusted
/// together.
const ROUNDS: usize = 3;

/// The bones that set the size of the world, with their lengths in shares of the height.
const SIZE_BONES: [(usize, usize, f64); 8] = [
    (p::LEFT_HIP, p::LEFT_KNEE, 0.245),
    (p::RIGHT_HIP, p::RIGHT_KNEE, 0.245),
    (p::LEFT_KNEE, p::LEFT_ANKLE, 0.246),
    (p::RIGHT_KNEE, p::RIGHT_ANKLE, 0.246),
    (p::LEFT_SHOULDER, p::LEFT_ELBOW, 0.186),
    (p::RIGHT_SHOULDER, p::RIGHT_ELBOW, 0.186),
    (p::LEFT_ELBOW, p::LEFT_WRIST, 0.146),
    (p::RIGHT_ELBOW, p::RIGHT_WRIST, 0.146),
];

/// One clip of the person: the times and keypoints of its track, and the size of its pictures.
#[derive(Debug, Clone, Copy)]
pub struct Clip<'a> {
    pub times_ms: &'a [u64],
    pub frames: &'a [Points],
    pub size: (u32, u32),
}

/// The turn and the shift that best carry the points `a` onto the points `b` (Horn's method).
fn best_fit(a: &[Vec3], b: &[Vec3]) -> Option<(Quat, Vec3)> {
    if a.len() < 3 || a.len() != b.len() {
        return None;
    }
    let n = a.len() as f64;
    let mean = |points: &[Vec3]| {
        points
            .iter()
            .fold(Vec3::default(), |sum, &point| sum + point * (1.0 / n))
    };
    let (ca, cb) = (mean(a), mean(b));
    let mut s = [[0.0; 3]; 3];
    for (&pa, &pb) in a.iter().zip(b) {
        let (da, db) = (pa - ca, pb - cb);
        let (da, db) = ([da.x, da.y, da.z], [db.x, db.y, db.z]);
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += da[i] * db[j];
            }
        }
    }
    let [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]] = s;
    let m = [
        [xx + yy + zz, yz - zy, zx - xz, xy - yx],
        [yz - zy, xx - yy - zz, xy + yx, zx + xz],
        [zx - xz, xy + yx, -xx + yy - zz, yz + zy],
        [xy - yx, zx + xz, yz + zy, -xx - yy + zz],
    ];
    let (_, vectors) = symmetric_eigen(m);
    let [w, x, y, z] = vectors[0];
    let turn = Quat { w, x, y, z }.normalized();
    Some((turn, cb - turn.rotate(ca)))
}

/// The torso of one picture of a clip in metres in the frame of its camera, from the lift of that
/// clip alone: the depth of the hips is the focal length over the pixels per metre.
fn torso_in_camera(
    clip: &Clip,
    lifted: &Lifted,
    index: usize,
    focal: f64,
) -> Option<[Vec3; TORSO.len()]> {
    let frame = &clip.frames[index];
    let points = &lifted.points[index];
    let s = lifted.scale[index];
    let middle = points[p::MID_HIP]?;
    if s <= 0.0 {
        return None;
    }
    let (cx, cy) = (f64::from(clip.size.0) / 2.0, f64::from(clip.size.1) / 2.0);
    let mut torso = [Vec3::default(); TORSO.len()];
    for (slot, &j) in torso.iter_mut().zip(&TORSO) {
        let point = points[j]?;
        if frame[j].score < SEEN {
            return None;
        }
        *slot = Vec3::new(
            point.x - cx / s,
            point.y - cy / s,
            focal / s + point.z - middle.z,
        );
    }
    Some(torso)
}

/// The picture of a clip nearest to `at_ms`, within 40 ms.
fn nearest(times_ms: &[u64], at_ms: f64) -> Option<usize> {
    let after = times_ms.partition_point(|&t| (t as f64) < at_ms);
    [after.checked_sub(1), Some(after)]
        .into_iter()
        .flatten()
        .filter(|&i| i < times_ms.len())
        .min_by(|&a, &b| {
            (times_ms[a] as f64 - at_ms)
                .abs()
                .total_cmp(&(times_ms[b] as f64 - at_ms).abs())
        })
        .filter(|&i| (times_ms[i] as f64 - at_ms).abs() <= 40.0)
}

/// A small deterministic stream of picks for the random trials.
struct Picks(u64);

impl Picks {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

/// The first guess of where camera `k` stands against the first camera: the turn and shift that
/// carry the torso seen by the first camera onto the torso seen by camera `k`, over the moments
/// both lifts agree on (random trials keep the moments where one lift chose a wrong depth out).
fn first_guess(
    clips: &[Clip],
    lifts: &[Lifted],
    offset_ms: f64,
    k: usize,
) -> Result<(Quat, Vec3), String> {
    let focals = [first_focal(&clips[0]), first_focal(&clips[k])];
    let main = &clips[0];
    let shared: Vec<([Vec3; TORSO.len()], [Vec3; TORSO.len()])> = main
        .times_ms
        .iter()
        .enumerate()
        .filter_map(|(i, &t)| {
            let a = torso_in_camera(main, &lifts[0], i, focals[0])?;
            let index = nearest(clips[k].times_ms, t as f64 + offset_ms)?;
            let b = torso_in_camera(&clips[k], &lifts[k], index, focals[1])?;
            Some((a, b))
        })
        .collect();
    if shared.len() < LEAST_SHARED {
        return Err(format!(
            "camera {} saw the whole torso at the same time as camera 1 in only {} pictures: \
             the two cameras must both see the person for a few seconds",
            k + 1,
            shared.len()
        ));
    }
    let fits = |chosen: &[usize]| {
        let a: Vec<Vec3> = chosen.iter().flat_map(|&i| shared[i].0).collect();
        let b: Vec<Vec3> = chosen.iter().flat_map(|&i| shared[i].1).collect();
        best_fit(&a, &b)
    };
    let agreeing = |(turn, shift): (Quat, Vec3)| -> Vec<usize> {
        (0..shared.len())
            .filter(|&i| {
                let (a, b) = &shared[i];
                let gap: f64 = a
                    .iter()
                    .zip(b)
                    .map(|(&pa, &pb)| (turn.rotate(pa) + shift - pb).length())
                    .sum();
                gap / TORSO.len() as f64 <= SAME_POSE
            })
            .collect()
    };
    let mut picks = Picks(k as u64 + 7);
    let mut best: Vec<usize> = Vec::new();
    for _ in 0..300 {
        let chosen = [
            picks.below(shared.len()),
            picks.below(shared.len()),
            picks.below(shared.len()),
        ];
        if let Some(fit) = fits(&chosen) {
            let agree = agreeing(fit);
            if agree.len() > best.len() {
                best = agree;
            }
        }
    }
    for _ in 0..3 {
        if let Some(fit) = fits(&best) {
            let agree = agreeing(fit);
            if agree.len() >= best.len() {
                best = agree;
            }
        }
    }
    if best.len() < LEAST_SHARED {
        return Err(format!(
            "camera {} could not be placed: its view and camera 1's agree in only {} pictures",
            k + 1,
            best.len()
        ));
    }
    fits(&best).ok_or_else(|| format!("camera {} could not be placed", k + 1))
}

/// The first guess of the focal length of a clip's camera.
fn first_focal(clip: &Clip) -> f64 {
    FIRST_FOCAL * f64::from(clip.size.0.max(clip.size.1))
}

/// The first guess of camera `k` (the main clip's camera is the world frame), with the clips
/// lined up at `offset_ms`: where the torso seen by both lifts agrees.
///
/// # Parameters
///
/// - `clips`: the clips, the main one first.
/// - `lifts`: the lift of each clip from its own view alone.
/// - `offset_ms`: the time in clip `k` of the moment at 0 ms in the main clip.
/// - `k`: the camera to guess.
///
/// # Returns
///
/// The camera, and the main camera at its first guess.
///
/// # Errors
///
/// A message when the two views do not share enough moments where they agree.
pub fn guess_camera(
    clips: &[Clip],
    lifts: &[Lifted],
    offset_ms: f64,
    k: usize,
) -> Result<(Camera, Camera), String> {
    let (rotation, offset) = first_guess(clips, lifts, offset_ms, k)?;
    Ok((
        Camera {
            rotation,
            offset,
            ..Camera::at_origin(clips[k].size, first_focal(&clips[k]))
        },
        Camera::at_origin(clips[0].size, first_focal(&clips[0])),
    ))
}

/// The keypoint read with `j` when a view swapped left and right.
fn partner(j: usize) -> usize {
    match j {
        1 | 3 | 5 | 7 | 9 | 11 | 13 | 15 => j + 1,
        2 | 4 | 6 | 8 | 10 | 12 | 14 | 16 => j - 1,
        20 | 22 | 24 => j + 1,
        21 | 23 | 25 => j - 1,
        _ => j,
    }
}

/// The points of the moments placed from the cameras as they are, each with the view of it in
/// every camera (the left or the right keypoint, whichever the camera saw nearer to where the
/// point falls, since a view can swap them).
fn tracks_of(cameras: &[Camera], views: &[Vec<Option<Points>>], moments: &[usize]) -> Vec<Track3> {
    let mut tracks = Vec::new();
    for &i in moments {
        let placed = triangulate(cameras, &views[i]);
        for (j, point) in placed.iter().enumerate() {
            let Some(point) = point.filter(|q| q.views >= 2) else {
                continue;
            };
            let seen: Vec<(usize, f64, f64, f64)> = views[i]
                .iter()
                .enumerate()
                .filter_map(|(k, view)| {
                    let view = view.as_ref()?;
                    let (u, v, _) = cameras[k].project(point.at)?;
                    [view[j], view[partner(j)]]
                        .into_iter()
                        .filter(|q| q.score >= SEEN)
                        .min_by(|a, b| {
                            ((a.x - u).powi(2) + (a.y - v).powi(2))
                                .total_cmp(&((b.x - u).powi(2) + (b.y - v).powi(2)))
                        })
                        .map(|q| (k, q.x, q.y, q.score))
                })
                .collect();
            if seen.len() >= 2 {
                tracks.push(Track3 { at: point.at, seen });
            }
        }
    }
    tracks
}

/// Where each camera stands, which way it points and its focal length, from the person alone.
///
/// The lift of each clip alone gives the torso in metres in the frame of its camera; the turn and
/// shift that carry the first camera's torso onto another's are a first guess of where that
/// camera stands. Then the points are placed from all the views, the cameras are moved to where
/// they miss those points least, and this is done again until it settles (a bundle adjustment
/// done in turns). The size of the world is set last, so that the long bones of the limbs have
/// the lengths a person of `height` has.
///
/// # Parameters
///
/// - `clips`: the clips, the first one the main clip (its camera is the world frame).
/// - `lifts`: the lift of each clip from its own view alone.
/// - `offsets_ms`: for each clip, the time in it of the moment at 0 ms in the main clip.
/// - `views`: for each picture of the main clip, the keypoints each camera saw at that moment.
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// The cameras, in the order of the clips.
///
/// # Errors
///
/// A message that says which camera could not be placed and why.
pub fn calibrate(
    clips: &[Clip],
    lifts: &[Lifted],
    offsets_ms: &[f64],
    views: &[Vec<Option<Points>>],
    height: f64,
) -> Result<Vec<Camera>, String> {
    let mut cameras = vec![Camera::at_origin(clips[0].size, first_focal(&clips[0]))];
    for (k, &offset) in offsets_ms.iter().enumerate().skip(1) {
        cameras.push(guess_camera(clips, lifts, offset, k)?.0);
    }
    let rich: Vec<usize> = (0..views.len())
        .filter(|&i| {
            views[i]
                .iter()
                .filter(|view| {
                    view.is_some_and(|points| {
                        points.iter().filter(|q| q.score >= SEEN).count() >= 8
                    })
                })
                .count()
                >= 2
        })
        .collect();
    let every = rich.len().div_ceil(MOST_MOMENTS).max(1);
    let moments: Vec<usize> = rich.into_iter().step_by(every).collect();
    for _ in 0..ROUNDS {
        let mut tracks = tracks_of(&cameras, views, &moments);
        adjust_bundle(&mut cameras, &mut tracks);
    }
    let placed: Vec<_> = moments
        .iter()
        .map(|&i| triangulate(&cameras, &views[i]))
        .collect();
    let (mut measured, mut table) = (0.0, 0.0);
    for (a, b, share) in SIZE_BONES {
        let mut lengths: Vec<f64> = placed
            .iter()
            .filter_map(|points| Some((points[a]?.at - points[b]?.at).length()))
            .collect();
        if lengths.len() >= 10 {
            lengths.sort_by(f64::total_cmp);
            measured += lengths[lengths.len() / 2];
            table += share * height;
        }
    }
    if measured > 0.0 {
        let grow = table / measured;
        for camera in cameras.iter_mut().skip(1) {
            camera.offset = camera.offset * grow;
        }
    }
    Ok(cameras)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_fit_finds_the_turn_and_shift_between_two_point_sets() {
        let turn = Quat::from_axis_angle(Vec3::new(0.3, 0.9, 0.1).normalized().unwrap(), 1.9);
        let shift = Vec3::new(0.5, -1.0, 2.0);
        let a = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.2, 0.0),
            Vec3::new(0.0, 1.0, 0.3),
            Vec3::new(0.2, 0.1, 1.0),
        ];
        let b: Vec<Vec3> = a.iter().map(|&q| turn.rotate(q) + shift).collect();
        let (found, moved) = best_fit(&a, &b).unwrap();
        for (&pa, &pb) in a.iter().zip(&b) {
            assert!((found.rotate(pa) + moved - pb).length() < 1e-9);
        }
    }
}
