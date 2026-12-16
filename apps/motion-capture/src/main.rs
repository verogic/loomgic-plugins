//! The motion-capture plugin: the 3D animation of a person in an ordinary video, as a GLB and a
//! BVH file, or a given model animated. It reads bodies, never faces or names. See README.md; the
//! protocol is spoken by the SDK in libs/plugin-sdk.

mod features;
mod shared;

use loomgicplugins_plugin_sdk::serve_stdio;

fn main() {
    serve_stdio(features::capture::run_method);
}
