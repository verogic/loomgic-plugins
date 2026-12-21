use crate::features::skeleton::{lift_depth, Lifted, Points, POINTS, SEEN};
use crate::shared::geometry::Vec3;

use super::calibrate_cameras_algorithm::{calibrate, guess_camera, Clip};
use super::camera_model::Camera;
use super::resample_track_algorithm::points_at;
use super::sync_clips_algorithm::clip_offsets;
use super::triangulate_algorithm::{triangulate, triangulate_body, LIMBS};

/// What was found about one camera.
#[derive(Debug, Clone, Copy)]
pub struct CameraFound {
    /// The camera, placed in the frame of the first one.
    pub camera: Camera,
    /// The time in this clip of the moment at 0 ms in the main clip.
    pub offset_ms: f64,
    /// How well this camera and the one it was lined up with (the main one, or another that
    /// agrees better) place the person at that offset (1 when they agree
    /// perfectly, 0 at the largest miss allowed), or `None` when the offset was given.
    pub agreement: Option<f64>,
    /// The share of the main clip's pictures this camera saw the person in.
    pub seen: f64,
}

/// The keypoints of the person in 3D from several cameras.
#[derive(Debug, Clone)]
pub struct SeenIn3d {
    /// For each picture of the main clip, each keypoint placed where the views agree (metres, in
    /// the frame of the first camera), an arm or leg point at its bone's length from its parent;
    /// `None` where the views could not place it.
    pub points: Vec<[Option<Vec3>; POINTS]>,
    /// The cameras, the main one first.
    pub cameras: Vec<CameraFound>,
    /// The share of keypoints seen by the main camera that were placed from the views.
    pub placed: f64,
}

/// What a keypoint costs when the two views do not place it: as much as the largest miss allowed.
const UNPLACED: f64 = 0.08;

/// How badly camera `k` and the main camera agree when the clips are lined up at `offset_ms`:
/// the average miss in metres over the keypoints both see (one they cannot place counts 8 cm),
/// over moments spread through the main clip.
fn disagreement(clips: &[Clip], cameras: [Camera; 2], offset_ms: f64, k: usize) -> f64 {
    let main = &clips[0];
    let every = (main.frames.len() / 200).max(1);
    let (mut both, mut sum) = (0usize, 0.0);
    for at in (0..main.frames.len()).step_by(every) {
        let at_ms = main.times_ms[at] as f64 + offset_ms;
        let Some(other) = points_at(clips[k].times_ms, clips[k].frames, at_ms) else {
            continue;
        };
        let found = triangulate(&cameras, &[Some(main.frames[at]), Some(other)]);
        for (j, placed) in found.iter().enumerate() {
            if main.frames[at][j].score >= SEEN && other[j].score >= SEEN {
                both += 1;
                sum += placed.map_or(UNPLACED, |point| point.miss.min(UNPLACED));
            }
        }
    }
    if both == 0 {
        UNPLACED
    } else {
        sum / both as f64
    }
}

/// The longest step and the shortest step of the search for a finer offset, in milliseconds.
const STEPS_MS: (f64, f64) = (32.0, 4.0);

/// How many times the cameras are placed again at a finer offset, at most.
const ROUNDS: usize = 4;

/// The offset at which camera `k` and the main camera agree best with the cameras as placed, from
/// `offset_ms`: it moves by 32 ms while they agree better, then by 16, 8 and 4 ms. It follows the
/// agreement as far as it goes, so a start half a scan step away still reaches the best moment.
fn finer_offset(clips: &[Clip], cameras: [Camera; 2], offset_ms: f64, k: usize) -> f64 {
    let miss = |offset: f64| disagreement(clips, cameras, offset, k);
    let mut best = (offset_ms, miss(offset_ms));
    let mut step = STEPS_MS.0;
    // A bound on the moves, so that a flat agreement cannot walk without end.
    let mut moves = 0;
    while step >= STEPS_MS.1 && moves < 100 {
        let better = [best.0 - step, best.0 + step]
            .map(|offset| (offset, miss(offset)))
            .into_iter()
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .filter(|tried| tried.1 < best.1);
        match better {
            Some(tried) => {
                best = tried;
                moves += 1;
            }
            None => step /= 2.0,
        }
    }
    best.0
}

