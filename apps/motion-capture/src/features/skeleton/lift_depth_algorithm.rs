use crate::shared::geometry::Vec3;

use super::points_model::{point as p, Points, POINTS, SEEN};

/// A bone between two keypoints whose depth is worked out: from `parent` to `child`, `length`
/// shares of the body height long.
#[derive(Debug, Clone, Copy)]
struct Bone {
    parent: usize,
    child: usize,
    length: f64,
    rule: Rule,
}

/// What the body allows a bone to do, used to choose between the two depths that fit the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Rule {
    /// No rule: only smooth motion chooses.
    Free,
    /// A thigh: the knee is not far behind the hip, and does not cross far over the other leg.
    Thigh,
    /// A shin: the knee bends backwards only, and not past 160°.
    Shin,
    /// From the ankle to a toe: the toes point forwards.
    Toe,
    /// From the ankle to the heel: the heel is behind.
    Heel,
    /// The upper arm: the elbow is not far behind the back, and rather in front of the shoulder.
    UpperArm,
    /// The forearm: the hand is not far behind the back, rather in front of the elbow, and the
    /// elbow does not bend past 150°.
    Forearm,
    /// From the neck to the nose: the nose is in front.
    Nose,
    /// From the neck to the head top: the head leans no more than 60° from the spine.
    HeadTop,
}

/// The limbs, parents before children. Lengths are body-height shares (Drillis and Contini).
const LIMBS: [Bone; 20] = [
    bone(p::NECK, p::NOSE, 0.115, Rule::Nose),
    bone(p::NECK, p::HEAD_TOP, 0.182, Rule::HeadTop),
    bone(p::LEFT_SHOULDER, p::LEFT_ELBOW, 0.186, Rule::UpperArm),
    bone(p::LEFT_ELBOW, p::LEFT_WRIST, 0.146, Rule::Forearm),
    bone(p::RIGHT_SHOULDER, p::RIGHT_ELBOW, 0.186, Rule::UpperArm),
    bone(p::RIGHT_ELBOW, p::RIGHT_WRIST, 0.146, Rule::Forearm),
    bone(p::LEFT_HIP, p::LEFT_KNEE, 0.245, Rule::Thigh),
    bone(p::LEFT_KNEE, p::LEFT_ANKLE, 0.246, Rule::Shin),
    bone(p::RIGHT_HIP, p::RIGHT_KNEE, 0.245, Rule::Thigh),
    bone(p::RIGHT_KNEE, p::RIGHT_ANKLE, 0.246, Rule::Shin),
    bone(p::LEFT_ANKLE, p::LEFT_HEEL, 0.05, Rule::Heel),
    bone(p::LEFT_ANKLE, p::LEFT_BIG_TOE, 0.135, Rule::Toe),
    bone(p::LEFT_ANKLE, p::LEFT_SMALL_TOE, 0.12, Rule::Toe),
    bone(p::RIGHT_ANKLE, p::RIGHT_HEEL, 0.05, Rule::Heel),
    bone(p::RIGHT_ANKLE, p::RIGHT_BIG_TOE, 0.135, Rule::Toe),
    bone(p::RIGHT_ANKLE, p::RIGHT_SMALL_TOE, 0.12, Rule::Toe),
    bone(p::LEFT_EAR, p::LEFT_EAR, 0.0, Rule::Free),
    bone(p::RIGHT_EAR, p::RIGHT_EAR, 0.0, Rule::Free),
    bone(p::LEFT_EYE, p::LEFT_EYE, 0.0, Rule::Free),
    bone(p::RIGHT_EYE, p::RIGHT_EYE, 0.0, Rule::Free),
];

/// The torso: the line from the right hip to the left hip, the line from the right shoulder to the
/// left shoulder, and the spine from the middle of the hips to the neck.
const HIP_WIDTH: f64 = 0.17;
const SHOULDER_WIDTH: f64 = 0.26;
const SPINE: f64 = 0.288;

