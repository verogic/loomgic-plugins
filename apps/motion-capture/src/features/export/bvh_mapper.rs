use std::fmt::Write;

use crate::features::skeleton::Motion;

/// BVH files are in centimetres.
const CENTIMETRES: f64 = 100.0;

/// The animation as a BVH file: the skeleton in its rest pose (Y up, facing +Z), then one line
/// per picture with the place of the hips and the rotation of every joint (`Zrotation Xrotation
/// Yrotation`, in degrees), in centimetres, at the pictures' mean interval.
///
/// # Parameters
///
/// - `motion`: the animation; it must have at least one picture.
///
/// # Returns
///
/// The text of the file.
pub fn to_bvh(motion: &Motion) -> String {
    let mut text = String::from("HIERARCHY\n");
    let children: Vec<Vec<usize>> = (0..motion.joints.len())
        .map(|at| {
            (0..motion.joints.len())
                .filter(|&c| motion.joints[c].parent == Some(at))
                .collect()
        })
        .collect();
    let mut order = Vec::with_capacity(motion.joints.len());
    write_joint(motion, &children, 0, 0, &mut text, &mut order);
    let frames = motion.times_ms.len();
    let interval = match (motion.times_ms.first(), motion.times_ms.last()) {
        (Some(&first), Some(&last)) if frames > 1 => (last - first) as f64 / 1000.0 / (frames - 1) as f64,
        _ => 1.0 / 30.0,
    };
    let _ = writeln!(text, "MOTION\nFrames: {frames}\nFrame Time: {interval:.6}");
    for t in 0..frames {
        let root = motion.root[t] * CENTIMETRES;
        let mut line = format!("{:.4} {:.4} {:.4}", root.x, root.y, root.z);
        for &at in &order {
            let (z, x, y) = motion.local[t][at].to_euler_zxy();
            let _ = write!(line, " {z:.4} {x:.4} {y:.4}");
        }
        text.push_str(&line);
        text.push('\n');
    }
    text
}

/// Writes joint `at` and its children; a joint with no children gets an end site.
fn write_joint(
    motion: &Motion,
    children: &[Vec<usize>],
    at: usize,
    depth: usize,
    text: &mut String,
    order: &mut Vec<usize>,
) {
    let indent = "  ".repeat(depth);
    let joint = &motion.joints[at];
    let offset = if joint.parent.is_some() {
        motion.offset(at) * CENTIMETRES
    } else {
        crate::shared::geometry::Vec3::default()
    };
    let kind = if joint.parent.is_none() { "ROOT" } else { "JOINT" };
    let _ = writeln!(text, "{indent}{kind} {}", joint.name);
    let _ = writeln!(text, "{indent}{{");
    let _ = writeln!(
        text,
        "{indent}  OFFSET {:.4} {:.4} {:.4}",
        offset.x, offset.y, offset.z
    );
    if joint.parent.is_none() {
        let _ = writeln!(
            text,
            "{indent}  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation"
        );
    } else {
        let _ = writeln!(text, "{indent}  CHANNELS 3 Zrotation Xrotation Yrotation");
    }
    order.push(at);
    if children[at].is_empty() {
        let end = joint.primary * (0.03 * motion.height * CENTIMETRES);
        let _ = writeln!(text, "{indent}  End Site\n{indent}  {{");
        let _ = writeln!(
            text,
            "{indent}    OFFSET {:.4} {:.4} {:.4}",
            end.x, end.y, end.z
        );
        let _ = writeln!(text, "{indent}  }}");
    }
    for &child in &children[at] {
        write_joint(motion, children, child, depth + 1, text, order);
    }
    let _ = writeln!(text, "{indent}}}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::skeleton;
    use crate::shared::geometry::{Quat, Vec3};

    #[test]
    fn a_still_skeleton_writes_a_hierarchy_and_one_line_per_picture() {
        let joints = skeleton(false);
        let count = joints.len();
        let motion = Motion {
            person: 1,
            joints,
            height: 1.7,
            times_ms: vec![0, 33, 67],
            local: vec![vec![Quat::IDENTITY; count]; 3],
            global: vec![vec![Quat::IDENTITY; count]; 3],
            root: vec![Vec3::new(0.0, 0.9, 0.0); 3],
            tilt: 0.0,
        };
        let text = to_bvh(&motion);
        assert!(text.starts_with("HIERARCHY\nROOT Hips\n"));
        assert!(text.contains("JOINT LeftForeArm"));
        assert!(text.contains("Frames: 3\nFrame Time: 0.033500"));
        let last = text.lines().last().unwrap();
        assert_eq!(last.split_whitespace().count(), 3 + 3 * count);
        assert!(last.starts_with("0.0000 90.0000 0.0000"));
        assert_eq!(text.matches('{').count(), text.matches('}').count());
    }
}
