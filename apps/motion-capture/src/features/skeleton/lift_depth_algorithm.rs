use crate::shared::geometry::Vec3;
use crate::shared::smoothing::{fill_gaps, window};

use super::balance_algorithm::off_balance;
use super::bone_lengths_algorithm::measure_bone_lengths;
use super::camera_tilt_algorithm::{camera_up, floor_slope};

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

/// The limbs, parents before children. Lengths are body-height shares (Drillis and Contini). The
/// arms and the head top are not measured from the video, so their shares are the ones between
/// the keypoints of the pose model, which sit closer together than the joints of the tables: a
/// table length makes a flat arm look short, and the depth step then turns it towards the camera.
const LIMBS: [Bone; 20] = [
    bone(p::NECK, p::NOSE, 0.115, Rule::Nose),
    bone(p::NECK, p::HEAD_TOP, 0.158, Rule::HeadTop),
    bone(p::LEFT_SHOULDER, p::LEFT_ELBOW, 0.155, Rule::UpperArm),
    bone(p::LEFT_ELBOW, p::LEFT_WRIST, 0.135, Rule::Forearm),
    bone(p::RIGHT_SHOULDER, p::RIGHT_ELBOW, 0.155, Rule::UpperArm),
    bone(p::RIGHT_ELBOW, p::RIGHT_WRIST, 0.135, Rule::Forearm),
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
/// left shoulder, and the spine from the middle of the hips to the neck. These and the limb lengths
/// are the first guesses (anatomy tables); the lengths used are measured from the video.
const HIP_WIDTH: f64 = 0.17;
const SHOULDER_WIDTH: f64 = 0.26;
const SPINE: f64 = 0.288;

/// How much a change of direction between two pictures costs, against the body rules.
const SMOOTHNESS: f64 = 4.0;
/// How much breaking a body rule costs.
const RULE: f64 = 3.0;
/// How much a depth that the depth map clearly contradicts costs, for a bone pointing straight
/// along the camera's line of sight.
const MAP: f64 = 4.0;
/// How much a pose whose centre of mass lies beyond the feet costs, for each tenth of a metre
/// (up to three tenths, so that a jump is not forced down).
const BALANCE: f64 = 2.0;
/// How much two feet cost whose depths go against the floor (see [`feet_cost`]): little, as a foot
/// that is lifted a hand high looks the same as one that stands farther away.
const FEET: f64 = 3.0;
/// The height difference of the ankles in the picture, in metres, from which it tells which one is
/// farther away, and the ones between which it stops to tell: that foot is lifted.
const FEET_CLEAR: f64 = 0.04;
const FEET_LIFTED: (f64, f64) = (0.2, 0.3);
/// The depth difference of the ankles, in metres, that costs in full.
const FEET_APART: f64 = 0.1;
/// The places in [`LIMBS`] of the upper arm and the forearm of the left and of the right arm.
const ARMS: [[usize; 2]; 2] = [[2, 3], [4, 5]];
/// How thick the torso is around the spine, as a share of the height, with an arm around it.
const TORSO_REACH: f64 = 0.09;
/// How thick the body itself is around the spine, as a share of the height.
const TORSO_BODY: f64 = 0.07;
/// How much an arm bone that crosses the spine in 3D costs: as much as passing through.
const CROSSING: f64 = 30.0;
/// How much an arm point deep inside the torso costs.
const INSIDE: f64 = 2.0;
/// How much an arm point that passes through the torso from one picture to the next costs: more
/// than the sharpest turn the smoothness allows.
const THROUGH: f64 = 30.0;
/// The most times the legs are chosen to find the slope of the floor; it stops sooner once the
/// slope changes by less than half a degree.
const FLOOR_ROUNDS: usize = 4;
/// How much a leg bone that reaches straight along the line of sight costs, against one that
/// lies in the plane facing the camera.
const LEAN: f64 = 1.5;
/// The places in [`LIMBS`] of the left thigh, the left shin, the right thigh and the right shin,
/// which are chosen together so that the body keeps its balance.
const LEGS: [usize; 4] = [6, 7, 8, 9];
/// The nearness difference (in shares of the person's spread) from which the depth map counts in
/// full; a smaller difference counts in proportion.
const MAP_CLEAR: f64 = 0.3;
/// How much a bone costs when it points along the line of sight against the depths of the depth
/// model for keypoints (see [`learned_cost`]).
const LEARNED: f64 = 8.0;
/// The depth difference between the two ends of a bone, as a share of the body height, from which
/// the depth model for keypoints counts in full; a smaller difference counts in proportion.
const LEARNED_CLEAR: f64 = 0.15;
/// The cosines of the largest bends of the knee (160°) and the elbow (150°), and how much more a
/// bend past them costs (their range is short, so the cost rises fast).
const KNEE_FOLD: f64 = -0.94;
const ELBOW_FOLD: f64 = -0.87;
const FOLD: f64 = RULE * 4.0;
/// What a leg bone costs when its depth changes sign from one picture to the next. A bone that
/// looks flat for one picture (its depth is near zero) can change sign there at no other cost,
/// so without this the legs swing in depth on the noise of the keypoints.
const FLIP: f64 = 8.0;
/// How long before and after a picture the depth of a bone is averaged, in milliseconds.
const STEADY_MS: u64 = 100;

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
    /// For each picture, how far in metres the centre of mass lies beyond the feet that carry
    /// it (0 when balanced or when it cannot be told): a pose no one can hold.
    pub off_balance: Vec<f64>,
}