/// How much a change of direction between two pictures costs, against the body rules.
const SMOOTHNESS: f64 = 4.0;
/// How much breaking a body rule costs.
const RULE: f64 = 3.0;
/// The cosines of the largest bends of the knee (160°) and the elbow (150°), and how much more a
/// bend past them costs (their range is short, so the cost rises fast).
const KNEE_FOLD: f64 = -0.94;
const ELBOW_FOLD: f64 = -0.87;
const FOLD: f64 = RULE * 4.0;

const fn bone(parent: usize, child: usize, length: f64, rule: Rule) -> Bone {
    Bone {
        parent,
        child,
        length,
        rule,
    }
}

/// The body of one person in 3D, picture by picture, from the cleaned keypoints of a track.
#[derive(Debug, Clone, PartialEq)]
pub struct Lifted {
    /// For each picture, the 3D place of each keypoint in metres, in the camera frame (x to the
    /// right, y down, z away from the camera), with the middle of the hips at depth 0; `None` for
    /// a point never seen.
    pub points: Vec<[Option<Vec3>; POINTS]>,
    /// For each picture, the pixels per metre used.
    pub scale: Vec<f64>,
}

/// The orthogonal frame of the torso in one picture: `left`, `up` and `forward` of the body.
#[derive(Debug, Clone, Copy)]
struct Torso {
    left: Vec3,
    up: Vec3,
    forward: Vec3,
}

/// Lifts the keypoints of a track into 3D for a person `height` metres tall.
///
/// The camera is taken as far away (scaled orthographic): a bone `L` long whose picture is `d`
/// pixels long at `s` pixels per metre has a depth of `±sqrt(L² - (d/s)²)`. The scale of each
/// picture is the smallest that lets every reliable bone fit, smoothed over half a second. The
/// sign of each depth is chosen for the whole video at once (the Viterbi algorithm) so that the
/// bones move smoothly and keep to what a body can do: the torso first (the nose is in front,
/// the toes point forwards, the shoulders turn with the hips), then each limb from the body out.
///
/// # Parameters
///
/// - `frames`: the cleaned keypoints, one entry per picture, in pixels.
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// The 3D points and the scale of each picture.
pub fn lift_depth(frames: &[Points], height: f64) -> Lifted {
    let scale = estimate_scale(frames, height);
    let torsos = solve_torso(frames, &scale, height);
    let mut points: Vec<[Option<Vec3>; POINTS]> = frames
        .iter()
        .zip(&scale)
        .zip(&torsos)
        .map(|((frame, &s), torso)| torso_points(frame, s, height, torso.1))
        .collect();
    let frames_torso: Vec<Torso> = torsos.iter().map(|(torso, _)| *torso).collect();
    for limb in LIMBS.iter().filter(|limb| limb.parent != limb.child) {
        solve_limb(frames, &scale, height, limb, &frames_torso, &mut points);
    }
    for limb in LIMBS.iter().filter(|limb| limb.parent == limb.child) {
        // Eyes and ears: at the depth of the nose, for the turn of the head.
        for (t, frame) in frames.iter().enumerate() {
            let point = frame[limb.child];
            if let (true, Some(nose)) = (point.score >= SEEN, points[t][p::NOSE]) {
                let s = scale[t];
                points[t][limb.child] = Some(Vec3::new(point.x / s, point.y / s, nose.z));
            }
        }
    }
    Lifted { points, scale }
}

/// The pixel length of the line between two points, when both were seen.
fn seen_length(frame: &Points, a: usize, b: usize, least: f64) -> Option<f64> {
    let (pa, pb) = (frame[a], frame[b]);
    (pa.score >= least && pb.score >= least)
        .then(|| ((pa.x - pb.x).powi(2) + (pa.y - pb.y).powi(2)).sqrt())
}

