use loomgicplugins_body_pose::models::ModelSpec;
use loomgicplugins_onnx_device::DeviceChoice;
use serde_json::Value;

/// How much of the body is captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    /// 17 keypoints: the head, the arms and the legs; the feet stay flat.
    Body,
    /// 26 keypoints: the body with the heels and the toes, so the feet turn.
    BodyFeet,
    /// The body, the feet and 21 points of each hand, so the fingers move.
    WholeBody,
}

/// The params of `capture`, read and checked.
#[derive(Debug, Clone)]
pub struct CaptureOptions {
    pub detail: Detail,
    /// The networks that read the bodies.
    pub model: &'static ModelSpec,
    pub device: DeviceChoice,
    /// The height of the person in metres.
    pub height: f64,
    /// How far a camera that is carried is over the floor, in metres.
    pub camera_height: f64,
    pub min_person_score: f32,
    pub most_people: usize,
    /// A model to animate, as loomgic gives a stored file.
    pub model_3d: Option<std::path::PathBuf>,
    /// Our joint names to the model's node names.
    pub bone_mapping: Option<Value>,
    /// Where the clearer copy (`enhanced`) starts in the video, in milliseconds.
    pub enhanced_from_ms: u64,
    /// Whether a depth map of each picture helps choose which way each bone points.
    pub depth_map: bool,
    /// For cameras 2, 3 and 4, the time in their video of the moment at 0 ms in the first
    /// camera's video, when it is known (`None`: found from the motion).
    pub camera_offsets_ms: [Option<f64>; 3],
}
