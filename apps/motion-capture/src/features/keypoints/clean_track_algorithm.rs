use crate::features::skeleton::{point as p, Point2, Points, POINTS, SEEN};
use crate::shared::smoothing::OneEuro;

/// A keypoint missing for longer than this is held, not drawn between the pictures around it.
const LONGEST_GAP_MS: f64 = 1000.0;
/// A filled keypoint gets this score, so that the 3D step trusts it less.
const FILLED_SCORE: f64 = 0.25;

/// The keypoints of a track picture by picture, in the Halpe order: the points of a 17-keypoint
/// model are copied and the neck, the head top and the middle of the hips are made from them.
///
/// # Parameters
///
/// - `keypoints`: the keypoints the model gave (17 or 26), each `(x, y, score)`.
///
/// # Returns
///
/// The 26 points; the feet stay unseen (score 0) for a 17-keypoint model.
pub fn to_halpe(keypoints: &[(f64, f64, f64)]) -> Points {
    let mut points = [Point2::default(); POINTS];
    for (at, &(x, y, score)) in keypoints.iter().take(POINTS).enumerate() {
        points[at] = Point2 { x, y, score };
    }
    if keypoints.len() < POINTS {
        let seen = points;
        let middle = |a: usize, b: usize| {
            let (pa, pb) = (seen[a], seen[b]);
            Point2 {
                x: (pa.x + pb.x) / 2.0,
                y: (pa.y + pb.y) / 2.0,
                score: pa.score.min(pb.score),
            }
        };
        points[p::NECK] = middle(p::LEFT_SHOULDER, p::RIGHT_SHOULDER);
        points[p::MID_HIP] = middle(p::LEFT_HIP, p::RIGHT_HIP);
        // The head top: above the middle of the ears, as far as the ears are above the shoulders'
        // middle again, when the ears are seen.
        let ears = middle(p::LEFT_EAR, p::RIGHT_EAR);
        let neck = points[p::NECK];
        points[p::HEAD_TOP] = Point2 {
            x: ears.x + (ears.x - neck.x) * 0.6,
            y: ears.y + (ears.y - neck.y) * 0.6,
            score: ears.score.min(neck.score) * 0.8,
        };
    }
    points
}

/// Cleans the keypoints of one track: a point missing (or unsure) for up to a second is drawn
/// between the pictures around it, a longer gap holds the nearest value, and every coordinate is
/// smoothed with the One Euro filter scaled to the size of the person, run forwards and backwards
/// so that a fast move does not lag.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown.
/// - `frames`: the keypoints of each picture; a point with a score under [`SEEN`] counts as
///   missing.
///
/// # Returns
///
/// The cleaned keypoints. A point never seen in the whole track stays at score 0.
pub fn clean_track(times_ms: &[u64], frames: &[Points]) -> Vec<Points> {
    let times: Vec<f64> = times_ms.iter().map(|&t| t as f64 / 1000.0).collect();
    let size = person_size(frames);
    let filter = OneEuro {
        min_cutoff: 2.0,
        // A strike is over in three or four pictures: the filter opens within one of them.
        beta: 4.0 / size.max(1.0),
        d_cutoff: 6.0,
    };
    let mut out = frames.to_vec();
    for joint in 0..POINTS {
        let known: Vec<usize> = (0..frames.len())
            .filter(|&t| frames[t][joint].score >= SEEN)
            .collect();
        if known.is_empty() {
            for frame in &mut out {
                frame[joint].score = 0.0;
            }
            continue;
        }
        let mut xs = vec![0.0; frames.len()];
        let mut ys = vec![0.0; frames.len()];
        let mut scores = vec![0.0; frames.len()];
        for t in 0..frames.len() {
            let after = known.partition_point(|&k| k < t);
            let point = frames[t][joint];
            if point.score >= SEEN {
                (xs[t], ys[t], scores[t]) = (point.x, point.y, point.score);
                continue;
            }
            let before = after.checked_sub(1).map(|i| known[i]);
            let next = known.get(after).copied();
            let (x, y, score) = match (before, next) {
                (Some(a), Some(b)) if (times[b] - times[a]) * 1000.0 <= LONGEST_GAP_MS => {
                    let share = (times[t] - times[a]) / (times[b] - times[a]).max(1e-6);
                    let (pa, pb) = (frames[a][joint], frames[b][joint]);
                    (
                        pa.x + (pb.x - pa.x) * share,
                        pa.y + (pb.y - pa.y) * share,
                        FILLED_SCORE,
                    )
                }
                (Some(a), _) => (frames[a][joint].x, frames[a][joint].y, 0.1),
                (None, Some(b)) => (frames[b][joint].x, frames[b][joint].y, 0.1),
                (None, None) => (point.x, point.y, 0.0),
            };
            (xs[t], ys[t], scores[t]) = (x, y, score);
        }
        let xs = filter.filter_both_ways(&xs, &times);
        let ys = filter.filter_both_ways(&ys, &times);
        for t in 0..frames.len() {
            out[t][joint] = Point2 {
                x: xs[t],
                y: ys[t],
                score: scores[t],
            };
        }
    }
    out
}

