use std::path::{Path, PathBuf};

use loomgicplugins_body_pose::session::with_network;
use loomgicplugins_model_cache::{locate_model, ModelFile};
use loomgicplugins_onnx_device::DeviceChoice;
use loomgicplugins_plugin_sdk::{Cancel, Failure};
use ort::value::Tensor;

use crate::features::skeleton::{Points, POINTS, SEEN};

use super::depth_crop_algorithm::{DepthCrop, DEPTH_SIDE};

/// Depth Anything V2 Small (Apache-2.0), as converted to ONNX by onnx-community (Apache-2.0),
/// in full precision: the smaller quantised files lose depth detail.
pub const DEPTH_MODEL: ModelFile = ModelFile {
    file: "depth-anything-v2-small-4472b73.onnx",
    url: "https://huggingface.co/onnx-community/depth-anything-v2-small/resolve/4472b7362082ad9968fee890ca0f1e5aca36b93d/onnx/model.onnx",
    sha256: "afb6a5c28f3b6bf1618c6e43f02073ef9dfdc70e937502d51603e57b0a1df10c",
    bytes: 99_060_839,
};

/// How near each keypoint of one picture is to the camera, against the others: 0 at the median of
/// the person, +1 nearer by the spread of the person (the 10th to the 90th percentile), −1
/// farther; `None` for a point not seen.
pub type Nearness = [Option<f64>; POINTS];

/// The file of the depth model on this computer, downloaded the first time.
///
/// # Errors
///
/// A failure with the status the model cache gives (503 when it cannot be downloaded).
pub fn locate_depth_model(cancel: &Cancel) -> Result<PathBuf, Failure> {
    locate_model("motion-capture", &DEPTH_MODEL, |message| {
        cancel.progress(message)
    })
    .map_err(|error| Failure::status(error.code, error.message).retryable(error.retryable))
}

/// Reads how near each seen keypoint of a person is, from a depth map of a square around them.
///
/// The network gives a relative inverse depth (larger is nearer) with no unit, so each point is
/// the median of the 3 × 3 pixels around it, measured against the person's own spread.
///
/// # Parameters
///
/// - `model`: the depth model file.
/// - `device`: where the network runs.
/// - `rgb`: the picture as `rgb24` bytes.
/// - `size`: its width and height.
/// - `points`: the person's keypoints in the picture's pixels.
///
/// # Returns
///
/// The nearness of each keypoint, all `None` when fewer than four were seen or the map is flat
/// over the person.
///
/// # Errors
///
/// A 500 when the network cannot run.
pub fn read_nearness(
    model: &Path,
    device: DeviceChoice,
    rgb: &[u8],
    size: (usize, usize),
    points: &Points,
) -> Result<Nearness, Failure> {
    let mut nearness = [None; POINTS];
    let Some(crop) = DepthCrop::around(points) else {
        return Ok(nearness);
    };
    let input = Tensor::from_array(([1usize, 3, DEPTH_SIDE, DEPTH_SIDE], crop.sample(rgb, size)))
        .map_err(|error| broken("the picture could not be given", &error))?;
    let (map, _) = with_network(model, device, |session| {
        let outputs = session
            .run(ort::inputs!["pixel_values" => input])
            .map_err(|error| broken("it could not look", &error))?;
        let (_, numbers) = outputs["predicted_depth"]
            .try_extract_tensor::<f32>()
            .map_err(|error| broken("its answer is not numbers", &error))?;
        Ok(numbers.to_vec())
    })?;
    if map.len() != DEPTH_SIDE * DEPTH_SIDE {
        return Err(broken("its answer has the wrong size", &map.len()));
    }
    let raw: Vec<(usize, f64)> = points
        .iter()
        .enumerate()
        .filter(|(_, point)| point.score >= SEEN)
        .map(|(at, point)| {
            let (u, v) = crop.to_crop(point.x, point.y);
            (at, around(&map, u, v))
        })
        .collect();
    if raw.len() < 4 {
        return Ok(nearness);
    }
    let mut sorted: Vec<f64> = raw.iter().map(|&(_, value)| value).collect();
    sorted.sort_by(f64::total_cmp);
    let pick = |share: f64| sorted[((sorted.len() - 1) as f64 * share).round() as usize];
    let (low, middle, high) = (pick(0.1), pick(0.5), pick(0.9));
    let spread = high - low;
    if spread <= 1e-6 * middle.abs().max(1.0) {
        return Ok(nearness);
    }
    for (at, value) in raw {
        nearness[at] = Some((value - middle) / spread);
    }
    Ok(nearness)
}

/// The median of the 3 × 3 map pixels around `(u, v)` (the edge repeated outside).
fn around(map: &[f32], u: f64, v: f64) -> f64 {
    let last = (DEPTH_SIDE - 1) as f64;
    let mut values = Vec::with_capacity(9);
    for dv in -1..=1 {
        for du in -1..=1 {
            let x = (u.floor() + f64::from(du)).clamp(0.0, last) as usize;
            let y = (v.floor() + f64::from(dv)).clamp(0.0, last) as usize;
            values.push(f64::from(map[y * DEPTH_SIDE + x]));
        }
    }
    values.sort_by(f64::total_cmp);
    values[4]
}

fn broken(what: &str, error: &dyn std::fmt::Display) -> Failure {
    Failure::status(500, format!("the depth network: {what}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_depth_model_is_pinned() {
        assert_eq!(DEPTH_MODEL.sha256.len(), 64);
        assert!(DEPTH_MODEL
            .url
            .contains("/resolve/4472b7362082ad9968fee890ca0f1e5aca36b93d/"));
    }

    #[test]
    fn a_point_takes_the_median_around_it() {
        let mut map = vec![1.0f32; DEPTH_SIDE * DEPTH_SIDE];
        map[10 * DEPTH_SIDE + 10] = 100.0;
        assert_eq!(around(&map, 10.5, 10.5), 1.0);
        assert_eq!(around(&map, -5.0, -5.0), 1.0);
    }
}