/// The pixels per metre of each picture: the smallest that lets the torso, the thighs and the shins
/// fit their lengths, then the largest over a third of a second around it, then the mean over
/// half a second (people do not come closer to the camera in a jump).
fn estimate_scale(frames: &[Points], height: f64) -> Vec<f64> {
    let checks: [(usize, usize, f64); 7] = [
        (p::RIGHT_HIP, p::LEFT_HIP, HIP_WIDTH),
        (p::RIGHT_SHOULDER, p::LEFT_SHOULDER, SHOULDER_WIDTH),
        (p::MID_HIP, p::NECK, SPINE),
        (p::LEFT_HIP, p::LEFT_KNEE, 0.245),
        (p::RIGHT_HIP, p::RIGHT_KNEE, 0.245),
        (p::LEFT_KNEE, p::LEFT_ANKLE, 0.246),
        (p::RIGHT_KNEE, p::RIGHT_ANKLE, 0.246),
    ];
    let raw: Vec<Option<f64>> = frames
        .iter()
        .map(|frame| {
            checks
                .iter()
                .filter_map(|&(a, b, share)| {
                    seen_length(frame, a, b, 0.5).map(|d| d / (share * height))
                })
                .fold(None, |best: Option<f64>, value| {
                    Some(best.map_or(value, |b| b.max(value)))
                })
        })
        .collect();
    let filled = fill_gaps(&raw);
    let widest = window(&filled, 3, |values| {
        values.iter().copied().fold(f64::MIN, f64::max)
    });
    window(&widest, 7, |values| {
        values.iter().sum::<f64>() / values.len() as f64
    })
}

/// The values with each gap filled from its neighbours (the nearest value at either end; 100 pixels
/// per metre when nothing was seen at all).
fn fill_gaps(values: &[Option<f64>]) -> Vec<f64> {
    let known: Vec<(usize, f64)> = values
        .iter()
        .enumerate()
        .filter_map(|(at, value)| value.map(|v| (at, v)))
        .collect();
    if known.is_empty() {
        return vec![100.0; values.len()];
    }
    (0..values.len())
        .map(|at| match known.binary_search_by(|(k, _)| k.cmp(&at)) {
            Ok(found) => known[found].1,
            Err(0) => known[0].1,
            Err(after) if after == known.len() => known[after - 1].1,
            Err(after) => {
                let (a, va) = known[after - 1];
                let (b, vb) = known[after];
                va + (vb - va) * (at - a) as f64 / (b - a) as f64
            }
        })
        .collect()
}

/// `reduce` of the values within `radius` of each place.
fn window(values: &[f64], radius: usize, reduce: impl Fn(&[f64]) -> f64) -> Vec<f64> {
    (0..values.len())
        .map(|at| {
            let from = at.saturating_sub(radius);
            let to = (at + radius + 1).min(values.len());
            reduce(&values[from..to])
        })
        .collect()
}

/// The depth difference of a bone `length` metres long whose picture is `d` pixels long.
fn depth_of(d: f64, length: f64, scale: f64) -> f64 {
    (length * length - (d / scale).powi(2)).max(0.0).sqrt()
}

/// The direction of a bone in 3D for a depth sign, in metres.
fn direction(frame: &Points, a: usize, b: usize, s: f64, length: f64, sign: f64) -> Vec3 {
    let (pa, pb) = (frame[a], frame[b]);
    let d = ((pa.x - pb.x).powi(2) + (pa.y - pb.y).powi(2)).sqrt();
    Vec3::new(
        (pb.x - pa.x) / s,
        (pb.y - pa.y) / s,
        sign * depth_of(d, length, s),
    )
}

