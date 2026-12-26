use serde_json::{json, Value};

use crate::features::skeleton::{body, Motion};
use crate::shared::geometry::{Quat, Vec3};
use crate::shared::gltf::Glb;

use super::bone_names_policy::{match_bones, Matched};

/// The place, turn and size of a node (glTF nodes may only be scaled the same on every axis here).
#[derive(Debug, Clone, Copy)]
struct Place {
    t: Vec3,
    r: Quat,
    s: f64,
}

impl Place {
    const ORIGIN: Place = Place {
        t: Vec3 { x: 0.0, y: 0.0, z: 0.0 },
        r: Quat::IDENTITY,
        s: 1.0,
    };

    /// `local` placed inside `self`.
    fn then(self, local: Place) -> Place {
        Place {
            t: self.t + self.r.rotate(local.t * self.s),
            r: (self.r * local.r).normalized(),
            s: self.s * local.s,
        }
    }

    /// A point of the world in the frame of `self`.
    fn inside(self, point: Vec3) -> Vec3 {
        self.r.conjugate().rotate(point - self.t) * (1.0 / self.s.max(1e-9))
    }
}

/// What came of animating a model.
#[derive(Debug, Clone)]
pub struct Retargeted {
    /// The model with the new animation, as GLB bytes.
    pub bytes: Vec<u8>,
    /// How the joints were matched.
    pub matched: Matched,
    /// Our joints that drive a node of the model.
    pub driven: Vec<&'static str>,
    /// Our main joints the model has no node for.
    pub missing: Vec<&'static str>,
}

