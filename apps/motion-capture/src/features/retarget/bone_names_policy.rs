use std::collections::HashMap;

use serde_json::Value;

use crate::features::skeleton::JointSpec;

/// The VRM humanoid names of our joints: (our name, VRM 1.0 name, VRM 0.x name).
const VRM: [(&str, &str, &str); 17] = [
    ("Hips", "hips", "hips"),
    ("Spine", "spine", "spine"),
    ("Chest", "chest", "chest"),
    ("Neck", "neck", "neck"),
    ("Head", "head", "head"),
    ("LeftShoulder", "leftShoulder", "leftShoulder"),
    ("LeftArm", "leftUpperArm", "leftUpperArm"),
    ("LeftForeArm", "leftLowerArm", "leftLowerArm"),
    ("LeftHand", "leftHand", "leftHand"),
    ("RightShoulder", "rightShoulder", "rightShoulder"),
    ("RightArm", "rightUpperArm", "rightUpperArm"),
    ("RightForeArm", "rightLowerArm", "rightLowerArm"),
    ("RightHand", "rightHand", "rightHand"),
    ("LeftUpLeg", "leftUpperLeg", "leftUpperLeg"),
    ("LeftLeg", "leftLowerLeg", "leftLowerLeg"),
    ("LeftFoot", "leftFoot", "leftFoot"),
    ("LeftToeBase", "leftToes", "leftToes"),
];
const VRM_RIGHT_LEG: [(&str, &str); 4] = [
    ("RightUpLeg", "rightUpperLeg"),
    ("RightLeg", "rightLowerLeg"),
    ("RightFoot", "rightFoot"),
    ("RightToeBase", "rightToes"),
];

/// Other names a model may give our joints (after a prefix such as `mixamorig:` is taken off).
const ALIASES: [(&str, &[&str]); 3] = [
    ("Chest", &["Spine2", "UpperChest", "Spine02"]),
    ("Spine", &["Spine01", "Spine1"]),
    ("HeadTop_End", &["HeadTop", "Head_end", "HeadTop_End_end"]),
];

/// How the joints of a model were matched to ours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Matched {
    /// By the model's VRM humanoid extension.
    Vrm,
    /// By the names of its nodes (Mixamo names, with any prefix).
    Names,
    /// By the mapping given.
    Mapping,
}

impl Matched {
    /// The word the result uses for it.
    pub fn as_str(&self) -> &'static str {
        match self {
            Matched::Vrm => "vrm",
            Matched::Names => "names",
            Matched::Mapping => "mapping",
        }
    }
}

/// Which node of the model each of our joints drives.
///
/// The order of preference: a `mapping` given by the person (our joint name → node name), then the
/// model's VRM humanoid extension (1.0 or 0.x), then the node names: a name matches when, without
/// any prefix up to `:` or `_` and without case, it is one of ours or a known other name.
///
/// # Parameters
///
/// - `document`: the model's glTF JSON.
/// - `joints`: our skeleton.
/// - `mapping`: an object of our joint names to node names, when one was given.
///
/// # Returns
///
/// The node for each of our joints (`None` when the model has none) and how they were matched.
///
/// # Errors
///
/// A message when the mapping names a joint we do not have or a node the model does not have.
pub fn match_bones(
    document: &Value,
    joints: &[JointSpec],
    mapping: Option<&Value>,
) -> Result<(Vec<Option<usize>>, Matched), String> {
    let nodes = document["nodes"].as_array().cloned().unwrap_or_default();
    let by_name: HashMap<String, usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(at, node)| node["name"].as_str().map(|name| (name.to_string(), at)))
        .collect();
    if let Some(map) = mapping.and_then(Value::as_object) {
        let mut found = vec![None; joints.len()];
        for (ours, theirs) in map {
            let at = joints
                .iter()
                .position(|joint| joint.name == ours)
                .ok_or_else(|| format!("the mapping names {ours:?}, which is not one of our joints"))?;
            let name = theirs.as_str().unwrap_or_default();
            let node = by_name
                .get(name)
                .ok_or_else(|| format!("the mapping names the node {name:?}, which the model does not have"))?;
            found[at] = Some(*node);
        }
        return Ok((found, Matched::Mapping));
    }
    if let Some(found) = vrm_bones(document, joints) {
        return Ok((found, Matched::Vrm));
    }
    let plain: Vec<(String, usize)> = nodes
        .iter()
        .enumerate()
        .filter_map(|(at, node)| node["name"].as_str().map(|name| (plain_name(name), at)))
        .collect();
    let found = joints
        .iter()
        .map(|joint| {
            let mut names = vec![joint.name.to_lowercase()];
            for (ours, others) in ALIASES {
                if ours == joint.name {
                    names.extend(others.iter().map(|other| other.to_lowercase()));
                }
            }
            names
                .iter()
                .find_map(|wanted| plain.iter().find(|(name, _)| name == wanted).map(|(_, at)| *at))
        })
        .collect();
    Ok((found, Matched::Names))
}

