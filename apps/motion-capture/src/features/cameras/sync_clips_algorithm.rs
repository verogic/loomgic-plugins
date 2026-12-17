use crate::features::skeleton::{point as p, POINTS};
use crate::shared::geometry::Vec3;

/// The step of the motion signal, in milliseconds (30 pictures a second).
const STEP_MS: f64 = 1000.0 / 30.0;

/// The bones whose turning makes the motion signal: the upper arms, forearms, thighs and shins.
const BONES: [(usize, usize); 8] = [
    (p::LEFT_SHOULDER, p::LEFT_ELBOW),
    (p::LEFT_ELBOW, p::LEFT_WRIST),
    (p::RIGHT_SHOULDER, p::RIGHT_ELBOW),
    (p::RIGHT_ELBOW, p::RIGHT_WRIST),
    (p::LEFT_HIP, p::LEFT_KNEE),
    (p::LEFT_KNEE, p::LEFT_ANKLE),
    (p::RIGHT_HIP, p::RIGHT_KNEE),
    (p::RIGHT_KNEE, p::RIGHT_ANKLE),
];

/// How many pictures apart the bones are compared: over a fifth of a second the limbs move far
/// more than the keypoints shake.
const SPAN: usize = 6;

/// How many steps apart two offsets must be to count as two (a third of a second).
const PEAK_APART: usize = 10;

/// The least time the two clips must share to be compared, in steps (3 seconds).
const LEAST_OVERLAP: usize = 90;

/// A bone with its depth folded to the near side: the lift from one view may choose the wrong
/// side, and the fold makes the two choices one, so the speed of the bone is the same from any
/// camera.
fn folded(points: &[Option<Vec3>; POINTS], a: usize, b: usize) -> Option<Vec3> {
    let d = points[b]? - points[a]?;
    Some(Vec3::new(d.x, d.y, d.z.abs()))
}

/// How much the limbs of a person move in each step of the clip, from the lift of that clip: how
/// fast the arm and leg bones turn over a fifth of a second (in metres a second at their ends),
/// on a log scale so that one fast move does not decide alone. A bone turns as fast whichever side it is seen from, so this
/// signal is the same in every view. `None` for a step with no picture.
fn motion_signal(times_ms: &[u64], points: &[[Option<Vec3>; POINTS]]) -> (f64, Vec<Option<f64>>) {
    let Some((&first, &last)) = times_ms.first().zip(times_ms.last()) else {
        return (0.0, Vec::new());
    };
    let steps = ((last - first) as f64 / STEP_MS).round() as usize + 1;
    let mut signal = vec![None; steps];
    for at in SPAN..points.len() {
        let dt = (times_ms[at] - times_ms[at - SPAN]) as f64 / 1000.0;
        if dt <= 0.0 || dt > 0.08 * SPAN as f64 {
            continue;
        }
        let (mut sum, mut count) = (0.0, 0);
        for (a, b) in BONES {
            if let (Some(before), Some(now)) =
                (folded(&points[at - SPAN], a, b), folded(&points[at], a, b))
            {
                sum += (now - before).length();
                count += 1;
            }
        }
        if count >= 4 {
            let speed = sum / count as f64 / dt;
            let step = ((times_ms[at] - first) as f64 - 500.0 * dt) / STEP_MS;
            signal[(step.round().max(0.0) as usize).min(steps - 1)] = Some(speed.ln_1p());
        }
    }
    (first as f64, smoothed(&signal))
}

/// The signal averaged over a quarter of a second around each step: the noise of the keypoints
/// shakes it from picture to picture, the moves of the limbs last longer.
fn smoothed(signal: &[Option<f64>]) -> Vec<Option<f64>> {
    const HALF: usize = 4;
    (0..signal.len())
        .map(|at| {
            signal[at]?;
            let near: Vec<f64> = signal[at.saturating_sub(HALF)..(at + HALF + 1).min(signal.len())]
                .iter()
                .flatten()
                .copied()
                .collect();
            Some(near.iter().sum::<f64>() / near.len() as f64)
        })
        .collect()
}

/// How well two signals move together when `other` is moved `lag` steps against `main`: the
/// correlation over the steps both have, with how many there were.
fn correlation(main: &[Option<f64>], other: &[Option<f64>], lag: isize) -> (f64, usize) {
    let pairs: Vec<(f64, f64)> = main
        .iter()
        .enumerate()
        .filter_map(|(a, value)| {
            let b = a as isize + lag;
            let theirs = other.get(usize::try_from(b).ok()?)?;
            Some(((*value)?, (*theirs)?))
        })
        .collect();
    let n = pairs.len();
    if n < 3 {
        return (f64::NEG_INFINITY, n);
    }
    let (ma, mb) = pairs.iter().fold((0.0, 0.0), |(x, y), (a, b)| {
        (x + a / n as f64, y + b / n as f64)
    });
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (a, b) in &pairs {
        ab += (a - ma) * (b - mb);
        aa += (a - ma).powi(2);
        bb += (b - mb).powi(2);
    }
    if aa <= 0.0 || bb <= 0.0 {
        return (f64::NEG_INFINITY, n);
    }
    (ab / (aa * bb).sqrt(), n)
}

