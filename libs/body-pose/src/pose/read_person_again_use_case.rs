use loomgicplugins_onnx_device::DeviceChoice;
use loomgicplugins_plugin_sdk::Failure;

use crate::models::{ModelPaths, ModelSpec, Pipeline};
use crate::people::{Keypoint, Person};

use super::arms_algorithm::{arms_box, only_arms};
use super::estimate_rtmpose_use_case::estimate_rtmpose;
use super::mirror_algorithm::{bring_back, can_mirror, mirror_box, mirror_picture};
use super::upper_body_algorithm::{only_upper_body, upper_body_box};

/// Reads the keypoints of a person that was found once more, in other ways: in the picture turned
/// left to right, and in a closer crop of the upper body, plain and turned. A pose network that is
/// wrong in one of them is often right in another, so readings that drift apart show where it
/// cannot be trusted, and which one to take is a choice over the whole video.
///
/// # Parameters
///
/// - `spec`, `paths`: the pose model and where its files are.
/// - `device`: what the network runs on.
/// - `rgb`, `size`: the `rgb24` picture and its width and height.
/// - `person`: the person as they were found in this picture.
///
/// # Returns
///
/// The other readings, each with as many keypoints as `person` has, in pixels of the picture: the
/// mirrored one, then the two of the upper body, whose knees and feet have the score 0. The list
/// is empty for a model that cannot do it (MoveNet, or keypoints with no known left and right
/// pairs).
///
/// # Errors
///
/// A failure of the network.
pub fn read_person_again(
    spec: &ModelSpec,
    paths: &ModelPaths,
    device: DeviceChoice,
    rgb: &[u8],
    size: (usize, usize),
    person: &Person,
) -> Result<Vec<Vec<Keypoint>>, Failure> {
    if spec.pipeline != Pipeline::RtmPose || !can_mirror(person.keypoints.len()) {
        return Ok(Vec::new());
    }
    let turned = mirror_picture(rgb, size);
    let look =
        |bbox: &[f32; 5], mirrored: bool| look(paths, device, (rgb, &turned), size, bbox, mirrored);
    let [x1, y1, x2, y2] = person.bbox;
    let mut readings = vec![look(&[x1, y1, x2, y2, person.score], true)?];
    let upper = upper_body_box(person);
    for mirrored in [false, true] {
        readings.push(only_upper_body(look(&upper, mirrored)?));
    }
    Ok(readings)
}

/// Reads the arms of a person once more, plain and turned left to right, in a crop that fits
/// round the arms and the hips: there they are larger than in a reading of the whole body, which
/// helps where they cross, are blurred or go behind the body.
///
/// # Parameters
///
/// - `spec`, `paths`: the pose model and where its files are.
/// - `device`: what the network runs on.
/// - `rgb`, `size`: the `rgb24` picture and its width and height.
/// - `points`: where earlier readings have the shoulders, the elbows, the wrists and the hips, in
///   pixels.
/// - `height`: the height of the person in pixels.
///
/// # Returns
///
/// The two readings, in pixels of the picture; every keypoint but those of the arms has the score
/// 0. The list is empty without points, and for a model that cannot do it (MoveNet).
///
/// # Errors
///
/// A failure of the network.
pub fn read_arms_again(
    spec: &ModelSpec,
    paths: &ModelPaths,
    device: DeviceChoice,
    rgb: &[u8],
    size: (usize, usize),
    points: &[(f32, f32)],
    height: f32,
) -> Result<Vec<Vec<Keypoint>>, Failure> {
    let Some(arms) = arms_box(points, height) else {
        return Ok(Vec::new());
    };
    if spec.pipeline != Pipeline::RtmPose {
        return Ok(Vec::new());
    }
    let turned = mirror_picture(rgb, size);
    [false, true]
        .into_iter()
        .map(|mirrored| look(paths, device, (rgb, &turned), size, &arms, mirrored).map(only_arms))
        .collect()
}

/// The keypoints in the box, read in the first picture, or in the second one: the same picture
/// turned left to right.
fn look(
    paths: &ModelPaths,
    device: DeviceChoice,
    (rgb, turned): (&[u8], &[u8]),
    size: (usize, usize),
    bbox: &[f32; 5],
    mirrored: bool,
) -> Result<Vec<Keypoint>, Failure> {
    if mirrored {
        let bbox = mirror_box(bbox, size.0);
        let (other, _) = estimate_rtmpose(&paths.pose, device, turned, size, &bbox)?;
        return Ok(bring_back(&other.keypoints, size.0));
    }
    let (other, _) = estimate_rtmpose(&paths.pose, device, rgb, size, bbox)?;
    Ok(other.keypoints)
}
