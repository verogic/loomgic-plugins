use crate::features::skeleton::{Point2, Points, POINTS};

/// The longest step between two pictures that is filled in between them.
const LONGEST_STEP_MS: f64 = 80.0;

/// The keypoints of a track at the time `at_ms`, read between the two pictures around it.
///
/// # Parameters
///
/// - `times_ms`: the time of each picture of the track, in order.
/// - `frames`: the keypoints of each picture.
/// - `at_ms`: the time asked for, in the time of the track's video.
///
/// # Returns
///
/// The keypoints, each placed in proportion between the two pictures and as sure as the less sure
/// of the two; `None` outside the track or across a gap of more than 80 ms.
pub fn points_at(times_ms: &[u64], frames: &[Points], at_ms: f64) -> Option<Points> {
    let after = times_ms.partition_point(|&t| (t as f64) < at_ms);
    if after < times_ms.len() && (times_ms[after] as f64 - at_ms).abs() < 1e-6 {
        return Some(frames[after]);
    }
    if after == 0 || after == times_ms.len() {
        return None;
    }
    let (t0, t1) = (times_ms[after - 1] as f64, times_ms[after] as f64);
    if t1 - t0 > LONGEST_STEP_MS {
        return None;
    }
    let share = (at_ms - t0) / (t1 - t0);
    let (a, b) = (&frames[after - 1], &frames[after]);
    Some(std::array::from_fn::<Point2, POINTS, _>(|i| Point2 {
        x: a[i].x + (b[i].x - a[i].x) * share,
        y: a[i].y + (b[i].y - a[i].y) * share,
        score: a[i].score.min(b[i].score),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_between_two_pictures_is_read_in_proportion_and_a_gap_is_not_filled() {
        let mut a = [Point2::default(); POINTS];
        let mut b = a;
        a[0] = Point2 {
            x: 10.0,
            y: 0.0,
            score: 0.9,
        };
        b[0] = Point2 {
            x: 20.0,
            y: 4.0,
            score: 0.5,
        };
        let frames = [a, b, b];
        let times = [100, 140, 400];
        let p = points_at(&times, &frames, 110.0).unwrap();
        assert!((p[0].x - 12.5).abs() < 1e-9 && (p[0].y - 1.0).abs() < 1e-9);
        assert_eq!(p[0].score, 0.5);
        assert!(points_at(&times, &frames, 200.0).is_none());
        assert!(points_at(&times, &frames, 90.0).is_none());
        assert_eq!(points_at(&times, &frames, 400.0).unwrap()[0].x, 20.0);
    }
}
