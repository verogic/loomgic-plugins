use crate::features::skeleton::{Points, SEEN};

/// The side of the square the depth network reads, in pixels (a multiple of its 14-pixel patches).
pub const DEPTH_SIDE: usize = 518;

/// The mean and the spread of each colour that the network was trained with (ImageNet).
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];

/// A square of the picture around a person, read at [`DEPTH_SIDE`] pixels a side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthCrop {
    /// The top left corner in the picture's pixels.
    pub left: f64,
    pub top: f64,
    /// The side in the picture's pixels.
    pub side: f64,
}

impl DepthCrop {
    /// The square around the seen keypoints of a person, a fifth larger than they reach, so that
    /// the network sees the floor and the room around them.
    ///
    /// # Returns
    ///
    /// The square, or `None` with fewer than two keypoints seen.
    pub fn around(points: &Points) -> Option<DepthCrop> {
        let seen: Vec<(f64, f64)> = points
            .iter()
            .filter(|point| point.score >= SEEN)
            .map(|point| (point.x, point.y))
            .collect();
        if seen.len() < 2 {
            return None;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(x, y) in &seen {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        let side = (x1 - x0).max(y1 - y0).max(1.0) * 1.2;
        Some(DepthCrop {
            left: (x0 + x1) / 2.0 - side / 2.0,
            top: (y0 + y1) / 2.0 - side / 2.0,
            side,
        })
    }

    /// Where a point of the picture falls in the network's square, in its pixels.
    pub fn to_crop(self, x: f64, y: f64) -> (f64, f64) {
        let per = DEPTH_SIDE as f64 / self.side;
        ((x - self.left) * per, (y - self.top) * per)
    }

    /// The square as the network takes it: three planes (red, green, blue) of
    /// [`DEPTH_SIDE`]² values, each normalised by the training mean and spread. Each pixel is the
    /// nearest of the picture; outside the picture the edge is repeated.
    ///
    /// # Parameters
    ///
    /// - `rgb`: the picture as `rgb24` bytes, row after row with no padding.
    /// - `size`: its width and height.
    pub fn sample(self, rgb: &[u8], size: (usize, usize)) -> Vec<f32> {
        let (width, height) = size;
        let plane = DEPTH_SIDE * DEPTH_SIDE;
        let mut out = vec![0.0f32; 3 * plane];
        let per = self.side / DEPTH_SIDE as f64;
        for v in 0..DEPTH_SIDE {
            let y = (self.top + (v as f64 + 0.5) * per)
                .floor()
                .clamp(0.0, (height - 1) as f64) as usize;
            for u in 0..DEPTH_SIDE {
                let x = (self.left + (u as f64 + 0.5) * per)
                    .floor()
                    .clamp(0.0, (width - 1) as f64) as usize;
                let at = (y * width + x) * 3;
                for channel in 0..3 {
                    let value = f32::from(rgb[at + channel]) / 255.0;
                    out[channel * plane + v * DEPTH_SIDE + u] =
                        (value - MEAN[channel]) / STD[channel];
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::{Point2, POINTS};

    #[test]
    fn the_square_holds_the_person_and_maps_their_points_inside() {
        let mut points = [Point2::default(); POINTS];
        points[0] = Point2 {
            x: 100.0,
            y: 50.0,
            score: 0.9,
        };
        points[1] = Point2 {
            x: 140.0,
            y: 450.0,
            score: 0.9,
        };
        points[2] = Point2 {
            x: 900.0,
            y: 900.0,
            score: 0.1,
        };
        let crop = DepthCrop::around(&points).unwrap();
        assert!((crop.side - 480.0).abs() < 1e-9);
        let (u, v) = crop.to_crop(120.0, 250.0);
        assert!(
            (u - 259.0).abs() < 1e-9 && (v - 259.0).abs() < 1e-9,
            "{u} {v}"
        );
        let (_, top) = crop.to_crop(100.0, 50.0);
        assert!(top > 0.0);
    }

    #[test]
    fn the_sample_is_normalised_and_repeats_the_edge() {
        let crop = DepthCrop {
            left: -10.0,
            top: -10.0,
            side: 30.0,
        };
        // A 4 × 4 picture, all white.
        let rgb = vec![255u8; 4 * 4 * 3];
        let planes = crop.sample(&rgb, (4, 4));
        assert_eq!(planes.len(), 3 * DEPTH_SIDE * DEPTH_SIDE);
        let red = (1.0 - MEAN[0]) / STD[0];
        assert!(planes
            .iter()
            .take(DEPTH_SIDE * DEPTH_SIDE)
            .all(|&v| (v - red).abs() < 1e-6));
    }
}
