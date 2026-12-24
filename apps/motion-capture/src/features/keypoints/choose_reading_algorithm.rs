use crate::features::skeleton::{point as p, Point2, Points, POINTS};

use super::clean_track_algorithm::person_size;

/// Two readings of a keypoint nearer to each other than this (in heights of the person) say the
/// same.
const NEAR: f64 = 0.035;
/// What a move from one picture to the next costs, for each height of the person, and the move
/// after which it costs no more: a strike moves far, and a hand that is lost can come back
/// anywhere.
const MOVE: f64 = 6.0;
const FARTHEST: f64 = 0.25;
/// What a keypoint costs that the network is not sure of, and one that no other reading confirms.
const UNSURE: f64 = 1.0;
const ALONE: f64 = 0.5;
/// What a reading costs that has the same joint of the left and of the right limb on one spot, and
/// how far apart (in heights of the person) the two are when it costs nothing. Where two limbs
/// cross, a reading often gives the place of the limb in front to both.
const ONE_SPOT: f64 = 0.5;
const SPOT: f64 = 0.08;
/// The joints of a left limb with the same joints of the right one.
const PAIRS: [(usize, usize); 4] = [
    (p::LEFT_ELBOW, p::RIGHT_ELBOW),
    (p::LEFT_WRIST, p::RIGHT_WRIST),
    (p::LEFT_KNEE, p::RIGHT_KNEE),
    (p::LEFT_ANKLE, p::RIGHT_ANKLE),
];
/// The time between two pictures for which [`MOVE`] holds; a longer step costs less.
const STEP_MS: f64 = 1000.0 / 30.0;
/// The readings from this one on are closer crops, in which the network gives lower scores for
/// the same keypoint: they count this much more.
const FIRST_CLOSE: usize = 2;
const CLOSE_SCORE: f64 = 1.35;

/// Takes one place for each keypoint of each picture out of several readings. Where the readings
/// drift apart, their mean is a place where no reading saw the keypoint. So one of them is chosen,
/// for the whole video at once (Viterbi): a sure one, which others confirm, which does not jump
/// away from the pictures before and after, and which does not have the left and the right limb on
/// one spot where another reading tells them apart. The place is then the mean of the readings that
/// say the same as the chosen one.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown.
/// - `readings`: the readings of each picture, in the same order in each: the whole body first
///   (plain, mirrored), then the closer crops. A picture without the person has none.
///
/// # Returns
///
/// The keypoints of each picture. The score is lower where the other readings disagree, and 0 in
/// a picture without readings.
pub fn choose_reading(times_ms: &[u64], readings: &[Vec<Points>]) -> Vec<Points> {
    let mut out = vec![[Point2::default(); POINTS]; readings.len()];
    let first: Vec<Points> = readings
        .iter()
        .filter_map(|ways| ways.first().copied())
        .collect();
    let size = person_size(&first).max(1.0);
    // The pictures with the person: the way goes from one to the next, over the gaps.
    let known: Vec<usize> = (0..readings.len())
        .filter(|&t| !readings[t].is_empty())
        .collect();
    for joint in 0..POINTS {
        let ways: Vec<Vec<Point2>> = known
            .iter()
            .map(|&t| {
                let points = readings[t].iter().enumerate();
                points.map(|(way, r)| weighed(r[joint], way)).collect()
            })
            .collect();
        let other = PAIRS.iter().find_map(|&(left, right)| match joint {
            _ if joint == left => Some(right),
            _ if joint == right => Some(left),
            _ => None,
        });
        let mut costs: Vec<f64> = Vec::new();
        let mut from: Vec<Vec<usize>> = Vec::with_capacity(ways.len());
        for (i, points) in ways.iter().enumerate() {
            let mut now = Vec::with_capacity(points.len());
            let mut back = Vec::with_capacity(points.len());
            for (way, point) in points.iter().enumerate() {
                let one_spot = other.map_or(0.0, |other| {
                    let gap = apart(point, &readings[known[i]][way][other]) / size;
                    (1.0 - gap / SPOT).max(0.0)
                });
                let own = UNSURE * (1.0 - point.score)
                    + ALONE * (1.0 - support(point, points, size))
                    + ONE_SPOT * one_spot;
                let (before, cost) = match i.checked_sub(1) {
                    None => (0, 0.0),
                    Some(last) => {
                        let step = (times_ms[known[i]] - times_ms[known[last]]) as f64;
                        let slack = (STEP_MS / step.max(1.0)).min(1.0);
                        let moved = |a: &Point2| (apart(a, point) / size).min(FARTHEST);
                        ways[last]
                            .iter()
                            .zip(&costs)
                            .map(|(a, cost)| cost + MOVE * moved(a) * slack)
                            .enumerate()
                            .min_by(|a, b| a.1.total_cmp(&b.1))
                            .unwrap_or((0, 0.0))
                    }
                };
                now.push(own + cost);
                back.push(before);
            }
            costs = now;
            from.push(back);
        }
        let mut chosen = (0..costs.len())
            .min_by(|&a, &b| costs[a].total_cmp(&costs[b]))
            .unwrap_or(0);
        for i in (0..ways.len()).rev() {
            out[known[i]][joint] = middle_near(&ways[i][chosen], &ways[i], size);
            chosen = from[i][chosen];
        }
    }
    out
}

