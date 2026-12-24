/// The side of the square picture the hand model reads.
pub const HAND_SIDE: usize = 224;

/// A square around a hand, turned so that the forearm points up in it (the hand model reads hands
/// with the fingers up best).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandCrop {
    /// The middle of the square in the picture, in pixels.
    pub centre: (f64, f64),
    /// The side of the square in the picture, in pixels.
    pub side: f64,
    /// The picture direction of the square's right edge (a unit vector, y down).
    pub right: (f64, f64),
    /// The picture direction of the square's downward edge.
    pub down: (f64, f64),
}

/// One way to look at a hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandLook {
    /// How far the hand is taken to bend from the line of the forearm, in degrees.
    pub bend: f64,
    /// Whether the picture is mirrored: a left hand then looks like a right one.
    pub mirrored: bool,
}

/// The ways each hand is looked at. The model reads a hand best with its fingers up and gives
/// up when they point elsewhere, and it reads the mirrored picture a little differently.
pub const HAND_LOOKS: [HandLook; 10] = [
    look(0.0, false),
    look(-60.0, false),
    look(-30.0, false),
    look(30.0, false),
    look(60.0, false),
    look(0.0, true),
    look(-60.0, true),
    look(-30.0, true),
    look(30.0, true),
    look(60.0, true),
];

const fn look(bend: f64, mirrored: bool) -> HandLook {
    HandLook { bend, mirrored }
}

/// The square for the hand at `wrist`, given its `elbow`, for one way to `look` at it: 1.5
/// forearms wide (at least 24 pixels), centred a little past the wrist along the forearm, or
/// along the way the hand is taken to bend.
///
/// # Returns
///
/// The square, or `None` when the wrist and the elbow are at the same place.
pub fn hand_crop(wrist: (f64, f64), elbow: (f64, f64), look: HandLook) -> Option<HandCrop> {
    let along = (wrist.0 - elbow.0, wrist.1 - elbow.1);
    let length = (along.0 * along.0 + along.1 * along.1).sqrt();
    if length < 1.0 {
        return None;
    }
    let (sin, cos) = look.bend.to_radians().sin_cos();
    let fore = (along.0 / length, along.1 / length);
    let up = (fore.0 * cos - fore.1 * sin, fore.0 * sin + fore.1 * cos);
    let side = (length * 1.5).max(24.0);
    // A bent hand turns about the wrist, so the wrist stays nearer to the middle.
    let ahead = if look.bend == 0.0 {
        length * 0.45
    } else {
        side * 0.2
    };
    let across = if look.mirrored { -1.0 } else { 1.0 };
    Some(HandCrop {
        centre: (wrist.0 + up.0 * ahead, wrist.1 + up.1 * ahead),
        side,
        right: (-up.1 * across, up.0 * across),
        down: (-up.0, -up.1),
    })
}

impl HandCrop {
    /// Where the point `(u, v)` of the square (0 to [`HAND_SIDE`]) is in the picture.
    pub fn to_picture(self, u: f64, v: f64) -> (f64, f64) {
        let k = self.side / HAND_SIDE as f64;
        let (a, b) = ((u - HAND_SIDE as f64 / 2.0) * k, (v - HAND_SIDE as f64 / 2.0) * k);
        (
            self.centre.0 + a * self.right.0 + b * self.down.0,
            self.centre.1 + a * self.right.1 + b * self.down.1,
        )
    }

    /// A direction `(x, y)` of the square in picture directions (the length is kept).
    pub fn turn(self, x: f64, y: f64) -> (f64, f64) {
        (
            x * self.right.0 + y * self.down.0,
            x * self.right.1 + y * self.down.1,
        )
    }

    /// The square as the hand model's input: `HAND_SIDE` × `HAND_SIDE` RGB numbers from 0 to 1,
    /// row after row, sampled from the `rgb24` picture of `size` (width, height) with bilinear
    /// filtering; outside the picture is black.
    pub fn sample(self, rgb: &[u8], size: (usize, usize)) -> Vec<f32> {
        let mut out = Vec::with_capacity(HAND_SIDE * HAND_SIDE * 3);
        for v in 0..HAND_SIDE {
            for u in 0..HAND_SIDE {
                let (x, y) = self.to_picture(u as f64 + 0.5, v as f64 + 0.5);
                out.extend(bilinear(rgb, size, x - 0.5, y - 0.5));
            }
        }
        out
    }
}

/// The colour at `(x, y)` of the picture (pixel centres at whole numbers), from 0 to 1.
fn bilinear(rgb: &[u8], size: (usize, usize), x: f64, y: f64) -> [f32; 3] {
    let (width, height) = (size.0 as i64, size.1 as i64);
    let (x0, y0) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = (x - x0 as f64, y - y0 as f64);
    let pixel = |px: i64, py: i64| -> [f64; 3] {
        if px < 0 || py < 0 || px >= width || py >= height {
            return [0.0; 3];
        }
        let at = ((py * width + px) * 3) as usize;
        [
            f64::from(rgb[at]),
            f64::from(rgb[at + 1]),
            f64::from(rgb[at + 2]),
        ]
    };
    let (a, b, c, d) = (
        pixel(x0, y0),
        pixel(x0 + 1, y0),
        pixel(x0, y0 + 1),
        pixel(x0 + 1, y0 + 1),
    );
    let mut colour = [0.0f32; 3];
    for k in 0..3 {
        let top = a[k] + (b[k] - a[k]) * fx;
        let bottom = c[k] + (d[k] - c[k]) * fx;
        colour[k] = ((top + (bottom - top) * fy) / 255.0) as f32;
    }
    colour
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_square_points_the_forearm_up_and_maps_back_to_the_picture() {
        // A forearm pointing to the right: the square's up is the picture's right.
        let crop = hand_crop((100.0, 50.0), (60.0, 50.0), HAND_LOOKS[0]).unwrap();
        assert_eq!(crop.centre, (118.0, 50.0));
        assert_eq!(crop.side, 60.0);
        let top_middle = crop.to_picture(112.0, 0.0);
        assert!((top_middle.0 - 148.0).abs() < 1e-9 && (top_middle.1 - 50.0).abs() < 1e-9);
        assert!(hand_crop((5.0, 5.0), (5.0, 5.0), HAND_LOOKS[0]).is_none());
        let rgb = vec![255u8; 200 * 100 * 3];
        let pixels = crop.sample(&rgb, (200, 100));
        assert_eq!(pixels.len(), HAND_SIDE * HAND_SIDE * 3);
        assert!(pixels.iter().all(|&v| (0.0..=1.0).contains(&v)));
    }

    #[test]
    fn a_bent_look_turns_the_square_and_a_mirrored_one_swaps_its_sides() {
        let crop = |look| hand_crop((100.0, 50.0), (60.0, 50.0), look).unwrap();
        // The forearm points to the right; a bend of 60° points the square's up down there.
        let down = crop(look(60.0, false)).down;
        assert!((down.0 + 0.5).abs() < 1e-9 && (down.1 + 0.75_f64.sqrt()).abs() < 1e-9);
        let (plain, mirrored) = (crop(look(0.0, false)), crop(look(0.0, true)));
        assert_eq!(plain.down, mirrored.down);
        assert_eq!(plain.right.1, -mirrored.right.1);
    }
}
