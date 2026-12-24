//! How the camera moved: the shift of the background from picture to picture, so that the path
//! of a person does not follow a camera that pans, and the motion of a carried camera over the
//! floor, from the floor it shows.

mod floor_align_algorithm;
mod floor_motion_algorithm;
mod pan_shift_algorithm;
mod read_camera_pan_use_case;
mod read_floor_motion_use_case;

pub use read_camera_pan_use_case::read_camera_pan;
pub use read_floor_motion_use_case::read_floor_motion;
