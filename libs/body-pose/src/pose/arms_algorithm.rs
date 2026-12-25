use std::ops::RangeInclusive;

use crate::people::{joint, Keypoint};

/// The room left round the arms and the hips, in heights of the person. A hand goes on past its
/// wrist.
const ROOM: f32 = 0.15;
/// The crop of a box is made this much larger (see `crop_for`), so the box is made smaller first.
const PADDING: f32 = 1.25;
/// The shoulders, the elbows and the wrists, which both lists of keypoints have at one place.
const ARMS: RangeInclusive<usize> = joint::LEFT_SHOULDER..=joint::RIGHT_WRIST;

/// The box (`x1, y1, x2, y2, score`) round both arms and the hips of a person. The hips belong in
/// it: without the torso the network cannot tell where an arm behind the body goes on.
///
/// # Parameters
///
/// - `points`: where the shoulders, the elbows, the wrists and the hips are, in pixels.
/// - `height`: the height of the person in pixels.
///
/// # Returns
///
/// The box, or `None` without points.
pub fn arms_box(points: &[(f32, f32)], height: f32) -> Option<[f32; 5]> {
    if points.is_empty() {
        return None;
    }
    let span = |values: &dyn Fn(&(f32, f32)) -> f32| {
        let (low, high) = points
            .iter()
            .map(values)
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), v| {
                (low.min(v), high.max(v))
            });
        let half = ((high - low) / 2.0 + ROOM * height) / PADDING;
        let middle = (low + high) / 2.0;
        (middle - half, middle + half)
    };
    let (x1, x2) = span(&|p| p.0);
    let (y1, y2) = span(&|p| p.1);
    Some([x1, y1, x2, y2, 1.0])
}

/// The keypoints of a reading of the arms: the others may be outside its crop, so they get the
/// score 0.
pub fn only_arms(mut keypoints: Vec<Keypoint>) -> Vec<Keypoint> {
    for (at, keypoint) in keypoints.iter_mut().enumerate() {
        if !ARMS.contains(&at) {
            keypoint.score = 0.0;
        }
    }
    keypoints
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_has_the_arms_inside_with_room_for_the_hands() {
        let [x1, y1, x2, y2, _] = arms_box(&[(100.0, 200.0), (300.0, 260.0)], 500.0).unwrap();
        // As the network gets it, with the padding.
        let (wide, high) = ((x2 - x1) * PADDING, (y2 - y1) * PADDING);
        assert!((wide - 350.0).abs() < 1e-3 && (high - 210.0).abs() < 1e-3);
        assert!(((x1 + x2) / 2.0 - 200.0).abs() < 1e-3);
        assert!(arms_box(&[], 500.0).is_none());
    }

    #[test]
    fn only_the_arms_of_a_reading_count() {
        let seen = Keypoint {
            x: 1.0,
            y: 2.0,
            score: 0.8,
        };
        let points = only_arms(vec![seen; 26]);
        assert_eq!(points[joint::LEFT_WRIST].score, 0.8);
        assert_eq!(points[joint::LEFT_HIP].score, 0.0);
        assert_eq!(points[25].score, 0.0);
    }
}
