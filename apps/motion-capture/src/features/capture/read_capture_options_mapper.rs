use loomgicplugins_body_pose::models::{feet_model_named, model_named};
use loomgicplugins_onnx_device::DeviceChoice;
use loomgicplugins_plugin_sdk::{flag, number, text, whole_number, Failure};
use serde_json::Value;

use super::capture_options_contract::{CaptureOptions, Detail};

/// The params of `capture` as options: `detail` (`body`, `body-feet` or `whole-body`, default
/// `body-feet`), `quality` (`small` or `medium`, default `medium`), `device` (`auto`, `cpu`, `gpu`
/// or `gpu:N`), `height` (0.5 to 2.5 m, default 1.7), `minPersonScore` (default 0.5),
/// `maxPeople` (default 4), `model3d` (a stored `.glb` file), `boneMapping` (an object),
/// `enhancedFromMs` (default 0) and `depthMap` (default true).
///
/// # Errors
///
/// A 400 that says which param is wrong.
pub fn read_capture_options(params: &Value) -> Result<CaptureOptions, Failure> {
    let detail = match text(params, "detail", Some("body-feet"), 20)?
        .unwrap_or_default()
        .as_str()
    {
        "body" => Detail::Body,
        "body-feet" => Detail::BodyFeet,
        "whole-body" => Detail::WholeBody,
        other => {
            return Err(Failure::status(
                400,
                format!("detail must be body, body-feet or whole-body, not {other:?}"),
            ))
        }
    };
    let quality = text(params, "quality", Some("medium"), 10)?.unwrap_or_default();
    if quality != "small" && quality != "medium" {
        return Err(Failure::status(
            400,
            format!("quality must be small or medium, not {quality:?}"),
        ));
    }
    let model = match detail {
        Detail::Body => model_named(&format!("rtmpose-{quality}")),
        _ => feet_model_named(&format!("rtmpose-{quality}-feet")),
    }
    .ok_or_else(|| Failure::status(500, "a pose model of the catalogue went missing"))?;
    let device_text = text(params, "device", Some("auto"), 12)?.unwrap_or_default();
    let device = DeviceChoice::parse(&device_text).ok_or_else(|| {
        Failure::status(
            400,
            format!(
                "device must be auto, cpu, gpu or gpu:N (an adapter number), not {device_text:?}"
            ),
        )
    })?;
    let model_3d = match params.get("model3d") {
        None | Some(Value::Null) => None,
        Some(Value::Object(file)) => Some(
            file.get("file")
                .and_then(Value::as_str)
                .map(std::path::PathBuf::from)
                .ok_or_else(|| {
                    Failure::status(
                        400,
                        "model3d must be a stored file (loomgic gives its path as file)",
                    )
                })?,
        ),
        Some(_) => {
            return Err(Failure::status(
                400,
                "model3d must be a stored .glb file, as loomgic gives it",
            ))
        }
    };
    let bone_mapping = match params.get("boneMapping") {
        None | Some(Value::Null) => None,
        Some(map @ Value::Object(entries)) if entries.values().all(Value::is_string) => Some(map.clone()),
        Some(_) => {
            return Err(Failure::status(
                400,
                "boneMapping must be an object of our joint names to the model's node names, such as {\"Hips\": \"pelvis\"}",
            ))
        }
    };
    Ok(CaptureOptions {
        detail,
        model,
        device,
        height: number(params, "height", 1.7, 0.5, 2.5)?,
        min_person_score: number(params, "minPersonScore", 0.5, 0.05, 1.0)? as f32,
        most_people: whole_number(params, "maxPeople", 4, 1, 30)? as usize,
        model_3d,
        bone_mapping,
        enhanced_from_ms: whole_number(params, "enhancedFromMs", 0, 0, 86_400_000)? as u64,
        depth_map: flag(params, "depthMap", true)?,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn nothing_given_means_the_feet_with_the_medium_model() {
        let options = read_capture_options(&json!({})).unwrap();
        assert_eq!(options.detail, Detail::BodyFeet);
        assert_eq!(options.model.name, "rtmpose-medium-feet");
        assert_eq!(options.height, 1.7);
        assert!(options.depth_map);
        assert!(options.model_3d.is_none());
    }

    #[test]
    fn what_is_given_is_used_and_what_is_wrong_is_a_400() {
        let options = read_capture_options(&json!({
            "detail": "body", "quality": "small", "model3d": { "file": "C:/m.glb" },
            "boneMapping": { "Hips": "pelvis" }, "height": 1.8
        }))
        .unwrap();
        assert_eq!(options.model.name, "rtmpose-small");
        assert_eq!(options.model_3d.unwrap().to_string_lossy(), "C:/m.glb");
        for wrong in [
            json!({ "detail": "face" }),
            json!({ "quality": "large" }),
            json!({ "height": 4 }),
            json!({ "model3d": 3 }),
            json!({ "boneMapping": { "Hips": 1 } }),
        ] {
            let failure = read_capture_options(&wrong).unwrap_err();
            assert_eq!(failure.code, Some(json!(400)), "{wrong}");
        }
    }
}
