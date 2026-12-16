use std::path::Path;

use loomgicplugins_body_pose::models::locate_models;
use loomgicplugins_frame_reader::{read_video_region, PixelFormat, VideoRegion};
use loomgicplugins_onnx_device::DeviceChoice;
use loomgicplugins_plugin_sdk::{Cancel, Failure};
use loomgicplugins_work_files::unique_work_file_name;
use serde_json::{json, Value};

use crate::features::depth_map::{locate_depth_model, read_nearness, Nearness};
use crate::features::detail::needs_detail;
use crate::features::export::{to_bvh, to_glb};
use crate::features::keypoints::{locate_hand_model, read_tracks, Enhanced, ReadSettings};
use crate::features::retarget::retarget;
use crate::features::skeleton::{lift_depth, point, pose_motion, HandShape, Points, POINTS};

use super::capture_options_contract::Detail;
use super::read_capture_options_mapper::read_capture_options;

/// A wrist at least this sure without a hand found counts as a hand missed.
const WRIST_SEEN: f64 = 0.5;

/// The `capture` action: the 3D animation of the main person in a video.
///
/// Params: `media` (a video, decoded by loomgic), `enhanced` (an optional clearer copy of a
/// stretch, decoded too, starting at `enhancedFromMs`), and the options of
/// [`read_capture_options`]. It reads the people in every picture, follows the one seen longest,
/// lifts their keypoints into 3D and turns them into joint rotations.
///
/// # Returns
///
/// `{ animation, bvh, model?, person, people, pictures, fromMs, toMs, needsDetail, matched?,
/// driven?, missing?, detail, poseModel, device }`. `animation` is a GLB with a simple body,
/// `bvh` the same motion for animation tools, `model` the given model animated.
///
/// # Errors
///
/// A 400 for a wrong param or input, a 422 when nobody is followed or the model cannot be used,
/// a 500 when the work folder is missing, a network failure, or `CANCELLED`.
pub fn capture(params: &Value, cancel: &Cancel) -> Result<Value, Failure> {
    let mut options = read_capture_options(params)?;
    options.device = DeviceChoice::resolve(options.device, cancel.granted_device());
    let video = decoded(params, "media")?
        .ok_or_else(|| Failure::status(400, "media is missing: give a video"))?;
    let copy = decoded(params, "enhanced")?;
    let work_dir = cancel
        .work_dir()
        .ok_or_else(|| {
            Failure::status(500, "loomgic gave no work folder to write the animation in")
        })?
        .to_path_buf();
    let model_bytes = match &options.model_3d {
        Some(path) => Some(std::fs::read(path).map_err(|error| {
            Failure::status(
                400,
                format!("the model {} could not be read: {error}", path.display()),
            )
        })?),
        None => None,
    };
    let paths = locate_models(options.model, cancel)?;
    let depth_model = if options.depth_map {
        Some(locate_depth_model(cancel)?)
    } else {
        None
    };
    let hands = match options.detail {
        Detail::WholeBody => Some(locate_hand_model(cancel)?),
        _ => None,
    };
    let enhanced = copy.as_ref().map(|region| Enhanced {
        video: region,
        from_ms: options.enhanced_from_ms,
        use_ms: vec![(
            options.enhanced_from_ms,
            options.enhanced_from_ms + region.end_ms.saturating_sub(region.start_ms),
        )],
    });
    let settings = ReadSettings {
        model: options.model,
        paths,
        hands,
        device: options.device,
        min_score: options.min_person_score,
        most_people: options.most_people,
    };
    let (tracks, report) = read_tracks(&video, enhanced.as_ref(), &settings, cancel)?;
    let Some(main) = tracks.first() else {
        return Err(Failure::status(
            422,
            "nobody was followed through the video: no person was seen in ten pictures or more",
        ));
    };
    let nearness = match &depth_model {
        Some(model) => Some(read_all_nearness(
            model,
            options.device,
            &video,
            &main.times_ms,
            &main.frames,
            cancel,
        )?),
        None => None,
    };
    cancel.progress("lifting the body into 3D");
    let lifted = lift_depth(&main.frames, options.height, nearness.as_deref());
    let hand_shapes: Option<Vec<[Option<HandShape>; 2]>> = (options.detail == Detail::WholeBody)
        .then(|| {
            main.hands
                .iter()
                .map(|both| both.clone().map(|hand| hand.map(|h| h.shape)))
                .collect()
        });
    let motion = pose_motion(
        main.person,
        &main.times_ms,
        &lifted,
        hand_shapes.as_deref(),
        options.height,
    );
    let animation = write_file(
        &work_dir,
        "motion-capture",
        "glb",
        &to_glb(&motion),
        "model/gltf-binary",
    )?;
    let bvh = write_file(
        &work_dir,
        "motion-capture",
        "bvh",
        to_bvh(&motion).as_bytes(),
        "text/plain",
    )?;
    let hands_missing: Vec<bool> = main
        .frames
        .iter()
        .zip(&main.hands)
        .map(|(points, hands)| {
            options.detail == Detail::WholeBody
                && [(point::LEFT_WRIST, 0), (point::RIGHT_WRIST, 1)]
                    .iter()
                    .any(|&(wrist, side)| {
                        points[wrist].score >= WRIST_SEEN && hands[side].is_none()
                    })
        })
        .collect();
    let unclear = needs_detail(&main.times_ms, &main.sureness, &hands_missing);
    let mut result = json!({
        "animation": animation,
        "bvh": bvh,
        "person": main.person,
        "people": tracks.len(),
        "pictures": main.times_ms.len(),
        "fromMs": main.times_ms.first(),
        "toMs": main.times_ms.last(),
        "needsDetail": {
            "any": !unclear.ranges.is_empty(),
            "ranges": unclear.ranges.iter().map(|&(from, to)| json!({ "fromMs": from, "toMs": to })).collect::<Vec<_>>(),
            "fromMs": unclear.ranges.first().map(|r| r.0),
            "toMs": unclear.ranges.last().map(|r| r.1),
        },
        "depthMap": options.depth_map,
        "detail": match options.detail { Detail::Body => "body", Detail::BodyFeet => "body-feet", Detail::WholeBody => "whole-body" },
        "poseModel": options.model.name,
        "device": report.map(|report| report.to_value()),
    });
    if let Some(bytes) = model_bytes {
        cancel.progress("animating the model");
        let done = retarget(&bytes, &motion, options.bone_mapping.as_ref()).map_err(|message| {
            Failure::status(422, format!("the model cannot be animated: {message}"))
        })?;
        result["model"] = write_file(
            &work_dir,
            "motion-capture-model",
            "glb",
            &done.bytes,
            "model/gltf-binary",
        )?;
        result["matched"] = json!(done.matched.as_str());
        result["driven"] = json!(done.driven);
        result["missing"] = json!(done.missing);
    }
    Ok(result)
}

