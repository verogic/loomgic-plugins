use crate::shared::smoothing::{fill_gaps, window};

use super::points_model::{point as p, Points};

/// A keypoint counts for a measurement when the model is at least this sure of it.
const SURE: f64 = 0.5;
/// How far a measured length may be from the anatomy table, as a share of it either way.
const SPREAD: f64 = 0.3;
/// How far a measured length must be from the table length to replace it, as a share of it. A bone
/// that never quite lies flat measures a little short, and a little short loses a small bend.
const DEAD_ZONE: f64 = 0.05;
/// How far apart in length (a share of the longer) the two thighs, and the two shins, may look in
/// a picture that counts as standing upright.
const LEGS_ALIKE: f64 = 0.05;
/// The fewest pictures a measurement needs; below this the table length is used.
const ENOUGH: usize = 10;
/// How long the two bones of one leg look together against the spine, between the keypoints of a
/// pose model, when a person stands upright and far from the camera.
const LEGS_TO_SPINE: f64 = 1.45;
/// How far the legs may be under [`LEGS_TO_SPINE`] in a picture that counts for a measurement, as
/// a share of it. A phone that looks down at a person close to it shows short legs under a long
/// spine, and lengths measured there are wrong for the rest of the video. Longer legs are no
/// fault: a torso that leans towards the camera looks short, and the stature is the measure.
const IN_PROPORTION: f64 = 0.15;

/// The keypoints that the height of a standing person is measured between: the head top, and the
/// lowest of the ankles, the heels and the toes.
const FEET: [usize; 8] = [
    p::LEFT_ANKLE,
    p::RIGHT_ANKLE,
    p::LEFT_HEEL,
    p::RIGHT_HEEL,
    p::LEFT_BIG_TOE,
    p::RIGHT_BIG_TOE,
    p::LEFT_SMALL_TOE,
    p::RIGHT_SMALL_TOE,
];

/// Measures the length of each bone of a person from the keypoints of a whole video.
///
/// A keypoint model does not mark the centres of the joints that anatomy tables measure: its neck
/// sits higher and its knees and ankles closer together than the tables say. Bone lengths that do
/// not match the keypoints make a straight limb look short, and the depth step then turns it
/// towards or away from the camera. So the lengths come from the video:
///
/// 1. The spine (the middle of the hips to the neck) against the whole height, in the pictures
///    where the person stands upright: both legs straight and alike in length, and the spine
///    within 20° of vertical in the picture (the median of them; of all pictures when fewer than
///    10 are upright). A picture counts only when the legs are not shorter against the spine than a
///    person's are: a phone that is close and looks down shows short legs under a long spine, and
///    the lengths of such a picture are wrong for the rest of the video.
/// 2. Each bone against the stature in the same upright pictures, where the legs are straight and
///    mostly flat in the picture: the 90th percentile, so that a hip line or a shoulder line seen
///    from the side does not count. The stature, not the spine, is the measure, because a torso
///    that leans towards the camera looks short and would make every other bone look long.
/// 3. When fewer than 10 pictures are upright: each bone over the pixels per metre of each
///    picture from the spine (the largest over a third of a second, then the mean over half a
///    second), the 90th percentile.
///
/// Every length stays within 30% of its table length. The table length is kept when the measured
/// one is within 5% of it, or when the bone was seen in fewer than 10 pictures.
///
/// # Parameters
///
/// - `frames`: the cleaned keypoints of one person, one entry per picture, in pixels.
/// - `height`: the height of the person in metres.
/// - `bones`: each bone as (from keypoint, to keypoint, table length in metres). The spine is
///   the bone from the middle of the hips to the neck.
///
/// # Returns
///
/// The length of each bone of `bones` in metres, in the same order.
pub fn measure_bone_lengths(
    frames: &[Points],
    height: f64,
    bones: &[(usize, usize, f64)],
) -> Vec<f64> {
    let spine_table = bones
        .iter()
        .find(|&&(a, b, _)| (a, b) == (p::MID_HIP, p::NECK))
        .map_or(0.288 * height, |bone| bone.2);
    let spine_pixels: Vec<Option<f64>> = frames
        .iter()
        .map(|frame| pixel_length(frame, p::MID_HIP, p::NECK))
        .collect();
    let statures = |upright_only: bool| -> Vec<f64> {
        frames
            .iter()
            .zip(&spine_pixels)
            .filter(|(frame, _)| !upright_only || measurable(frame))
            .filter_map(|(frame, spine)| Some(stature(frame)? / (*spine)?))
            .filter(|ratio| ratio.is_finite())
            .collect()
    };
    let spine = percentile(statures(true), 0.5)
        .or_else(|| percentile(statures(false), 0.5))
        .map_or(spine_table, |ratio| within(height / ratio, spine_table));
    let raw: Vec<Option<f64>> = spine_pixels.iter().map(|d| d.map(|d| d / spine)).collect();
    let widest = window(&fill_gaps(&raw), 5, |values| {
        values.iter().copied().fold(f64::MIN, f64::max)
    });
    let scale = window(&widest, 7, |values| {
        values.iter().sum::<f64>() / values.len() as f64
    });
    bones
        .iter()
        .map(|&(a, b, table)| {
            if (a, b) == (p::MID_HIP, p::NECK) {
                return spine;
            }
            // Upright, the bone is measured against the stature of the same picture, which a lean
            // towards the camera shortens much less than it shortens the spine.
            let upright_seen: Vec<f64> = frames
                .iter()
                .filter(|frame| measurable(frame))
                .filter_map(|frame| Some(pixel_length(frame, a, b)? / stature(frame)? * height))
                .collect();
            let seen = percentile(upright_seen, 0.9).or_else(|| {
                let all: Vec<f64> = frames
                    .iter()
                    .zip(&scale)
                    .filter_map(|(frame, &s)| Some(pixel_length(frame, a, b)? / s))
                    .collect();
                percentile(all, 0.9)
            });
            seen.map_or(table, |length| within(length, table))
        })
        .collect()
}

