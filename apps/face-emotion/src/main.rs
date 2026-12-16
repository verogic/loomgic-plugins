//! The face emotion plugin: finds the faces in a video, follows each one, and says which
//! expression it shows over time. See README.md; the protocol is spoken by the SDK in
//! libs/plugin-sdk.

mod features;

use loomgicplugins_plugin_sdk::serve_stdio;

fn main() {
    serve_stdio(features::methods::run_method);
}
