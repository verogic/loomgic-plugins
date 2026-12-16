use std::path::PathBuf;

use loomgicplugins_model_cache::locate_model as locate_file;
use loomgicplugins_plugin_sdk::{Cancel, Failure};

use super::model_catalog_config::EMOTION;

/// The file of the emotion model, downloaded first when it is not on the computer yet (see the
/// model cache).
pub fn locate_model(cancel: &Cancel) -> Result<PathBuf, Failure> {
    locate_file("voice-tone", &EMOTION, |message| cancel.progress(message))
        .map_err(|error| Failure::status(error.code, error.message).retryable(error.retryable))
}
