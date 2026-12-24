use crate::features::hand_state::finger_reach;
use crate::shared::geometry::{Quat, Vec3};

use super::read_hand_use_case::{HandRead, HandSeen};

/// What a read costs that the model is not sure of, that it takes for the other hand, whose wrist
/// is away from the arm's, and that the other reads of the same picture do not confirm.
const UNSURE: f64 = 2.0;
const OTHER_HAND: f64 = 1.5;
const AWAY: f64 = 1.5;
const ALONE: f64 = 1.0;
/// How far the wrist of the hand can be from the arm's at no cost, in lengths of the forearm, and
/// over how much more the cost grows to [`AWAY`].
const AT_WRIST: f64 = 0.15;
const AWAY_RAMP: f64 = 0.4;
/// What a read costs with fingers longer than a hand has: the model takes a forearm that passes
/// behind a fist for its fingers. The fingertips of a flat hand reach 1.9 times as far as the
/// knuckles; the cost grows from there over the ramp.
const TOO_LONG: f64 = 2.0;
const FLAT: f64 = 1.9;
const TOO_LONG_RAMP: f64 = 0.2;
/// Two reads that turn the hand less than this from each other say the same, in degrees.
const SAME: f64 = 35.0;
/// What it costs to turn the hand by this many degrees between two reads, and the most it costs.
const TURN: f64 = 30.0;
const MOST_TURN: f64 = 3.0;
/// The time between two reads for which [`TURN`] holds, in milliseconds. After a longer one the
/// hand can have turned farther.
const STEP_MS: f64 = 1000.0 / 15.0;
/// What a picture costs in which no read is taken.
const NOT_SEEN: f64 = 3.0;
/// The ways kept from one picture to the next, the cheapest ones.
const KEPT: usize = 30;

/// One way through the pictures up to now.
#[derive(Debug, Clone, Copy)]
struct Way {
    /// The last read taken: its picture and its place among the reads there.
    last: Option<(usize, usize)>,
    cost: f64,
    /// The way it goes on from, among those of the picture before.
    from: usize,
}

/// Takes one read of a hand in each picture, or none, for the whole video at once.
///
/// In one picture the back of a hand and its palm look alike, and near the other hand the model
/// reads the wrong one. A hand does not turn over and back between two pictures. So the cheapest
/// way through all the reads is taken (Viterbi): reads that the model is sure of, of the right
/// hand, at the wrist, which the other reads of the picture confirm, and which turn the hand little
/// from the last read taken. Where every read is worse than none, the hand counts as not seen,
/// and the way remembers how it was before.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown, rising.
/// - `reads`: the reads of the hand in each picture; none where the arm was not seen.
/// - `right`: whether it is the right hand.
///
/// # Returns
///
/// The hand of each picture.
pub fn choose_hand(
    times_ms: &[u64],
    reads: Vec<Vec<HandRead>>,
    right: bool,
) -> Vec<Option<HandSeen>> {
    let turns: Vec<Vec<Quat>> = reads
        .iter()
        .map(|reads| reads.iter().map(|r| palm_turn(&r.hand.shape)).collect())
        .collect();
    let start = [Way {
        last: None,
        cost: 0.0,
        from: 0,
    }];
    let mut steps: Vec<Vec<Way>> = Vec::with_capacity(reads.len());
    for (t, here) in reads.iter().enumerate() {
        let before = steps.last().map_or(&start[..], |ways| &ways[..]);
        let mut now: Vec<Way> = Vec::with_capacity(here.len() + before.len());
        for (k, read) in here.iter().enumerate() {
            let turn_cost = |(s, j): (usize, usize)| {
                let steps = (times_ms[t] - times_ms[s]) as f64 / STEP_MS;
                let turned = degrees(turns[s][j], turns[t][k]) / TURN;
                turned.min(MOST_TURN) / steps.max(1.0).sqrt()
            };
            let (from, cost) = before
                .iter()
                .map(|way| way.cost + way.last.map_or(0.0, turn_cost))
                .enumerate()
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or((0, 0.0));
            let own = own_cost(read, right) + ALONE * (1.0 - support(k, here, &turns[t]));
            now.push(Way {
                last: Some((t, k)),
                cost: own + cost,
                from,
            });
        }
        now.extend(before.iter().enumerate().map(|(from, way)| Way {
            last: way.last,
            cost: way.cost + NOT_SEEN,
            from,
        }));
        now.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        now.truncate(KEPT);
        steps.push(now);
    }
    // The ways are sorted: the first one is the cheapest.
    let mut at = 0;
    let mut taken = vec![None; reads.len()];
    for (t, ways) in steps.iter().enumerate().rev() {
        let way = ways[at];
        taken[t] = way.last.filter(|&(s, _)| s == t).map(|(_, k)| k);
        at = way.from;
    }
    reads
        .into_iter()
        .zip(taken)
        .map(|(mut reads, taken)| taken.map(|k| reads.swap_remove(k).hand))
        .collect()
}