/// The eight ways the torso can sit in each picture (the depth signs of the hip line, the
/// shoulder line and the spine), chosen for the whole video with the Viterbi algorithm.
fn solve_torso(frames: &[Points], scale: &[f64], height: f64) -> Vec<(Torso, [f64; 3])> {
    const SIGNS: [f64; 2] = [1.0, -1.0];
    let states: Vec<[f64; 3]> = SIGNS
        .iter()
        .flat_map(|&a| {
            SIGNS
                .iter()
                .flat_map(move |&b| SIGNS.iter().map(move |&c| [a, b, c]))
        })
        .collect();
    let bones = |frame: &Points, s: f64, state: &[f64; 3]| {
        [
            direction(
                frame,
                p::RIGHT_HIP,
                p::LEFT_HIP,
                s,
                HIP_WIDTH * height,
                state[0],
            ),
            direction(
                frame,
                p::RIGHT_SHOULDER,
                p::LEFT_SHOULDER,
                s,
                SHOULDER_WIDTH * height,
                state[1],
            ),
            direction(frame, p::MID_HIP, p::NECK, s, SPINE * height, state[2]),
        ]
    };
    let candidates: Vec<Vec<[Vec3; 3]>> = frames
        .iter()
        .zip(scale)
        .map(|(frame, &s)| states.iter().map(|state| bones(frame, s, state)).collect())
        .collect();
    let unary: Vec<Vec<f64>> = frames
        .iter()
        .zip(scale)
        .zip(&candidates)
        .map(|((frame, &s), options)| {
            options
                .iter()
                .map(|bones| torso_cost(frame, s, height, bones))
                .collect()
        })
        .collect();
    let chosen = viterbi(&unary, |t, a, b| {
        let (before, now) = (&candidates[t - 1][a], &candidates[t][b]);
        (0..3).map(|k| unit_change(before[k], now[k])).sum::<f64>() * SMOOTHNESS
    });
    chosen
        .iter()
        .enumerate()
        .map(|(t, &state)| {
            let bones = candidates[t][state];
            (torso_frame(&bones), states[state])
        })
        .collect()
}

/// How far apart two directions are: the squared distance of their unit vectors (0 to 4).
fn unit_change(a: Vec3, b: Vec3) -> f64 {
    match (a.normalized(), b.normalized()) {
        (Some(a), Some(b)) => (a - b).dot(a - b),
        _ => 0.0,
    }
}

/// The frame of the torso from its three bones: left from the shoulders and the hips, up along the
/// spine, forward from their cross product.
fn torso_frame(bones: &[Vec3; 3]) -> Torso {
    let up = bones[2].normalized().unwrap_or(Vec3::new(0.0, -1.0, 0.0));
    let across = bones[0].normalized().unwrap_or(Vec3::new(1.0, 0.0, 0.0))
        + bones[1].normalized().unwrap_or(Vec3::new(1.0, 0.0, 0.0));
    let left = across
        .without(up)
        .normalized()
        .unwrap_or(Vec3::new(1.0, 0.0, 0.0));
    let forward = left.cross(up);
    Torso { left, up, forward }
}

/// What a way of placing the torso costs in one picture: shoulders turned against the hips, a nose
/// behind the face, toes that point backwards, and leaning back more than forwards.
fn torso_cost(frame: &Points, s: f64, height: f64, bones: &[Vec3; 3]) -> f64 {
    let torso = torso_frame(bones);
    let mut cost = 0.0;
    if let (Some(hips), Some(shoulders)) = (bones[0].normalized(), bones[1].normalized()) {
        cost += (hips - shoulders).dot(hips - shoulders) * 1.5;
    }
    // The nose sits in front of the neck: its sideways offset in the picture tells which way the
    // body is turned.
    let (nose, neck) = (frame[p::NOSE], frame[p::NECK]);
    if nose.score >= 0.5 && neck.score >= SEEN {
        let offset = ((nose.x - neck.x) / s / (0.03 * height)).clamp(-1.0, 1.0);
        cost += (-torso.forward.x * offset).max(0.0) * RULE;
    }
    // The toes point forwards: the heel-to-toe line in the picture tells it too.
    for (heel, toe) in [
        (p::LEFT_HEEL, p::LEFT_BIG_TOE),
        (p::RIGHT_HEEL, p::RIGHT_BIG_TOE),
    ] {
        let (h, t) = (frame[heel], frame[toe]);
        if h.score >= 0.5 && t.score >= 0.5 {
            let along = ((t.x - h.x) / s / (0.05 * height)).clamp(-1.0, 1.0);
            cost += (-torso.forward.x * along).max(0.0) * RULE * 0.5;
        }
    }
    if let Some(spine) = bones[2].normalized() {
        cost += (-spine.dot(torso.forward)).max(0.0) * RULE * 0.3;
    }
    cost
}

