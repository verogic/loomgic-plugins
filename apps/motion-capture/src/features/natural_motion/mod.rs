//! The last check of a movement: a small network that learned how people move reads the finished
//! limbs and says where they naturally are. Only the depth is taken from it, which one camera does
//! not show; the body rules and the picture are applied again after it. The network is trained on
//! the CMU motion capture database only.

mod natural_series_algorithm;
mod read_natural_motion_use_case;

pub use read_natural_motion_use_case::{locate_natural_motion_model, with_natural_depths};
