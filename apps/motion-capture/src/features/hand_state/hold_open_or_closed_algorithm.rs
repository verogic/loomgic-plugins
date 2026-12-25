use crate::features::skeleton::HandShape;

/// The knuckle of each of the four fingers (not the thumb) among the landmarks; the next two
/// joints and the tip follow it.
const KNUCKLES: [usize; 4] = [5, 9, 13, 17];
/// The reach of the fingers (see [`finger_reach`]) between a closed and an open hand, the distance from
/// it that counts once, and the most a read counts.
pub(super) const BETWEEN: f64 = 1.35;
pub(super) const CLEAR: f64 = 0.2;
const MOST: f64 = 2.0;
/// What it costs to open or to close.
const CHANGE: f64 = 3.0;
/// The time since the last read for which a read counts in full, in milliseconds.
const STEP_MS: f64 = 1000.0 / 15.0;
/// How far the three joints of a finger bend, in degrees, in a fist and in a hand that is open.
const FIST: [f64; 3] = [80.0, 95.0, 60.0];
const OPEN: [f64; 3] = [12.0, 15.0, 10.0];

/// The surest that the model is of a read that does not count. The weight grows from there to 1.
const DOUBTED: f64 = 0.2;
/// Fingers that reach farther than those of a flat hand are not fingers, but for example the
/// forearm behind a fist.
const TOO_LONG: f64 = 2.15;

/// What all the reads of a hand in one picture say together: open or closed.
///
/// The read whose place and turn fit best can be the one that gets the fingers wrong, and a read
/// too poor to give the shape of a hand can still tell a fist from a flat hand. So every read has
/// a say, the more the surer the model is of it.
///
/// # Parameters
///
/// - `reads`: how sure the model is of each read (0 to 1), and the landmarks.
///
/// # Returns
///
/// From -2 (closed) to 2 (open), nearer to 0 the poorer the reads are; `None` when none counts.
pub fn open_or_closed<'a>(reads: impl Iterator<Item = (f64, &'a HandShape)>) -> Option<f64> {
    let (mut says, mut weight) = (0.0, 0.0);
    for (score, hand) in reads {
        let share = ((score - DOUBTED) / (1.0 - DOUBTED)).clamp(0.0, 1.0);
        if let Some(reach) = finger_reach(hand).filter(|&reach| reach < TOO_LONG) {
            says += share * ((reach - BETWEEN) / CLEAR).clamp(-MOST, MOST);
            weight += share;
        }
    }
    (weight > 0.0).then(|| says / weight.max(1.0))
}

/// Decides for the whole video when each hand is open and when it is a fist, and shapes the
/// fingers to it.
///
/// The hand model tells a fist from an open hand well, but it bends the fingers of a fist only
/// half way, and in single pictures it is wrong. So the two are told apart by how far the
/// fingertips reach, over time, where opening and closing cost (Viterbi). In a closed hand the
/// four fingers then get the bend of a fist. In an open hand they keep the bend that was read, or
/// are straightened where the read showed a fist. The palm and the thumb stay as they are.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown, rising.
/// - `says`: what the reads of the left and the right hand say in each picture, as
///   [`open_or_closed`] gives it; `None` where the hand was not read.
/// - `hands`: the left and the right hand of each picture (x to the right, y down, z away from the
///   camera); the fingers are changed in place.
///
/// # Returns
///
/// For each picture, whether the left and the right hand are closed; `None` for a hand that was
/// never read.
pub fn hold_open_or_closed(
    times_ms: &[u64],
    says: &[[Option<f64>; 2]],
    hands: &mut [[Option<HandShape>; 2]],
) -> Vec<[Option<bool>; 2]> {
    let mut out = vec![[None; 2]; times_ms.len()];
    for side in 0..2 {
        let said: Vec<(usize, f64)> = says
            .iter()
            .enumerate()
            .filter_map(|(t, both)| Some((t, both[side]?)))
            .collect();
        let states = closed(times_ms, &said);
        for (t, both) in hands.iter_mut().enumerate() {
            // The state of the nearest picture in which the hand was read.
            let after = said.partition_point(|&(u, _)| u < t);
            let nearest = [after.checked_sub(1), Some(after)]
                .into_iter()
                .flatten()
                .filter(|&i| i < said.len())
                .min_by_key(|&i| times_ms[said[i].0].abs_diff(times_ms[t]));
            let Some(closed) = nearest.map(|i| states[i]) else {
                continue;
            };
            out[t][side] = Some(closed);
            let Some(hand) = both[side].as_mut() else {
                continue;
            };
            if closed {
                bend_fingers(hand, side == 0, FIST);
            } else if finger_reach(hand).is_some_and(|reach| reach < BETWEEN) {
                bend_fingers(hand, side == 0, OPEN);
            }
        }
    }
    out
}

