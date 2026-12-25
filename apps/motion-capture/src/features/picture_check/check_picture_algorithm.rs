use crate::features::skeleton::{joint_places, point as p, seen_from_camera, Motion, Points, SEEN};

/// A limb that points further than this from its keypoints in the picture does not agree with it.
const OFF: f64 = 20.0;
/// A limb shorter than this in the picture (in heights of the person) points at the camera or away
/// from it: a pixel turns it far, so it is not checked.
const SHORTEST: f64 = 0.08;
/// Moments of one limb closer than this are one, and a shorter moment is a flicker.
const JOIN_MS: u64 = 200;
const FLICKER_MS: u64 = 60;
/// The bones of the limbs: the joint at the end of each, and the keypoints at its two ends.
const LIMBS: [(usize, [usize; 2]); 8] = [
    (8, [p::LEFT_SHOULDER, p::LEFT_ELBOW]),
    (9, [p::LEFT_ELBOW, p::LEFT_WRIST]),
    (12, [p::RIGHT_SHOULDER, p::RIGHT_ELBOW]),
    (13, [p::RIGHT_ELBOW, p::RIGHT_WRIST]),
    (15, [p::LEFT_HIP, p::LEFT_KNEE]),
    (16, [p::LEFT_KNEE, p::LEFT_ANKLE]),
    (19, [p::RIGHT_HIP, p::RIGHT_KNEE]),
    (20, [p::RIGHT_KNEE, p::RIGHT_ANKLE]),
];

/// How well a finished motion agrees with the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct PictureCheck {
    /// The share of the limbs, over all pictures, that point as the picture shows them.
    pub agrees: f64,
    /// The moments where a limb does not, in the order of time.
    pub moments: Vec<Moment>,
}

/// A moment in which a limb of the figure points another way than the picture shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    /// The joint at the start of the limb's bone, such as `LeftForeArm`.
    pub limb: &'static str,
    pub from_ms: u64,
    pub to_ms: u64,
    /// The largest angle between the two in the picture, in degrees.
    pub degrees: f64,
}

/// Holds the finished figure against the picture: every upper arm, forearm, thigh and shin is
/// turned back into the view of the camera, and its direction there compared with the keypoints.
/// The rules of the body (how far a joint turns, that limbs do not cross) and the smoothing can
/// pull a limb away from what was seen; this says where.
///
/// # Parameters
///
/// - `motion`: the finished motion.
/// - `frames`: the keypoints of each of its pictures.
/// - `turn`: how far the camera had turned to its right in each picture, in radians.
///
/// # Returns
///
/// The share that agrees (1 when no limb could be checked) and the moments that do not.
pub fn check_picture(motion: &Motion, frames: &[Points], turn: &[f64]) -> PictureCheck {
    let mut off = vec![[None; LIMBS.len()]; frames.len()];
    for (t, (points, off)) in frames.iter().zip(&mut off).enumerate() {
        let places = joint_places(&motion.joints, &motion.global[t], motion.height);
        let person = person_size(points);
        for ((end, [a, b]), off) in LIMBS.into_iter().zip(off) {
            let (a, b) = (points[a], points[b]);
            let shown = (b.x - a.x, b.y - a.y);
            if a.score.min(b.score) < SEEN || shown.0.hypot(shown.1) < SHORTEST * person {
                continue;
            }
            let Some(start) = motion.joints[end].parent else {
                continue;
            };
            let bone = seen_from_camera(places[end] - places[start], motion.tilt, turn[t]);
            // The picture has y down.
            let (x, y) = (bone.x, -bone.y);
            let angle = (x * shown.1 - y * shown.0).atan2(x * shown.0 + y * shown.1);
            *off = Some(angle.abs().to_degrees());
        }
    }
    let checked: Vec<f64> = off.iter().flatten().flatten().copied().collect();
    let agree = checked.iter().filter(|&&degrees| degrees <= OFF).count();
    let mut moments = Vec::new();
    for (at, (end, _)) in LIMBS.into_iter().enumerate() {
        let limb = motion.joints[end]
            .parent
            .map_or("", |start| motion.joints[start].name);
        let mut found: Vec<Moment> = Vec::new();
        for (&time, off) in motion.times_ms.iter().zip(&off) {
            let Some(degrees) = off[at].filter(|&degrees| degrees > OFF) else {
                continue;
            };
            match found.last_mut() {
                Some(last) if time - last.to_ms <= JOIN_MS => {
                    last.to_ms = time;
                    last.degrees = last.degrees.max(degrees);
                }
                _ => found.push(Moment {
                    limb,
                    from_ms: time,
                    to_ms: time,
                    degrees,
                }),
            }
        }
        moments.extend(
            found
                .into_iter()
                .filter(|moment| moment.to_ms - moment.from_ms >= FLICKER_MS),
        );
    }
    moments.sort_by_key(|moment| moment.from_ms);
    PictureCheck {
        agrees: if checked.is_empty() {
            1.0
        } else {
            agree as f64 / checked.len() as f64
        },
        moments,
    }
}