/// The orthogonal frame of the torso in one picture: `left`, `up` and `forward` of the body.
#[derive(Debug, Clone, Copy)]
struct Torso {
    left: Vec3,
    up: Vec3,
    forward: Vec3,
}

/// The lengths in metres of the bones that lie flat in the picture often enough to be measured
/// (the hip line, the shoulder line, the spine, then the thighs and the shins as in [`LEGS`]), and
/// the same bones as (from, to, length) for [`estimate_scale`]. The others (the arms, often held
/// in front, the head, the feet) keep their table lengths.
fn measured_bones(frames: &[Points], height: f64) -> (Vec<f64>, Vec<(usize, usize, f64)>) {
    let leg = |at: usize| (LIMBS[at].parent, LIMBS[at].child, LIMBS[at].length * height);
    let measured = measure_bone_lengths(
        frames,
        height,
        &[
            (p::RIGHT_HIP, p::LEFT_HIP, HIP_WIDTH * height),
            (p::RIGHT_SHOULDER, p::LEFT_SHOULDER, SHOULDER_WIDTH * height),
            (p::MID_HIP, p::NECK, SPINE * height),
            leg(6),
            leg(7),
            leg(8),
            leg(9),
        ],
    );
    // The torso, the thighs and the shins set the scale.
    let checks = (0..7)
        .map(|at| match at {
            0 => (p::RIGHT_HIP, p::LEFT_HIP, measured[0]),
            1 => (p::RIGHT_SHOULDER, p::LEFT_SHOULDER, measured[1]),
            2 => (p::MID_HIP, p::NECK, measured[2]),
            _ => (LIMBS[at + 3].parent, LIMBS[at + 3].child, measured[at]),
        })
        .collect();
    (measured, checks)
}

/// The pixels per metre of each picture of a track, as [`lift_depth`] uses them.
///
/// # Parameters
///
/// - `frames`: the cleaned keypoints, one entry per picture, in pixels.
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// One scale per picture.
pub fn picture_scale(frames: &[Points], height: f64) -> Vec<f64> {
    estimate_scale(frames, &measured_bones(frames, height).1)
}

/// Lifts the keypoints of a track into 3D for a person `height` metres tall.
///
/// The camera is taken as far away (scaled orthographic): a bone `L` long whose picture is `d`
/// pixels long at `s` pixels per metre has a depth of `±sqrt(L² - (d/s)²)`. The scale of each
/// picture is the smallest that lets every reliable bone fit, smoothed over half a second. The
/// sign of each depth is chosen for the whole video at once (the Viterbi algorithm) so that the
/// bones move smoothly and keep to what a body can do: the torso first (the nose is in front,
/// the toes point forwards, the shoulders turn with the hips), then each limb from the body out.
/// A leg bone pays to change its depth sign, and the depth of each limb bone is then averaged
/// over a fifth of a second (see [`steady_depths`]), because the depth of a bone that lies
/// nearly flat in the picture moves far with a pixel of noise.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown.
/// - `frames`: the cleaned keypoints, one entry per picture, in pixels.
/// - `height`: the height of the person in metres.
/// - `nearness`: when a depth map was read, how near each keypoint is to the camera in each
///   picture (larger is nearer, in shares of the person's spread). An arm, head or foot depth
///   that the map contradicts costs more in the choice, so the map decides where the rules only
///   guess. The torso and the legs do not use it: the floor and the balance decide them better,
///   and the map's reading of the feet near the floor would tip the floor.
/// - `learned`: when the depth model for keypoints ran, the depth in metres of each keypoint in
///   each picture against the middle of the hips (larger is farther from the camera). A bone of
///   the torso, a leg, an arm, the head or a foot that points against it costs more in the choice.
///
/// # Returns
///
/// The 3D points and the scale of each picture.
pub fn lift_depth(
    times_ms: &[u64],
    frames: &[Points],
    height: f64,
    nearness: Option<&[[Option<f64>; POINTS]]>,
    learned: Option<&[[f64; POINTS]]>,
) -> Lifted {
    let (measured, checks) = measured_bones(frames, height);
    let torso_lengths = [measured[0], measured[1], measured[2]];
    let mut lengths: Vec<f64> = LIMBS.iter().map(|limb| limb.length * height).collect();
    lengths[6..10].copy_from_slice(&measured[3..7]);
    let scale = estimate_scale(frames, &checks);
    let torsos = solve_torso(frames, &scale, height, torso_lengths, learned);
    let mut points: Vec<[Option<Vec3>; POINTS]> = frames
        .iter()
        .zip(&scale)
        .zip(&torsos)
        .map(|((frame, &s), torso)| torso_points(frame, s, torso_lengths, torso.1))
        .collect();
    let frames_torso: Vec<Torso> = torsos.iter().map(|(torso, _)| *torso).collect();
    // The phone may point up or down. A choice of the legs, first against the spine of standing
    // pictures, shows the slope of the floor between the feet of wide stances; the legs are chosen
    // again against that floor until the slope holds.
    let mut up = camera_up(frames, &points);
    for _ in 0..FLOOR_ROUNDS {
        let mut trial = points.clone();
        solve_legs(
            frames,
            &scale,
            (height, up),
            &lengths,
            (&frames_torso, learned),
            &mut trial,
        );
        let Some(slope) = floor_slope(&trial, height) else {
            break;
        };
        let next = Vec3::new(0.0, -1.0, slope).normalized().unwrap_or(up);
        let settled = next.dot(up) > (0.5_f64).to_radians().cos();
        up = next;
        if settled {
            break;
        }
    }
    for (at, limb) in LIMBS.iter().enumerate() {
        if at == LEGS[0] {
            solve_legs(
                frames,
                &scale,
                (height, up),
                &lengths,
                (&frames_torso, learned),
                &mut points,
            );
        }
        if let Some(arm) = ARMS.iter().find(|arm| arm[0] == at) {
            solve_arm(
                frames,
                &scale,
                (height, &lengths),
                *arm,
                (nearness, learned),
                &frames_torso,
                &mut points,
            );
        }
        if limb.parent == limb.child || LEGS.contains(&at) || ARMS.iter().any(|a| a.contains(&at)) {
            continue;
        }
        let length = lengths[at];
        solve_limb(
            frames,
            &scale,
            height,
            (limb, length),
            (nearness, learned),
            &frames_torso,
            &mut points,
        );
    }
    steady_depths(times_ms, &mut points);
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
    let off_balance = points
        .iter()
        .map(|frame| off_balance(frame, height, up).unwrap_or(0.0))
        .collect();
    Lifted {
        points,
        scale,
        off_balance,
    }
}