/// Animates a provided model with the motion: every node matched to one of our joints is turned
/// so that its bone points where ours points, and the hips move as ours do, scaled by the model's
/// hip height. A foot is turned so that its sole lies as ours does: a foot that is flat on the
/// floor in the motion stays as flat as the model's rest pose has it. When the model's hips are
/// narrower than ours, its legs open by the difference, so that feet that stand side by side do not
/// end up inside each other. The model keeps its own rest pose, meshes and skin; its own animations
/// are replaced.
///
/// The model may stand in a T-pose or an A-pose and face any way about the vertical: its facing is
/// read from its hips (or shoulders). A node that is not matched keeps its rest turn.
///
/// # Parameters
///
/// - `model`: the bytes of a `.glb` file (glTF 2.0 with its buffer inside).
/// - `motion`: the animation.
/// - `mapping`: our joint names to the model's node names, when the names do not say.
///
/// # Errors
///
/// A message when the model cannot be read, keeps its data in other files, or has no hips that
/// can be found.
pub fn retarget(model: &[u8], motion: &Motion, mapping: Option<&Value>) -> Result<Retargeted, String> {
    let mut glb = Glb::parse(model)?;
    let buffers = glb.json["buffers"].as_array().cloned().unwrap_or_default();
    if buffers.len() > 1 || buffers.iter().any(|buffer| buffer.get("uri").is_some()) {
        return Err("the model keeps its data in other files: give a .glb with everything inside".into());
    }
    let joints = &motion.joints;
    let (nodes_of, matched) = match_bones(&glb.json, joints, mapping)?;
    let Some(hips_node) = nodes_of[body::HIPS] else {
        return Err("no hips were found in the model: name its bones the Mixamo way, use a VRM model, or give a mapping".into());
    };
    let count = glb.json["nodes"].as_array().map_or(0, Vec::len);
    let local: Vec<Place> = (0..count).map(|at| local_place(&glb.json["nodes"][at])).collect();
    let parent = parents(&glb.json, count);
    let order = top_down(&parent);
    let mut rest = vec![Place::ORIGIN; count];
    for &at in &order {
        rest[at] = parent[at].map_or(Place::ORIGIN, |p| rest[p]).then(local[at]);
    }
    let position = |joint: usize| nodes_of[joint].map(|node| rest[node].t);
    // The yaw that turns the model to face +Z, as our skeleton does.
    let facing = facing_turn(
        position(14).zip(position(18)).or(position(7).zip(position(11))),
        position(body::HIPS).zip(position(body::HEAD).or(position(body::NECK))),
    );
    let aligned = |v: Vec3| facing.rotate(v);
    // For each of our joints: the turn from the model's rest bone to our rest bone.
    let mut to_ours = vec![None; joints.len()];
    for (j, joint) in joints.iter().enumerate() {
        let Some(node) = nodes_of[j] else { continue };
        // The child that lies along the joint: of a hand the middle finger, not the thumb.
        let along = |c: usize| motion.offset(c).normalized().map_or(-1.0, |v| v.dot(joint.primary));
        let child = (0..joints.len())
            .filter(|&c| joints[c].parent == Some(j) && nodes_of[c].is_some())
            .max_by(|&a, &b| along(a).total_cmp(&along(b)))
            .and_then(|c| nodes_of[c]);
        let bone = child
            .map(|c| aligned(rest[c].t - rest[node].t))
            .filter(|v| v.length() > 1e-6)
            .or_else(|| joint.parent.and_then(|p| to_ours[p].map(|(_, dir): (Quat, Vec3)| dir)))
            .unwrap_or(joint.primary);
        // A foot is aimed by its sole, which lies flat in the rest pose. The line from the ankle
        // to the toes slopes down, more so on a model with a high ankle: aimed as a bone, it
        // would lift the toes and push the heel into the floor.
        let sole = Vec3::new(bone.x, 0.0, bone.z);
        let bone = if FEET.contains(&j) && sole.length() > 1e-6 {
            sole
        } else {
            bone
        };
        let turn = Quat::between_frames(bone, joint.secondary, joint.primary, joint.secondary, joint.secondary);
        to_ours[j] = Some((turn, bone));
    }
    let joint_of: Vec<Option<usize>> = (0..count)
        .map(|node| nodes_of.iter().position(|&n| n == Some(node)))
        .collect();
    let floor = (0..count)
        .map(|at| aligned(rest[at].t).y)
        .fold(f64::INFINITY, f64::min);
    let hips_rest = aligned(rest[hips_node].t);
    let scale = (hips_rest.y - floor).max(1e-6) / motion.offset(0).y;
    let animated: Vec<usize> = (0..count).filter(|&n| joint_of[n].is_some()).collect();
    // The model's feet: the nodes of our ankles and toes and every node below them (a toe end).
    // Its legs are not as long as ours, so the hips are raised or lowered in each picture until
    // the lowest of them is as high as it is in the rest pose: on the floor, never in it.
    let feet: Vec<usize> = (0..count)
        .filter(|&node| {
            let mut at = Some(node);
            while let Some(n) = at {
                if joint_of[n].is_some_and(|j| FEET.contains(&j)) {
                    return true;
                }
                at = parent[n];
            }
            false
        })
        .collect();
    let foot_rest = feet
        .iter()
        .map(|&n| aligned(rest[n].t).y)
        .fold(f64::INFINITY, f64::min);
    let mut turns: Vec<Vec<f32>> = vec![Vec::new(); count];
    let mut hips_places: Vec<f32> = Vec::new();
    for t in 0..motion.times_ms.len() {
        // Every node of the model, with the left and the right leg opened by a turn of their own.
        let pose = |opened: [Quat; 2]| {
            let mut now = vec![Place::ORIGIN; count];
            for &at in &order {
                let above = parent[at].map_or(Place::ORIGIN, |p| now[p]);
                let mut place = above.then(local[at]);
                if let Some((j, (turn, _))) = joint_of[at].and_then(|j| Some((j, to_ours[j]?))) {
                    let leg = LEGS.iter().position(|[hip, knee, _]| j == *hip || j == *knee);
                    let open = leg.map_or(Quat::IDENTITY, |side| opened[side]);
                    let delta = open * motion.global[t][j] * turn;
                    place.r = (facing.conjugate() * delta * facing * rest[at].r).normalized();
                }
                if at == hips_node {
                    let root = motion.root[t];
                    let wanted = Vec3::new(
                        hips_rest.x + root.x * scale,
                        floor + root.y * scale,
                        hips_rest.z + root.z * scale,
                    );
                    place.t = facing.conjugate().rotate(wanted);
                }
                now[at] = place;
            }
            now
        };
        let ours = motion.global[t][body::HIPS].rotate(motion.offset(LEGS[0][0]) - motion.offset(LEGS[1][0])) * scale;
        let now = pose([Quat::IDENTITY; 2]);
        let opened = legs_opened(ours, |joint| nodes_of[joint].map(|node| aligned(now[node].t)));
        let now = opened.map_or(now, pose);
        for &at in &animated {
            let above = parent[at].map_or(Quat::IDENTITY, |p| now[p].r);
            let turn_here = (above.conjugate() * now[at].r).normalized();
            turns[at].extend([turn_here.x, turn_here.y, turn_here.z, turn_here.w].map(|v| v as f32));
        }
        // Raise or lower the hips (and so the whole body) to put the lowest foot node on the
        // floor, as our own path keeps our lowest foot on it.
        let lowest = feet
            .iter()
            .map(|&n| aligned(now[n].t).y)
            .fold(f64::INFINITY, f64::min);
        let lift = if lowest.is_finite() && foot_rest.is_finite() {
            foot_rest - lowest
        } else {
            0.0
        };
        let hips_world = now[hips_node].t + facing.conjugate().rotate(Vec3::new(0.0, lift, 0.0));
        let inside = parent[hips_node].map_or(Place::ORIGIN, |p| now[p]).inside(hips_world);
        hips_places.extend([inside.x, inside.y, inside.z].map(|v| v as f32));
    }
    write_animation(&mut glb, motion, &animated, &turns, hips_node, &hips_places, &local);
    let driven = (0..joints.len()).filter(|&j| nodes_of[j].is_some()).map(|j| joints[j].name).collect();
    let missing = (0..22.min(joints.len()))
        .filter(|&j| nodes_of[j].is_none() && j != body::HEAD_TOP)
        .map(|j| joints[j].name)
        .collect();
    Ok(Retargeted {
        bytes: glb.to_bytes(),
        matched,
        driven,
        missing,
    })
}

