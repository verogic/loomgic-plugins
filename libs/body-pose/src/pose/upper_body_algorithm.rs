use crate::people::{joint, Keypoint, Person};

/// The upper body's box, in lengths of the torso (the middle of the shoulders to the middle of the
/// hips): half its width, half its height, and how far its middle is above the torso's middle.
/// There is room for a raised arm.
const HALF_WIDTH: f32 = 0.6;
const HALF_HEIGHT: f32 = 0.58;
const ABOVE: f32 = 0.22;
/// A torso seen from above or bent looks short: it counts as at least this share of the person's
/// height.
const SHORTEST_TORSO: f32 = 0.2;
/// The knees and the ankles of both lists of keypoints, and the feet of the Halpe points.
const BELOW: [usize; 10] = [13, 14, 15, 16, 20, 21, 22, 23, 24, 25];

/// The box (`x1, y1, x2, y2, score`) round the head, the arms and the hips of a person, from the
/// shoulders and the hips, sure or not.
pub fn upper_body_box(person: &Person) -> [f32; 5] {
    let middle = |a: usize, b: usize| {
        let (a, b) = (person.keypoints[a], person.keypoints[b]);
        ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
    };
    let shoulders = middle(joint::LEFT_SHOULDER, joint::RIGHT_SHOULDER);
    let hips = middle(joint::LEFT_HIP, joint::RIGHT_HIP);
    let torso = (shoulders.0 - hips.0)
        .hypot(shoulders.1 - hips.1)
        .max(person.height() * SHORTEST_TORSO);
    let x = (shoulders.0 + hips.0) / 2.0;
    let y = (shoulders.1 + hips.1) / 2.0 - ABOVE * torso;
    [
        x - HALF_WIDTH * torso,
        y - HALF_HEIGHT * torso,
        x + HALF_WIDTH * torso,
        y + HALF_HEIGHT * torso,
        person.score,
    ]
}

/// The keypoints of a reading of the upper body: the knees, the ankles and the feet are outside
/// its crop, so they get the score 0.
pub fn only_upper_body(mut keypoints: Vec<Keypoint>) -> Vec<Keypoint> {
    for at in BELOW {
        if let Some(keypoint) = keypoints.get_mut(at) {
            keypoint.score = 0.0;
        }
    }
    keypoints
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standing() -> Person {
        let mut keypoints = vec![
            Keypoint {
                x: 100.0,
                y: 100.0,
                score: 0.9
            };
            26
        ];
        for (at, x, y) in [
            (joint::LEFT_SHOULDER, 120.0, 100.0),
            (joint::RIGHT_SHOULDER, 80.0, 100.0),
            (joint::LEFT_HIP, 110.0, 200.0),
            (joint::RIGHT_HIP, 90.0, 200.0),
        ] {
            keypoints[at] = Keypoint { x, y, score: 0.9 };
        }
        Person {
            keypoints,
            bbox: [60.0, 40.0, 140.0, 400.0],
            score: 0.9,
        }
    }

    #[test]
    fn the_box_holds_the_head_and_the_hips_but_not_the_knees() {
        let [x1, y1, x2, y2, _] = upper_body_box(&standing());
        assert!(x1 < 80.0 && x2 > 120.0, "{x1} {x2}");
        assert!(y1 < 71.0, "{y1}");
        assert!(y2 > 180.0 && y2 < 300.0, "{y2}");
    }

    #[test]
    fn a_torso_that_looks_flat_still_gets_a_box() {
        let mut person = standing();
        for at in [joint::LEFT_HIP, joint::RIGHT_HIP] {
            person.keypoints[at].y = 101.0;
        }
        let [_, y1, _, y2, _] = upper_body_box(&person);
        assert!(y2 - y1 > 80.0, "{y1} {y2}");
    }

    #[test]
    fn the_legs_are_not_read_in_the_upper_body() {
        let keypoints = only_upper_body(standing().keypoints);
        assert_eq!(keypoints[joint::LEFT_ANKLE].score, 0.0);
        assert_eq!(keypoints[joint::LEFT_WRIST].score, 0.9);
        assert_eq!(only_upper_body(vec![Keypoint::default(); 17]).len(), 17);
    }
}
