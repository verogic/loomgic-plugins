use crate::shared::geometry::Vec3;
use crate::shared::smoothing::OneEuro;

use super::points_model::{point as p, POINTS};
use super::pose_motion_algorithm::HandShape;

/// The widest a hand may point away from its forearm, in degrees: past this the hand model read
/// something else (the other hand, a sleeve) and the read is left out.
const WIDEST_BEND: f64 = 100.0;
/// The longest gap, in milliseconds, that a hand missed in some pictures is drawn across.
const LONGEST_GAP_MS: u64 = 400;

/// Cleans the hands read in each picture so that the fingers and the wrist move as a hand does.
///
/// A read whose hand points more than 100° away from its forearm is left out, since a wrist does
/// not bend that far. A hand missed for up to 0.4 s is drawn between the pictures around it, so
/// that the fingers do not drop to rest for one picture. Each landmark is then smoothed with the
/// One Euro filter, run forwards and backwards over each stretch where the hand is known.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown.
/// - `points`: the 3D points of each picture in the camera frame (x right, y down, z away), for
///   the forearms.
/// - `hands`: the left and the right hand of each picture, in the same frame.
///
/// # Returns
///
/// The cleaned hands, one entry per picture.
pub fn clean_hands(
    times_ms: &[u64],
    points: &[[Option<Vec3>; POINTS]],
    hands: &[[Option<HandShape>; 2]],
) -> Vec<[Option<HandShape>; 2]> {
    let mut out: Vec<[Option<HandShape>; 2]> = hands.to_vec();
    for (side, (elbow, wrist)) in [
        (p::LEFT_ELBOW, p::LEFT_WRIST),
        (p::RIGHT_ELBOW, p::RIGHT_WRIST),
    ]
    .into_iter()
    .enumerate()
    {
        let mut track: Vec<Option<HandShape>> = hands
            .iter()
            .zip(points)
            .map(|(both, at)| {
                let hand = both[side]?;
                let fore = at[wrist]? - at[elbow]?;
                (angle(hand[9] - hand[0], fore) <= WIDEST_BEND).then_some(hand)
            })
            .collect();
        fill_short_gaps(times_ms, &mut track);
        smooth(times_ms, &mut track);
        for (frame, hand) in out.iter_mut().zip(track) {
            frame[side] = hand;
        }
    }
    out
}

/// The angle between two directions in degrees; 0 when one has no length.
fn angle(a: Vec3, b: Vec3) -> f64 {
    match (a.normalized(), b.normalized()) {
        (Some(a), Some(b)) => a.dot(b).clamp(-1.0, 1.0).acos().to_degrees(),
        _ => 0.0,
    }
}

/// Draws each landmark between the hands around a gap of up to [`LONGEST_GAP_MS`].
fn fill_short_gaps(times_ms: &[u64], track: &mut [Option<HandShape>]) {
    let known: Vec<usize> = (0..track.len()).filter(|&t| track[t].is_some()).collect();
    for pair in known.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if b - a < 2 || times_ms[b] - times_ms[a] > LONGEST_GAP_MS {
            continue;
        }
        let (Some(from), Some(to)) = (track[a], track[b]) else {
            continue;
        };
        for t in a + 1..b {
            let share = (times_ms[t] - times_ms[a]) as f64 / (times_ms[b] - times_ms[a]) as f64;
            track[t] = Some(std::array::from_fn(|i| from[i].lerp(to[i], share)));
        }
    }
}

/// Smooths each coordinate of each landmark over every stretch where the hand is known.
fn smooth(times_ms: &[u64], track: &mut [Option<HandShape>]) {
    let filter = OneEuro {
        min_cutoff: 4.0,
        beta: 2.0,
        d_cutoff: 1.0,
    };
    let mut start = 0;
    while start < track.len() {
        if track[start].is_none() {
            start += 1;
            continue;
        }
        let end = (start..track.len())
            .find(|&t| track[t].is_none())
            .unwrap_or(track.len());
        let times: Vec<f64> = times_ms[start..end]
            .iter()
            .map(|&t| t as f64 / 1000.0)
            .collect();
        let stretch: Vec<HandShape> = track[start..end].iter().flatten().copied().collect();
        for landmark in 0..21 {
            let axis = |get: fn(Vec3) -> f64| -> Vec<f64> {
                let values: Vec<f64> = stretch.iter().map(|hand| get(hand[landmark])).collect();
                filter.filter_both_ways(&values, &times)
            };
            let (xs, ys, zs) = (axis(|v| v.x), axis(|v| v.y), axis(|v| v.z));
            for (k, hand) in track[start..end].iter_mut().enumerate() {
                if let Some(hand) = hand {
                    hand[landmark] = Vec3::new(xs[k], ys[k], zs[k]);
                }
            }
        }
        start = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An open hand pointing along `dir` from the origin.
    fn hand(dir: Vec3) -> HandShape {
        std::array::from_fn(|i| dir * (i as f64 * 0.01))
    }

    fn arm(fore: Vec3) -> [Option<Vec3>; POINTS] {
        let mut at = [None; POINTS];
        at[p::LEFT_ELBOW] = Some(Vec3::new(0.0, 0.0, 0.0));
        at[p::LEFT_WRIST] = Some(fore);
        at
    }

    #[test]
    fn a_hand_against_its_forearm_is_left_out_and_short_gaps_are_filled() {
        let down = Vec3::new(0.0, 1.0, 0.0);
        let times: Vec<u64> = (0..10).map(|t| t * 33).collect();
        let points: Vec<_> = (0..10).map(|_| arm(down * 0.25)).collect();
        let mut hands: Vec<[Option<HandShape>; 2]> =
            (0..10).map(|_| [Some(hand(down)), None]).collect();
        // A read pointing back up the forearm, and a hand missed for two pictures.
        hands[3][0] = Some(hand(down * -1.0));
        hands[6][0] = None;
        hands[7][0] = None;
        let clean = clean_hands(&times, &points, &hands);
        for frame in &clean {
            let h = frame[0].expect("every picture has the hand");
            assert!(angle(h[9] - h[0], down) < 1.0);
            assert!(frame[1].is_none());
        }
    }

    #[test]
    fn a_long_gap_stays_empty() {
        let down = Vec3::new(0.0, 1.0, 0.0);
        let times: Vec<u64> = (0..30).map(|t| t * 33).collect();
        let points: Vec<_> = (0..30).map(|_| arm(down * 0.25)).collect();
        let hands: Vec<[Option<HandShape>; 2]> = (0..30)
            .map(|t| [(!(5..25).contains(&t)).then(|| hand(down)), None])
            .collect();
        let clean = clean_hands(&times, &points, &hands);
        assert!(clean[15][0].is_none());
        assert!(clean[4][0].is_some() && clean[25][0].is_some());
    }
}
