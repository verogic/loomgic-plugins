//! Open or closed: decides over time whether each hand is open or a fist, and gives the fingers
//! the shape that goes with it.

mod carry_fingers_algorithm;
mod hold_open_or_closed_algorithm;

pub use carry_fingers_algorithm::carry_fingers;
pub use hold_open_or_closed_algorithm::{finger_reach, hold_open_or_closed, open_or_closed};
