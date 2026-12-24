use crate::features::skeleton::{point as p, Points};

/// How far apart two joined wrists look in the picture, in metres.
const NEAR: f64 = 0.07;
/// How far apart the wrists of two free arms look: about as far as the shoulders, give or take
/// the first number, or anywhere within the second.
const BESIDE: f64 = 0.18;
const ANYWHERE: f64 = 0.35;
/// What the speed says next to what the gap says.
const SPEED: f64 = 0.5;
/// The evidence that has to be there before it counts for joined hands.
const DOUBT: f64 = 1.0;
/// How much one picture counts at 30 pictures a second: pictures next to each other show nearly
/// the same.
const PICTURE: f64 = 0.25;
/// What it costs to join or to part.
const CHANGE: f64 = 6.0;
/// The gap between the shoulders in the picture, in metres, from which joined hands can be told
/// from arms side by side, and over how much more it comes to count in full.
const SHOULDERS: f64 = 0.15;
const SHOULDERS_RAMP: f64 = 0.1;
/// The speeds are measured over this long before and after each picture, in milliseconds.
const AROUND_MS: u64 = 100;
/// A wrist at least this sure counts in full.
const SURE: f64 = 0.5;
/// The time of one picture for which [`PICTURE`] holds, in milliseconds.
const STEP_MS: f64 = 1000.0 / 30.0;

/// Tells in which pictures the two hands of a person are joined.
///
/// One picture cannot tell it: seen from the side, two arms held out side by side look like two
/// hands that touch. The movement can. Joined hands keep close together while they travel, and
/// they were seen to come together. So each picture gives evidence (the gap between the wrists
/// against the gap between the shoulders, and how much of their speed the wrists share), and the
/// cheapest way through the whole video decides, where joining and parting cost. A picture in
/// which the shoulders hide each other says nothing for joined hands: there, hands that were
/// joined before stay joined until they part.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown, rising.
/// - `frames`: the cleaned keypoints of each picture, in pixels.
/// - `scale`: the pixels per metre of each picture.
///
/// # Returns
///
/// Whether the hands are joined, for each picture.
pub fn joined_hands(times_ms: &[u64], frames: &[Points], scale: &[f64]) -> Vec<bool> {
    let evidence: Vec<f64> = (0..frames.len())
        .map(|t| evidence(times_ms, frames, scale, t))
        .collect();
    // The cost of the cheapest way that ends free, and of the one that ends joined.
    let mut cost = [0.0, CHANGE / 2.0];
    let mut back: Vec<[usize; 2]> = Vec::with_capacity(evidence.len());
    for evidence in &evidence {
        let from = [
            usize::from(cost[1] + CHANGE < cost[0]),
            usize::from(cost[1] <= cost[0] + CHANGE),
        ];
        cost = [
            cost[0].min(cost[1] + CHANGE),
            cost[1].min(cost[0] + CHANGE) - evidence,
        ];
        back.push(from);
    }
    let mut state = usize::from(cost[1] < cost[0]);
    let mut joined = vec![false; frames.len()];
    for (joined, from) in joined.iter_mut().zip(&back).rev() {
        *joined = state == 1;
        state = from[state];
    }
    joined
}

