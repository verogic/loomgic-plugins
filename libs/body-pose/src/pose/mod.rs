//! Finding the people in a picture and the keypoints of their bodies, with the pipeline a model
//! uses.

mod arms_algorithm;
mod detect_people_use_case;
mod estimate_rtmpose_use_case;
mod find_people_use_case;
mod mirror_algorithm;
mod movenet_algorithm;
mod read_person_again_use_case;
mod rtmpose_algorithm;
mod upper_body_algorithm;
mod yolox_algorithm;

pub use find_people_use_case::{find_people, FindSettings};
pub use read_person_again_use_case::{read_arms_again, read_person_again};