/// The step of the scan of offsets by the views, in milliseconds.
const SCAN_MS: f64 = 200.0;

/// How many of the best offsets of the scan by the views are tried.
const SCANNED: usize = 3;

/// The offsets at which camera `k` and the main camera agree best, from a rough placing of the
/// camera at each step of `SCAN_MS` over every offset where the clips share three seconds: the
/// lowest points of the average miss, the best first. The motion of a person seen from the front
/// and from the back can match badly, but the views still agree only where the clips line up.
fn scanned_offsets(clips: &[Clip], lifts: &[Lifted], k: usize) -> Vec<f64> {
    let (main, other) = (&clips[0], &clips[k]);
    let (Some(&main_first), Some(&main_last), Some(&other_first), Some(&other_last)) = (
        main.times_ms.first(),
        main.times_ms.last(),
        other.times_ms.first(),
        other.times_ms.last(),
    ) else {
        return Vec::new();
    };
    let low = other_first as f64 - main_last as f64 + 3000.0;
    let high = other_last as f64 - main_first as f64 - 3000.0;
    let mut scan = Vec::new();
    let mut offset = (low / SCAN_MS).ceil() * SCAN_MS;
    while offset <= high {
        let miss = guess_camera(clips, lifts, offset, k)
            .map_or(UNPLACED, |(camera, main_camera)| {
                disagreement(clips, [main_camera, camera], offset, k)
            });
        scan.push((offset, miss));
        offset += SCAN_MS;
    }
    let mut lowest: Vec<(f64, f64)> = (0..scan.len())
        .filter(|&i| {
            scan[i].1 < UNPLACED
                && (i == 0 || scan[i - 1].1 >= scan[i].1)
                && (i + 1 == scan.len() || scan[i + 1].1 >= scan[i].1)
        })
        .map(|i| scan[i])
        .collect();
    lowest.sort_by(|x, y| x.1.total_cmp(&y.1));
    lowest
        .into_iter()
        .take(SCANNED)
        .map(|(offset, _)| offset)
        .collect()
}

/// A pair of cameras lined up: the offset in milliseconds, how badly the two agree there (the
/// average miss in metres) and that agreement as a score (1 at best, 0 at the largest miss).
type Pair = (f64, f64, f64);

/// Camera `k` placed with the main camera alone from `offset_ms`: the offset moved to where the
/// two placed cameras agree best, how badly they agree there (the average miss in metres) and that
/// agreement as a score (1 when they agree perfectly, 0 at the largest miss allowed). `None` when
/// the pair cannot be placed.
fn paired(
    clips: &[Clip],
    lifts: &[Lifted],
    offset_ms: f64,
    k: usize,
    height: f64,
) -> Option<(f64, f64, f64)> {
    let pair = [clips[0], clips[k]];
    let pair_lifts = [lifts[0].clone(), lifts[k].clone()];
    let mut offset = offset_ms;
    let mut best: Option<(f64, f64)> = None;
    // The cameras placed at a wrong offset pull the best agreement towards that offset: place
    // them again at each finer offset while the two agree better, and keep the best round.
    for _ in 0..ROUNDS {
        let offsets = [0.0, offset];
        // A round that cannot place the pair ends the search: the best round before it stays.
        let Some(cameras) = calibrate(
            &pair,
            &pair_lifts,
            &offsets,
            &views_at(&pair, &offsets),
            height,
        )
        .ok()
        .filter(|cameras| plausible(&pair, cameras)) else {
            break;
        };
        let cameras = [cameras[0], cameras[1]];
        let finer = finer_offset(&pair, cameras, offset, 1);
        let miss = disagreement(&pair, cameras, finer, 1);
        if best.is_some_and(|(_, least)| miss >= least) {
            break;
        }
        best = Some((finer, miss));
        let moved = (finer - offset).abs();
        offset = finer;
        if moved < STEPS_MS.0 {
            break;
        }
    }
    best.map(|(finer, miss)| (finer, miss, 1.0 - miss / UNPLACED))
}

