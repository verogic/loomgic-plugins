//! The visual phrases plugin: finds when a phrase describes what a video shows ("two cats sleeping
//! on a couch"), with an image-text model and no language model. See README.md; the protocol is
//! spoken by the SDK in libs/plugin-sdk.

mod features;

use loomgicplugins_plugin_sdk::serve_stdio;

fn main() {
    serve_stdio(features::methods::run_method);
}