/// How much picture `t` speaks for joined hands (above 0) or against them (below 0).
fn evidence(times_ms: &[u64], frames: &[Points], scale: &[f64], t: usize) -> f64 {
    let at = |t: usize, joint: usize| {
        let point = frames[t][joint];
        (point.x / scale[t], point.y / scale[t])
    };
    let gap = |a: usize, b: usize| minus(at(t, a), at(t, b));
    let wrists = gap(p::LEFT_WRIST, p::RIGHT_WRIST);
    let shoulders = gap(p::LEFT_SHOULDER, p::RIGHT_SHOULDER);
    let apart = length(wrists);
    let beside = likely(length(minus(wrists, shoulders)), BESIDE).exp();
    let free = (0.5 * beside + 0.5 * likely(apart, ANYWHERE).exp()).ln();
    let near = (likely(apart, NEAR) - free).clamp(-8.0, 4.0);

    let before = (0..t)
        .rev()
        .take_while(|&b| times_ms[t] - times_ms[b] <= AROUND_MS)
        .last()
        .unwrap_or(t);
    let after = (t + 1..frames.len())
        .take_while(|&a| times_ms[a] - times_ms[t] <= AROUND_MS)
        .last()
        .unwrap_or(t);
    let seconds = (times_ms[after] - times_ms[before]) as f64 / 1000.0;
    let together = if seconds > 0.0 {
        let speed = |joint: usize| {
            let moved = minus(at(after, joint), at(before, joint));
            (moved.0 / seconds, moved.1 / seconds)
        };
        // The speed of a hand against the shoulders: a body that walks takes both hands along.
        let (left, right) = (speed(p::LEFT_SHOULDER), speed(p::RIGHT_SHOULDER));
        let body = ((left.0 + right.0) / 2.0, (left.1 + right.1) / 2.0);
        let hands = [p::LEFT_WRIST, p::RIGHT_WRIST].map(|wrist| minus(speed(wrist), body));
        let fast = length(hands[0]) + length(hands[1]);
        let differ = length(minus(hands[0], hands[1]));
        (likely(differ, 0.15 + 0.15 * fast) - likely(differ, 0.15 + 0.6 * fast)).clamp(-4.0, 2.0)
    } else {
        0.0
    };

    let mut says = near + SPEED * together - DOUBT;
    if says > 0.0 || apart < BESIDE {
        says *= ((length(shoulders) - SHOULDERS) / SHOULDERS_RAMP).clamp(0.0, 1.0);
    }
    let sure = frames[t][p::LEFT_WRIST]
        .score
        .min(frames[t][p::RIGHT_WRIST].score);
    let time = match t.checked_sub(1) {
        Some(last) => ((times_ms[t] - times_ms[last]) as f64 / STEP_MS).clamp(0.3, 3.0),
        None => 1.0,
    };
    PICTURE * says * (sure / SURE).clamp(0.0, 1.0) * time
}

/// The logarithm of how likely a distance is when it spreads by `spread` in the picture.
fn likely(distance: f64, spread: f64) -> f64 {
    let share = distance / spread;
    -0.5 * share * share - (std::f64::consts::TAU * spread * spread).ln()
}

fn minus(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 - b.0, a.1 - b.1)
}

fn length(v: (f64, f64)) -> f64 {
    v.0.hypot(v.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::{Point2, POINTS};

    const SCALE: f64 = 200.0;

    /// A person whose shoulders are `wide` metres apart in the picture, with the wrists at the
    /// places given, in metres.
    fn person(wide: f64, left: (f64, f64), right: (f64, f64)) -> Points {
        let mut points = [Point2::default(); POINTS];
        let mut put = |joint: usize, at: (f64, f64)| {
            points[joint] = Point2 {
                x: at.0 * SCALE,
                y: at.1 * SCALE,
                score: 0.8,
            };
        };
        put(p::LEFT_SHOULDER, (wide / 2.0, 0.0));
        put(p::RIGHT_SHOULDER, (-wide / 2.0, 0.0));
        put(p::LEFT_WRIST, left);
        put(p::RIGHT_WRIST, right);
        points
    }

    fn told(frames: &[Points]) -> Vec<bool> {
        let times: Vec<u64> = (0..frames.len() as u64).map(|t| t * 33).collect();
        joined_hands(&times, frames, &vec![SCALE; frames.len()])
    }

    /// A hand that swings up and down.
    fn swing(t: usize) -> f64 {
        0.3 + 0.2 * (t as f64 * 0.2).sin()
    }

    #[test]
    fn hands_that_come_together_and_travel_together_are_joined() {
        let frames: Vec<Points> = (0..90)
            .map(|t| {
                let y = swing(t);
                if (30..60).contains(&t) {
                    person(0.35, (0.03, y), (-0.03, y))
                } else {
                    person(0.35, (0.4, y), (-0.4, 0.6 - y))
                }
            })
            .collect();
        let joined = told(&frames);
        assert!(joined[35..55].iter().all(|&j| j), "{joined:?}");
        assert!(!joined[..25].iter().any(|&j| j), "{joined:?}");
        assert!(!joined[65..].iter().any(|&j| j), "{joined:?}");
    }

    #[test]
    fn arms_side_by_side_seen_from_the_side_are_not_joined() {
        let frames: Vec<Points> = (0..90)
            .map(|t| person(0.02, (0.5, swing(t)), (0.5, swing(t) + 0.02)))
            .collect();
        assert!(!told(&frames).iter().any(|&j| j));
    }

    #[test]
    fn joined_hands_stay_joined_while_the_body_turns_side_on() {
        let frames: Vec<Points> = (0..90)
            .map(|t| {
                let wide = if t < 40 { 0.35 } else { 0.02 };
                person(wide, (0.03, swing(t)), (-0.03, swing(t)))
            })
            .collect();
        assert!(told(&frames)[60]);
    }

    #[test]
    fn a_video_without_pictures_gives_nothing() {
        assert!(joined_hands(&[], &[], &[]).is_empty());
    }
}
