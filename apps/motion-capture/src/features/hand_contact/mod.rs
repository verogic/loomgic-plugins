//! Hands that touch: finds the stretches of a video in which the two hands of a person are
//! joined, from how they move together, and keeps them at one depth there.

mod join_depths_algorithm;
mod joined_hands_algorithm;

pub use join_depths_algorithm::join_depths;
pub use joined_hands_algorithm::joined_hands;