/// The torso keypoints in 3D for one picture: the middle of the hips at depth 0, the hips and the
/// shoulders either side of their middles.
fn torso_points(frame: &Points, s: f64, height: f64, signs: [f64; 3]) -> [Option<Vec3>; POINTS] {
    let mut at = [None; POINTS];
    let flat = |i: usize| Vec3::new(frame[i].x / s, frame[i].y / s, 0.0);
    let middle = flat(p::MID_HIP);
    at[p::MID_HIP] = Some(middle);
    let hip_line = direction(
        frame,
        p::RIGHT_HIP,
        p::LEFT_HIP,
        s,
        HIP_WIDTH * height,
        signs[0],
    );
    at[p::LEFT_HIP] = Some(Vec3::new(
        flat(p::LEFT_HIP).x,
        flat(p::LEFT_HIP).y,
        hip_line.z / 2.0,
    ));
    at[p::RIGHT_HIP] = Some(Vec3::new(
        flat(p::RIGHT_HIP).x,
        flat(p::RIGHT_HIP).y,
        -hip_line.z / 2.0,
    ));
    let spine = direction(frame, p::MID_HIP, p::NECK, s, SPINE * height, signs[2]);
    let neck = middle + spine;
    at[p::NECK] = Some(neck);
    let shoulders = direction(
        frame,
        p::RIGHT_SHOULDER,
        p::LEFT_SHOULDER,
        s,
        SHOULDER_WIDTH * height,
        signs[1],
    );
    at[p::LEFT_SHOULDER] = Some(Vec3::new(
        flat(p::LEFT_SHOULDER).x,
        flat(p::LEFT_SHOULDER).y,
        neck.z + shoulders.z / 2.0,
    ));
    at[p::RIGHT_SHOULDER] = Some(Vec3::new(
        flat(p::RIGHT_SHOULDER).x,
        flat(p::RIGHT_SHOULDER).y,
        neck.z - shoulders.z / 2.0,
    ));
    at
}

/// Chooses the depth sign of one limb for the whole video and places its child keypoint.
fn solve_limb(
    frames: &[Points],
    scale: &[f64],
    height: f64,
    limb: &Bone,
    torsos: &[Torso],
    points: &mut [[Option<Vec3>; POINTS]],
) {
    let length = limb.length * height;
    let candidates: Vec<[Vec3; 2]> = frames
        .iter()
        .zip(scale)
        .map(|(frame, &s)| {
            [
                direction(frame, limb.parent, limb.child, s, length, 1.0),
                direction(frame, limb.parent, limb.child, s, length, -1.0),
            ]
        })
        .collect();
    let unary: Vec<Vec<f64>> = (0..frames.len())
        .map(|t| {
            let weight = frames[t][limb.child].score.clamp(0.1, 1.0);
            candidates[t]
                .iter()
                .map(|&dir| rule_cost(limb, dir, &torsos[t], &points[t], height) * weight)
                .collect()
        })
        .collect();
    let chosen = viterbi(&unary, |t, a, b| {
        unit_change(candidates[t - 1][a], candidates[t][b]) * SMOOTHNESS
    });
    for (t, &state) in chosen.iter().enumerate() {
        let seen = frames[t][limb.child].score > 0.0 && frames[t][limb.parent].score > 0.0;
        if let (true, Some(parent)) = (seen, points[t][limb.parent]) {
            points[t][limb.child] = Some(parent + candidates[t][state]);
        }
    }
}

