//! Open or closed: decides over time whether each hand is open or a fist, and gives the fingers
//! the shape that goes with it.

mod hold_open_or_closed_algorithm;

pub use hold_open_or_closed_algorithm::{finger_reach, hold_open_or_closed};