/// How near each keypoint of the followed person is in every second picture (the pictures between
/// are left out: at 15 pictures a second the depth changes little between two, and the network is
/// the slowest step).
fn read_all_nearness(
    model: &Path,
    device: DeviceChoice,
    video: &VideoRegion,
    times_ms: &[u64],
    frames: &[Points],
    cancel: &Cancel,
) -> Result<Vec<Nearness>, Failure> {
    let mut all = vec![[None; POINTS]; frames.len()];
    for (at, (&time, points)) in times_ms.iter().zip(frames).enumerate() {
        if at % 2 == 1 {
            continue;
        }
        if cancel.is_cancelled() {
            return Err(Failure::named("CANCELLED", "cancelled"));
        }
        if at % 20 == 0 {
            cancel.progress(&format!("depth map: {at} of {} pictures", frames.len()));
        }
        let Ok(index) = video
            .frames
            .binary_search_by_key(&time, |frame| frame.pts_ms)
        else {
            continue;
        };
        if let Some(rgb) = video.pixels(index) {
            all[at] = read_nearness(model, device, rgb, (video.width, video.height), points)?;
        }
    }
    Ok(all)
}

/// The decoded video of the input `key`, when it was given.
fn decoded(params: &Value, key: &str) -> Result<Option<VideoRegion>, Failure> {
    let Some(input) = params.get(key).filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let video = read_video_region(input)
        .map_err(|error| Failure::status(error.code, error.message))?
        .ok_or_else(|| {
            Failure::status(
                400,
                format!(
                    "{key} must be a video loomgic decoded for this plugin (it asks for pictures)"
                ),
            )
        })?;
    if video.format != PixelFormat::Rgb24 {
        return Err(Failure::status(
            400,
            format!("{key}: this plugin reads colour pictures (rgb24)"),
        ));
    }
    Ok(Some(video))
}

/// Writes a result file in the work folder and gives it as loomgic takes it back.
fn write_file(
    folder: &Path,
    prefix: &str,
    extension: &str,
    bytes: &[u8],
    mime: &str,
) -> Result<Value, Failure> {
    let file = folder.join(unique_work_file_name(prefix, extension));
    std::fs::write(&file, bytes).map_err(|error| {
        Failure::status(
            500,
            format!("{} could not be written: {error}", file.display()),
        )
    })?;
    Ok(json!({ "workFile": file.to_string_lossy(), "mime": mime }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_undecoded_video_and_a_wrong_param_are_400s() {
        let cancel = Cancel::default();
        let failure = capture(&json!({}), &cancel).unwrap_err();
        assert!(
            failure.message.contains("media is missing"),
            "{}",
            failure.message
        );
        let failure = capture(&json!({ "media": "a.mp4" }), &cancel).unwrap_err();
        assert_eq!(failure.code, Some(json!(400)));
        let failure = capture(&json!({ "media": "a.mp4", "detail": "face" }), &cancel).unwrap_err();
        assert!(failure.message.contains("face"), "{}", failure.message);
    }
}
