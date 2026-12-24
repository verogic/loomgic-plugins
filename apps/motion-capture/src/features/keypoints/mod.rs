//! The keypoints of the people in a video: the body of each person in every picture, their hands
//! when asked, each person followed through the video, the best of several readings of the body
//! and of each hand chosen, and the body cleaned.

mod choose_hand_algorithm;
mod choose_reading_algorithm;
mod clean_track_algorithm;
mod hand_crop_algorithm;
mod read_hand_use_case;
mod read_tracks_use_case;

pub use read_hand_use_case::locate_hand_model;
pub use read_tracks_use_case::{read_tracks, Enhanced, ReadSettings};