/// The height of a person in the picture, from the lengths of the torso and the legs: they add up
/// to about four fifths of it. A bent person counts as smaller.
fn person_size(points: &Points) -> f64 {
    let long = |a: usize, b: usize| (points[a].x - points[b].x).hypot(points[a].y - points[b].y);
    let leg = |hip, knee, ankle| long(hip, knee) + long(knee, ankle);
    let legs = leg(p::LEFT_HIP, p::LEFT_KNEE, p::LEFT_ANKLE).max(leg(
        p::RIGHT_HIP,
        p::RIGHT_KNEE,
        p::RIGHT_ANKLE,
    ));
    (long(p::NECK, p::MID_HIP) + legs) / 0.8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::{skeleton, Point2, POINTS};
    use crate::shared::geometry::{Quat, Vec3};

    /// A person who stands with the arms out for `count` pictures, and the keypoints of the same.
    fn standing(count: usize) -> (Motion, Vec<Points>) {
        let joints = skeleton(false);
        let turns = vec![vec![Quat::IDENTITY; joints.len()]; count];
        let motion = Motion {
            person: 1,
            joints: joints.clone(),
            height: 1.7,
            times_ms: (0..count as u64).map(|t| t * 33).collect(),
            local: turns.clone(),
            global: turns,
            root: vec![Vec3::default(); count],
            tilt: 0.0,
        };
        let mut points = [Point2::default(); POINTS];
        let mut put = |at: usize, joint: usize| {
            let rest = joints[joint].rest;
            points[at] = Point2 {
                x: 200.0 + rest.x * 400.0,
                y: 400.0 - rest.y * 400.0,
                score: 0.9,
            };
        };
        put(p::NECK, 3);
        put(p::MID_HIP, 0);
        for (end, [a, b]) in LIMBS {
            put(a, joints[end].parent.unwrap());
            put(b, end);
        }
        (motion, vec![points; count])
    }

    #[test]
    fn a_figure_that_stands_as_the_picture_shows_agrees_with_it() {
        let (motion, frames) = standing(10);
        let check = check_picture(&motion, &frames, &[0.0; 10]);
        assert_eq!(check.agrees, 1.0);
        assert!(check.moments.is_empty());
    }

    #[test]
    fn a_forearm_that_points_elsewhere_is_named_with_its_moment() {
        let (motion, mut frames) = standing(20);
        // The picture shows the left hand up over the elbow in pictures 5 to 10; one picture alone
        // is a flicker.
        for t in (5..=10).chain([17]) {
            let elbow = frames[t][p::LEFT_ELBOW];
            frames[t][p::LEFT_WRIST].x = elbow.x;
            frames[t][p::LEFT_WRIST].y = elbow.y - 60.0;
        }
        let check = check_picture(&motion, &frames, &[0.0; 20]);
        assert_eq!(check.moments.len(), 1, "{:?}", check.moments);
        let moment = &check.moments[0];
        assert_eq!(
            (moment.limb, moment.from_ms, moment.to_ms),
            ("LeftForeArm", 165, 330)
        );
        assert!((moment.degrees - 90.0).abs() < 1.0, "{}", moment.degrees);
        assert!((check.agrees - 153.0 / 160.0).abs() < 1e-9);
    }

    #[test]
    fn a_limb_that_points_at_the_camera_or_was_not_seen_is_not_checked() {
        let (motion, mut frames) = standing(10);
        for points in &mut frames {
            points[p::LEFT_WRIST] = Point2 {
                y: points[p::LEFT_ELBOW].y - 10.0,
                ..points[p::LEFT_ELBOW]
            };
            points[p::RIGHT_WRIST].score = 0.1;
            points[p::RIGHT_WRIST].y -= 300.0;
        }
        assert!(check_picture(&motion, &frames, &[0.0; 10])
            .moments
            .is_empty());
    }
}