/// Our ankle and toe joints: the left and right feet and toe bases.
const FEET: [usize; 4] = [16, 17, 20, 21];

/// Our hip, knee and ankle joints of the left and of the right leg.
const LEGS: [[usize; 3]; 2] = [[14, 15, 16], [18, 19, 20]];

/// The turns that open the legs of a model whose hips are narrower than ours, the left and then the
/// right, so that its ankles are as far apart as ours. `ours` is the line from our right hip to our
/// left one at the size of the model and `place` tells where the model has a joint. `None` when its
/// hips are as wide as ours, or when it has no such joints.
fn legs_opened(ours: Vec3, place: impl Fn(usize) -> Option<Vec3>) -> Option<[Quat; 2]> {
    let left = ours.normalized()?;
    let narrow = ours.length() - (place(LEGS[0][0])? - place(LEGS[1][0])?).dot(left);
    if narrow < 1e-4 {
        return None;
    }
    let open = |[hip, _, ankle]: [usize; 3], by: Vec3| {
        let leg = place(ankle)? - place(hip)?;
        let wanted = leg + by;
        let axis = leg.cross(wanted);
        Some(Quat::from_axis_angle(axis.normalized()?, axis.length().atan2(leg.dot(wanted))))
    };
    Some([open(LEGS[0], left * (narrow / 2.0))?, open(LEGS[1], left * (-narrow / 2.0))?])
}

