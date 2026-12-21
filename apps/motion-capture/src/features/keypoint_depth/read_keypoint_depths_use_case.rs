use std::path::{Path, PathBuf};

use loomgicplugins_body_pose::session::with_network;
use loomgicplugins_model_cache::{locate_model, ModelFile};
use loomgicplugins_onnx_device::DeviceChoice;
use loomgicplugins_plugin_sdk::{Cancel, Failure};
use ort::value::Tensor;

use crate::features::skeleton::{Points, POINTS};

use super::depth_series_algorithm::{depths_at, model_input, CHANNELS};

/// The depth model for keypoints (MIT, made for this plugin): a network of convolutions over time
/// (0.9 million weights), trained only on the CMU Graphics Lab Motion Capture Database, which is
/// free for research and commercial use.
pub const KEYPOINT_DEPTH_MODEL: ModelFile = ModelFile {
    file: "keypoint-depth-e1e8cf7.onnx",
    url: "https://github.com/verogic/loomgic-plugins/releases/download/motion-capture-models@keypoint-depth-e1e8cf7/keypoint-depth-e1e8cf7.onnx",
    sha256: "e1e8cf79dc9528ceaf4527873c7b665808b2f87142702dd6b900a3df9fd83236",
    bytes: 3_614_674,
};

/// The file of the depth model for keypoints on this computer, downloaded the first time.
///
/// # Errors
///
/// A failure with the status the model cache gives (503 when it cannot be downloaded).
pub fn locate_keypoint_depth_model(cancel: &Cancel) -> Result<PathBuf, Failure> {
    locate_model("motion-capture", &KEYPOINT_DEPTH_MODEL, |message| {
        cancel.progress(message)
    })
    .map_err(|error| Failure::status(error.code, error.message).retryable(error.retryable))
}

/// Reads how far each keypoint of a track is from the camera against the middle of the hips, from
/// the keypoints of the whole track at once.
///
/// The network runs on the processor whatever device the pose models use: it is small, and the
/// same numbers on every computer keep the result the same.
///
/// # Parameters
///
/// - `model`: the model file.
/// - `times_ms`: when each picture is shown, rising.
/// - `frames`: the cleaned keypoints of each picture, in pixels.
/// - `scale`: the pixels per metre of each picture.
/// - `height`: the height of the person in metres.
///
/// # Returns
///
/// For each picture, the depth of each keypoint in metres (larger is farther from the camera).
///
/// # Errors
///
/// A 500 when the network cannot run or its answer has the wrong size.
pub fn read_keypoint_depths(
    model: &Path,
    times_ms: &[u64],
    frames: &[Points],
    scale: &[f64],
    height: f64,
) -> Result<Vec<[f64; POINTS]>, Failure> {
    let (numbers, count) = model_input(times_ms, frames, scale, height);
    if count == 0 {
        return Ok(Vec::new());
    }
    let input = Tensor::from_array(([1usize, CHANNELS, count], numbers))
        .map_err(|error| broken("the keypoints could not be given", &error))?;
    let (answer, _) = with_network(model, DeviceChoice::Cpu, |session| {
        let outputs = session
            .run(ort::inputs!["keypoints" => input])
            .map_err(|error| broken("it could not run", &error))?;
        let (_, numbers) = outputs["depths"]
            .try_extract_tensor::<f32>()
            .map_err(|error| broken("its answer is not numbers", &error))?;
        Ok(numbers.to_vec())
    })?;
    if answer.len() != POINTS * count {
        return Err(broken("its answer has the wrong size", &answer.len()));
    }
    Ok(depths_at(times_ms, &answer, count, height))
}

fn broken(what: &str, error: &dyn std::fmt::Display) -> Failure {
    Failure::status(
        500,
        format!("the depth model for keypoints: {what}: {error}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_named_with_its_sum_and_size() {
        assert_eq!(KEYPOINT_DEPTH_MODEL.sha256.len(), 64);
        assert!(KEYPOINT_DEPTH_MODEL.file.ends_with(".onnx"));
        assert!(KEYPOINT_DEPTH_MODEL
            .url
            .starts_with("https://github.com/verogic/loomgic-plugins/releases/download/"));
        assert!(KEYPOINT_DEPTH_MODEL
            .url
            .ends_with(KEYPOINT_DEPTH_MODEL.file));
    }
}
