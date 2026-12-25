use crate::features::skeleton::{joint_places, Motion};
use crate::shared::geometry::{Quat, Vec3};

/// The joints of each leg: the hip, the knee, the ankle and the toes.
const LEGS: [[usize; 4]; 2] = [[14, 15, 16, 17], [18, 19, 20, 21]];
/// A foot slower than the first stands, one quicker than the second does not, in metres a second,
/// over the time either side in milliseconds.
const STANDS: f64 = 0.2;
const MOVES: f64 = 0.5;
const BESIDE_MS: u64 = 100;
/// A foot up to the first height over the floor is put down in full, one over the second is
/// lifted on purpose and stays, in heights of the person.
const NEAR: f64 = 0.07;
const LIFTED: f64 = 0.12;
/// A foot that stands is held on the mean of its spots over this time either side.
const SPOT_MS: u64 = 300;
/// The most of its length that a leg is stretched to.
const STRAIGHT: f64 = 0.995;

/// Puts a foot that stands still a little over the floor on the floor.
///
/// The depth of each leg is a guess, so a foot that stands can come out a few centimetres up while
/// the other one carries the body. A foot that does not move most likely stands: it is moved
/// straight down to the floor and held on one spot. (Along the line of sight it would keep its
/// place in the picture, but a small error of the height is a large one along the floor, and the
/// foot slides.) The knee bends in its own plane, and the sole keeps its turn. A foot that moves or
/// is well over the floor stays.
///
/// # Parameters
///
/// - `motion`: the motion; the turns of the thighs, the shins and the feet are changed in place.
pub fn plant_feet(motion: &mut Motion) {
    let count = motion.times_ms.len();
    let height = motion.height;
    let places: Vec<Vec<Vec3>> = motion
        .global
        .iter()
        .map(|turns| joint_places(&motion.joints, turns, height))
        .collect();
    let times = motion.times_ms.clone();
    for leg in LEGS {
        let [_, _, ankle, toes] = leg;
        let world = |t: usize, joint: usize| motion.root[t] + places[t][joint];
        let share: Vec<f64> = (0..count)
            .map(|t| {
                let from = times.partition_point(|&time| time + BESIDE_MS < times[t]);
                let to = times.partition_point(|&time| time <= times[t] + BESIDE_MS) - 1;
                let seconds = (times[to] - times[from]) as f64 / 1000.0;
                if seconds <= 0.0 {
                    return 0.0;
                }
                let speed = [ankle, toes]
                    .map(|joint| (world(to, joint) - world(from, joint)).length() / seconds);
                ((MOVES - speed[0].max(speed[1])) / (MOVES - STANDS)).clamp(0.0, 1.0)
            })
            .collect();
        // How far each picture trusts the floor, and where the foot is when it stands on it.
        let (stands, spots): (Vec<f64>, Vec<Vec3>) = (0..count)
            .map(|t| {
                let over = [ankle, toes]
                    .map(|joint| world(t, joint).y - motion.joints[joint].rest.y * height);
                let down = over[0].min(over[1]).max(0.0);
                let near = (LIFTED * height - down) / ((LIFTED - NEAR) * height);
                let spot = world(t, ankle) - Vec3::new(0.0, down, 0.0);
                (share[t] * near.clamp(0.0, 1.0), spot)
            })
            .unzip();
        // A foot that stands is on one spot: the mean of the pictures around.
        let around = |t: usize, reach: u64| {
            let from = times.partition_point(|&time| time + reach < times[t]);
            from..times.partition_point(|&time| time <= times[t] + reach)
        };
        let moves: Vec<Vec3> = (0..count)
            .map(|t| {
                let (mut spot, mut weight) = (Vec3::default(), 0.0);
                for u in around(t, SPOT_MS) {
                    spot = spot + spots[u] * stands[u];
                    weight += stands[u];
                }
                let trust = around(t, BESIDE_MS);
                let share = trust.clone().map(|u| stands[u]).sum::<f64>() / trust.len() as f64;
                if weight < 1e-6 {
                    return Vec3::default();
                }
                (spot * (1.0 / weight) - world(t, ankle)) * share
            })
            .collect();
        for (t, &by) in moves.iter().enumerate() {
            if by.length() > 1e-4 {
                move_ankle(motion, t, leg, &places[t], by);
            }
        }
    }
}