/// Camera `k` lined up in time with camera `a`: the best few offsets for the motion and the best
/// few of a scan by the views, each tried with the two cameras placed alone. Gives the best one
/// as [`paired`] does, the offset being the time in clip `k` of the moment at 0 ms in clip `a`;
/// `None` when the pair cannot be placed at any of them.
fn lined_up(
    clips: &[Clip],
    lifts: &[Lifted],
    a: usize,
    k: usize,
    height: f64,
) -> Option<(f64, f64, f64)> {
    let pair = [clips[a], clips[k]];
    let pair_lifts = [lifts[a].clone(), lifts[k].clone()];
    let mut candidates: Vec<f64> = clip_offsets(
        (pair[0].times_ms, &pair_lifts[0].points),
        (pair[1].times_ms, &pair_lifts[1].points),
    )
    .into_iter()
    .map(|(offset, _)| offset)
    .collect();
    for offset in scanned_offsets(&pair, &pair_lifts, 1) {
        if candidates
            .iter()
            .all(|&known| (known - offset).abs() > SCAN_MS)
        {
            candidates.push(offset);
        }
    }
    candidates
        .iter()
        .filter_map(|&offset| paired(&pair, &pair_lifts, offset, 1, height))
        .min_by(|x, y| x.1.total_cmp(&y.1))
}

/// The least and the most focal length of a camera, against the larger side of its pictures:
/// from a very wide lens (about 136° across) to a long one (about 14°).
const FOCAL_RANGE: (f64, f64) = (0.2, 4.0);

/// Whether every camera has a focal length a real lens can have: a placing that the person could
/// not decide (a body that does not move, or a different person in each view) drifts to a focal
/// far outside it.
fn plausible(clips: &[Clip], cameras: &[Camera]) -> bool {
    clips.iter().zip(cameras).all(|(clip, camera)| {
        let side = f64::from(clip.size.0.max(clip.size.1));
        (FOCAL_RANGE.0 * side..=FOCAL_RANGE.1 * side).contains(&camera.focal)
    })
}

/// The length of each bone of [`LIMBS`]: the median over the pictures where the views place both
/// its ends, the same on the left and the right (the mean of the two sides), so that the few
/// pictures where two close views misplace a point along their line of sight do not count.
fn limb_lengths(cameras: &[Camera], views: &[Vec<Option<Points>>]) -> [f64; LIMBS.len()] {
    let mut measured: Vec<Vec<f64>> = vec![Vec::new(); LIMBS.len()];
    for view in views {
        let placed = triangulate(cameras, view);
        for (bone, &(parent, child)) in LIMBS.iter().enumerate() {
            if let (Some(a), Some(b)) = (placed[parent], placed[child]) {
                measured[bone].push((a.at - b.at).length());
            }
        }
    }
    let medians: Vec<Option<f64>> = measured
        .into_iter()
        .map(|mut all| {
            all.sort_by(f64::total_cmp);
            all.get(all.len() / 2).copied()
        })
        .collect();
    // The bones come in left and right pairs, side by side.
    std::array::from_fn(|bone| {
        let pair = [medians[bone & !1], medians[bone | 1]];
        let known: Vec<f64> = pair.into_iter().flatten().collect();
        if known.is_empty() {
            f64::INFINITY
        } else {
            known.iter().sum::<f64>() / known.len() as f64
        }
    })
}