/// Replaces the model's animations with ours. A node given as a matrix is rewritten as a place,
/// a turn and a size, because glTF animates only those.
fn write_animation(
    glb: &mut Glb,
    motion: &Motion,
    animated: &[usize],
    turns: &[Vec<f32>],
    hips: usize,
    hips_places: &[f32],
    local: &[Place],
) {
    glb.json.as_object_mut().map(|root| root.remove("animations"));
    let first = motion.times_ms.first().copied().unwrap_or(0);
    let times: Vec<f32> = motion.times_ms.iter().map(|&t| (t - first) as f32 / 1000.0).collect();
    let input = glb.add_floats(&times, "SCALAR", None, true);
    let mut samplers = Vec::new();
    let mut channels = Vec::new();
    for &node in animated {
        if let Some(matrix_node) = glb.json["nodes"][node].as_object_mut() {
            if matrix_node.remove("matrix").is_some() {
                let place = local[node];
                matrix_node.insert("translation".into(), json!([place.t.x, place.t.y, place.t.z]));
                matrix_node.insert("rotation".into(), json!([place.r.x, place.r.y, place.r.z, place.r.w]));
                matrix_node.insert("scale".into(), json!([place.s, place.s, place.s]));
            }
        }
        let output = glb.add_floats(&turns[node], "VEC4", None, false);
        channels.push(json!({ "sampler": samplers.len(), "target": { "node": node, "path": "rotation" } }));
        samplers.push(json!({ "input": input, "output": output, "interpolation": "LINEAR" }));
    }
    let output = glb.add_floats(hips_places, "VEC3", None, false);
    channels.push(json!({ "sampler": samplers.len(), "target": { "node": hips, "path": "translation" } }));
    samplers.push(json!({ "input": input, "output": output, "interpolation": "LINEAR" }));
    glb.push(
        "animations",
        json!({ "name": format!("person {}", motion.person), "samplers": samplers, "channels": channels }),
    );
}

/// The yaw (about +Y) that turns the model's front to +Z: the front is its left (`left`, from the
/// right hip or arm to the left one) crossed with its up (`up`, from the hips to the head).
fn facing_turn(left: Option<(Vec3, Vec3)>, up: Option<(Vec3, Vec3)>) -> Quat {
    let vertical = Vec3::new(0.0, 1.0, 0.0);
    let front = match (left, up) {
        (Some((l, r)), Some((hips, head))) => (l - r).cross(head - hips),
        (Some((l, r)), None) => (l - r).cross(vertical),
        _ => return Quat::IDENTITY,
    };
    let flat = Vec3::new(front.x, 0.0, front.z);
    if flat.normalized().is_none() {
        return Quat::IDENTITY;
    }
    Quat::between_frames(flat, vertical, Vec3::new(0.0, 0.0, 1.0), vertical, vertical)
}

/// The place of a node in its parent, from its `matrix` or its `translation`, `rotation` and
/// `scale` (a size that differs by axis is taken as the mean).
fn local_place(node: &Value) -> Place {
    let numbers = |key: &str| -> Option<Vec<f64>> {
        node[key].as_array().map(|list| list.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect())
    };
    if let Some(m) = numbers("matrix").filter(|m| m.len() == 16) {
        let columns = [
            Vec3::new(m[0], m[1], m[2]),
            Vec3::new(m[4], m[5], m[6]),
            Vec3::new(m[8], m[9], m[10]),
        ];
        let sizes = columns.map(|c| c.length());
        let unit = |at: usize| columns[at] * (1.0 / sizes[at].max(1e-12));
        return Place {
            t: Vec3::new(m[12], m[13], m[14]),
            r: Quat::from_columns(unit(0), unit(1), unit(2)).normalized(),
            s: (sizes[0] + sizes[1] + sizes[2]) / 3.0,
        };
    }
    let t = numbers("translation").filter(|v| v.len() == 3).map_or(Vec3::default(), |v| Vec3::new(v[0], v[1], v[2]));
    let r = numbers("rotation").filter(|v| v.len() == 4).map_or(Quat::IDENTITY, |v| {
        Quat { x: v[0], y: v[1], z: v[2], w: v[3] }.normalized()
    });
    let s = numbers("scale").filter(|v| v.len() == 3).map_or(1.0, |v| (v[0] + v[1] + v[2]) / 3.0);
    Place { t, r, s }
}

/// The parent of every node.
fn parents(document: &Value, count: usize) -> Vec<Option<usize>> {
    let mut parent = vec![None; count];
    for at in 0..count {
        for child in document["nodes"][at]["children"].as_array().into_iter().flatten() {
            if let Some(c) = child.as_u64().map(|c| c as usize).filter(|&c| c < count) {
                parent[c] = Some(at);
            }
        }
    }
    parent
}

