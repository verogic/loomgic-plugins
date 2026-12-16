//! The voice extractor plugin: splits the sound of a video into the voice and the rest, with
//! DeepFilterNet3. See README.md; the protocol is spoken by the SDK in libs/plugin-sdk.

mod features;

use loomgicplugins_plugin_sdk::serve_stdio;

fn main() {
    serve_stdio(features::methods::run_method);
}
