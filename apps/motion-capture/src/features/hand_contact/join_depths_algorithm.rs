use crate::features::skeleton::{point as p, Lifted};

/// The largest depth between the wrists of two joined hands, in metres: a palm against a fist.
const WIDEST: f64 = 0.12;
/// The hands come together and part in depth over this long, in milliseconds.
const RAMP_MS: f64 = 150.0;

/// Brings the wrists of joined hands to nearly the same depth.
///
/// With one camera each arm gets its depth by itself, so two hands that touch can end half a
/// metre apart. Where they are joined, what is over 0.12 m of the depth between the wrists is
/// taken away, half from each. The hand in front stays in front, nothing moves across the
/// picture, and the change comes and goes over 0.15 s. The elbows follow in the fit of the video.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown, rising.
/// - `joined`: whether the hands are joined in each picture (see [`super::joined_hands`]).
/// - `lifted`: the 3D points; the depths of the wrists are changed in place.
pub fn join_depths(times_ms: &[u64], joined: &[bool], lifted: &mut Lifted) {
    let shares = shares(times_ms, joined);
    for (frame, share) in lifted.points.iter_mut().zip(shares) {
        let (Some(left), Some(right)) = (frame[p::LEFT_WRIST], frame[p::RIGHT_WRIST]) else {
            continue;
        };
        let gap = left.z - right.z;
        let over = (gap.abs() - WIDEST).max(0.0) * gap.signum() * share / 2.0;
        for (wrist, shift) in [(p::LEFT_WRIST, -over), (p::RIGHT_WRIST, over)] {
            if let Some(v) = frame[wrist].as_mut() {
                v.z += shift;
            }
        }
    }
}

/// How much of the change each picture gets: all where the hands are joined, less and less up to
/// [`RAMP_MS`] away from there.
fn shares(times_ms: &[u64], joined: &[bool]) -> Vec<f64> {
    let mut shares = vec![0.0_f64; joined.len()];
    let mut pass = |order: &mut dyn Iterator<Item = usize>| {
        let mut last: Option<u64> = None;
        for t in order {
            if joined[t] {
                last = Some(times_ms[t]);
            }
            if let Some(last) = last {
                let away = times_ms[t].abs_diff(last) as f64;
                shares[t] = shares[t].max(1.0 - away / RAMP_MS);
            }
        }
    };
    pass(&mut (0..joined.len()));
    pass(&mut (0..joined.len()).rev());
    shares
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::POINTS;
    use crate::shared::geometry::Vec3;

    fn lifted(count: usize, left: f64, right: f64) -> Lifted {
        let mut frame = [None; POINTS];
        frame[p::LEFT_WRIST] = Some(Vec3::new(0.1, 0.2, left));
        frame[p::RIGHT_WRIST] = Some(Vec3::new(0.0, 0.2, right));
        Lifted {
            points: vec![frame; count],
            scale: vec![200.0; count],
            off_balance: vec![0.0; count],
        }
    }

    #[test]
    fn joined_wrists_come_to_one_depth_and_keep_their_order() {
        let times: Vec<u64> = (0..30).map(|t| t * 33).collect();
        let joined: Vec<bool> = (0..30).map(|t| (10..20).contains(&t)).collect();
        let mut points = lifted(30, 0.5, 0.1);
        join_depths(&times, &joined, &mut points);
        let gap = |t: usize| {
            let frame = &points.points[t];
            frame[p::LEFT_WRIST].unwrap().z - frame[p::RIGHT_WRIST].unwrap().z
        };
        assert!((gap(15) - WIDEST).abs() < 1e-9, "{}", gap(15));
        assert!((gap(0) - 0.4).abs() < 1e-9 && (gap(29) - 0.4).abs() < 1e-9);
        assert!(gap(8) > gap(9) && gap(9) > gap(10));
        assert_eq!(points.points[15][p::LEFT_WRIST].unwrap().x, 0.1);
    }

    #[test]
    fn wrists_that_are_near_already_stay() {
        let mut points = lifted(3, 0.1, 0.05);
        let before = points.clone();
        join_depths(&[0, 33, 66], &[true; 3], &mut points);
        assert_eq!(points, before);
    }
}
