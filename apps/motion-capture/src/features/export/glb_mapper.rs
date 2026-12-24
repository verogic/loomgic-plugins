use serde_json::{json, Value};

use crate::features::skeleton::Motion;
use crate::shared::geometry::{Quat, Vec3};
use crate::shared::gltf::{Glb, ARRAY_BUFFER};

/// The thickness of the bones drawn, as a share of the body height.
const BONE_WIDTH: f64 = 0.02;

/// The animation as a GLB model: the skeleton's joints as nodes (in the rest pose), a thin box
/// along each bone so that any viewer shows the body, and one animation that turns every joint
/// and moves the hips.
///
/// # Parameters
///
/// - `motion`: the animation.
///
/// # Returns
///
/// The bytes of the `.glb` file.
pub fn to_glb(motion: &Motion) -> Vec<u8> {
    let mut glb = Glb::new();
    let mesh = add_box(&mut glb);
    let count = motion.joints.len();
    // Joint nodes take the places 0..count, so that a joint's node is its place.
    for at in 0..count {
        let offset = motion.offset(at);
        let joint = &motion.joints[at];
        glb.push(
            "nodes",
            json!({ "name": joint.name, "translation": [offset.x, offset.y, offset.z] }),
        );
    }
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); count];
    for at in 0..count {
        if let Some(parent) = motion.joints[at].parent {
            children[parent].push(at);
        }
    }
    for list in children.iter_mut() {
        for child in list.clone() {
            let along = motion.offset(child);
            if along.length() < 1e-6 {
                continue;
            }
            let visual = glb.push("nodes", bone_node(along, motion.height, mesh));
            list.push(visual);
        }
    }
    for (at, list) in children.iter().enumerate() {
        if !list.is_empty() {
            glb.json["nodes"][at]["children"] = json!(list);
        }
    }
    glb.json["scene"] = json!(0);
    glb.json["scenes"] = json!([{ "nodes": [0] }]);
    add_animation(&mut glb, motion);
    glb.to_bytes()
}

/// A node with the box mesh stretched from the joint to `along` (its child's rest offset).
fn bone_node(along: Vec3, height: f64, mesh: usize) -> Value {
    let length = along.length();
    let turn = Quat::between_frames(
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
        along,
        Vec3::new(0.0, 0.0, 1.0),
        Vec3::new(1.0, 0.0, 0.0),
    );
    let middle = along * 0.5;
    let width = BONE_WIDTH * height;
    json!({
        "mesh": mesh,
        "translation": [middle.x, middle.y, middle.z],
        "rotation": [turn.x, turn.y, turn.z, turn.w],
        "scale": [width, length, width],
    })
}

/// Adds a unit box (from -0.5 to 0.5) with a light grey material and gives the mesh's place.
fn add_box(glb: &mut Glb) -> usize {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
    ];
    for (normal, u, v) in faces {
        let base = (positions.len() / 3) as u16;
        for (a, b) in [(-0.5f32, -0.5f32), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            for k in 0..3 {
                positions.push(normal[k] * 0.5 + u[k] * a + v[k] * b);
                normals.push(normal[k]);
            }
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let position = glb.add_floats(&positions, "VEC3", Some(ARRAY_BUFFER), true);
    let normal = glb.add_floats(&normals, "VEC3", Some(ARRAY_BUFFER), false);
    let index = glb.add_indices(&indices);
    let material = glb.push(
        "materials",
        json!({ "name": "bone", "pbrMetallicRoughness": { "baseColorFactor": [0.8, 0.82, 0.86, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.8 } }),
    );
    glb.push(
        "meshes",
        json!({ "name": "bone", "primitives": [{ "attributes": { "POSITION": position, "NORMAL": normal }, "indices": index, "material": material }] }),
    )
}

/// Adds the animation: the time of each picture from the first, the rotation of every joint node,
/// and the place of the hips.
fn add_animation(glb: &mut Glb, motion: &Motion) {
    let Some(&first) = motion.times_ms.first() else {
        return;
    };
    let times: Vec<f32> = motion
        .times_ms
        .iter()
        .map(|&t| (t - first) as f32 / 1000.0)
        .collect();
    let input = glb.add_floats(&times, "SCALAR", None, true);
    let mut samplers = Vec::new();
    let mut channels = Vec::new();
    for at in 0..motion.joints.len() {
        let rotations: Vec<f32> = motion
            .local
            .iter()
            .flat_map(|frame| {
                let q = frame[at];
                [q.x as f32, q.y as f32, q.z as f32, q.w as f32]
            })
            .collect();
        let output = glb.add_floats(&rotations, "VEC4", None, false);
        channels.push(json!({ "sampler": samplers.len(), "target": { "node": at, "path": "rotation" } }));
        samplers.push(json!({ "input": input, "output": output, "interpolation": "LINEAR" }));
    }
    let places: Vec<f32> = motion
        .root
        .iter()
        .flat_map(|v| [v.x as f32, v.y as f32, v.z as f32])
        .collect();
    let output = glb.add_floats(&places, "VEC3", None, false);
    channels.push(json!({ "sampler": samplers.len(), "target": { "node": 0, "path": "translation" } }));
    samplers.push(json!({ "input": input, "output": output, "interpolation": "LINEAR" }));
    glb.push(
        "animations",
        json!({ "name": format!("person {}", motion.person), "samplers": samplers, "channels": channels }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::skeleton;

    #[test]
    fn the_model_has_a_node_per_joint_a_box_per_bone_and_an_animation() {
        let joints = skeleton(false);
        let count = joints.len();
        let motion = Motion {
            person: 2,
            joints,
            height: 1.7,
            times_ms: vec![1000, 1033],
            local: vec![vec![Quat::IDENTITY; count]; 2],
            global: vec![vec![Quat::IDENTITY; count]; 2],
            root: vec![Vec3::new(0.0, 0.9, 0.0); 2],
            tilt: 0.0,
        };
        let glb = Glb::parse(&to_glb(&motion)).unwrap();
        assert_eq!(glb.json["nodes"][0]["name"], "Hips");
        let nodes = glb.json["nodes"].as_array().unwrap().len();
        assert_eq!(nodes, count + (count - 1));
        let animation = &glb.json["animations"][0];
        assert_eq!(animation["channels"].as_array().unwrap().len(), count + 1);
        let input = animation["samplers"][0]["input"].as_u64().unwrap() as usize;
        assert_eq!(glb.floats(input).unwrap(), vec![0.0, 0.033]);
    }
}