/// Averages the depth of every limb bone over [`STEADY_MS`] before and after each picture, and
/// places the limbs again from the body out.
///
/// The depth of a bone is the root of what its length leaves over its picture, so a pixel of
/// noise moves a bone that lies nearly flat in the picture by centimetres. The average is taken
/// of the depth times its own size (the square, with the sign kept), which the noise moves
/// evenly: a bone that truly swings through the flat keeps its swing, and one that only looks
/// flat for a picture keeps its depth.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown.
/// - `points`: the 3D points of each picture in the camera frame; changed in place (depths only).
fn steady_depths(times_ms: &[u64], points: &mut [[Option<Vec3>; POINTS]]) {
    let bones: Vec<&Bone> = LIMBS
        .iter()
        .filter(|limb| limb.parent != limb.child)
        .collect();
    // Every bone as it was chosen, before any is moved.
    let chosen: Vec<Vec<Option<Vec3>>> = bones
        .iter()
        .map(|bone| {
            points
                .iter()
                .map(|at| Some(at[bone.child]? - at[bone.parent]?))
                .collect()
        })
        .collect();
    let n = points.len();
    let (mut from, mut to) = (0, 0);
    for t in 0..n {
        while times_ms[t] - times_ms[from] > STEADY_MS {
            from += 1;
        }
        while to + 1 < n && times_ms[to + 1] - times_ms[t] <= STEADY_MS {
            to += 1;
        }
        for (bone, chosen) in bones.iter().zip(&chosen) {
            let (Some(now), Some(parent)) = (chosen[t], points[t][bone.parent]) else {
                continue;
            };
            let near = chosen[from..=to].iter().flatten();
            let (sum, count) = near.fold((0.0, 0.0), |(sum, count), bone| {
                (sum + bone.z * bone.z.abs(), count + 1.0)
            });
            let squared: f64 = sum / count;
            let depth = squared.signum() * squared.abs().sqrt();
            points[t][bone.child] = Some(parent + Vec3::new(now.x, now.y, depth));
        }
    }
}

/// The pixel length of the line between two points, when both were seen.
fn seen_length(frame: &Points, a: usize, b: usize, least: f64) -> Option<f64> {
    let (pa, pb) = (frame[a], frame[b]);
    (pa.score >= least && pb.score >= least)
        .then(|| ((pa.x - pb.x).powi(2) + (pa.y - pb.y).powi(2)).sqrt())
}