/// The nodes with every parent before its children.
fn top_down(parent: &[Option<usize>]) -> Vec<usize> {
    let mut order = Vec::with_capacity(parent.len());
    let mut stack: Vec<usize> = (0..parent.len()).filter(|&at| parent[at].is_none()).rev().collect();
    while let Some(at) = stack.pop() {
        order.push(at);
        stack.extend((0..parent.len()).filter(|&c| parent[c] == Some(at)).rev());
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::skeleton;

    /// A model of our own skeleton (Mixamo names, a `mixamorig:` prefix, under an armature node
    /// scaled 0.01 and turned to face -Z, as many exported models are).
    fn model_of(joints: &[crate::features::skeleton::JointSpec]) -> Vec<u8> {
        let mut glb = Glb::new();
        glb.push(
            "nodes",
            json!({ "name": "Armature", "scale": [0.01, 0.01, 0.01], "rotation": [0.0, 1.0, 0.0, 0.0], "children": [1] }),
        );
        for (at, joint) in joints.iter().enumerate() {
            let parent = joint.parent.map_or(Vec3::default(), |p| joints[p].rest);
            let offset = (joint.rest - parent) * 170.0;
            let children: Vec<usize> = (0..joints.len()).filter(|&c| joints[c].parent == Some(at)).map(|c| c + 1).collect();
            let mut node = json!({ "name": format!("mixamorig:{}", joint.name), "translation": [offset.x, offset.y, offset.z] });
            if !children.is_empty() {
                node["children"] = json!(children);
            }
            glb.push("nodes", node);
        }
        glb.json["scenes"] = json!([{ "nodes": [0] }]);
        glb.to_bytes()
    }

    #[test]
    fn a_model_of_our_skeleton_facing_away_moves_as_ours_does() {
        let joints = skeleton(false);
        let count = joints.len();
        // The left forearm turned to point straight forwards (+Z), the hips half a metre to the left.
        let bend = Quat::between_frames(
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        );
        let mut global = vec![Quat::IDENTITY; count];
        global[8] = bend;
        global[9] = bend;
        let motion = Motion {
            person: 1,
            joints: joints.clone(),
            height: 1.7,
            times_ms: vec![0, 100],
            local: vec![vec![Quat::IDENTITY; count]; 2],
            global: vec![global.clone(), global],
            root: vec![Vec3::new(0.5, 0.53 * 1.7, 0.0); 2],
            tilt: 0.0,
        };
        let done = retarget(&model_of(&joints), &motion, None).unwrap();
        assert_eq!(done.matched, Matched::Names);
        assert!(done.missing.is_empty(), "{:?}", done.missing);
        let glb = Glb::parse(&done.bytes).unwrap();
        let animation = &glb.json["animations"][0];
        // Follow the animated model at the first picture: where is the left hand?
        let count_nodes = glb.json["nodes"].as_array().unwrap().len();
        let mut local: Vec<Place> = (0..count_nodes).map(|at| local_place(&glb.json["nodes"][at])).collect();
        for channel in animation["channels"].as_array().unwrap() {
            let node = channel["target"]["node"].as_u64().unwrap() as usize;
            let sampler = &animation["samplers"][channel["sampler"].as_u64().unwrap() as usize];
            let values = glb.floats(sampler["output"].as_u64().unwrap() as usize).unwrap();
            let v: Vec<f64> = values.iter().map(|&x| f64::from(x)).collect();
            match channel["target"]["path"].as_str().unwrap() {
                "rotation" => local[node].r = Quat { x: v[0], y: v[1], z: v[2], w: v[3] },
                _ => local[node].t = Vec3::new(v[0], v[1], v[2]),
            }
        }
        let parent = parents(&glb.json, count_nodes);
        let mut world = vec![Place::ORIGIN; count_nodes];
        for at in top_down(&parent) {
            world[at] = parent[at].map_or(Place::ORIGIN, |p| world[p]).then(local[at]);
        }
        // Node = joint + 1. The model faces -Z, so its "forward" is -Z and its left is -X.
        let forearm = world[10].t - world[9].t;
        let forearm = forearm.normalized().unwrap();
        assert!((forearm - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-6, "{forearm:?}");
        let upper_arm = (world[9].t - world[8].t).normalized().unwrap();
        assert!((upper_arm - Vec3::new(-1.0, 0.0, 0.0)).length() < 1e-6, "{upper_arm:?}");
        // Our feet are flat, so the model's feet stay as its rest pose has them: the toes on the
        // floor (the lowest foot node, at its rest height, 0) and the ankles above them.
        let lowest = [17, 18, 21, 22].iter().map(|&n| world[n].t.y).fold(f64::INFINITY, f64::min);
        assert!(lowest.abs() < 1e-6, "{lowest}");
        for (ankle, toes) in [(17, 18), (21, 22)] {
            let rise = world[ankle].t.y - world[toes].t.y;
            assert!((rise - 0.039 * 1.7).abs() < 1e-6, "the ankle is {rise} m above the toes");
        }
        let hips = world[1].t;
        assert!(
            (hips - Vec3::new(-0.5, 0.53 * 1.7, 0.0)).length() < 1e-6,
            "{hips:?}"
        );
    }

    #[test]
    fn a_model_with_fingers_keeps_its_hands_straight_when_ours_are() {
        let joints = skeleton(true);
        let still = vec![vec![Quat::IDENTITY; joints.len()]];
        let motion = Motion {
            person: 1,
            joints: joints.clone(),
            height: 1.7,
            times_ms: vec![0],
            local: still.clone(),
            global: still,
            root: vec![Vec3::new(0.0, 0.53 * 1.7, 0.0)],
            tilt: 0.0,
        };
        let done = retarget(&model_of(&joints), &motion, None).unwrap();
        let glb = Glb::parse(&done.bytes).unwrap();
        let animation = &glb.json["animations"][0];
        let mut hands = 0;
        for channel in animation["channels"].as_array().unwrap() {
            let node = channel["target"]["node"].as_u64().unwrap() as usize;
            let name = glb.json["nodes"][node]["name"].as_str().unwrap();
            if !name.ends_with("Hand") {
                continue;
            }
            hands += 1;
            let sampler = &animation["samplers"][channel["sampler"].as_u64().unwrap() as usize];
            let turn = glb.floats(sampler["output"].as_u64().unwrap() as usize).unwrap();
            let degrees = 2.0 * f64::from(turn[3].abs().min(1.0)).acos().to_degrees();
            assert!(degrees < 2.0, "{name} is turned by {degrees} degrees");
        }
        assert_eq!(hands, 2);
    }

    #[test]
    fn only_a_model_with_narrower_hips_opens_its_legs_until_its_ankles_are_as_far_apart_as_ours() {
        // The hips 0.1 m apart, the right leg straight down and the left one a little forward.
        let place = |joint: usize| {
            Some(match joint {
                14 => Vec3::new(0.05, 0.9, 0.0),
                16 => Vec3::new(0.05, 0.1, 0.2),
                18 => Vec3::new(-0.05, 0.9, 0.0),
                _ => Vec3::new(-0.05, 0.1, 0.0),
            })
        };
        let [left, right] = legs_opened(Vec3::new(0.18, 0.0, 0.0), place).unwrap();
        let ankle = |turn: Quat, hip: usize| {
            let (hip, ankle) = (place(hip).unwrap(), place(hip + 2).unwrap());
            hip + turn.rotate(ankle - hip)
        };
        let gap = ankle(left, 14) - ankle(right, 18);
        assert!((gap - Vec3::new(0.18, 0.0, 0.2)).length() < 1e-3, "{gap:?}");

        assert!(legs_opened(Vec3::new(0.1, 0.0, 0.0), place).is_none());
        assert!(legs_opened(Vec3::new(0.06, 0.0, 0.0), place).is_none());
        assert!(legs_opened(Vec3::new(0.18, 0.0, 0.0), |_| None).is_none());
    }
}