/// The typical height of the person in pixels: the median distance from the neck to the middle
/// of the hips, times three.
pub(super) fn person_size(frames: &[Points]) -> f64 {
    let mut lengths: Vec<f64> = frames
        .iter()
        .filter(|f| f[p::NECK].score >= SEEN && f[p::MID_HIP].score >= SEEN)
        .map(|f| {
            ((f[p::NECK].x - f[p::MID_HIP].x).powi(2) + (f[p::NECK].y - f[p::MID_HIP].y).powi(2))
                .sqrt()
        })
        .collect();
    if lengths.is_empty() {
        return 100.0;
    }
    lengths.sort_by(f64::total_cmp);
    lengths[lengths.len() / 2] * 3.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_gap_is_drawn_in_a_long_one_is_held_and_jitter_is_smoothed() {
        let times: Vec<u64> = (0..40).map(|t| t * 100).collect();
        let frames: Vec<Points> = (0..40)
            .map(|t| {
                let mut points = [Point2::default(); POINTS];
                let jitter = if t % 2 == 0 { 2.0 } else { -2.0 };
                points[p::NECK] = Point2 {
                    x: 100.0,
                    y: 100.0,
                    score: 0.9,
                };
                points[p::MID_HIP] = Point2 {
                    x: 100.0,
                    y: 200.0,
                    score: 0.9,
                };
                let seen = !(5..8).contains(&t) && t < 25;
                points[p::NOSE] = Point2 {
                    x: 100.0 + t as f64 * 2.0 + jitter,
                    y: 80.0,
                    score: if seen { 0.9 } else { 0.0 },
                };
                points
            })
            .collect();
        let clean = clean_track(&times, &frames);
        assert_eq!(clean[6][p::NOSE].score, FILLED_SCORE);
        assert!(
            (clean[6][p::NOSE].x - 112.0).abs() < 4.0,
            "{}",
            clean[6][p::NOSE].x
        );
        assert_eq!(clean[30][p::NOSE].score, 0.1);
        let wobble = (clean[21][p::NOSE].x - clean[20][p::NOSE].x).abs();
        assert!(wobble < 4.0, "{wobble}");
        assert_eq!(clean[0][p::LEFT_HEEL].score, 0.0);
    }

    #[test]
    fn a_17_point_body_gets_a_neck_and_a_middle_of_the_hips() {
        let mut keypoints = vec![(0.0, 0.0, 0.9); 17];
        keypoints[p::LEFT_SHOULDER] = (120.0, 100.0, 0.9);
        keypoints[p::RIGHT_SHOULDER] = (80.0, 100.0, 0.9);
        let points = to_halpe(&keypoints);
        assert_eq!(points[p::NECK].x, 100.0);
        assert_eq!(points[p::LEFT_HEEL].score, 0.0);
    }
}
