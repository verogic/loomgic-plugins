use crate::features::skeleton::{body, joint_places, Motion};
use crate::shared::geometry::Quat;
use crate::shared::smoothing::window;

use super::hold_open_or_closed_algorithm::{BETWEEN, CLEAR};

/// The joints of one hand's fingers: five fingers of three joints and a tip, after the body.
const JOINTS: usize = 20;
/// The places of the four fingers (not the thumb) among them.
const FINGERS: [usize; 4] = [4, 8, 12, 16];
/// The pictures either side over which the fingers go from one shape to the other.
const RADIUS: usize = 2;

/// Gives the fingers the shape of an open hand or of a fist where the hand itself was not read.
///
/// Between two reads the fingers go slowly from one to the other. When the hand was closed in
/// between, but no read was good enough to give its shape, they stay open. In such a picture the
/// fingers are those of the nearest picture in which they do what the hand does (a fist must be a
/// clear one: every fist that was read is). The hand keeps
/// its own turn.
///
/// # Parameters
///
/// - `motion`: the motion; the fingers are changed in place. Without fingers nothing is done.
/// - `closed`: whether the left and the right hand are closed in each picture, as
///   [`super::hold_open_or_closed`] gives it.
pub fn carry_fingers(motion: &mut Motion, closed: &[[Option<bool>; 2]]) {
    let count = motion.times_ms.len();
    let Some(first) = motion.joints.len().checked_sub(2 * JOINTS) else {
        return;
    };
    let places: Vec<_> = motion
        .global
        .iter()
        .map(|turns| joint_places(&motion.joints, turns, motion.height))
        .collect();
    for (side, hand) in [body::LEFT_HAND, body::RIGHT_HAND].into_iter().enumerate() {
        let joints = first + side * JOINTS..first + (side + 1) * JOINTS;
        let shows: Vec<bool> = places
            .iter()
            .zip(closed)
            .map(|(places, closed)| {
                let reach = FINGERS.map(|finger| {
                    let knuckle = joints.start + finger;
                    let away = |joint: usize| (places[joint] - places[hand]).length();
                    away(knuckle + 3) / away(knuckle)
                });
                let reach = reach.iter().sum::<f64>() / reach.len() as f64;
                match closed[side] {
                    Some(true) => reach < BETWEEN - CLEAR,
                    Some(false) => reach >= BETWEEN,
                    None => true,
                }
            })
            .collect();
        let nearest = |t: usize| {
            (0..count)
                .filter(|&u| shows[u] && closed[u][side] == closed[t][side])
                .min_by_key(|&u| motion.times_ms[u].abs_diff(motion.times_ms[t]))
        };
        let from: Vec<Option<usize>> = (0..count).map(|t| nearest(t).filter(|&u| u != t)).collect();
        let changed: Vec<f64> = from
            .iter()
            .map(|u| f64::from(u8::from(u.is_some())))
            .collect();
        let share = window(&changed, RADIUS, |near| {
            near.iter().sum::<f64>() / near.len() as f64
        });
        let read = motion.local.clone();
        for t in 0..count {
            let Some(u) = from[t] else { continue };
            for joint in joints.clone() {
                motion.local[t][joint] = read[t][joint].slerp(read[u][joint], share[t]);
            }
            for joint in joints.clone() {
                if let Some(parent) = motion.joints[joint].parent {
                    let turn: Quat = motion.global[t][parent] * motion.local[t][joint];
                    motion.global[t][joint] = turn.normalized();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::skeleton;
    use crate::shared::geometry::Vec3;

    /// A left hand in each picture, a fist where `fist` says so and flat elsewhere.
    fn motion(fist: &[bool]) -> Motion {
        let joints = skeleton(true);
        let first = joints.len() - 2 * JOINTS;
        let bend = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), -1.4);
        let local: Vec<Vec<Quat>> = fist
            .iter()
            .map(|&fist| {
                let mut turns = vec![Quat::IDENTITY; joints.len()];
                if fist {
                    for joint in FINGERS.iter().flat_map(|f| first + f..first + f + 3) {
                        turns[joint] = bend;
                    }
                }
                turns
            })
            .collect();
        let global = local
            .iter()
            .map(|local| {
                let mut turns: Vec<Quat> = Vec::new();
                for (joint, spec) in joints.iter().enumerate() {
                    turns.push(
                        spec.parent
                            .map_or(local[joint], |up| turns[up] * local[joint]),
                    );
                }
                turns
            })
            .collect();
        Motion {
            person: 1,
            joints,
            height: 1.7,
            times_ms: (0..fist.len() as u64).map(|t| t * 33).collect(),
            local,
            global,
            root: vec![Vec3::default(); fist.len()],
            tilt: 0.0,
        }
    }

    #[test]
    fn a_closed_hand_that_was_not_read_gets_the_fist_of_the_nearest_picture() {
        let mut fist = vec![false; 40];
        fist[30..].fill(true);
        let mut hand = motion(&fist);
        let finger = hand.joints.len() - 2 * JOINTS + FINGERS[1];
        let closed: Vec<_> = (0..40)
            .map(|t| [Some((10..20).contains(&t) || t >= 30), None])
            .collect();
        let read = hand.clone();
        carry_fingers(&mut hand, &closed);
        let bend = |t: usize| hand.local[t][finger].angle_axis().0.abs();
        assert!((bend(15) - 1.4).abs() < 1e-6, "{}", bend(15));
        assert!(bend(10) > 0.5 && bend(10) < 1.4, "{}", bend(10));
        assert!(bend(9) < 1e-9 && bend(25) < 1e-9 && (bend(35) - 1.4).abs() < 1e-6);
        assert_eq!(
            hand.global[15][body::LEFT_HAND],
            read.global[15][body::LEFT_HAND]
        );
    }

    #[test]
    fn a_hand_that_shows_what_it_does_stays() {
        let fist: Vec<bool> = (0..20).map(|t| t > 9).collect();
        let mut hand = motion(&fist);
        let read = hand.local.clone();
        let closed: Vec<_> = fist.iter().map(|&fist| [Some(fist), None]).collect();
        carry_fingers(&mut hand, &closed);
        assert_eq!(hand.local, read);
    }
}
