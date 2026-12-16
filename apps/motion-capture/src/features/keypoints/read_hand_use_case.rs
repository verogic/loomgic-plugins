use std::path::Path;

use loomgicplugins_body_pose::session::with_network;
use loomgicplugins_model_cache::{locate_model, ModelFile};
use loomgicplugins_onnx_device::DeviceChoice;
use loomgicplugins_plugin_sdk::{Cancel, Failure};
use ort::value::Tensor;

use crate::shared::geometry::Vec3;

use super::hand_crop_algorithm::{hand_crop, HAND_SIDE};

/// MediaPipe's hand landmark model (full), as converted to ONNX by the OpenCV model zoo. Google
/// publishes the model under Apache-2.0 and the conversion is Apache-2.0 too.
pub const HAND_MODEL: ModelFile = ModelFile {
    file: "mediapipe-hand-landmark-2023feb.onnx",
    url: "https://huggingface.co/opencv/handpose_estimation_mediapipe/resolve/4b2a0b446e5cf2f11fb6b2c7251091c035d2c1f7/handpose_estimation_mediapipe_2023feb.onnx",
    sha256: "db0898ae717b76b075d9bf563af315b29562e11f8df5027a1ef07b02bef6d81c",
    bytes: 4_099_621,
};

/// A hand under this score is left out: the model saw no hand in the square.
const HAND_PRESENT: f64 = 0.5;

/// A hand the model read: its 21 landmarks (the wrist, then four points of each finger from the
/// thumb to the little finger).
#[derive(Debug, Clone, PartialEq)]
pub struct HandSeen {
    /// The landmarks in metres around the hand's middle, turned into picture directions (x to the
    /// right, y down, z away from the camera).
    pub shape: [Vec3; 21],
    /// The landmarks in pixels of the picture.
    pub picture: [(f64, f64); 21],
    /// How sure the model is that a hand is there (0 to 1).
    pub score: f64,
}

/// The file of the hand model on this computer, downloaded the first time.
///
/// # Errors
///
/// A failure with the status the model cache gives (503 when it cannot be downloaded).
pub fn locate_hand_model(cancel: &Cancel) -> Result<std::path::PathBuf, Failure> {
    locate_model("motion-capture", &HAND_MODEL, |message| cancel.progress(message))
        .map_err(|error| Failure::status(error.code, error.message).retryable(error.retryable))
}

/// Reads the hand at `wrist` (with its `elbow`) in one `rgb24` picture of `size`.
///
/// # Returns
///
/// The hand, or `None` when the forearm has no length or the model sees no hand.
///
/// # Errors
///
/// A 500 when the network cannot run.
pub fn read_hand(
    model: &Path,
    device: DeviceChoice,
    rgb: &[u8],
    size: (usize, usize),
    wrist: (f64, f64),
    elbow: (f64, f64),
) -> Result<Option<HandSeen>, Failure> {
    let Some(crop) = hand_crop(wrist, elbow) else {
        return Ok(None);
    };
    let input = Tensor::from_array(([1usize, HAND_SIDE, HAND_SIDE, 3], crop.sample(rgb, size)))
        .map_err(|error| broken("the crop could not be given", &error))?;
    let (answer, _) = with_network(model, device, |session| {
        let outputs = session
            .run(ort::inputs!["input_1" => input])
            .map_err(|error| broken("it could not look", &error))?;
        let take = |name: &str| -> Result<Vec<f32>, Failure> {
            let (_, numbers) = outputs[name]
                .try_extract_tensor::<f32>()
                .map_err(|error| broken("its answer is not numbers", &error))?;
            Ok(numbers.to_vec())
        };
        Ok((take("Identity")?, take("Identity_1")?, take("Identity_3")?))
    })?;
    let (landmarks, presence, world) = answer;
    if landmarks.len() != 63 || world.len() != 63 || presence.is_empty() {
        return Err(broken("its answer has the wrong size", &landmarks.len()));
    }
    let score = f64::from(presence[0]);
    if score < HAND_PRESENT {
        return Ok(None);
    }
    let mut shape = [Vec3::default(); 21];
    let mut picture = [(0.0, 0.0); 21];
    for at in 0..21 {
        let (u, v) = (
            f64::from(landmarks[at * 3]),
            f64::from(landmarks[at * 3 + 1]),
        );
        picture[at] = crop.to_picture(u, v);
        let (x, y) = crop.turn(f64::from(world[at * 3]), f64::from(world[at * 3 + 1]));
        shape[at] = Vec3::new(x, y, f64::from(world[at * 3 + 2]));
    }
    Ok(Some(HandSeen {
        shape,
        picture,
        score,
    }))
}

fn broken(what: &str, error: &dyn std::fmt::Display) -> Failure {
    Failure::status(500, format!("the hand network: {what}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_model_is_pinned() {
        assert_eq!(HAND_MODEL.sha256.len(), 64);
        assert!(HAND_MODEL.url.starts_with("https://huggingface.co/opencv/"));
    }
}