/// The hand of every picture, from the pictures in which it was read: between two reads their mean
/// by time, and next to a picture in which it was not seen, the read on the other side.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown, rising.
/// - `read_ms`: when each picture with reads is shown, a part of `times_ms`.
/// - `hands`: the hand of each picture with reads.
///
/// # Returns
///
/// The hand of each picture of `times_ms`.
pub fn fill_between(
    times_ms: &[u64],
    read_ms: &[u64],
    hands: &[Option<HandSeen>],
) -> Vec<Option<HandSeen>> {
    let between = |time: &u64| {
        let after = match read_ms.binary_search(time) {
            Ok(at) => return hands[at].clone(),
            Err(after) => after,
        };
        let a = after.checked_sub(1).and_then(|at| hands[at].as_ref());
        let b = hands.get(after).and_then(Option::as_ref);
        match (a, b) {
            (Some(a), Some(b)) => {
                let (from, to) = (read_ms[after - 1], read_ms[after]);
                Some(mean(a, b, (time - from) as f64 / (to - from) as f64))
            }
            (one, other) => one.or(other).cloned(),
        }
    };
    times_ms.iter().map(between).collect()
}

fn mean(a: &HandSeen, b: &HandSeen, share: f64) -> HandSeen {
    let part = |from: f64, to: f64| from + (to - from) * share;
    HandSeen {
        shape: std::array::from_fn(|k| a.shape[k].lerp(b.shape[k], share)),
        picture: std::array::from_fn(|k| {
            let (from, to) = (a.picture[k], b.picture[k]);
            (part(from.0, to.0), part(from.1, to.1))
        }),
        score: part(a.score, b.score),
    }
}

/// What a read costs by itself.
fn own_cost(read: &HandRead, right: bool) -> f64 {
    let this_hand = if right { read.right } else { 1.0 - read.right };
    UNSURE * (1.0 - read.hand.score)
        + OTHER_HAND * (1.0 - this_hand)
        + AWAY * ((read.off - AT_WRIST) / AWAY_RAMP).clamp(0.0, 1.0)
        + finger_reach(&read.hand.shape).map_or(0.0, |reach| {
            TOO_LONG * ((reach - FLAT) / TOO_LONG_RAMP).clamp(0.0, 1.0)
        })
}

/// The share of the scores of all reads of a picture that turn the hand as read `k` does, itself
/// counted.
fn support(k: usize, reads: &[HandRead], turns: &[Quat]) -> f64 {
    let all: f64 = reads.iter().map(|read| read.hand.score).sum();
    let same = reads.iter().zip(turns);
    let same = same.filter(|(_, turn)| degrees(turns[k], **turn) < SAME);
    same.map(|(read, _)| read.hand.score).sum::<f64>() / all.max(1e-6)
}

/// How the palm is turned: along the middle finger, and its thumb side.
fn palm_turn(shape: &[Vec3; 21]) -> Quat {
    let along = (shape[9] - shape[0]).normalized().unwrap_or_default();
    let out = along.cross(shape[5] - shape[17]);
    let out = out.normalized().unwrap_or_default();
    Quat::from_columns(along, out, along.cross(out))
}

