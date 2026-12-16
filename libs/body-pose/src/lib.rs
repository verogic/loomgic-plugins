//! The people in a picture and the keypoints of their bodies: the pose models, the networks that
//! read them, and following each person from picture to picture. Shared by the plugins that
//! look at bodies (movement, motion-capture).

pub mod models;
pub mod people;
pub mod pose;
pub mod session;
pub mod tracking;
