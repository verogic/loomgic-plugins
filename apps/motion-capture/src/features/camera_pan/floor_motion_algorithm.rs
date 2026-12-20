use crate::features::skeleton::{point as p, Points, SEEN};
use crate::shared::smoothing::OneEuro;

/// A ray must point at least this far below the horizon (as a slope) to meet the floor at a
/// place that can be measured.
const BELOW_HORIZON: f64 = 0.02;
/// The fewest pictures with a foot that the tilt of a video is read from.
const ENOUGH: usize = 10;

/// What puts a pixel of a camera on the floor under it.
#[derive(Debug, Clone, Copy)]
pub struct FloorCamera {
    /// The middle of the picture, in pixels.
    pub centre: (f64, f64),
    /// The focal length, in pixels.
    pub focal: f64,
}

impl FloorCamera {
    /// Where the floor point that a pixel shows is, laid flat.
    ///
    /// # Parameters
    ///
    /// - `pixel`: the pixel (x to the right, y down).
    /// - `tilt`: how far the camera looks down, in radians. The camera does not roll.
    /// - `drop`: how far the floor is below the camera, in metres.
    ///
    /// # Returns
    ///
    /// The place in metres around the point under the camera: to the right of the camera, and
    /// ahead of it. `None` for a pixel at the horizon or above it.
    pub fn flatten(&self, pixel: (f64, f64), tilt: f64, drop: f64) -> Option<(f64, f64)> {
        let x = (pixel.0 - self.centre.0) / self.focal;
        let y = (pixel.1 - self.centre.1) / self.focal;
        let (sin, cos) = tilt.sin_cos();
        let below = y * cos + sin;
        (below > BELOW_HORIZON).then(|| {
            let depth = drop / below;
            (depth * x, depth * (cos - y * sin))
        })
    }

    /// The pixel that shows a place on the floor: the reverse of [`FloorCamera::flatten`].
    ///
    /// # Parameters
    ///
    /// - `place`: the place in metres around the point under the camera (right, ahead).
    /// - `tilt`: how far the camera looks down, in radians.
    /// - `drop`: how far the floor is below the camera, in metres.
    ///
    /// # Returns
    ///
    /// The pixel; `None` for a place behind the camera.
    pub fn pixel_of(&self, place: (f64, f64), tilt: f64, drop: f64) -> Option<(f64, f64)> {
        let (sin, cos) = tilt.sin_cos();
        let depth = drop * sin + place.1 * cos;
        (depth > 1e-6).then(|| {
            (
                self.centre.0 + self.focal * place.0 / depth,
                self.centre.1 + self.focal * (drop * cos - place.1 * sin) / depth,
            )
        })
    }
}

/// A turn about the vertical and a shift over the floor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rigid {
    /// The turn in radians, from the right towards ahead.
    pub angle: f64,
    /// The shift in metres (right, ahead), made after the turn.
    pub shift: (f64, f64),
}

impl Rigid {
    /// No turn and no shift.
    pub const STILL: Rigid = Rigid {
        angle: 0.0,
        shift: (0.0, 0.0),
    };

    /// A place turned and then shifted.
    pub fn apply(&self, place: (f64, f64)) -> (f64, f64) {
        let (sin, cos) = self.angle.sin_cos();
        (
            cos * place.0 - sin * place.1 + self.shift.0,
            sin * place.0 + cos * place.1 + self.shift.1,
        )
    }

    /// The motion that makes `first` and then this one.
    pub fn after(&self, first: &Rigid) -> Rigid {
        Rigid {
            angle: self.angle + first.angle,
            shift: self.apply(first.shift),
        }
    }

    /// The motion that takes this one back.
    pub fn inverse(&self) -> Rigid {
        let (sin, cos) = self.angle.sin_cos();
        Rigid {
            angle: -self.angle,
            shift: (
                -(cos * self.shift.0 + sin * self.shift.1),
                -(-sin * self.shift.0 + cos * self.shift.1),
            ),
        }
    }
}