/// The pixel length between two keypoints when the model is sure of both and they differ.
fn pixel_length(frame: &Points, a: usize, b: usize) -> Option<f64> {
    let (pa, pb) = (frame[a], frame[b]);
    let d = ((pa.x - pb.x).powi(2) + (pa.y - pb.y).powi(2)).sqrt();
    (a != b && pa.score >= SURE && pb.score >= SURE && d > 1.0).then_some(d)
}

/// Whether the person stands upright in a picture: each leg straight (the thigh and the shin within
/// 15° of one line), the two thighs and the two shins within 5% of the same length, and the spine
/// within 20° of vertical.
pub(super) fn upright(frame: &Points) -> bool {
    let line = |a: usize, b: usize| -> Option<(f64, f64)> {
        pixel_length(frame, a, b)?;
        Some((frame[b].x - frame[a].x, frame[b].y - frame[a].y))
    };
    let angle = |u: (f64, f64), v: (f64, f64)| {
        let cos =
            (u.0 * v.0 + u.1 * v.1) / ((u.0 * u.0 + u.1 * u.1) * (v.0 * v.0 + v.1 * v.1)).sqrt();
        cos.clamp(-1.0, 1.0).acos().to_degrees()
    };
    let straight = |hip: usize, knee: usize, ankle: usize| matches!((line(hip, knee), line(knee, ankle)), (Some(t), Some(s)) if angle(t, s) <= 15.0);
    let spine_up = line(p::MID_HIP, p::NECK).is_some_and(|v| angle(v, (0.0, -1.0)) <= 20.0);
    // Standing, the two legs look the same length: one that looks shorter points at the camera.
    let alike = |a: (usize, usize), b: (usize, usize)| match (
        pixel_length(frame, a.0, a.1),
        pixel_length(frame, b.0, b.1),
    ) {
        (Some(l), Some(r)) => (l - r).abs() <= LEGS_ALIKE * l.max(r),
        _ => false,
    };
    spine_up
        && straight(p::LEFT_HIP, p::LEFT_KNEE, p::LEFT_ANKLE)
        && straight(p::RIGHT_HIP, p::RIGHT_KNEE, p::RIGHT_ANKLE)
        && alike((p::LEFT_HIP, p::LEFT_KNEE), (p::RIGHT_HIP, p::RIGHT_KNEE))
        && alike(
            (p::LEFT_KNEE, p::LEFT_ANKLE),
            (p::RIGHT_KNEE, p::RIGHT_ANKLE),
        )
}

/// Whether the bones can be measured in a picture: the person stands upright, and the legs are not
/// shorter against the spine than a person's are. They look shorter when the camera is close and
/// looks down, which makes every length measured in the picture wrong.
fn measurable(frame: &Points) -> bool {
    let leg = |hip: usize, knee: usize, ankle: usize| {
        Some(pixel_length(frame, hip, knee)? + pixel_length(frame, knee, ankle)?)
    };
    let legs = match (
        leg(p::LEFT_HIP, p::LEFT_KNEE, p::LEFT_ANKLE),
        leg(p::RIGHT_HIP, p::RIGHT_KNEE, p::RIGHT_ANKLE),
    ) {
        (Some(left), Some(right)) => (left + right) / 2.0,
        _ => return false,
    };
    upright(frame)
        && pixel_length(frame, p::MID_HIP, p::NECK)
            .is_some_and(|spine| legs / spine >= LEGS_TO_SPINE * (1.0 - IN_PROPORTION))
}

