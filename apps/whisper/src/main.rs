//! The whisper plugin: writes down what is said in a video or a sound, with the time of each
//! sentence, using whisper.cpp. It runs on the processor, or on a graphics card through Vulkan (AMD,
//! NVIDIA, Intel) when built with the `vulkan` feature. See README.md; the protocol is spoken by the
//! SDK in libs/plugin-sdk.

mod features;

use loomgicplugins_plugin_sdk::serve_stdio;

fn main() {
    serve_stdio(features::methods::run_method);
}
