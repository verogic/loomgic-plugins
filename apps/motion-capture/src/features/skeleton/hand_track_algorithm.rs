use crate::shared::geometry::{Quat, Vec3};
use crate::shared::smoothing::OneEuro;

use super::points_model::{point as p, POINTS};
use super::pose_motion_algorithm::HandShape;

/// The widest a hand may point away from its forearm, in degrees: past this the hand model read
/// something else (the other hand, a sleeve) and the read is left out.
const WIDEST_BEND: f64 = 100.0;
/// The longest gap, in milliseconds, that a hand missed in some pictures is drawn across.
const LONGEST_GAP_MS: u64 = 400;

/// The spread, in milliseconds, of the weights that steady a hand joint's turn over time.
const STEADY_MS: f64 = 200.0;

/// How far, in milliseconds, a read of the hand looks for other reads that agree with it.
const AGREE_MS: u64 = 500;
/// The widest angle, in radians, between two turns that agree (60°).
const AGREE: f64 = std::f64::consts::FRAC_PI_3;

/// The reads of a hand that the reads around them confirm.
///
/// The hand model sometimes takes the palm for the back of the hand, which turns the hand by
/// about half a turn for a picture or two. A read is kept when at least half of the reads
/// within 0.5 s of it (itself with them) turn the hand within 60° of it.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown.
/// - `known`: whether the hand was read in each picture.
/// - `turns`: the turn of the hand against its forearm in each picture.
///
/// # Returns
///
/// Whether each picture has a read that the others confirm.
pub fn confirmed_reads(times_ms: &[u64], known: &[bool], turns: &[Quat]) -> Vec<bool> {
    let reads: Vec<usize> = (0..turns.len()).filter(|&t| known[t]).collect();
    let mut kept = vec![false; turns.len()];
    for &t in &reads {
        let (mut near, mut agree) = (0, 0);
        for &other in &reads {
            if times_ms[other].abs_diff(times_ms[t]) > AGREE_MS {
                continue;
            }
            near += 1;
            let between = turns[t].conjugate() * turns[other];
            if 2.0 * between.w.abs().min(1.0).acos() <= AGREE {
                agree += 1;
            }
        }
        kept[t] = 2 * agree >= near;
    }
    kept
}

/// Steadies the turn of one hand joint against its parent over a whole video.
///
/// The hand model reads a hand in some pictures only, and each read is unsure by a few degrees.
/// A joint keeps its turn against its parent between two reads: the pictures between them go
/// along the shortest arc from one to the other, and the pictures before the first read and
/// after the last one hold that read. Each picture then takes the mean of the turns around it,
/// with weights that fall off with a spread of 0.1 s. A hand thus moves with its forearm and
/// never jumps to the forearm's line when it is missed.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown.
/// - `known`: whether the hand was read in each picture.
/// - `turns`: the turn of the joint against its parent in each picture, changed in place.
///   Nothing changes when the hand was never read.
pub fn steady_turns(times_ms: &[u64], known: &[bool], turns: &mut [Quat]) {
    let reads: Vec<usize> = (0..turns.len()).filter(|&t| known[t]).collect();
    let (Some(&first), Some(&last)) = (reads.first(), reads.last()) else {
        return;
    };
    for t in 0..first {
        turns[t] = turns[first];
    }
    for t in last + 1..turns.len() {
        turns[t] = turns[last];
    }
    for pair in reads.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        for t in a + 1..b {
            let share = (times_ms[t] - times_ms[a]) as f64 / (times_ms[b] - times_ms[a]) as f64;
            turns[t] = turns[a].slerp(turns[b], share);
        }
    }
    let filled = turns.to_vec();
    let mut from = 0;
    for (t, turn) in turns.iter_mut().enumerate() {
        let now = times_ms[t] as f64;
        while now - times_ms[from] as f64 > 3.0 * STEADY_MS {
            from += 1;
        }
        let centre = filled[t];
        let mut sum = Quat {
            w: 0.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        for (other, &at) in filled.iter().zip(times_ms).skip(from) {
            let apart = (at as f64 - now) / STEADY_MS;
            if apart > 3.0 {
                break;
            }
            // A turn and its negative are the same turn: take the one on the centre's side.
            let dot =
                centre.w * other.w + centre.x * other.x + centre.y * other.y + centre.z * other.z;
            let weight = (-0.5 * apart * apart).exp() * dot.signum();
            sum = Quat {
                w: sum.w + other.w * weight,
                x: sum.x + other.x * weight,
                y: sum.y + other.y * weight,
                z: sum.z + other.z * weight,
            };
        }
        *turn = sum.normalized();
    }
}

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
    fn a_joint_keeps_its_turn_while_the_hand_is_missed() {
        let times: Vec<u64> = (0..60).map(|t| t * 33).collect();
        let bent = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), 0.5);
        // Read in the pictures 10 to 14 and 40 to 44 only; the others fell to rest.
        let known: Vec<bool> = (0..60)
            .map(|t| (10..15).contains(&t) || (40..45).contains(&t))
            .collect();
        let mut turns: Vec<Quat> = known
            .iter()
            .map(|&k| if k { bent } else { Quat::IDENTITY })
            .collect();
        steady_turns(&times, &known, &mut turns);
        for turn in &turns {
            assert!((turn.angle_axis().0 - 0.5).abs() < 1e-9, "{turn:?}");
        }
    }

    #[test]
    fn a_read_that_is_off_for_one_picture_moves_the_joint_little() {
        let times: Vec<u64> = (0..60).map(|t| t * 33).collect();
        let known = vec![true; 60];
        let mut turns = vec![Quat::IDENTITY; 60];
        turns[30] = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), 0.6);
        steady_turns(&times, &known, &mut turns);
        let most = turns.iter().map(|q| q.angle_axis().0).fold(0.0, f64::max);
        assert!(most < 0.1, "{most}");
    }

    #[test]
    fn a_read_that_flips_the_hand_for_two_pictures_is_not_confirmed() {
        let times: Vec<u64> = (0..20).map(|t| t * 33).collect();
        let flipped = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), 3.0);
        let mut turns = vec![Quat::IDENTITY; 20];
        turns[8] = flipped;
        turns[9] = flipped;
        let mut known = vec![true; 20];
        known[3] = false;
        let kept = confirmed_reads(&times, &known, &turns);
        for (t, &k) in kept.iter().enumerate() {
            assert_eq!(k, known[t] && t != 8 && t != 9, "picture {t}");
        }
    }

    #[test]
    fn a_hand_never_read_is_left_alone() {
        let times: Vec<u64> = (0..5).map(|t| t * 33).collect();
        let turn = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), 0.3);
        let mut turns = vec![turn; 5];
        steady_turns(&times, &[false; 5], &mut turns);
        assert_eq!(turns, vec![turn; 5]);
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