/// The angle between two turns, in degrees.
fn degrees(a: Quat, b: Quat) -> f64 {
    let between = a.conjugate() * b;
    (2.0 * between.w.abs().min(1.0).acos()).to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat hand that points up, turned about its own line by `turn` degrees.
    fn read(turn: f64, score: f64, right: f64) -> HandRead {
        let (sin, cos) = turn.to_radians().sin_cos();
        let mut shape = [Vec3::default(); 21];
        shape[9] = Vec3::new(0.0, -0.1, 0.0);
        shape[5] = Vec3::new(0.02 * cos, -0.1, 0.02 * sin);
        shape[17] = Vec3::new(-0.02 * cos, -0.1, -0.02 * sin);
        HandRead {
            hand: HandSeen {
                shape,
                picture: [(turn, 0.0); 21],
                score,
            },
            right,
            off: 0.05,
        }
    }

    /// The turns of the hands taken, for a right hand.
    fn taken(reads: Vec<Vec<HandRead>>) -> Vec<Option<f64>> {
        let times: Vec<u64> = (0..reads.len() as u64).map(|t| t * 66).collect();
        let hands = choose_hand(&times, reads, true);
        let turn = |hand: Option<HandSeen>| hand.map(|h| h.picture[0].0);
        hands.into_iter().map(turn).collect()
    }

    #[test]
    fn a_palm_taken_for_the_back_of_the_hand_in_one_picture_is_not_taken() {
        let mut reads = vec![vec![read(0.0, 0.8, 0.9), read(180.0, 0.7, 0.9)]; 9];
        reads[4] = vec![read(0.0, 0.6, 0.9), read(180.0, 0.9, 0.9)];
        assert_eq!(taken(reads), vec![Some(0.0); 9]);
    }

    #[test]
    fn a_read_of_the_other_hand_is_left_out() {
        let mut reads = vec![vec![read(0.0, 0.9, 0.95)]; 9];
        reads[4] = vec![read(120.0, 0.9, 0.05)];
        let turns = taken(reads);
        assert_eq!(turns[4], None);
        assert_eq!(turns[5], Some(0.0));
    }

    #[test]
    fn a_forearm_behind_a_fist_is_not_taken_for_its_fingers() {
        let with_tips = |turn: f64, score: f64, tips: f64| {
            let mut read = read(turn, score, 0.9);
            read.hand.shape[13] = read.hand.shape[9];
            for knuckle in [5, 9, 13, 17] {
                read.hand.shape[knuckle + 3] = read.hand.shape[knuckle] * tips;
            }
            read
        };
        let reads = vec![vec![with_tips(0.0, 0.6, 1.0), with_tips(90.0, 0.8, 2.3)]; 9];
        assert_eq!(taken(reads), vec![Some(0.0); 9]);
        // Without the false fingers the surer read is taken.
        let reads = vec![vec![with_tips(0.0, 0.6, 1.0), with_tips(90.0, 0.8, 1.8)]; 9];
        assert_eq!(taken(reads), vec![Some(90.0); 9]);
    }

    #[test]
    fn a_hand_that_really_turns_is_followed() {
        let reads = (0..9).map(|t| vec![read(f64::from(t) * 20.0, 0.9, 0.9)]);
        let turns = taken(reads.collect());
        assert!(turns.iter().all(Option::is_some), "{turns:?}");
    }

    #[test]
    fn pictures_without_reads_give_no_hand() {
        assert_eq!(taken(vec![Vec::new(); 3]), vec![None; 3]);
        assert!(choose_hand(&[], Vec::new(), true).is_empty());
    }

    #[test]
    fn a_picture_between_two_reads_gets_their_mean() {
        let hand = |turn| Some(read(turn, 0.8, 0.9).hand);
        let hands = [hand(0.0), hand(10.0), None];
        let filled = fill_between(&[0, 33, 66, 99, 132, 165], &[0, 66, 132], &hands);
        let turns: Vec<Option<f64>> = filled
            .iter()
            .map(|hand| hand.as_ref().map(|h| h.picture[0].0))
            .collect();
        assert_eq!(
            turns,
            [Some(0.0), Some(5.0), Some(10.0), Some(10.0), None, None]
        );
    }
}