/// How far the tips of the four fingers are from the wrist, against their knuckles: nearly 2 for a
/// flat hand, about 1 for a fist.
///
/// # Parameters
///
/// - `hand`: the landmarks of the hand.
///
/// # Returns
///
/// The mean of the four fingers, or `None` for a hand without a size.
pub fn finger_reach(hand: &HandShape) -> Option<f64> {
    let mut sum = 0.0;
    for knuckle in KNUCKLES {
        let palm = (hand[knuckle] - hand[0]).length();
        if palm < 1e-9 {
            return None;
        }
        sum += (hand[knuckle + 3] - hand[0]).length() / palm;
    }
    Some(sum / KNUCKLES.len() as f64)
}

/// Whether the hand is closed in each of the pictures `said` (the picture and what its reads say).
fn closed(times_ms: &[u64], said: &[(usize, f64)]) -> Vec<bool> {
    // The cost of the cheapest way that ends open, and of the one that ends closed.
    let mut cost = [0.0_f64; 2];
    let mut back: Vec<[usize; 2]> = Vec::with_capacity(said.len());
    for (i, &(t, says)) in said.iter().enumerate() {
        let step = i.checked_sub(1).map_or(STEP_MS, |last| {
            (times_ms[t] - times_ms[said[last].0]) as f64
        });
        let says = says * (step / STEP_MS).min(1.0);
        back.push([
            usize::from(cost[1] + CHANGE < cost[0]),
            usize::from(cost[1] <= cost[0] + CHANGE),
        ]);
        cost = [
            cost[0].min(cost[1] + CHANGE) + (-says).max(0.0),
            cost[1].min(cost[0] + CHANGE) + says.max(0.0),
        ];
    }
    let mut state = usize::from(cost[1] < cost[0]);
    let mut closed = vec![false; said.len()];
    for (closed, from) in closed.iter_mut().zip(&back).rev() {
        *closed = state == 1;
        state = from[state];
    }
    closed
}