/// A node name without a prefix up to the last `:` (Mixamo: `mixamorig:Hips`) or a known prefix,
/// in small letters.
fn plain_name(name: &str) -> String {
    let after_colon = name.rsplit(':').next().unwrap_or(name);
    let lower = after_colon.to_lowercase();
    for prefix in ["mixamorig_", "mixamorig", "armature_", "bip01_", "bip_"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    lower
}

/// The nodes named by a VRM humanoid extension, when the model has one.
fn vrm_bones(document: &Value, joints: &[JointSpec]) -> Option<Vec<Option<usize>>> {
    let extensions = &document["extensions"];
    let mut named: HashMap<String, usize> = HashMap::new();
    if let Some(bones) = extensions["VRMC_vrm"]["humanoid"]["humanBones"].as_object() {
        for (bone, value) in bones {
            if let Some(node) = value["node"].as_u64() {
                named.insert(bone.clone(), node as usize);
            }
        }
    } else {
        let bones = extensions["VRM"]["humanoid"]["humanBones"].as_array()?;
        for value in bones {
            if let (Some(bone), Some(node)) = (value["bone"].as_str(), value["node"].as_u64()) {
                named.insert(bone.to_string(), node as usize);
            }
        }
    }
    let vrm1 = extensions["VRMC_vrm"].is_object();
    Some(
        joints
            .iter()
            .map(|joint| {
                let name = vrm_name(joint.name, vrm1)?;
                named.get(&name).copied()
            })
            .collect(),
    )
}

/// The VRM name of one of our joints, fingers included.
fn vrm_name(ours: &str, vrm1: bool) -> Option<String> {
    if let Some((_, one, zero)) = VRM.iter().find(|(name, _, _)| *name == ours) {
        return Some(if vrm1 { one } else { zero }.to_string());
    }
    if let Some((_, name)) = VRM_RIGHT_LEG.iter().find(|(name, _)| *name == ours) {
        return Some(name.to_string());
    }
    // Fingers: LeftHandIndex1 → leftIndexProximal.
    let (side, rest) = if let Some(rest) = ours.strip_prefix("LeftHand") {
        ("left", rest)
    } else {
        ("right", ours.strip_prefix("RightHand")?)
    };
    let (finger, number) = rest.split_at(rest.len().checked_sub(1)?);
    let finger = match finger {
        "Pinky" => "Little",
        other => other,
    };
    let segment = match (finger, number, vrm1) {
        ("Thumb", "1", true) => "Metacarpal",
        ("Thumb", "2", true) => "Proximal",
        ("Thumb", "1", false) | (_, "1", _) => "Proximal",
        ("Thumb", "2", false) | (_, "2", _) => "Intermediate",
        (_, "3", _) => "Distal",
        _ => return None,
    };
    Some(format!("{side}{finger}{segment}"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::features::skeleton::skeleton;

    #[test]
    fn mixamo_names_vrm_bones_and_a_mapping_are_matched() {
        let joints = skeleton(true);
        let at = |name: &str| joints.iter().position(|j| j.name == name).unwrap();
        let mixamo = json!({ "nodes": [
            { "name": "Armature" }, { "name": "mixamorig:Hips" }, { "name": "mixamorig:Spine2" },
            { "name": "mixamorig:LeftHandIndex1" }
        ]});
        let (found, how) = match_bones(&mixamo, &joints, None).unwrap();
        assert_eq!(how, Matched::Names);
        assert_eq!(found[at("Hips")], Some(1));
        assert_eq!(found[at("Chest")], Some(2));
        assert_eq!(found[at("LeftHandIndex1")], Some(3));
        assert_eq!(found[at("Neck")], None);

        let vrm1 = json!({ "nodes": [{}, {}, {}], "extensions": { "VRMC_vrm": { "humanoid": { "humanBones": {
            "hips": { "node": 0 }, "leftThumbMetacarpal": { "node": 1 }, "rightLittleDistal": { "node": 2 }
        }}}}});
        let (found, how) = match_bones(&vrm1, &joints, None).unwrap();
        assert_eq!(how, Matched::Vrm);
        assert_eq!(found[at("LeftHandThumb1")], Some(1));
        assert_eq!(found[at("RightHandPinky3")], Some(2));

        let vrm0 = json!({ "nodes": [{}, {}], "extensions": { "VRM": { "humanoid": { "humanBones": [
            { "bone": "leftThumbIntermediate", "node": 1 }
        ]}}}});
        let (found, _) = match_bones(&vrm0, &joints, None).unwrap();
        assert_eq!(found[at("LeftHandThumb2")], Some(1));

        let named = json!({ "nodes": [{ "name": "pelvis" }] });
        let (found, how) = match_bones(&named, &joints, Some(&json!({ "Hips": "pelvis" }))).unwrap();
        assert_eq!((found[at("Hips")], how), (Some(0), Matched::Mapping));
        assert!(match_bones(&named, &joints, Some(&json!({ "Tail": "pelvis" }))).is_err());
        assert!(match_bones(&named, &joints, Some(&json!({ "Hips": "root" }))).is_err());
    }
}