/// The keypoint with the score it counts with: more in a closer crop, never above 1.
fn weighed(point: Point2, way: usize) -> Point2 {
    let more = if way < FIRST_CLOSE { 1.0 } else { CLOSE_SCORE };
    Point2 {
        score: (point.score * more).clamp(0.0, 1.0),
        ..point
    }
}

fn apart(a: &Point2, b: &Point2) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The share of the scores of all readings that says the same as `point`, itself counted.
fn support(point: &Point2, points: &[Point2], size: f64) -> f64 {
    let all: f64 = points.iter().map(|p| p.score).sum();
    let near = points.iter().filter(|p| apart(p, point) < NEAR * size);
    near.map(|p| p.score).sum::<f64>() / all.max(1e-6)
}

/// The mean of the readings that say the same as `point`, weighed by their scores.
fn middle_near(point: &Point2, points: &[Point2], size: f64) -> Point2 {
    let near = points.iter().filter(|p| apart(p, point) < NEAR * size);
    let (mut x, mut y, mut score, mut total) = (0.0, 0.0, 0.0, 0.0);
    for p in near {
        x += p.x * p.score;
        y += p.y * p.score;
        score += p.score * p.score;
        total += p.score;
    }
    if total < 1e-6 {
        return Point2 {
            score: 0.0,
            ..*point
        };
    }
    Point2 {
        x: x / total,
        y: y / total,
        score: score / total * (0.6 + 0.4 * support(point, points, size)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body 300 pixels high whose right wrist is at `(x, y)`.
    fn body(x: f64, y: f64, score: f64) -> Points {
        let mut points = [Point2::default(); POINTS];
        let at = |x, y, score| Point2 { x, y, score };
        points[p::NECK] = at(100.0, 100.0, 0.9);
        points[p::MID_HIP] = at(100.0, 200.0, 0.9);
        points[p::RIGHT_WRIST] = at(x, y, score);
        points
    }

    fn times(count: usize) -> Vec<u64> {
        (0..count).map(|t| t as u64 * 33).collect()
    }

    #[test]
    fn readings_that_agree_are_averaged() {
        let readings = vec![vec![body(100.0, 50.0, 0.8), body(104.0, 50.0, 0.8)]; 5];
        let wrist = choose_reading(&times(5), &readings)[2][p::RIGHT_WRIST];
        assert!((wrist.x - 102.0).abs() < 1e-9, "{}", wrist.x);
        assert!((wrist.score - 0.8).abs() < 1e-9, "{}", wrist.score);
    }

    #[test]
    fn where_readings_drift_apart_the_one_that_fits_the_video_is_taken_not_their_mean() {
        // The hand is up at the head; in picture 2 the plain reading puts it on the belly.
        let mut readings = vec![vec![body(100.0, 50.0, 0.7), body(100.0, 50.0, 0.7)]; 5];
        readings[2][0] = body(100.0, 180.0, 0.7);
        let points = choose_reading(&times(5), &readings);
        assert_eq!(points[2][p::RIGHT_WRIST].y, 50.0);
        assert!(points[2][p::RIGHT_WRIST].score < points[1][p::RIGHT_WRIST].score);
    }

    #[test]
    fn a_fast_strike_that_the_readings_confirm_is_kept() {
        let mut readings = vec![vec![body(100.0, 180.0, 0.4), body(100.0, 180.0, 0.4)]; 6];
        for ways in &mut readings[3..] {
            *ways = vec![
                body(100.0, 50.0, 0.8),
                body(100.0, 180.0, 0.3),
                body(100.0, 50.0, 0.6),
            ];
        }
        let points = choose_reading(&times(6), &readings);
        assert_eq!(points[2][p::RIGHT_WRIST].y, 180.0);
        assert_eq!(points[3][p::RIGHT_WRIST].y, 50.0);
    }

    #[test]
    fn a_picture_without_the_person_stays_unseen() {
        let mut readings = vec![vec![body(100.0, 50.0, 0.8)]; 4];
        readings[1].clear();
        let points = choose_reading(&times(4), &readings);
        assert_eq!(points[1][p::RIGHT_WRIST].score, 0.0);
        assert_eq!(points[2][p::RIGHT_WRIST].y, 50.0);
        assert!(choose_reading(&[], &[]).is_empty());
    }

    #[test]
    fn a_reading_with_both_wrists_on_one_spot_gives_way_to_one_that_tells_them_apart() {
        // The left wrist is at (60, 50) in every reading. The closer crops put the right one there
        // too, with a better score.
        let way = |x: f64, score: f64| {
            let mut body = body(x, 50.0, score);
            body[p::LEFT_WRIST] = Point2 {
                x: 60.0,
                y: 50.0,
                score: 0.9,
            };
            body
        };
        let ways = vec![way(20.0, 0.6), way(21.0, 0.6), way(62.0, 0.5), way(62.0, 0.5)];
        let points = choose_reading(&times(5), &vec![ways; 5]);
        assert!((points[2][p::RIGHT_WRIST].x - 20.5).abs() < 0.1);
        // Hands that touch are on one spot in every reading, and stay there.
        let points = choose_reading(&times(5), &vec![vec![way(62.0, 0.6); 4]; 5]);
        assert!((points[2][p::RIGHT_WRIST].x - 62.0).abs() < 1e-9);
    }
}