/// The lift of each camera's own view at each picture of the main clip, with the clips lined up:
/// the picture of that clip nearest in time, when one lies within 80 ms.
fn shapes_at(
    clips: &[Clip],
    lifts: &[Lifted],
    offsets: &[f64],
) -> Vec<Vec<Option<[Option<Vec3>; POINTS]>>> {
    clips[0]
        .times_ms
        .iter()
        .map(|&t| {
            clips
                .iter()
                .zip(lifts)
                .zip(offsets)
                .map(|((clip, lift), offset)| {
                    let at = t as f64 + offset;
                    let after = clip.times_ms.partition_point(|&s| (s as f64) < at);
                    [after.wrapping_sub(1), after]
                        .into_iter()
                        .filter(|&i| i < clip.times_ms.len())
                        .min_by(|&i, &j| {
                            (clip.times_ms[i] as f64 - at)
                                .abs()
                                .total_cmp(&(clip.times_ms[j] as f64 - at).abs())
                        })
                        .filter(|&i| (clip.times_ms[i] as f64 - at).abs() <= 80.0)
                        .map(|i| lift.points[i])
                })
                .collect()
        })
        .collect()
}

/// The keypoints every camera saw at each picture of the main clip, with the clips lined up.
fn views_at(clips: &[Clip], offsets: &[f64]) -> Vec<Vec<Option<Points>>> {
    let main = &clips[0];
    main.times_ms
        .iter()
        .zip(main.frames)
        .map(|(&t, frame)| {
            clips
                .iter()
                .zip(offsets)
                .enumerate()
                .map(|(k, (clip, offset))| {
                    if k == 0 {
                        Some(*frame)
                    } else {
                        points_at(clip.times_ms, clip.frames, t as f64 + offset)
                    }
                })
                .collect()
        })
        .collect()
}