/// Bends the three joints of each finger by `bends` towards the palm, from the line of the hand.
fn bend_fingers(hand: &mut HandShape, left: bool, bends: [f64; 3]) {
    let Some(along) = (hand[9] - hand[0]).normalized() else {
        return;
    };
    // The thumb is on the other side of a right hand.
    let out = along.cross(hand[5] - hand[17]);
    let Some(palm) = (if left { out } else { -out }).normalized() else {
        return;
    };
    for knuckle in KNUCKLES {
        let lengths: [f64; 3] =
            std::array::from_fn(|k| (hand[knuckle + k + 1] - hand[knuckle + k]).length());
        let mut at = hand[knuckle];
        let mut bent = 0.0_f64;
        for (k, (length, bend)) in lengths.into_iter().zip(bends).enumerate() {
            bent += bend.to_radians();
            at = at + (along * bent.cos() + palm * bent.sin()) * length;
            hand[knuckle + k + 1] = at;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::geometry::Vec3;

    /// A left hand that points to the right of the picture with the palm down (the thumb away
    /// from the camera), its fingers bent by `bends`.
    fn hand(bends: [f64; 3]) -> HandShape {
        let mut hand = [Vec3::default(); 21];
        for (finger, knuckle) in KNUCKLES.into_iter().enumerate() {
            let side = 0.03 - 0.02 * finger as f64;
            for k in 0..4 {
                hand[knuckle + k] = Vec3::new(0.09 + 0.025 * k as f64, 0.0, -side);
            }
        }
        bend_fingers(&mut hand, true, bends);
        hand
    }

    /// What one sure read of each hand says.
    fn sure(hands: &[[Option<HandShape>; 2]]) -> Vec<[Option<f64>; 2]> {
        let says = |hand: &Option<HandShape>| open_or_closed(hand.iter().map(|hand| (1.0, hand)));
        hands.iter().map(|[a, b]| [says(a), says(b)]).collect()
    }

    /// The reach of the left hand in each picture after the step.
    fn held(hands: Vec<HandShape>) -> Vec<f64> {
        let times: Vec<u64> = (0..hands.len() as u64).map(|t| t * 66).collect();
        let mut both: Vec<_> = hands.into_iter().map(|h| [Some(h), None]).collect();
        let says = sure(&both);
        hold_open_or_closed(&times, &says, &mut both);
        assert!(both.iter().all(|both| both[1].is_none()));
        let left = both.iter().map(|both| both[0].as_ref().unwrap());
        left.map(|hand| finger_reach(hand).unwrap()).collect()
    }

    #[test]
    fn a_half_closed_read_becomes_a_fist_that_curls_to_the_palm() {
        let mut hands = vec![[Some(hand([60.0, 60.0, 50.0])), None]; 6];
        let times: Vec<u64> = (0..6).map(|t| t * 66).collect();
        let says = sure(&hands);
        hold_open_or_closed(&times, &says, &mut hands);
        let fist = hands[3][0].unwrap();
        assert!(
            finger_reach(&fist).unwrap() < 1.05,
            "{:?}",
            finger_reach(&fist)
        );
        // The thumb of this left hand is nearer to the camera, so its palm looks down.
        assert!(fist[10].y > 0.02, "{:?}", fist[10]);
    }

    #[test]
    fn one_wrong_picture_does_not_open_a_fist_or_close_a_hand() {
        let (open, fist) = (hand([5.0; 3]), hand([70.0, 70.0, 50.0]));
        let mut hands = vec![fist; 15];
        hands[7] = hand([40.0, 40.0, 20.0]);
        assert!(held(hands).iter().all(|&r| r < 1.05));
        let mut hands = vec![open; 15];
        hands[7] = hand([60.0, 60.0, 40.0]);
        assert!(held(hands).iter().all(|&r| r > 1.5));
    }

    #[test]
    fn an_open_hand_keeps_its_fingers_and_a_real_change_is_followed() {
        let (open, fist) = (hand([20.0, 25.0, 10.0]), hand([70.0, 80.0, 50.0]));
        let hands = (0..20).map(|t| if t < 10 { open } else { fist });
        let held = held(hands.collect());
        assert!((held[5] - finger_reach(&open).unwrap()).abs() < 1e-12);
        assert!(held[9] > 1.35 && held[10] < 1.05, "{held:?}");
    }

    #[test]
    fn the_other_reads_outvote_the_one_that_was_taken() {
        let (open, fist) = (hand([5.0; 3]), hand([70.0, 70.0, 50.0]));
        let says = open_or_closed([(0.8, &open), (0.8, &open), (0.9, &fist)].into_iter()).unwrap();
        assert!(says > 0.5, "{says}");
        let mut hands = vec![[Some(fist), None]; 10];
        let times: Vec<u64> = (0..10).map(|t| t * 66).collect();
        let closed = hold_open_or_closed(&times, &[[Some(says), None]; 10], &mut hands);
        assert_eq!(closed, [[Some(false), None]; 10]);
        assert!(finger_reach(&hands[5][0].unwrap()).unwrap() > 1.5);
    }

    #[test]
    fn poor_reads_say_little_but_enough_over_time() {
        let fist = hand([70.0, 70.0, 50.0]);
        let poor = open_or_closed(std::iter::once((0.4, &fist))).unwrap();
        assert!(poor < 0.0 && poor > -0.8, "{poor}");
        assert!(open_or_closed(std::iter::once((0.1, &fist))).is_none());
        // The hand has no shape in any picture, but it is known to be closed after a while.
        let mut says = vec![[Some(2.0), None]; 5];
        says.extend(vec![[Some(poor), None]; 25]);
        let times: Vec<u64> = (0..30).map(|t| t * 66).collect();
        let closed = hold_open_or_closed(&times, &says, &mut vec![[None, None]; 30]);
        assert_eq!((closed[2][0], closed[20][0]), (Some(false), Some(true)));
    }
}