/// The pixels per metre of each picture: the second largest of the pixels per metre that the
/// bones of `checks` (from, to, length in metres) give, so that one bone whose length is a little
/// short does not make every other bone look turned towards the camera; then the median over half
/// a second (people do not come closer to the camera in a jump).
fn estimate_scale(frames: &[Points], checks: &[(usize, usize, f64)]) -> Vec<f64> {
    let raw: Vec<Option<f64>> = frames
        .iter()
        .map(|frame| {
            let mut values: Vec<f64> = checks
                .iter()
                .filter_map(|&(a, b, length)| seen_length(frame, a, b, 0.5).map(|d| d / length))
                .collect();
            values.sort_by(|x, y| y.total_cmp(x));
            values.get(1).or(values.first()).copied()
        })
        .collect();
    window(&fill_gaps(&raw), 7, |values| {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        sorted[sorted.len() / 2]
    })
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
fn solve_torso(
    frames: &[Points],
    scale: &[f64],
    height: f64,
    lengths: [f64; 3],
    learned: Option<&[[f64; POINTS]]>,
) -> Vec<(Torso, [f64; 3])> {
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
            direction(frame, p::RIGHT_HIP, p::LEFT_HIP, s, lengths[0], state[0]),
            direction(
                frame,
                p::RIGHT_SHOULDER,
                p::LEFT_SHOULDER,
                s,
                lengths[1],
                state[1],
            ),
            direction(frame, p::MID_HIP, p::NECK, s, lengths[2], state[2]),
        ]
    };
    let candidates: Vec<Vec<[Vec3; 3]>> = frames
        .iter()
        .zip(scale)
        .map(|(frame, &s)| states.iter().map(|state| bones(frame, s, state)).collect())
        .collect();
    const ENDS: [(usize, usize); 3] = [
        (p::RIGHT_HIP, p::LEFT_HIP),
        (p::RIGHT_SHOULDER, p::LEFT_SHOULDER),
        (p::MID_HIP, p::NECK),
    ];
    let unary: Vec<Vec<f64>> = frames
        .iter()
        .zip(scale)
        .zip(&candidates)
        .enumerate()
        .map(|(t, ((frame, &s), options))| {
            let depths = learned.and_then(|all| all.get(t));
            options
                .iter()
                .map(|bones| {
                    let says: f64 = ENDS
                        .iter()
                        .zip(bones)
                        .map(|(&(a, b), &dir)| learned_cost(depths, a, b, dir, height))
                        .sum();
                    torso_cost(frame, s, height, bones) + says
                })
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
/// behind the face, toes that point backwards, and a spine that bends back, away from the level
/// front of the body.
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
    // A body bends forwards far more than backwards (a squat, a bow, a landing). The front is
    // taken level: the front of the torso frame is always square to the spine and says nothing.
    let front = Vec3::new(torso.left.z, 0.0, -torso.left.x).normalized();
    if let (Some(spine), Some(front)) = (bones[2].normalized(), front) {
        cost += (-spine.dot(front)).max(0.0) * RULE;
    }
    cost
}

/// The torso keypoints in 3D for one picture: the middle of the hips at depth 0, the hips and the
/// shoulders either side of their middles.
fn torso_points(
    frame: &Points,
    s: f64,
    lengths: [f64; 3],
    signs: [f64; 3],
) -> [Option<Vec3>; POINTS] {
    let mut at = [None; POINTS];
    let flat = |i: usize| Vec3::new(frame[i].x / s, frame[i].y / s, 0.0);
    let middle = flat(p::MID_HIP);
    at[p::MID_HIP] = Some(middle);
    let hip_line = direction(frame, p::RIGHT_HIP, p::LEFT_HIP, s, lengths[0], signs[0]);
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
    let spine = direction(frame, p::MID_HIP, p::NECK, s, lengths[2], signs[2]);
    let neck = middle + spine;
    at[p::NECK] = Some(neck);
    let shoulders = direction(
        frame,
        p::RIGHT_SHOULDER,
        p::LEFT_SHOULDER,
        s,
        lengths[1],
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

/// What the networks say about the depths of a track, when they ran: how near each keypoint is in
/// each picture from the depth map, and the depth of each keypoint from the depth model for
/// keypoints (see [`lift_depth`]).
type Evidence<'a> = (
    Option<&'a [[Option<f64>; POINTS]]>,
    Option<&'a [[f64; POINTS]]>,
);

/// Chooses the depth sign of one limb for the whole video and places its child keypoint.
fn solve_limb(
    frames: &[Points],
    scale: &[f64],
    height: f64,
    (limb, length): (&Bone, f64),
    (nearness, learned): Evidence,
    torsos: &[Torso],
    points: &mut [[Option<Vec3>; POINTS]],
) {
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
            let near = nearness.and_then(|all| all.get(t));
            let depths = learned.and_then(|all| all.get(t));
            candidates[t]
                .iter()
                .map(|&dir| {
                    (rule_cost(limb, dir, &torsos[t], &points[t], height)
                        + map_cost(near, limb.parent, limb.child, dir)
                        + learned_cost(depths, limb.parent, limb.child, dir, height))
                        * weight
                })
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

/// Where `point` is against the torso (the spine from the middle of the hips to the neck, `reach`
/// thick), in the camera frame: `None` when it is clear of the torso in the picture, otherwise the
/// side in depth (-1 nearer the camera, 1 further) and how deep inside the torso it is (0 on its
/// surface or outside, 1 on the spine).
fn torso_side(at: &[Option<Vec3>; POINTS], point: Vec3, reach: f64) -> Option<(f64, f64)> {
    let (a, b) = (at[p::MID_HIP]?, at[p::NECK]?);
    let line = b - a;
    let share = ((point - a).dot(line) / line.dot(line).max(1e-12)).clamp(0.0, 1.0);
    let near = a + line * share;
    let flat = (point.x - near.x).powi(2) + (point.y - near.y).powi(2);
    if flat >= reach * reach {
        return None;
    }
    let gap = (reach * reach - flat).sqrt();
    let here = point.z - near.z;
    let side = if here < 0.0 { -1.0 } else { 1.0 };
    Some((side, (1.0 - here.abs() / gap).max(0.0)))
}

/// One way to place an arm in one picture: the points with its elbow and wrist placed, and each
/// of the two against the torso (see [`torso_side`]).
type ArmWay = ([Option<Vec3>; POINTS], [Option<(f64, f64)>; 2]);

/// Chooses the depth signs of the upper arm and the forearm of one arm together (four ways in each
/// picture) for the whole video, then places the elbow and the wrist.
///
/// Besides the rules, the depth map and smooth motion, an elbow or a wrist over the torso in the
/// picture must be in front of it or behind it: inside it costs more, and passing from one side to
/// the other while it stays over the torso (through the body) costs more than any turn.
fn solve_arm(
    frames: &[Points],
    scale: &[f64],
    (height, lengths): (f64, &[f64]),
    arm: [usize; 2],
    (nearness, learned): Evidence,
    torsos: &[Torso],
    points: &mut [[Option<Vec3>; POINTS]],
) {
    let candidates: Vec<[[Vec3; 2]; 2]> = frames
        .iter()
        .zip(scale)
        .map(|(frame, &s)| {
            arm.map(|at| {
                let bone = &LIMBS[at];
                [1.0, -1.0]
                    .map(|sign| direction(frame, bone.parent, bone.child, s, lengths[at], sign))
            })
        })
        .collect();
    let sign_of = |state: usize, bone: usize| (state >> bone) & 1;
    let placed = |t: usize, state: usize| -> [Option<Vec3>; POINTS] {
        let mut at = points[t];
        for (k, &limb) in arm.iter().enumerate() {
            let bone = &LIMBS[limb];
            let seen = frames[t][bone.child].score > 0.0 && frames[t][bone.parent].score > 0.0;
            at[bone.child] = match (seen, at[bone.parent]) {
                (true, Some(parent)) => Some(parent + candidates[t][k][sign_of(state, k)]),
                _ => None,
            };
        }
        at
    };
    let reach = TORSO_REACH * height;
    let joints = arm.map(|at| LIMBS[at].child);
    // For each picture and way: the placed points and each joint against the torso.
    let ways: Vec<Vec<ArmWay>> = (0..frames.len())
        .map(|t| {
            (0..4)
                .map(|state| {
                    let at = placed(t, state);
                    let sides = joints.map(|j| at[j].and_then(|q| torso_side(&at, q, reach)));
                    (at, sides)
                })
                .collect()
        })
        .collect();
    let unary: Vec<Vec<f64>> = (0..frames.len())
        .map(|t| {
            let near = nearness.and_then(|all| all.get(t));
            let depths = learned.and_then(|all| all.get(t));
            (0..4)
                .map(|state| {
                    let (at, sides) = &ways[t][state];
                    let bones: f64 = arm
                        .iter()
                        .enumerate()
                        .map(|(k, &limb)| {
                            let bone = &LIMBS[limb];
                            let dir = candidates[t][k][sign_of(state, k)];
                            let weight = frames[t][bone.child].score.clamp(0.1, 1.0);
                            (rule_cost(bone, dir, &torsos[t], at, height)
                                + map_cost(near, bone.parent, bone.child, dir)
                                + learned_cost(depths, bone.parent, bone.child, dir, height))
                                * weight
                        })
                        .sum();
                    let inside: f64 = sides.iter().flatten().map(|(_, deep)| INSIDE * deep).sum();
                    let crossing: f64 = arm
                        .iter()
                        .map(|&limb| {
                            let bone = &LIMBS[limb];
                            match (at[bone.parent], at[bone.child]) {
                                (Some(from), Some(to)) => {
                                    CROSSING * bone_in_torso(at, from, to, TORSO_BODY * height)
                                }
                                _ => 0.0,
                            }
                        })
                        .sum();
                    bones + inside + crossing
                })
                .collect()
        })
        .collect();
    let chosen = viterbi(&unary, |t, a, b| {
        let turns: f64 = (0..2)
            .map(|k| {
                unit_change(
                    candidates[t - 1][k][sign_of(a, k)],
                    candidates[t][k][sign_of(b, k)],
                )
            })
            .sum::<f64>()
            * SMOOTHNESS;
        let through: f64 = (0..2)
            .map(|k| match (ways[t - 1][a].1[k], ways[t][b].1[k]) {
                (Some((before, _)), Some((now, _))) if before != now => THROUGH,
                _ => 0.0,
            })
            .sum();
        turns + through
    });
    for (t, &state) in chosen.iter().enumerate() {
        for &j in &joints {
            points[t][j] = ways[t][state].0[j];
        }
    }
}

/// How deep a bone from `from` to `to` goes into the body around the spine (the middle of the
/// hips to the neck, `radius` thick) in 3D: 0 when it stays out, 1 when it crosses the spine.
fn bone_in_torso(at: &[Option<Vec3>; POINTS], from: Vec3, to: Vec3, radius: f64) -> f64 {
    let (Some(a), Some(b)) = (at[p::MID_HIP], at[p::NECK]) else {
        return 0.0;
    };
    let line = b - a;
    let length = line.dot(line).max(1e-12);
    (1..8)
        .map(|k| {
            let q = from.lerp(to, k as f64 / 8.0);
            let near = a + line * ((q - a).dot(line) / length).clamp(0.0, 1.0);
            let gap = q - near;
            (1.0 - gap.dot(gap).sqrt() / radius).max(0.0)
        })
        .fold(0.0, f64::max)
}

/// Chooses the depth signs of both legs together (sixteen ways in each picture) for the whole
/// video, so that besides the rules and smooth motion, the centre of mass stays
/// over the feet, the foot that is higher in the picture is the farther one ([`feet_cost`]) and a bone seldom changes its sign ([`FLIP`]); then places the knees and the
/// ankles.
fn solve_legs(
    frames: &[Points],
    scale: &[f64],
    (height, up): (f64, Vec3),
    lengths: &[f64],
    (torsos, learned): (&[Torso], Option<&[[f64; POINTS]]>),
    points: &mut [[Option<Vec3>; POINTS]],
) {
    let candidates: Vec<[[Vec3; 2]; 4]> = frames
        .iter()
        .zip(scale)
        .map(|(frame, &s)| {
            LEGS.map(|at| {
                let bone = &LIMBS[at];
                [1.0, -1.0]
                    .map(|sign| direction(frame, bone.parent, bone.child, s, lengths[at], sign))
            })
        })
        .collect();
    let sign_of = |state: usize, bone: usize| (state >> bone) & 1;
    let placed = |t: usize, state: usize| -> [Option<Vec3>; POINTS] {
        let mut at = points[t];
        for (k, &leg) in LEGS.iter().enumerate() {
            let bone = &LIMBS[leg];
            let seen = frames[t][bone.child].score > 0.0 && frames[t][bone.parent].score > 0.0;
            at[bone.child] = match (seen, at[bone.parent]) {
                (true, Some(parent)) => Some(parent + candidates[t][k][sign_of(state, k)]),
                _ => None,
            };
        }
        at
    };
    // Along the line of sight, level with the floor.
    let sight = Vec3::new(0.0, 0.0, 1.0)
        .without(up)
        .normalized()
        .unwrap_or(Vec3::new(0.0, 0.0, 1.0));
    let unary: Vec<Vec<f64>> = (0..frames.len())
        .map(|t| {
            let depths = learned.and_then(|all| all.get(t));
            (0..16)
                .map(|state| {
                    let at = placed(t, state);
                    let bones: f64 = LEGS
                        .iter()
                        .enumerate()
                        .map(|(k, &leg)| {
                            let bone = &LIMBS[leg];
                            let dir = candidates[t][k][sign_of(state, k)];
                            let weight = frames[t][bone.child].score.clamp(0.1, 1.0);
                            (rule_cost(bone, dir, &torsos[t], &at, height)
                                + lean_cost(dir, sight)
                                + learned_cost(depths, bone.parent, bone.child, dir, height))
                                * weight
                        })
                        .sum();
                    let off = off_balance(&at, height, up).unwrap_or(0.0);
                    bones + BALANCE * (off / 0.1).min(3.0) + feet_cost(&at)
                })
                .collect()
        })
        .collect();
    let chosen = viterbi(&unary, |t, a, b| {
        (0..4)
            .map(|k| {
                unit_change(
                    candidates[t - 1][k][sign_of(a, k)],
                    candidates[t][k][sign_of(b, k)],
                )
            })
            .sum::<f64>()
            * SMOOTHNESS
            + FLIP * f64::from((a ^ b).count_ones())
    });
    let chosen: Vec<[Option<Vec3>; POINTS]> = chosen
        .iter()
        .enumerate()
        .map(|(t, &state)| placed(t, state))
        .collect();
    points.copy_from_slice(&chosen);
}

/// What the depths of the two ankles cost against the floor. The camera is above the floor, so of
/// two feet that stand, the one farther away is higher in the picture. Where the legs cross in the
/// picture, this tells the leg in front from the one behind. A foot that is much higher than the
/// other one is lifted, and tells nothing.
fn feet_cost(at: &[Option<Vec3>; POINTS]) -> f64 {
    let (Some(left), Some(right)) = (at[p::LEFT_ANKLE], at[p::RIGHT_ANKLE]) else {
        return 0.0;
    };
    // y goes down and z goes away.
    let line = left - right;
    let (height, (from, to)) = (line.y.abs(), FEET_LIFTED);
    let tells = (height / FEET_CLEAR).min(1.0) * ((to - height) / (to - from)).clamp(0.0, 1.0);
    let wrong = (line.z * line.y.signum() / FEET_APART).clamp(0.0, 1.0);
    FEET * tells * wrong
}

/// What a leg bone costs for reaching along the line of sight, level with the floor (`sight`):
/// of two depths that the picture allows, the one that keeps the bone nearer to the plane that
/// faces the camera costs less, so a leg that looks straight up and down stands straight up and
/// down, and the legs of a person standing still do not open like scissors in depth.
fn lean_cost(dir: Vec3, sight: Vec3) -> f64 {
    dir.normalized()
        .map_or(0.0, |unit| LEAN * unit.dot(sight).abs())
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

/// What a bone direction from keypoint `a` to `b` costs against the depth map of its picture: a
/// bone that points away from the camera where the map says its end is nearer (or the other way
/// round) costs up to [`MAP`], more the more it points along the line of sight and the clearer
/// the map is.
fn map_cost(near: Option<&[Option<f64>; POINTS]>, a: usize, b: usize, dir: Vec3) -> f64 {
    let Some((Some(from), Some(to))) = near.map(|n| (n[a], n[b])) else {
        return 0.0;
    };
    let Some(unit) = dir.normalized() else {
        return 0.0;
    };
    let says = to - from;
    // In the camera frame z points away: a bone whose end is nearer has a negative z.
    if unit.z * says > 0.0 {
        MAP * (says.abs() / MAP_CLEAR).min(1.0) * unit.z.abs()
    } else {
        0.0
    }
}

/// What a bone direction from keypoint `a` to `b` costs against the depths that the depth model
/// for keypoints gives for its picture (`depths`, in metres, larger is farther): a bone that
/// points away from the camera where the model puts its end nearer (or the other way round) costs
/// up to [`LEARNED`], more the more it points along the line of sight and the larger the depth
/// difference of the model is against [`LEARNED_CLEAR`] of the body `height`.
fn learned_cost(depths: Option<&[f64; POINTS]>, a: usize, b: usize, dir: Vec3, height: f64) -> f64 {
    let (Some(depths), Some(unit)) = (depths, dir.normalized()) else {
        return 0.0;
    };
    let says = depths[b] - depths[a];
    if unit.z * says < 0.0 {
        LEARNED * (says.abs() / (LEARNED_CLEAR * height)).min(1.0) * unit.z.abs()
    } else {
        0.0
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
        world[p::LEFT_ELBOW] = at(0.1467, 0.1397, 0.0417);
        world[p::LEFT_WRIST] = at(0.1467, 0.038, 0.1619);
        world[p::RIGHT_ELBOW] = at(-0.1467, 0.1397, 0.0417);
        world[p::RIGHT_WRIST] = at(-0.1467, 0.038, 0.1619);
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
    fn a_torso_that_bends_towards_its_front_costs_less_than_one_that_bends_back() {
        let nothing = [Point2 {
            x: 0.0,
            y: 0.0,
            score: 0.0,
        }; POINTS];
        // The left hip is on the right of the picture: the person faces the camera (-z).
        let across = Vec3::new(0.3, 0.0, 0.0);
        let cost = |depth: f64| {
            let bones = [across, across, Vec3::new(0.0, -0.4, depth)];
            torso_cost(&nothing, 200.0, 1.7, &bones)
        };
        assert!(cost(-0.2) + 1.0 < cost(0.2), "{} {}", cost(-0.2), cost(0.2));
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
    fn the_depth_map_decides_a_hand_held_behind_the_elbow() {
        // The right hand behind the elbow: the rules rather put it in front.
        let frames: Vec<(Points, [Vec3; POINTS])> = (0..30)
            .map(|t| {
                let (mut picture, mut world) = person(-0.3 + f64::from(t) * 0.02, 0.3);
                let h = 1.7;
                let behind = world[p::RIGHT_ELBOW] + Vec3::new(0.0, 0.1 * h, 0.091 * h);
                world[p::RIGHT_WRIST] = behind;
                picture[p::RIGHT_WRIST] = Point2 {
                    x: 300.0 + behind.x * 200.0,
                    y: 400.0 + behind.y * 200.0,
                    score: 0.9,
                };
                (picture, world)
            })
            .collect();
        let pictures: Vec<Points> = frames.iter().map(|(picture, _)| *picture).collect();
        let times: Vec<u64> = (0..pictures.len() as u64).map(|t| t * 33).collect();
        let nearness: Vec<[Option<f64>; POINTS]> = frames
            .iter()
            .map(|(picture, world)| {
                let mut near = [None; POINTS];
                for i in 0..POINTS {
                    if picture[i].score > 0.0 {
                        near[i] = Some(-world[i].z / 0.5);
                    }
                }
                near
            })
            .collect();
        let error = |lifted: &Lifted| -> f64 {
            frames
                .iter()
                .enumerate()
                .map(|(t, (_, world))| {
                    let found = lifted.points[t][p::RIGHT_WRIST].unwrap();
                    (found.z - (world[p::RIGHT_WRIST].z - world[p::MID_HIP].z)).abs()
                })
                .fold(0.0, f64::max)
        };
        let guessed = error(&lift_depth(&times, &pictures, 1.7, None, None));
        let measured = error(&lift_depth(&times, &pictures, 1.7, Some(&nearness), None));
        // The depth model for keypoints decides it as well, without the map.
        let depths: Vec<[f64; POINTS]> = frames
            .iter()
            .map(|(_, world)| std::array::from_fn(|i| world[i].z - world[p::MID_HIP].z))
            .collect();
        let learned = error(&lift_depth(&times, &pictures, 1.7, None, Some(&depths)));
        assert!(
            learned < 0.05,
            "the worst wrist depth error with the depth model was {learned} m"
        );
        assert!(guessed > 0.15, "the rules alone got it right: {guessed}");
        assert!(
            measured < 0.05,
            "the worst wrist depth error with the map was {measured} m"
        );
    }

    #[test]
    fn a_bone_against_the_depth_model_costs_more_the_clearer_the_model_is() {
        let mut depths = [0.0; POINTS];
        depths[p::LEFT_KNEE] = -0.3;
        let away = Vec3::new(0.0, 0.3, 0.3);
        let near = Vec3::new(0.0, 0.3, -0.3);
        let cost = |depths: &[f64; POINTS], dir| {
            learned_cost(Some(depths), p::LEFT_HIP, p::LEFT_KNEE, dir, 1.7)
        };
        assert_eq!(cost(&depths, near), 0.0);
        let clear = cost(&depths, away);
        assert!((clear - LEARNED * (0.5_f64).sqrt()).abs() < 1e-9, "{clear}");
        depths[p::LEFT_KNEE] = -0.03;
        assert!(cost(&depths, away) < clear / 5.0);
        assert_eq!(
            learned_cost(None, p::LEFT_HIP, p::LEFT_KNEE, away, 1.7),
            0.0
        );
    }

    #[test]
    fn of_two_standing_feet_the_higher_one_in_the_picture_is_farther_away() {
        let feet = |height: f64, depth: f64| {
            let mut at = [None; POINTS];
            at[p::LEFT_ANKLE] = Some(Vec3::new(0.1, 0.8 - height, 3.0 + depth));
            at[p::RIGHT_ANKLE] = Some(Vec3::new(0.0, 0.8, 3.0));
            feet_cost(&at)
        };
        assert_eq!(feet(0.06, 0.25), 0.0);
        assert_eq!(feet(0.06, -0.25), FEET);
        assert_eq!(feet(-0.06, 0.25), FEET);
        // Level feet tell nothing, and neither does a kick.
        assert_eq!(feet(0.0, -0.25), 0.0);
        assert_eq!(feet(0.5, -0.25), 0.0);
        assert_eq!(feet_cost(&[None; POINTS]), 0.0);
    }

    #[test]
    fn a_forearm_from_behind_the_back_to_the_front_crosses_the_torso() {
        let mut at = [None; POINTS];
        at[p::MID_HIP] = Some(Vec3::new(0.0, 0.0, 0.0));
        at[p::NECK] = Some(Vec3::new(0.0, -0.5, 0.0));
        let through = bone_in_torso(
            &at,
            Vec3::new(0.0, -0.3, 0.2),
            Vec3::new(0.05, -0.3, -0.2),
            0.12,
        );
        let beside = bone_in_torso(
            &at,
            Vec3::new(0.3, -0.3, 0.2),
            Vec3::new(0.3, -0.3, -0.2),
            0.12,
        );
        assert!(through > 0.5, "{through}");
        assert_eq!(beside, 0.0);
    }

    #[test]
    fn a_point_over_the_torso_has_a_side_and_a_depth_inside() {
        let mut at = [None; POINTS];
        at[p::MID_HIP] = Some(Vec3::new(0.0, 0.0, 0.0));
        at[p::NECK] = Some(Vec3::new(0.0, -0.5, 0.0));
        let reach = 0.15;
        assert_eq!(
            torso_side(&at, Vec3::new(0.0, -0.2, 0.0), reach),
            Some((1.0, 1.0))
        );
        assert_eq!(
            torso_side(&at, Vec3::new(0.0, -0.2, -0.3), reach),
            Some((-1.0, 0.0))
        );
        assert_eq!(torso_side(&at, Vec3::new(0.3, -0.2, 0.0), reach), None);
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
        let times: Vec<u64> = (0..pictures.len() as u64).map(|t| t * 33).collect();
        let lifted = lift_depth(&times, &pictures, 1.7, None, None);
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

    /// Pictures with only a hip and a knee, the thigh at the depths `depths`, 33 ms apart.
    fn thighs(depths: &[f64]) -> (Vec<u64>, Vec<[Option<Vec3>; POINTS]>) {
        let points = depths
            .iter()
            .map(|&depth| {
                let mut at = [None; POINTS];
                at[p::LEFT_HIP] = Some(Vec3::new(0.1, 0.0, 0.0));
                at[p::LEFT_KNEE] = Some(Vec3::new(0.1, 0.3, depth));
                at
            })
            .collect();
        ((0..depths.len() as u64).map(|t| t * 33).collect(), points)
    }

    #[test]
    fn a_bone_that_looks_flat_for_one_picture_keeps_its_depth() {
        let mut depths = [0.3; 15];
        depths[7] = 0.0;
        let (times, mut points) = thighs(&depths);
        steady_depths(&times, &mut points);
        for (t, at) in points.iter().enumerate() {
            let knee = at[p::LEFT_KNEE].unwrap();
            assert!((knee.z - 0.3).abs() < 0.03, "picture {t}: {}", knee.z);
            assert_eq!((knee.x, knee.y), (0.1, 0.3));
        }
    }

    #[test]
    fn a_bone_that_swings_through_the_flat_keeps_its_swing() {
        let depths: Vec<f64> = (0..21).map(|t| -0.3 + 0.03 * f64::from(t)).collect();
        let (times, mut points) = thighs(&depths);
        steady_depths(&times, &mut points);
        for (t, at) in points.iter().enumerate().take(18).skip(3) {
            let found = at[p::LEFT_KNEE].unwrap().z;
            assert!((found - depths[t]).abs() < 0.06, "picture {t}: {found}");
        }
        assert!(points[3][p::LEFT_KNEE].unwrap().z < -0.15);
        assert!(points[17][p::LEFT_KNEE].unwrap().z > 0.15);
    }
}