/// When the other clip may show what the main clip shows, from the motion of the person in both.
///
/// The limbs turn fast and slow at the same moments in every view, so the two clips line up where
/// those speeds agree best. A motion that repeats (a walk, a dance to a beat) agrees at more than
/// one offset, so the best few are given, for the views themselves to decide between.
///
/// # Parameters
///
/// - `main`: the times of the main clip's pictures and the lift of the person in each.
/// - `other`: the same for the other clip.
///
/// # Returns
///
/// Up to four offsets in milliseconds, the best first (a moment at `t` in the main clip is at
/// `t + offset` in the other), each with how well the motions agree there (a correlation, 1 at
/// best); empty when the clips share less than three seconds of motion at any offset. A short
/// overlap counts less than a long one, since it can match by chance.
pub fn clip_offsets(
    main: (&[u64], &[[Option<Vec3>; POINTS]]),
    other: (&[u64], &[[Option<Vec3>; POINTS]]),
) -> Vec<(f64, f64)> {
    let (main_start, a) = motion_signal(main.0, main.1);
    let (other_start, b) = motion_signal(other.0, other.1);
    let shorter = a.len().min(b.len()).max(1);
    let least = LEAST_OVERLAP.min(shorter * 3 / 4).max(30);
    let first_lag = -(a.len() as isize);
    // A short overlap can match by chance: the match counts in proportion to the square root of
    // the share of the shorter clip it covers.
    let scores: Vec<f64> = (first_lag..b.len() as isize)
        .map(|lag| {
            let (r, n) = correlation(&a, &b, lag);
            let share = (n as f64 / shorter as f64).min(1.0).sqrt();
            if n >= least {
                r * share
            } else {
                f64::NEG_INFINITY
            }
        })
        .collect();
    let mut peaks: Vec<usize> = (0..scores.len())
        .filter(|&i| {
            scores[i].is_finite()
                && scores[i.saturating_sub(PEAK_APART)..(i + PEAK_APART + 1).min(scores.len())]
                    .iter()
                    .all(|&other| other <= scores[i])
        })
        .collect();
    peaks.sort_by(|&x, &y| scores[y].total_cmp(&scores[x]));
    peaks.dedup_by(|x, y| x.abs_diff(*y) <= PEAK_APART);
    peaks
        .into_iter()
        .take(4)
        .map(|index| {
            let lag = first_lag + index as isize;
            let mut shift = 0.0;
            if index > 0 && index + 1 < scores.len() {
                let (l, m, h) = (scores[index - 1], scores[index], scores[index + 1]);
                let bend = l - 2.0 * m + h;
                if l.is_finite() && h.is_finite() && bend < 0.0 {
                    shift = (0.5 * (l - h) / bend).clamp(-0.5, 0.5);
                }
            }
            (
                other_start - main_start + (lag as f64 + shift) * STEP_MS,
                correlation(&a, &b, lag).0,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A person whose limbs move in bursts at uneven moments, seen at 30 pictures a second, with
    /// the motion of a clip that started `late_ms` later; `flip` turns the depth of every bone of
    /// every third picture to the other side, as a lift from one view may.
    fn clip(count: usize, late_ms: f64, flip: bool) -> (Vec<u64>, Vec<[Option<Vec3>; POINTS]>) {
        let times: Vec<u64> = (0..count).map(|i| (i as f64 * STEP_MS) as u64).collect();
        let points = times
            .iter()
            .enumerate()
            .map(|(i, &t)| {
                let s = (t as f64 + late_ms) / 1000.0;
                let swing = (s * 1.3).sin() * (s * 0.37).sin().powi(3) + (s * 5.1).sin() * 0.1;
                let mut points = [Some(Vec3::default()); POINTS];
                for (k, (a, b)) in BONES.iter().enumerate() {
                    let angle = swing * (1.0 + k as f64 * 0.1);
                    let side = if flip && i % 3 == 0 { -1.0 } else { 1.0 };
                    points[*b] = Some(
                        points[*a].unwrap()
                            + Vec3::new(0.0, 0.3 * angle.cos(), side * 0.3 * angle.sin()),
                    );
                }
                points
            })
            .collect();
        (times, points)
    }

    #[test]
    fn two_clips_of_the_same_motion_are_lined_up_from_it() {
        let (ta, pa) = clip(900, 0.0, false);
        // The other clip began 2.4 s after the main one, and its lift turned some bones wrongly.
        let (tb, pb) = clip(900, 2400.0, true);
        let (offset, r) = clip_offsets((&ta, &pa), (&tb, &pb))[0];
        assert!((offset + 2400.0).abs() < 20.0, "{offset}");
        assert!(r > 0.9, "{r}");
    }
}
