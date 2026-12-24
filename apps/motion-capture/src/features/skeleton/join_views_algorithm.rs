use crate::shared::geometry::Vec3;

use super::lift_depth_algorithm::Lifted;
use super::points_model::{point as p, POINTS};

/// The bones from the middle of the hips out, parents before children: a point that the cameras
/// could not place hangs from its parent as the lift from the first camera turned it.
const TREE: [(usize, usize); 25] = [
    (p::MID_HIP, p::LEFT_HIP),
    (p::MID_HIP, p::RIGHT_HIP),
    (p::MID_HIP, p::NECK),
    (p::NECK, p::LEFT_SHOULDER),
    (p::NECK, p::RIGHT_SHOULDER),
    (p::NECK, p::NOSE),
    (p::NECK, p::HEAD_TOP),
    (p::NOSE, p::LEFT_EYE),
    (p::NOSE, p::RIGHT_EYE),
    (p::NOSE, p::LEFT_EAR),
    (p::NOSE, p::RIGHT_EAR),
    (p::LEFT_SHOULDER, p::LEFT_ELBOW),
    (p::LEFT_ELBOW, p::LEFT_WRIST),
    (p::RIGHT_SHOULDER, p::RIGHT_ELBOW),
    (p::RIGHT_ELBOW, p::RIGHT_WRIST),
    (p::LEFT_HIP, p::LEFT_KNEE),
    (p::LEFT_KNEE, p::LEFT_ANKLE),
    (p::RIGHT_HIP, p::RIGHT_KNEE),
    (p::RIGHT_KNEE, p::RIGHT_ANKLE),
    (p::LEFT_ANKLE, p::LEFT_HEEL),
    (p::LEFT_ANKLE, p::LEFT_BIG_TOE),
    (p::LEFT_ANKLE, p::LEFT_SMALL_TOE),
    (p::RIGHT_ANKLE, p::RIGHT_HEEL),
    (p::RIGHT_ANKLE, p::RIGHT_BIG_TOE),
    (p::RIGHT_ANKLE, p::RIGHT_SMALL_TOE),
];

/// The lift from the first camera with every point that several cameras placed put where they
/// placed it.
///
/// A point the cameras could not place keeps the direction the lift gave it from its parent; a
/// picture where they placed nothing keeps the lift as it is. The depths are then moved so that
/// the middle of the hips is at depth 0, as the lift gives them.
///
/// # Parameters
///
/// - `lifted`: the lift from the first camera alone (its camera frame, metres).
/// - `placed`: for each picture, the points the cameras placed, in the same frame.
///
/// # Returns
///
/// The joined points, with the scale and the balance of the lift.
pub fn join_views(lifted: &Lifted, placed: &[[Option<Vec3>; POINTS]]) -> Lifted {
    let points = lifted
        .points
        .iter()
        .zip(placed)
        .map(|(lift, seen)| {
            let pairs: Vec<Vec3> = (0..POINTS)
                .filter_map(|j| Some(seen[j]? - lift[j]?))
                .collect();
            if pairs.is_empty() {
                return *lift;
            }
            let shift = pairs.iter().fold(Vec3::default(), |sum, &d| {
                sum + d * (1.0 / pairs.len() as f64)
            });
            let mut out: [Option<Vec3>; POINTS] = *seen;
            if out[p::MID_HIP].is_none() {
                out[p::MID_HIP] = lift[p::MID_HIP].map(|point| point + shift);
            }
            for (parent, child) in TREE {
                if out[child].is_some() {
                    continue;
                }
                out[child] = match (out[parent], lift[parent], lift[child]) {
                    (Some(base), Some(from), Some(to)) => Some(base + (to - from)),
                    _ => lift[child].map(|point| point + shift),
                };
            }
            if let Some(middle) = out[p::MID_HIP] {
                for point in out.iter_mut().flatten() {
                    point.z -= middle.z;
                }
            }
            out
        })
        .collect();
    Lifted {
        points,
        scale: lifted.scale.clone(),
        off_balance: lifted.off_balance.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_placed_point_wins_and_an_unplaced_one_hangs_from_its_parent() {
        let mut lift = [None; POINTS];
        lift[p::MID_HIP] = Some(Vec3::new(0.0, 0.0, 0.0));
        lift[p::LEFT_HIP] = Some(Vec3::new(0.1, 0.0, 0.0));
        lift[p::LEFT_KNEE] = Some(Vec3::new(0.1, 0.4, 0.1));
        let lifted = Lifted {
            points: vec![lift],
            scale: vec![100.0],
            off_balance: vec![0.0],
        };
        let mut seen = [None; POINTS];
        seen[p::MID_HIP] = Some(Vec3::new(1.0, 0.0, 3.0));
        seen[p::LEFT_HIP] = Some(Vec3::new(1.1, 0.0, 3.05));
        let joined = join_views(&lifted, &[seen]);
        let points = joined.points[0];
        assert_eq!(points[p::MID_HIP], Some(Vec3::new(1.0, 0.0, 0.0)));
        let hip = points[p::LEFT_HIP].unwrap();
        assert!((hip - Vec3::new(1.1, 0.0, 0.05)).length() < 1e-9);
        let knee = points[p::LEFT_KNEE].unwrap();
        assert!((knee - Vec3::new(1.1, 0.4, 0.15)).length() < 1e-9);
    }
}