/// How far the head top is above the lowest foot keypoint, in pixels.
fn stature(frame: &Points) -> Option<f64> {
    let top = frame[p::HEAD_TOP];
    let lowest = FEET
        .iter()
        .map(|&i| frame[i])
        .filter(|point| point.score >= SURE)
        .map(|point| point.y)
        .fold(None, |low: Option<f64>, y| {
            Some(low.map_or(y, |l| l.max(y)))
        })?;
    (top.score >= SURE).then_some(lowest - top.y)
}

/// The value at `share` of the way through the sorted values, when there are enough of them.
fn percentile(mut values: Vec<f64>, share: f64) -> Option<f64> {
    if values.len() < ENOUGH {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let at = ((values.len() - 1) as f64 * share).round() as usize;
    Some(values[at])
}

/// `length`, kept within [`SPREAD`] of the table length; the table length when they are within
/// [`DEAD_ZONE`] of each other.
fn within(length: f64, table: f64) -> f64 {
    if (length / table - 1.0).abs() <= DEAD_ZONE {
        return table;
    }
    length.clamp(table * (1.0 - SPREAD), table * (1.0 + SPREAD))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::points_model::{Point2, POINTS};

    const H: f64 = 1.7;
    const PER_METRE: f64 = 265.0;

    /// A person standing upright and facing the camera, whose keypoints are spaced like a pose
    /// model's: the spine 0.35 of the height and each thigh 0.21, with the knees bending more in
    /// later pictures (so the thighs look shorter there).
    fn standing(bend: f64) -> Points {
        let mut at = [Point2::default(); POINTS];
        let mut put = |i: usize, x: f64, up: f64| {
            at[i] = Point2 {
                x: 240.0 + x * H * PER_METRE,
                y: 500.0 - up * H * PER_METRE,
                score: 0.9,
            };
        };
        let thigh = 0.21 * bend.cos();
        put(p::HEAD_TOP, 0.0, 1.0);
        put(p::NECK, 0.0, 0.88);
        put(p::MID_HIP, 0.0, 0.53);
        put(p::LEFT_HIP, 0.05, 0.53);
        put(p::RIGHT_HIP, -0.05, 0.53);
        put(p::LEFT_KNEE, 0.05, 0.53 - thigh);
        put(p::RIGHT_KNEE, -0.05, 0.53 - thigh);
        put(p::LEFT_ANKLE, 0.06, 0.06);
        put(p::RIGHT_ANKLE, -0.06, 0.06);
        put(p::LEFT_HEEL, 0.06, 0.0);
        put(p::RIGHT_HEEL, -0.06, 0.0);
        at
    }

    #[test]
    fn bones_are_measured_as_the_keypoints_space_them() {
        let frames: Vec<Points> = (0..40).map(|t| standing(f64::from(t) * 0.02)).collect();
        let bones = [
            (p::MID_HIP, p::NECK, 0.288 * H),
            (p::LEFT_HIP, p::LEFT_KNEE, 0.245 * H),
            (p::LEFT_HIP, p::RIGHT_HIP, 0.17 * H),
        ];
        let lengths = measure_bone_lengths(&frames, H, &bones);
        assert!(frames.iter().all(upright));
        assert!((lengths[0] - 0.35 * H).abs() < 0.01, "spine {}", lengths[0]);
        assert!((lengths[1] - 0.21 * H).abs() < 0.01, "thigh {}", lengths[1]);
        // The hips are closer than 30% under the table: they stop at the limit.
        assert!(
            (lengths[2] - 0.17 * H * 0.7).abs() < 1e-9,
            "hips {}",
            lengths[2]
        );
    }

    #[test]
    fn pictures_taken_close_from_above_do_not_set_the_lengths() {
        // Sixty pictures where the legs look a quarter shorter, as a phone held close and pointed
        // down shows them, then forty from far away.
        let close = |mut frame: Points| {
            let hips = frame[p::MID_HIP].y;
            for point in &mut frame {
                if point.score > 0.0 && point.y > hips {
                    point.y = hips + (point.y - hips) * 0.75;
                }
            }
            frame
        };
        let frames: Vec<Points> = (0..100)
            .map(|t| {
                if t < 60 {
                    close(standing(0.0))
                } else {
                    standing(0.0)
                }
            })
            .collect();
        let bones = [(p::MID_HIP, p::NECK, 0.288 * H)];
        let lengths = measure_bone_lengths(&frames, H, &bones);
        assert!(upright(&frames[0]) && !measurable(&frames[0]));
        assert!(measurable(&frames[99]));
        assert!((lengths[0] - 0.35 * H).abs() < 0.01, "spine {}", lengths[0]);
    }

    #[test]
    fn a_short_video_keeps_the_table_lengths() {
        let frames: Vec<Points> = (0..5).map(|_| standing(0.0)).collect();
        let bones = [(p::LEFT_HIP, p::LEFT_KNEE, 0.245 * H)];
        assert_eq!(measure_bone_lengths(&frames, H, &bones), vec![0.245 * H]);
    }
}