/// The person of several clips in 3D: the clips lined up in time (from the motion and the views,
/// unless the offset is given), the cameras placed, and each keypoint of each picture of the main
/// clip placed where the views agree, with the arms and the legs held to their bones' lengths.
///
/// Each camera is lined up against every camera that already is (the main one first), and the
/// pair that agrees best is taken. The offsets tried for a pair are the best few for the motion
/// and the best few of a scan by the views. At each, the two cameras are placed alone, the
/// offset follows the agreement of the two
/// (to 4 ms), and the pair is placed again there while they agree better. Once all the cameras are
/// placed, each offset found is made finer where the views agree best, and the cameras are placed
/// again.
///
/// # Parameters
///
/// - `clips`: the clips, the main one first.
/// - `given_ms`: for each clip after the first, the offset when it is known (the time in that
///   clip of the moment at 0 ms in the main clip).
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// The placed keypoints and what was found about each camera.
///
/// # Errors
///
/// A message that says which clip could not be lined up or which camera could not be placed.
pub fn see_in_3d(
    clips: &[Clip],
    given_ms: &[Option<f64>],
    height: f64,
) -> Result<SeenIn3d, String> {
    let lifts: Vec<Lifted> = clips
        .iter()
        .map(|clip| lift_depth(clip.times_ms, clip.frames, height, None, None))
        .collect();
    let mut lined: Vec<Option<f64>> = vec![None; clips.len()];
    let mut agreements = vec![None; clips.len()];
    lined[0] = Some(0.0);
    for (k, offset) in lined.iter_mut().enumerate().skip(1) {
        *offset = given_ms.get(k - 1).copied().flatten();
    }
    // A camera may share little with the main one and much with another: each camera is lined
    // up against every camera that already is, and the pair that agrees best is taken first.
    let mut tried: Vec<Vec<Option<Option<Pair>>>> = vec![vec![None; clips.len()]; clips.len()];
    while let Some(waiting) = lined.iter().position(Option::is_none) {
        let mut best: Option<(usize, usize, Pair)> = None;
        for k in (0..clips.len()).filter(|&k| lined[k].is_none()) {
            for a in (0..clips.len()).filter(|&a| lined[a].is_some()) {
                let found =
                    *tried[a][k].get_or_insert_with(|| lined_up(clips, &lifts, a, k, height));
                if let Some(found) = found {
                    if best.is_none_or(|(_, _, least)| found.1 < least.1) {
                        best = Some((a, k, found));
                    }
                }
            }
        }
        let (a, k, found) = best.filter(|best| best.2 .1 < UNPLACED).ok_or_else(|| {
            format!(
                "camera {} could not be lined up in time with another camera: give its offset \
                 in offsetsMs",
                waiting + 1
            )
        })?;
        lined[k] = Some(lined[a].unwrap_or(0.0) + found.0);
        agreements[k] = Some(found.2);
    }
    let mut offsets: Vec<f64> = lined.into_iter().flatten().collect();
    let mut views = views_at(clips, &offsets);
    let mut cameras = calibrate(clips, &lifts, &offsets, &views, height)?;
    if agreements.iter().any(Option::is_some) {
        for k in 1..clips.len() {
            if agreements[k].is_some() {
                offsets[k] = finer_offset(clips, [cameras[0], cameras[k]], offsets[k], k);
            }
        }
        views = views_at(clips, &offsets);
        cameras = calibrate(clips, &lifts, &offsets, &views, height)?;
    }
    if !plausible(clips, &cameras) {
        return Err(
            "the cameras could not be placed from the person: the person must move, \
                    with the whole body in view, and be the first person followed in every video"
                .to_owned(),
        );
    }
    let lengths = limb_lengths(&cameras, &views);
    let (mut asked, mut found) = (0usize, 0usize);
    let shapes = shapes_at(clips, &lifts, &offsets);
    let mut previous = [None; POINTS];
    let points = views
        .iter()
        .zip(&shapes)
        .map(|(view, shape)| {
            let placed = triangulate_body(&cameras, view, shape, &lengths, &previous);
            previous = std::array::from_fn(|j| placed[j].map(|point| point.at));
            let main_view = view[0].as_ref();
            std::array::from_fn(|j| {
                if main_view.is_some_and(|points| points[j].score >= SEEN) {
                    asked += 1;
                    if placed[j].is_some() {
                        found += 1;
                    }
                }
                placed[j].map(|point| point.at)
            })
        })
        .collect();
    let found_cameras = cameras
        .iter()
        .enumerate()
        .map(|(k, &camera)| CameraFound {
            camera,
            offset_ms: offsets[k],
            agreement: agreements[k],
            seen: views.iter().filter(|view| view[k].is_some()).count() as f64
                / views.len().max(1) as f64,
        })
        .collect();
    Ok(SeenIn3d {
        points,
        cameras: found_cameras,
        placed: found as f64 / asked.max(1) as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::{point as p, Point2};
    use crate::shared::geometry::Quat;

    const H: f64 = 1.7;

    /// A camera at `at` that looks at `target` (world: x right, y down, z away from camera 1).
    fn looking(at: Vec3, target: Vec3, focal: f64) -> Camera {
        let forward = (target - at).normalized().unwrap();
        let right = Vec3::new(0.0, 1.0, 0.0)
            .cross(forward)
            .normalized()
            .unwrap();
        let down = forward.cross(right);
        let rotation = Quat::from_columns(right, down, forward).conjugate();
        Camera {
            rotation,
            offset: -rotation.rotate(at),
            focal,
            centre: (320.0, 240.0),
        }
    }

    /// A person 1.7 m tall who sways, turns and swings their arms and legs, at second `s`.
    fn body(s: f64) -> [Vec3; POINTS] {
        let yaw = 0.6 * (0.25 * s).sin() + 0.15 * s;
        let left = Vec3::new(yaw.cos(), 0.0, yaw.sin());
        let up = Vec3::new(0.0, -1.0, 0.0);
        let forward = left.cross(up);
        let centre = Vec3::new(0.3 * (0.4 * s).sin(), 0.0, 3.5 + 0.3 * (0.3 * s).cos());
        let at =
            |l: f64, u: f64, f: f64| centre + left * (l * H) + up * (u * H) + forward * (f * H);
        let limb = |from: Vec3, swing: f64, length: f64| {
            from + (up * -swing.cos() + forward * swing.sin()) * (length * H)
        };
        let mut b = [Vec3::default(); POINTS];
        b[p::MID_HIP] = at(0.0, 0.0, 0.0);
        b[p::LEFT_HIP] = at(0.085, 0.0, 0.0);
        b[p::RIGHT_HIP] = at(-0.085, 0.0, 0.0);
        b[p::NECK] = at(0.0, 0.288, 0.0);
        b[p::LEFT_SHOULDER] = at(0.13, 0.288, 0.0);
        b[p::RIGHT_SHOULDER] = at(-0.13, 0.288, 0.0);
        b[p::HEAD_TOP] = at(0.0, 0.47, 0.0);
        b[p::NOSE] = at(0.0, 0.39, 0.06);
        b[p::LEFT_EYE] = at(0.02, 0.41, 0.05);
        b[p::RIGHT_EYE] = at(-0.02, 0.41, 0.05);
        b[p::LEFT_EAR] = at(0.045, 0.4, 0.0);
        b[p::RIGHT_EAR] = at(-0.045, 0.4, 0.0);
        for (side, sign, phase) in [(0, 1.0, 0.0), (1, -1.0, 0.3)] {
            let (sh, el, wr) = [
                (p::LEFT_SHOULDER, p::LEFT_ELBOW, p::LEFT_WRIST),
                (p::RIGHT_SHOULDER, p::RIGHT_ELBOW, p::RIGHT_WRIST),
            ][side];
            let arm = sign * 0.8 * (1.5 * s + phase).sin();
            b[el] = limb(b[sh], arm, 0.186);
            b[wr] = limb(b[el], arm + 0.5 + 0.4 * (2.0 * s + phase).sin(), 0.146);
            let (hip, knee, ankle, heel, big, small) = [
                (
                    p::LEFT_HIP,
                    p::LEFT_KNEE,
                    p::LEFT_ANKLE,
                    p::LEFT_HEEL,
                    p::LEFT_BIG_TOE,
                    p::LEFT_SMALL_TOE,
                ),
                (
                    p::RIGHT_HIP,
                    p::RIGHT_KNEE,
                    p::RIGHT_ANKLE,
                    p::RIGHT_HEEL,
                    p::RIGHT_BIG_TOE,
                    p::RIGHT_SMALL_TOE,
                ),
            ][side];
            let leg = -sign * 0.5 * (1.2 * s).sin();
            b[knee] = limb(b[hip], leg, 0.245);
            b[ankle] = limb(
                b[knee],
                leg - 0.3 - 0.3 * (1.2 * s + 1.0 + phase).sin(),
                0.246,
            );
            b[heel] = b[ankle] + up * (-0.03 * H) + forward * (-0.03 * H);
            b[big] = b[ankle] + up * (-0.04 * H) + forward * (0.13 * H) + left * (sign * 0.01 * H);
            b[small] =
                b[ankle] + up * (-0.04 * H) + forward * (0.11 * H) + left * (sign * 0.04 * H);
        }
        b
    }

    /// What a camera films of the body from `from_ms` for `count` pictures, its clock `late_ms`
    /// behind the moment shown (a picture at `t` shows the body at `t - late_ms`).
    fn film(camera: &Camera, from_ms: u64, count: usize, late_ms: f64) -> (Vec<u64>, Vec<Points>) {
        let mut noise = 12345u64;
        let times: Vec<u64> = (0..count)
            .map(|i| from_ms + (i as f64 * 1000.0 / 30.0) as u64)
            .collect();
        let frames = times
            .iter()
            .map(|&t| {
                let b = body((t as f64 - late_ms) / 1000.0);
                std::array::from_fn(|j| {
                    noise = noise
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1);
                    let jitter = ((noise >> 40) as f64 / (1u64 << 24) as f64 - 0.5) * 2.0;
                    match camera.project(b[j]) {
                        Some((x, y, _)) => Point2 {
                            x: x + jitter,
                            y: y - jitter,
                            score: 0.9,
                        },
                        None => Point2::default(),
                    }
                })
            })
            .collect();
        (times, frames)
    }

    #[test]
    fn a_pair_placed_from_an_offset_a_scan_step_away_finds_the_true_offset() {
        let target = Vec3::new(0.0, 0.0, 3.5);
        let truth = [
            Camera::at_origin((640, 480), 500.0),
            looking(Vec3::new(3.4, -0.4, 3.0), target, 420.0),
        ];
        let films = [film(&truth[0], 0, 450, 0.0), film(&truth[1], 0, 450, 300.0)];
        let clips: Vec<Clip> = films
            .iter()
            .map(|(times, frames)| Clip {
                times_ms: times,
                frames,
                size: (640, 480),
            })
            .collect();
        let lifts: Vec<Lifted> = clips
            .iter()
            .map(|clip| lift_depth(clip.times_ms, clip.frames, H, None, None))
            .collect();
        // The scan steps by 200 ms, so the nearest offset it gives may be 100 ms or more away.
        let (offset, miss, _) = paired(&clips, &lifts, 300.0 + 160.0, 1, H).unwrap();
        assert!((offset - 300.0).abs() < 20.0, "{offset}");
        assert!(miss < 0.01, "{miss}");
    }

    #[test]
    fn three_cameras_are_lined_up_placed_and_see_the_body_where_it_is() {
        let target = Vec3::new(0.0, 0.0, 3.5);
        let truth = [
            Camera::at_origin((640, 480), 500.0),
            looking(Vec3::new(3.4, -0.4, 3.0), target, 420.0),
            looking(Vec3::new(-2.6, -0.8, 6.2), target, 560.0),
        ];
        let films = [
            film(&truth[0], 0, 600, 0.0),
            film(&truth[1], 500, 640, 1700.0),
            film(&truth[2], 0, 560, -900.0),
        ];
        let clips: Vec<Clip> = films
            .iter()
            .map(|(times, frames)| Clip {
                times_ms: times,
                frames,
                size: (640, 480),
            })
            .collect();
        let seen = see_in_3d(&clips, &[None, None], H).unwrap();
        assert!(
            (seen.cameras[1].offset_ms - 1700.0).abs() < 20.0,
            "{}",
            seen.cameras[1].offset_ms
        );
        assert!(
            (seen.cameras[2].offset_ms + 900.0).abs() < 20.0,
            "{}",
            seen.cameras[2].offset_ms
        );
        // The cameras stand where they stood and point where they pointed; their distance from
        // the person is the least certain (a slightly longer lens farther away looks much the
        // same), and it does not change the shape of the body.
        for (found, real) in seen.cameras.iter().zip(&truth) {
            let gap = (found.camera.position() - real.position()).length();
            assert!(gap < 0.1, "camera off by {gap} m");
            let turn = (found.camera.rotation * real.rotation.conjugate()).normalized();
            let angle = 2.0 * turn.w.abs().min(1.0).acos();
            assert!(angle < 0.005, "camera turned by {angle} rad");
            assert!(
                (found.camera.focal / real.focal - 1.0).abs() < 0.02,
                "{}",
                found.camera.focal
            );
        }
        assert!(seen.placed > 0.9, "{}", seen.placed);
        // The body is measured from the middle of its hips, as the animation uses it.
        let mut errors: Vec<f64> = seen
            .points
            .iter()
            .zip(&films[0].0)
            .filter_map(|(points, &t)| Some((points, t, points[p::MID_HIP]?)))
            .flat_map(|(points, t, middle)| {
                let real = body(t as f64 / 1000.0);
                points
                    .iter()
                    .zip(real)
                    .filter_map(|(found, truth)| {
                        Some(((*found)? - middle - (truth - real[p::MID_HIP])).length())
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        errors.sort_by(f64::total_cmp);
        let median = errors[errors.len() / 2];
        let worst = errors[errors.len() * 95 / 100];
        assert!(median < 0.01, "median error {median} m");
        assert!(worst < 0.025, "95th percentile error {worst} m");
    }
}
