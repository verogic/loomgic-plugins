use loomgicplugins_plugin_sdk::{Cancel, Failure};
use serde_json::Value;

use super::capture_use_case::capture;

/// Runs an action of this plugin: `capture` (the 3D animation of the main person in a video).
///
/// # Errors
///
/// A 404 for an action it does not have, else what the action fails with.
pub fn run_method(action: &str, params: &Value, cancel: &Cancel) -> Result<Value, Failure> {
    match action {
        "capture" => capture(params, cancel),
        other => Err(Failure::status(
            404,
            format!("motion-capture has no action {other:?}: it has capture"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_action_it_does_not_have_is_a_404_that_names_the_one_it_has() {
        let failure = run_method("dance", &json!({}), &Cancel::default()).unwrap_err();
        assert_eq!(failure.code, Some(json!(404)));
        assert!(failure.message.contains("it has capture"));
    }
}