/// What a limb direction costs under the rule of its bone, in the torso frame of its picture.
fn rule_cost(
    limb: &Bone,
    dir: Vec3,
    torso: &Torso,
    at: &[Option<Vec3>; POINTS],
    height: f64,
) -> f64 {
    let Some(unit) = dir.normalized() else {
        return 0.0;
    };
    let forward = unit.dot(torso.forward);
    match limb.rule {
        Rule::Free => 0.0,
        Rule::Thigh => {
            // A thigh crosses the other by 30° at most.
            let side = if limb.parent == p::LEFT_HIP {
                1.0
            } else {
                -1.0
            };
            (-0.4 - forward).max(0.0) * RULE + (-0.5 - side * unit.dot(torso.left)).max(0.0) * RULE
        }
        Rule::Shin => {
            let Some(thigh) = upper_bone(limb.parent, at) else {
                return 0.0;
            };
            let fold = (KNEE_FOLD - thigh.dot(unit)).max(0.0) * FOLD;
            // The knee bends backwards: thigh × shin points to the body's left when bent.
            let bend = thigh.cross(unit);
            if bend.length() < 0.25 {
                return fold;
            }
            fold + (-bend.dot(torso.left)).max(0.0) * RULE * 2.0
        }
        Rule::Toe => (0.2 - forward).max(0.0) * RULE,
        Rule::Heel => forward.max(0.0) * RULE,
        Rule::UpperArm => (-0.5 - forward).max(0.0) * RULE + (-forward).max(0.0) * RULE * 0.15,
        Rule::Forearm => match (at[limb.parent], at[p::NECK]) {
            (Some(elbow), Some(neck)) => {
                let hand = elbow + dir;
                let behind = -(hand - neck).dot(torso.forward) / (0.1 * height);
                // Both depths are often possible (the upper arm can turn): people mostly hold
                // their hands in front of the elbow, so that one is a little cheaper.
                let fold = upper_bone(limb.parent, at)
                    .map_or(0.0, |upper| (ELBOW_FOLD - upper.dot(unit)).max(0.0) * FOLD);
                (behind - 1.0).max(0.0) * RULE * 0.5 + (-forward).max(0.0) * RULE * 0.3 + fold
            }
            _ => 0.0,
        },
        Rule::Nose => (0.3 - forward).max(0.0) * RULE,
        Rule::HeadTop => (0.5 - unit.dot(torso.up)).max(0.0) * RULE,
    }
}

/// The unit direction of the bone that ends at a knee (from the hip) or an elbow (from the
/// shoulder), when both points are placed.
fn upper_bone(joint: usize, at: &[Option<Vec3>; POINTS]) -> Option<Vec3> {
    let start = match joint {
        p::LEFT_KNEE => p::LEFT_HIP,
        p::RIGHT_KNEE => p::RIGHT_HIP,
        p::LEFT_ELBOW => p::LEFT_SHOULDER,
        p::RIGHT_ELBOW => p::RIGHT_SHOULDER,
        _ => return None,
    };
    (at[joint]? - at[start]?).normalized()
}

