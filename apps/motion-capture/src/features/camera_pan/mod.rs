//! How the camera moved: the shift of the background from picture to picture, so that the path
//! of a person does not follow a camera that pans.

mod pan_shift_algorithm;
mod read_camera_pan_use_case;

pub use read_camera_pan_use_case::read_camera_pan;
