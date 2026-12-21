use crate::features::skeleton::{point as p, Points, POINTS, SEEN};

/// The time between two pictures that the network reads, in milliseconds: 30 pictures a second,
/// the rate of the motions it was trained on.
const STEP_MS: f64 = 1000.0 / 30.0;

/// The numbers the network reads for one keypoint in one picture: across and down.
const AXES: usize = 2;

/// The numbers the network reads for one picture.
pub const CHANNELS: usize = POINTS * AXES;

/// The keypoints of a track as the network reads them: 30 pictures a second from the first
/// picture to the last, each keypoint measured from the middle of the hips in body heights.
///
/// A keypoint never seen takes the place of the ankle of its foot, or of the middle of the hips
/// when it is not on a foot, because the network was trained on bodies with every keypoint.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown, rising.
/// - `frames`: the cleaned keypoints of each picture, in pixels.
/// - `scale`: the pixels per metre of each picture.
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// The numbers, one row of pictures after another for each of the [`CHANNELS`] (keypoint by
/// keypoint, across then down), and how many pictures a row holds; no numbers and 0 for an empty
/// track.
pub fn model_input(
    times_ms: &[u64],
    frames: &[Points],
    scale: &[f64],
    height: f64,
) -> (Vec<f32>, usize) {
    let (Some(&first), Some(&last)) = (times_ms.first(), times_ms.last()) else {
        return (Vec::new(), 0);
    };
    let count = ((last - first) as f64 / STEP_MS).floor() as usize + 1;
    let shares: Vec<[[f64; AXES]; POINTS]> = frames
        .iter()
        .zip(scale)
        .map(|(frame, &s)| {
            let middle = frame[p::MID_HIP];
            let unit = (s * height).max(1e-9);
            std::array::from_fn(|k| {
                let point = frame[stand_in(frame, k)];
                [(point.x - middle.x) / unit, (point.y - middle.y) / unit]
            })
        })
        .collect();
    let mut input = vec![0.0_f32; CHANNELS * count];
    let mut at = 0;
    for i in 0..count {
        let time = first as f64 + i as f64 * STEP_MS;
        while at + 2 < times_ms.len() && times_ms[at + 1] as f64 <= time {
            at += 1;
        }
        let (a, b, share) = between(times_ms, at, time);
        for k in 0..POINTS {
            for axis in 0..AXES {
                let value = shares[a][k][axis] + (shares[b][k][axis] - shares[a][k][axis]) * share;
                input[(k * AXES + axis) * count + i] = value as f32;
            }
        }
    }
    (input, count)
}

/// The depth of each keypoint in each picture of the track, in metres against the middle of the
/// hips (larger is farther from the camera), from the answer of the network.
///
/// # Parameters
///
/// - `times_ms`: when each picture of the track is shown, rising.
/// - `answer`: the answer of the network: for each keypoint a row of `count` depths in body
///   heights, at 30 pictures a second from the first picture of the track.
/// - `count`: how many pictures a row holds, at least 1 when the track has pictures.
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// One entry per picture of the track.
pub fn depths_at(
    times_ms: &[u64],
    answer: &[f32],
    count: usize,
    height: f64,
) -> Vec<[f64; POINTS]> {
    let Some(&first) = times_ms.first() else {
        return Vec::new();
    };
    times_ms
        .iter()
        .map(|&time| {
            let place = ((time - first) as f64 / STEP_MS).min((count - 1) as f64);
            let a = place.floor() as usize;
            let b = (a + 1).min(count - 1);
            let share = place - a as f64;
            std::array::from_fn(|k| {
                let (from, to) = (answer[k * count + a], answer[k * count + b]);
                (f64::from(from) + f64::from(to - from) * share) * height
            })
        })
        .collect()
}

/// The keypoint whose place stands in for keypoint `k` in a picture: itself when it was seen.
fn stand_in(frame: &Points, k: usize) -> usize {
    if frame[k].score >= SEEN {
        return k;
    }
    let ankle = match k {
        p::LEFT_BIG_TOE | p::LEFT_SMALL_TOE | p::LEFT_HEEL => p::LEFT_ANKLE,
        p::RIGHT_BIG_TOE | p::RIGHT_SMALL_TOE | p::RIGHT_HEEL => p::RIGHT_ANKLE,
        _ => p::MID_HIP,
    };
    if frame[ankle].score >= SEEN {
        ankle
    } else {
        p::MID_HIP
    }
}

/// The two pictures around `time` (from picture `at` on) and how far `time` is from the first to
/// the second, from 0 to 1.
fn between(times_ms: &[u64], at: usize, time: f64) -> (usize, usize, f64) {
    let next = (at + 1).min(times_ms.len() - 1);
    let span = (times_ms[next] - times_ms[at]) as f64;
    if span <= 0.0 {
        return (at, at, 0.0);
    }
    (
        at,
        next,
        ((time - times_ms[at] as f64) / span).clamp(0.0, 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::Point2;

    fn picture(x: f64) -> Points {
        let mut frame = [Point2 {
            x: 100.0,
            y: 200.0,
            score: 1.0,
        }; POINTS];
        frame[p::LEFT_WRIST].x = 100.0 + x;
        frame[p::LEFT_HEEL].score = 0.0;
        frame[p::LEFT_ANKLE].y = 380.0;
        frame
    }

    #[test]
    fn the_keypoints_are_read_at_thirty_pictures_a_second_in_body_heights() {
        // 60 pictures a second for a tenth of a second: the wrist moves 6 pixels a picture.
        let times: Vec<u64> = (0..7)
            .map(|i| (i as f64 * 1000.0 / 60.0).round() as u64)
            .collect();
        let frames: Vec<Points> = (0..7).map(|i| picture(i as f64 * 6.0)).collect();
        let (input, count) = model_input(&times, &frames, &[100.0; 7], 2.0);
        assert_eq!(count, 4);
        assert_eq!(input.len(), CHANNELS * count);
        let wrist = &input[p::LEFT_WRIST * AXES * count..][..count];
        // 12 pixels for each picture of the network, at 200 pixels for a body height.
        for (i, &value) in wrist.iter().enumerate() {
            assert!(
                (f64::from(value) - i as f64 * 0.06).abs() < 2e-3,
                "{wrist:?}"
            );
        }
        // The heel was not seen: it stands where the ankle is, 180 pixels below the hips.
        let heel_down = input[(p::LEFT_HEEL * AXES + 1) * count];
        assert!((f64::from(heel_down) - 0.9).abs() < 1e-6);
    }

    #[test]
    fn the_answer_is_given_back_in_metres_for_each_picture_of_the_track() {
        let times = [0, 17, 33, 50, 67];
        let count = 3;
        let mut answer = vec![0.0_f32; POINTS * count];
        answer[p::NOSE * count..][..count].copy_from_slice(&[0.0, 0.1, 0.2]);
        let depths = depths_at(&times, &answer, count, 2.0);
        assert_eq!(depths.len(), 5);
        assert!((depths[1][p::NOSE] - 0.102).abs() < 1e-6);
        assert!((depths[4][p::NOSE] - 0.4).abs() < 1e-6);
        assert_eq!(depths[2][p::NECK], 0.0);
    }

    #[test]
    fn an_empty_track_gives_nothing() {
        assert_eq!(model_input(&[], &[], &[], 1.7), (Vec::new(), 0));
        assert!(depths_at(&[], &[], 0, 1.7).is_empty());
    }
}