/// The cheapest sequence of states: `unary[t][state]` is the cost of a state at time `t` and
/// `step(t, before, now)` the cost of moving from one state at `t - 1` to another at `t`.
fn viterbi(unary: &[Vec<f64>], step: impl Fn(usize, usize, usize) -> f64) -> Vec<usize> {
    let Some(first) = unary.first() else {
        return Vec::new();
    };
    let mut cost = first.clone();
    let mut back: Vec<Vec<usize>> = vec![vec![0; first.len()]];
    for (t, here) in unary.iter().enumerate().skip(1) {
        let mut next = vec![f64::INFINITY; here.len()];
        let mut from = vec![0; here.len()];
        for (now, slot) in next.iter_mut().enumerate() {
            for (before, &so_far) in cost.iter().enumerate() {
                let total = so_far + step(t, before, now) + here[now];
                if total < *slot {
                    *slot = total;
                    from[now] = before;
                }
            }
        }
        cost = next;
        back.push(from);
    }
    let mut state = cost
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
        .map_or(0, |(at, _)| at);
    let mut path = vec![0; unary.len()];
    for t in (0..unary.len()).rev() {
        path[t] = state;
        state = back[t][state];
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::points_model::Point2;

    /// A standing person facing the camera, turned `yaw` radians to their left, seen at 200 pixels
    /// per metre, 1.7 m tall, with the left knee bent forwards by `bend` radians.
    fn person(yaw: f64, bend: f64) -> (Points, [Vec3; POINTS]) {
        let h = 1.7;
        // Body frame in camera coordinates: facing the camera is forward = -z.
        let forward = Vec3::new(-yaw.sin(), 0.0, -yaw.cos());
        let up = Vec3::new(0.0, -1.0, 0.0);
        let left = up.cross(forward);
        let at = |l: f64, u: f64, f: f64| (left * l + up * u + forward * f) * h;
        let mut world = [Vec3::default(); POINTS];
        world[p::MID_HIP] = at(0.0, 0.0, 0.0);
        world[p::LEFT_HIP] = at(0.085, 0.0, 0.0);
        world[p::RIGHT_HIP] = at(-0.085, 0.0, 0.0);
        world[p::NECK] = at(0.0, 0.288, 0.0);
        world[p::LEFT_SHOULDER] = at(0.13, 0.288, 0.0);
        world[p::RIGHT_SHOULDER] = at(-0.13, 0.288, 0.0);
        world[p::NOSE] = at(0.0, 0.37, 0.06);
        world[p::HEAD_TOP] = at(0.0, 0.47, 0.0);
        world[p::LEFT_ELBOW] = at(0.15, 0.11, 0.05);
        world[p::LEFT_WRIST] = at(0.15, 0.0, 0.18);
        world[p::RIGHT_ELBOW] = at(-0.15, 0.11, 0.05);
        world[p::RIGHT_WRIST] = at(-0.15, 0.0, 0.18);
        world[p::LEFT_KNEE] = at(0.085, -0.245 * bend.cos(), 0.245 * bend.sin());
        world[p::LEFT_ANKLE] = world[p::LEFT_KNEE] + at(0.0, -0.246, 0.0);
        world[p::RIGHT_KNEE] = at(-0.085, -0.245, 0.0);
        world[p::RIGHT_ANKLE] = at(-0.085, -0.491, 0.0);
        world[p::LEFT_HEEL] = world[p::LEFT_ANKLE] + at(0.0, -0.039, -0.03);
        world[p::LEFT_BIG_TOE] = world[p::LEFT_ANKLE] + at(0.0, -0.039, 0.129);
        world[p::LEFT_SMALL_TOE] = world[p::LEFT_ANKLE] + at(0.03, -0.039, 0.113);
        world[p::RIGHT_HEEL] = world[p::RIGHT_ANKLE] + at(0.0, -0.039, -0.03);
        world[p::RIGHT_BIG_TOE] = world[p::RIGHT_ANKLE] + at(0.0, -0.039, 0.129);
        world[p::RIGHT_SMALL_TOE] = world[p::RIGHT_ANKLE] + at(-0.03, -0.039, 0.113);
        let mut picture = [Point2::default(); POINTS];
        for (i, point) in world.iter().enumerate() {
            if i == p::LEFT_EYE || i == p::RIGHT_EYE || i == p::LEFT_EAR || i == p::RIGHT_EAR {
                continue;
            }
            picture[i] = Point2 {
                x: 300.0 + point.x * 200.0,
                y: 400.0 + point.y * 200.0,
                score: 0.9,
            };
        }
        (picture, world)
    }

    /// A person facing the camera (camera frame: x right, y down, z away).
    fn facing() -> Torso {
        Torso {
            left: Vec3::new(1.0, 0.0, 0.0),
            up: Vec3::new(0.0, -1.0, 0.0),
            forward: Vec3::new(0.0, 0.0, -1.0),
        }
    }

    #[test]
    fn bends_past_what_a_body_allows_cost_more() {
        let torso = facing();
        let (forearm, thigh, shin, head) = (&LIMBS[3], &LIMBS[6], &LIMBS[7], &LIMBS[1]);
        let mut at = [None; POINTS];
        at[p::NECK] = Some(Vec3::new(0.0, 0.0, 0.0));
        at[p::LEFT_SHOULDER] = Some(Vec3::new(0.2, 0.0, 0.0));
        at[p::LEFT_ELBOW] = Some(Vec3::new(0.5, 0.0, 0.0));
        // The elbow: folded back along the upper arm, against bent down, both as far in front.
        let folded = rule_cost(forearm, Vec3::new(-0.24, 0.0, -0.05), &torso, &at, 1.7);
        let bent = rule_cost(forearm, Vec3::new(0.0, 0.24, -0.05), &torso, &at, 1.7);
        assert!(folded > bent + 1.0, "{folded} against {bent}");
        // The knee: folded up against the thigh, against bent back at a right angle.
        at[p::LEFT_HIP] = Some(Vec3::new(0.15, 0.5, 0.0));
        at[p::LEFT_KNEE] = Some(Vec3::new(0.15, 0.92, 0.0));
        let folded = rule_cost(shin, Vec3::new(0.0, -0.41, 0.07), &torso, &at, 1.7);
        let bent = rule_cost(shin, Vec3::new(0.0, 0.0, 0.42), &torso, &at, 1.7);
        assert!(folded > bent + 0.4, "{folded} against {bent}");
        // The thigh: across the other leg, against straight down.
        let across = rule_cost(thigh, Vec3::new(-0.3, 0.3, 0.0), &torso, &at, 1.7);
        let down = rule_cost(thigh, Vec3::new(0.0, 0.42, 0.0), &torso, &at, 1.7);
        assert!(across > down + 0.5, "{across} against {down}");
        // The head: bent 80° forwards, against 20°.
        let tilt = |degrees: f64| {
            let r = degrees.to_radians();
            Vec3::new(0.0, -r.cos(), -r.sin()) * 0.3
        };
        let far = rule_cost(head, tilt(80.0), &torso, &at, 1.7);
        let near = rule_cost(head, tilt(20.0), &torso, &at, 1.7);
        assert!(far > near + 0.8, "{far} against {near}");
    }

    #[test]
    fn a_turning_person_with_a_bent_knee_is_lifted_with_the_right_depths() {
        let frames: Vec<(Points, [Vec3; POINTS])> = (0..40)
            .map(|t| {
                person(
                    -0.6 + t as f64 * 0.03,
                    0.2 + 0.6 * (t as f64 / 10.0).sin().abs(),
                )
            })
            .collect();
        let pictures: Vec<Points> = frames.iter().map(|(picture, _)| *picture).collect();
        let lifted = lift_depth(&pictures, 1.7);
        let mut worst: f64 = 0.0;
        for (t, (_, world)) in frames.iter().enumerate() {
            let middle = world[p::MID_HIP];
            for i in [
                p::LEFT_SHOULDER,
                p::NOSE,
                p::LEFT_KNEE,
                p::LEFT_ANKLE,
                p::LEFT_BIG_TOE,
                p::RIGHT_WRIST,
            ] {
                let found = lifted.points[t][i].unwrap();
                let want_depth = world[i].z - middle.z;
                worst = worst.max((found.z - want_depth).abs());
            }
        }
        assert!(worst < 0.08, "the worst depth error was {worst} m");
        assert!(
            (lifted.scale[20] - 200.0).abs() < 25.0,
            "{}",
            lifted.scale[20]
        );
    }
}