/// How far the camera looks down in each picture, from the person: the lowest foot point is on
/// the floor, and the size of the body says how far away it is. A camera `camera_height` metres
/// over the floor then sees that point at one row for one tilt only.
///
/// # Parameters
///
/// - `frames`: the keypoints of each picture, in pixels.
/// - `scale`: the pixels per metre of the person in each picture.
/// - `times_ms`: when each picture is shown.
/// - `camera`: the camera.
/// - `camera_height`: how far the camera is over the floor, in metres.
///
/// # Returns
///
/// The tilt of each picture in radians, smoothed below 1 Hz; a picture with no foot takes the
/// tilt of the pictures around it. `None` with fewer than 10 pictures that show a foot.
pub fn tilt_from_feet(
    frames: &[Points],
    scale: &[f64],
    times_ms: &[u64],
    camera: &FloorCamera,
    camera_height: f64,
) -> Option<Vec<f64>> {
    const FEET: [usize; 6] = [
        p::LEFT_ANKLE,
        p::RIGHT_ANKLE,
        p::LEFT_HEEL,
        p::RIGHT_HEEL,
        p::LEFT_BIG_TOE,
        p::RIGHT_BIG_TOE,
    ];
    let read: Vec<Option<f64>> = frames
        .iter()
        .zip(scale)
        .map(|(frame, &scale)| {
            let lowest = FEET
                .iter()
                .filter(|&&i| frame[i].score >= SEEN)
                .map(|&i| frame[i].y)
                .fold(f64::NEG_INFINITY, f64::max);
            (lowest.is_finite() && scale > 0.0).then(|| {
                // scale = ((row - centre) cos(tilt) + focal sin(tilt)) / camera_height
                let under = lowest - camera.centre.1;
                (scale * camera_height / under.hypot(camera.focal))
                    .clamp(-1.0, 1.0)
                    .asin()
                    - under.atan2(camera.focal)
            })
        })
        .collect();
    let seen: Vec<(usize, f64)> = read
        .iter()
        .enumerate()
        .filter_map(|(t, tilt)| tilt.map(|tilt| (t, tilt)))
        .collect();
    if seen.len() < ENOUGH {
        return None;
    }
    // A picture with no foot: between the ones around it.
    let mut next = 0;
    let filled: Vec<f64> = (0..frames.len())
        .map(|t| {
            while next + 1 < seen.len() && seen[next + 1].0 <= t {
                next += 1;
            }
            let (from, a) = seen[next];
            match seen.get(next + 1) {
                Some(&(to, b)) if t > from => a + (b - a) * (t - from) as f64 / (to - from) as f64,
                _ => a,
            }
        })
        .collect();
    let times: Vec<f64> = times_ms.iter().map(|&t| t as f64 / 1000.0).collect();
    let slow = OneEuro {
        min_cutoff: 1.0,
        beta: 0.0,
        d_cutoff: 1.0,
    };
    Some(slow.filter_both_ways(&filled, &times))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::{Point2, POINTS};

    const CAMERA: FloorCamera = FloorCamera {
        centre: (240.0, 425.0),
        focal: 600.0,
    };

    #[test]
    fn a_floor_place_comes_back_from_its_pixel() {
        for place in [(0.0, 2.0), (-1.2, 3.5), (0.8, 1.1)] {
            let pixel = CAMERA.pixel_of(place, 0.3, 1.4).unwrap();
            let back = CAMERA.flatten(pixel, 0.3, 1.4).unwrap();
            assert!((back.0 - place.0).abs() < 1e-9 && (back.1 - place.1).abs() < 1e-9);
        }
    }

    #[test]
    fn a_pixel_above_the_horizon_is_not_on_the_floor() {
        // A level camera: the horizon is the middle row.
        assert!(CAMERA.flatten((240.0, 400.0), 0.0, 1.4).is_none());
        assert!(CAMERA.flatten((240.0, 700.0), 0.0, 1.4).is_some());
    }

    #[test]
    fn a_motion_and_its_inverse_cancel() {
        let motion = Rigid {
            angle: 0.4,
            shift: (0.3, -1.1),
        };
        let back = motion.inverse().apply(motion.apply((2.0, 5.0)));
        assert!((back.0 - 2.0).abs() < 1e-9 && (back.1 - 5.0).abs() < 1e-9);
        let twice = motion.after(&motion);
        let direct = motion.apply(motion.apply((2.0, 5.0)));
        let joined = twice.apply((2.0, 5.0));
        assert!((joined.0 - direct.0).abs() < 1e-9 && (joined.1 - direct.1).abs() < 1e-9);
    }

    #[test]
    fn the_tilt_is_read_from_where_the_feet_are_for_the_size_of_the_person() {
        // A camera 1.4 m over the floor that looks down by 0.2 rad at feet 3 m ahead.
        let (tilt, height) = (0.2_f64, 1.4);
        let feet = CAMERA.pixel_of((0.0, 3.0), tilt, height).unwrap();
        let depth = height * tilt.sin() + 3.0 * tilt.cos();
        let mut frame = [Point2::default(); POINTS];
        frame[p::LEFT_HEEL] = Point2 {
            x: feet.0,
            y: feet.1,
            score: 0.9,
        };
        let times: Vec<u64> = (0..20).map(|t| t * 33).collect();
        let found = tilt_from_feet(
            &[frame; 20],
            &[CAMERA.focal / depth; 20],
            &times,
            &CAMERA,
            height,
        )
        .unwrap();
        assert!((found[10] - tilt).abs() < 1e-6, "{}", found[10]);
        assert!(tilt_from_feet(&[frame; 5], &[200.0; 5], &times[..5], &CAMERA, height).is_none());
    }
}
