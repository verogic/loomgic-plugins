/// One keypoint of one picture after cleaning: where it is in pixels and how sure the model was (0
/// when it was never seen, low when it was filled in from the pictures around it).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point2 {
    pub x: f64,
    pub y: f64,
    pub score: f64,
}

/// How many keypoints a cleaned picture holds: the Halpe set of 26. A model of 17 keypoints fills
/// the neck, the head top and the middle of the hips from the others and leaves the feet unseen.
pub const POINTS: usize = 26;

/// The keypoints of one person in one picture, in the Halpe order.
pub type Points = [Point2; POINTS];

/// A point counts as seen when its score is at least this.
pub const SEEN: f64 = 0.3;

/// The places of the keypoints in the Halpe order.
pub mod point {
    pub const NOSE: usize = 0;
    pub const LEFT_EYE: usize = 1;
    pub const RIGHT_EYE: usize = 2;
    pub const LEFT_EAR: usize = 3;
    pub const RIGHT_EAR: usize = 4;
    pub const LEFT_SHOULDER: usize = 5;
    pub const RIGHT_SHOULDER: usize = 6;
    pub const LEFT_ELBOW: usize = 7;
    pub const RIGHT_ELBOW: usize = 8;
    pub const LEFT_WRIST: usize = 9;
    pub const RIGHT_WRIST: usize = 10;
    pub const LEFT_HIP: usize = 11;
    pub const RIGHT_HIP: usize = 12;
    pub const LEFT_KNEE: usize = 13;
    pub const RIGHT_KNEE: usize = 14;
    pub const LEFT_ANKLE: usize = 15;
    pub const RIGHT_ANKLE: usize = 16;
    pub const HEAD_TOP: usize = 17;
    pub const NECK: usize = 18;
    pub const MID_HIP: usize = 19;
    pub const LEFT_BIG_TOE: usize = 20;
    pub const RIGHT_BIG_TOE: usize = 21;
    pub const LEFT_SMALL_TOE: usize = 22;
    pub const RIGHT_SMALL_TOE: usize = 23;
    pub const LEFT_HEEL: usize = 24;
    pub const RIGHT_HEEL: usize = 25;
}