/// Moves an ankle `by` as far as the leg reaches; the knee stays in the plane it bends in.
fn move_ankle(motion: &mut Motion, t: usize, leg: [usize; 4], places: &[Vec3], by: Vec3) {
    let [hip, knee, ankle, _] = leg;
    let (thigh, shin) = (places[knee] - places[hip], places[ankle] - places[knee]);
    let (upper, lower) = (thigh.length(), shin.length());
    let target = thigh + shin + by;
    let far = target
        .length()
        .clamp((upper - lower).abs() + 1e-3, (upper + lower) * STRAIGHT);
    let Some(line) = target.normalized() else {
        return;
    };
    let front = motion.global[t][hip].rotate(Vec3::new(0.0, 0.0, 1.0));
    let Some(out) = thigh
        .without(line)
        .normalized()
        .filter(|_| thigh.without(line).length() > 0.02 * upper)
        .or_else(|| front.without(line).normalized())
    else {
        return;
    };
    let along = (upper * upper - lower * lower + far * far) / (2.0 * far);
    let aside = (upper * upper - along * along).max(0.0).sqrt();
    let new_thigh = line * along + out * aside;
    let new_shin = line * far - new_thigh;
    let turns = &mut motion.global[t];
    turns[hip] = (shortest_turn(thigh, new_thigh) * turns[hip]).normalized();
    turns[knee] = (shortest_turn(shin, new_shin) * turns[knee]).normalized();
    for joint in [hip, knee, ankle] {
        if let Some(parent) = motion.joints[joint].parent {
            motion.local[t][joint] =
                (motion.global[t][parent].conjugate() * motion.global[t][joint]).normalized();
        }
    }
}

/// The shortest turn that brings the direction `from` to the direction `to`.
fn shortest_turn(from: Vec3, to: Vec3) -> Quat {
    let axis = from.cross(to);
    let angle = axis.length().atan2(from.dot(to));
    axis.normalized()
        .map_or(Quat::IDENTITY, |axis| Quat::from_axis_angle(axis, angle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::skeleton;

    const HEIGHT: f64 = 1.7;

    /// A person who stands on the right foot for `count` pictures, the left hip and knee bent so
    /// that the left foot is over the floor.
    fn standing(count: usize, bend: f64) -> Motion {
        let joints = skeleton(false);
        let mut turns = vec![Quat::IDENTITY; joints.len()];
        let side = Vec3::new(1.0, 0.0, 0.0);
        turns[14] = Quat::from_axis_angle(side, -bend);
        turns[15] = Quat::from_axis_angle(side, bend);
        let local = joints
            .iter()
            .enumerate()
            .map(|(at, joint)| {
                joint
                    .parent
                    .map_or(turns[at], |up| turns[up].conjugate() * turns[at])
            })
            .collect();
        let hips = 0.53 * HEIGHT;
        Motion {
            person: 1,
            joints,
            height: HEIGHT,
            times_ms: (0..count as u64).map(|t| t * 33).collect(),
            local: vec![local; count],
            global: vec![turns; count],
            root: vec![Vec3::new(0.0, hips, 0.0); count],
            tilt: 0.0,
        }
    }

    fn ankle(motion: &Motion, t: usize, joint: usize) -> Vec3 {
        motion.root[t] + joint_places(&motion.joints, &motion.global[t], HEIGHT)[joint]
    }

    #[test]
    fn a_foot_that_stands_over_the_floor_goes_down_to_it() {
        let mut motion = standing(30, 0.4);
        let before = ankle(&motion, 15, 16);
        let rest = 0.039 * HEIGHT;
        assert!(
            before.y - rest > 0.05 && before.y - rest < 0.1,
            "{}",
            before.y
        );
        plant_feet(&mut motion);
        let after = ankle(&motion, 15, 16);
        assert!((after.y - rest).abs() < 0.01, "{} over {rest}", after.y);
        assert!((after.x - before.x).hypot(after.z - before.z) < 0.01);
        // The other foot stays, and the local turns say the same as the global ones.
        assert!((ankle(&motion, 15, 20).y - rest).abs() < 1e-6);
        let shin = motion.local[15][0] * motion.local[15][14] * motion.local[15][15];
        assert!(
            (shin.conjugate() * motion.global[15][15])
                .angle_axis()
                .0
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn a_lifted_foot_and_a_foot_that_moves_stay() {
        let mut motion = standing(30, 1.3);
        let before = ankle(&motion, 15, 16);
        plant_feet(&mut motion);
        assert!((ankle(&motion, 15, 16) - before).length() < 1e-9);

        let mut motion = standing(30, 0.4);
        for (t, root) in motion.root.iter_mut().enumerate() {
            root.x = t as f64 * 0.033;
        }
        let before = ankle(&motion, 15, 16);
        plant_feet(&mut motion);
        assert!((ankle(&motion, 15, 16) - before).length() < 1e-9);
    }
}
