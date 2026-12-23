use std::path::{Path, PathBuf};

use loomgicplugins_body_pose::session::with_network;
use loomgicplugins_model_cache::{locate_model, ModelFile};
use loomgicplugins_onnx_device::DeviceChoice;
use loomgicplugins_plugin_sdk::{Cancel, Failure};
use ort::value::Tensor;

use crate::features::skeleton::{joint_places, Lifted, Motion, Points};
use crate::shared::geometry::Vec3;

use super::natural_series_algorithm::{
    limbs_at, model_input, with_depths_of, Limbs, CHANNELS, LIMB_JOINTS,
};

/// The natural-motion model (MIT, made for this plugin): a network of convolutions over time
/// (0.9 million weights), trained only on the CMU Graphics Lab Motion Capture Database, which is
/// free for research and commercial use.
pub const NATURAL_MOTION_MODEL: ModelFile = ModelFile {
    file: "natural-motion-32fe741.onnx",
    url: "https://github.com/verogic/loomgic-plugins/releases/download/motion-capture-models@natural-motion-32fe741/natural-motion-32fe741.onnx",
    sha256: "32fe741c4f021f27dc647c8a7b7b6a041dece56546678a350234cdbaacdc0cc9",
    bytes: 3_629_893,
};

/// The joints of the skeleton that the network reads, in its order: the right leg, the left leg,
/// the left arm and the right arm, each from the body out.
const JOINTS: [usize; LIMB_JOINTS] = [18, 19, 20, 14, 15, 16, 7, 8, 9, 11, 12, 13];

/// The file of the natural-motion model on this computer, downloaded the first time.
///
/// # Errors
///
/// A failure with the status the model cache gives (503 when it cannot be downloaded).
pub fn locate_natural_motion_model(cancel: &Cancel) -> Result<PathBuf, Failure> {
    locate_model("motion-capture", &NATURAL_MOTION_MODEL, |message| {
        cancel.progress(message)
    })
    .map_err(|error| Failure::status(error.code, error.message).retryable(error.retryable))
}

/// Reads a finished movement with the network and gives the lifted points the depth at which the
/// limbs naturally are.
///
/// The network runs on the processor whatever device the pose models use, so that the result is
/// the same on every run.
///
/// # Parameters
///
/// - `model`: the model file.
/// - `motion`: the movement made from `lifted`.
/// - `lifted`: the 3D points of each picture (camera frame).
/// - `frames`: the cleaned keypoints of each picture.
/// - `turn`: how far the camera turned to its right since the first picture, in radians.
///
/// # Returns
///
/// The points for a better movement: the same places across the picture, other depths.
///
/// # Errors
///
/// A 500 when the network cannot run or its answer has the wrong size.
pub fn with_natural_depths(
    model: &Path,
    motion: &Motion,
    lifted: &Lifted,
    frames: &[Points],
    turn: &[f64],
) -> Result<Lifted, Failure> {
    let limbs: Vec<Limbs> = motion
        .global
        .iter()
        .zip(turn)
        .map(|(turns, turn)| {
            let places = joint_places(&motion.joints, turns, motion.height);
            // As the camera of the picture sees them: the movement has the camera's turn taken out.
            let (sin, cos) = turn.sin_cos();
            JOINTS.map(|joint| {
                let v = places[joint];
                Vec3::new(v.x * cos + v.z * sin, v.y, v.z * cos - v.x * sin)
            })
        })
        .collect();
    let (numbers, count) = model_input(&motion.times_ms, &limbs, frames, motion.height);
    if count == 0 {
        return Ok(lifted.clone());
    }
    let input = Tensor::from_array(([1usize, CHANNELS, count], numbers))
        .map_err(|error| broken("the movement could not be given", &error))?;
    let (answer, _) = with_network(model, DeviceChoice::Cpu, |session| {
        let outputs = session
            .run(ort::inputs!["joints" => input])
            .map_err(|error| broken("it could not run", &error))?;
        let (_, numbers) = outputs["natural"]
            .try_extract_tensor::<f32>()
            .map_err(|error| broken("its answer is not numbers", &error))?;
        Ok(numbers.to_vec())
    })?;
    if answer.len() != LIMB_JOINTS * 3 * count {
        return Err(broken("its answer has the wrong size", &answer.len()));
    }
    let natural = limbs_at(&motion.times_ms, &answer, count, motion.height);
    Ok(with_depths_of(lifted, &natural, motion.tilt))
}

fn broken(what: &str, error: &dyn std::fmt::Display) -> Failure {
    Failure::status(500, format!("the natural-motion model: {what}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_named_with_its_sum_and_size() {
        assert_eq!(NATURAL_MOTION_MODEL.sha256.len(), 64);
        assert!(NATURAL_MOTION_MODEL.file.ends_with(".onnx"));
        assert!(NATURAL_MOTION_MODEL
            .url
            .starts_with("https://github.com/verogic/loomgic-plugins/releases/download/"));
        assert!(NATURAL_MOTION_MODEL
            .url
            .ends_with(NATURAL_MOTION_MODEL.file));
    }
}
