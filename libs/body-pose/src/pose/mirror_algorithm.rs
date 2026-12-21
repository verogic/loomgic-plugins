use crate::people::Keypoint;

/// The left and right keypoints that trade places in a mirrored picture, for the 17 COCO points.
const COCO_PAIRS: [(usize, usize); 8] = [
    (1, 2),
    (3, 4),
    (5, 6),
    (7, 8),
    (9, 10),
    (11, 12),
    (13, 14),
    (15, 16),
];
/// The pairs the 26 Halpe points add: the big toes, the small toes and the heels.
const HALPE_PAIRS: [(usize, usize); 3] = [(20, 21), (22, 23), (24, 25)];

/// An `rgb24` picture of `size` (width, height) turned left to right.
pub fn mirror_picture(rgb: &[u8], size: (usize, usize)) -> Vec<u8> {
    let (width, height) = size;
    let mut out = vec![0; width * height * 3];
    for row in 0..height {
        for column in 0..width {
            let from = (row * width + column) * 3;
            let to = (row * width + width - 1 - column) * 3;
            out[to..to + 3].copy_from_slice(&rgb[from..from + 3]);
        }
    }
    out
}

/// A box (`x1, y1, x2, y2, score`) in a picture `width` wide, turned left to right.
pub fn mirror_box(bbox: &[f32; 5], width: usize) -> [f32; 5] {
    let w = width as f32;
    [w - bbox[2], bbox[1], w - bbox[0], bbox[3], bbox[4]]
}

/// Whether the keypoints of a mirrored reading can be brought back: true for the 17 COCO points
/// and the 26 Halpe points.
pub fn can_mirror(keypoints: usize) -> bool {
    keypoints == 17 || keypoints == 26
}

/// The keypoints read in a mirrored picture `width` pixels wide, back in the picture itself: the
/// places turned, the left and the right keypoints changed over. The list needs a count that
/// [`can_mirror`] knows.
pub fn bring_back(mirrored: &[Keypoint], width: usize) -> Vec<Keypoint> {
    let mut back: Vec<Keypoint> = mirrored
        .iter()
        .map(|k| Keypoint {
            x: width as f32 - k.x,
            y: k.y,
            score: k.score,
        })
        .collect();
    let extra: &[(usize, usize)] = if back.len() == 26 { &HALPE_PAIRS } else { &[] };
    for &(left, right) in COCO_PAIRS.iter().chain(extra) {
        back.swap(left, right);
    }
    back
}

/// Averages the keypoints read in a picture with those read in its mirror, so that what one
/// reading got wrong the other often gets right.
///
/// # Parameters
///
/// - `straight`: the keypoints read in the picture.
/// - `mirrored`: the keypoints read in the picture turned left to right.
/// - `width`: the width of the picture in pixels.
///
/// # Returns
///
/// For each keypoint, the place of the two readings weighted by how sure each is, and their mean
/// sureness. `straight` comes back unchanged when the two have different counts or the count has
/// no known left and right pairs.
pub fn average_mirrored(
    straight: &[Keypoint],
    mirrored: &[Keypoint],
    width: usize,
) -> Vec<Keypoint> {
    if straight.len() != mirrored.len() || !can_mirror(straight.len()) {
        return straight.to_vec();
    }
    let back = bring_back(mirrored, width);
    straight
        .iter()
        .zip(&back)
        .map(|(a, b)| {
            let total = (a.score + b.score).max(1e-6);
            Keypoint {
                x: (a.x * a.score + b.x * b.score) / total,
                y: (a.y * a.score + b.y * b.score) / total,
                score: (a.score + b.score) / 2.0,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f32, y: f32) -> Keypoint {
        Keypoint { x, y, score: 0.9 }
    }

    #[test]
    fn a_mirrored_reading_comes_back_to_the_same_places() {
        let width = 100;
        let straight: Vec<Keypoint> = (0..17).map(|i| point(10.0 + i as f32, i as f32)).collect();
        // What the network reads in the mirror: each side's point where the other side's is.
        let mut mirrored: Vec<Keypoint> = straight
            .iter()
            .map(|k| point(width as f32 - k.x, k.y))
            .collect();
        for (left, right) in COCO_PAIRS {
            mirrored.swap(left, right);
        }
        let both = average_mirrored(&straight, &mirrored, width);
        for (a, b) in straight.iter().zip(&both) {
            assert!((a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4);
        }
    }

    #[test]
    fn a_picture_and_its_box_turn_left_to_right() {
        let rgb: Vec<u8> = (0..2 * 3 * 3).map(|i| i as u8).collect();
        let turned = mirror_picture(&rgb, (3, 2));
        assert_eq!(&turned[0..3], &rgb[6..9]);
        assert_eq!(
            mirror_box(&[10.0, 5.0, 30.0, 50.0, 0.8], 100),
            [70.0, 5.0, 90.0, 50.0, 0.8]
        );
    }
}
