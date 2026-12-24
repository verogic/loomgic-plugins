use crate::features::skeleton::{Points, SEEN};

/// The longer side of the small grey picture that the shift is measured in, in pixels.
pub const SMALL_SIDE: usize = 200;

/// The fewest background pixels that two pictures must share for a shift to be measured.
const FEWEST: usize = 200;

/// A small grey copy of a picture.
#[derive(Debug, Clone)]
pub struct Small {
    pub width: usize,
    pub height: usize,
    /// The brightness of each pixel, a row after another, 0 to 255.
    pub grey: Vec<f32>,
    /// `true` where the pixel shows the background, not the person.
    pub background: Vec<bool>,
    /// The pixels of this copy per pixel of the picture.
    pub factor: f64,
}

/// A small grey copy of a picture, with the box around the person marked as not background.
///
/// # Parameters
///
/// - `pixels`: the picture, `bytes` bytes for each pixel (red, green, blue first), a row after
///   another.
/// - `size`: the width and the height of the picture in pixels.
/// - `bytes`: the bytes of one pixel.
/// - `person`: the keypoints of the person in the picture, in its pixels.
///
/// # Returns
///
/// The copy, whose longer side is [`SMALL_SIDE`] pixels; `None` when `pixels` is too short or
/// the picture is empty.
pub fn small_picture(
    pixels: &[u8],
    size: (usize, usize),
    bytes: usize,
    person: &Points,
) -> Option<Small> {
    grey_copy(pixels, size, bytes, person, SMALL_SIDE)
}

/// A grey copy of a picture like [`small_picture`], whose longer side is `side` pixels (the
/// picture's own size when it is smaller).
pub fn grey_copy(
    pixels: &[u8],
    size: (usize, usize),
    bytes: usize,
    person: &Points,
    side: usize,
) -> Option<Small> {
    let (w, h) = size;
    if w == 0 || h == 0 || bytes == 0 || pixels.len() < w * h * bytes {
        return None;
    }
    let factor = (side as f64 / w.max(h) as f64).min(1.0);
    let width = ((w as f64 * factor).round() as usize).max(1);
    let height = ((h as f64 * factor).round() as usize).max(1);
    let mut sum = vec![0.0_f32; width * height];
    let mut count = vec![0.0_f32; width * height];
    let colours = bytes.min(3);
    for y in 0..h {
        let row = (y * height / h) * width;
        for x in 0..w {
            let at = (y * w + x) * bytes;
            let light: u32 = pixels[at..at + colours].iter().map(|&v| u32::from(v)).sum();
            let cell = row + x * width / w;
            sum[cell] += light as f32 / colours as f32;
            count[cell] += 1.0;
        }
    }
    let grey = sum
        .iter()
        .zip(&count)
        .map(|(s, c)| if *c > 0.0 { s / c } else { 0.0 })
        .collect();
    let mut background = vec![true; width * height];
    let seen: Vec<(f64, f64)> = person
        .iter()
        .filter(|point| point.score >= SEEN)
        .map(|point| (point.x * factor, point.y * factor))
        .collect();
    if seen.len() > 4 {
        let fold = |get: fn(&(f64, f64)) -> f64| {
            seen.iter()
                .map(get)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                })
        };
        let ((x0, x1), (y0, y1)) = (fold(|p| p.0), fold(|p| p.1));
        // The body is wider than its keypoints, and its shadow lies at its feet.
        let (mx, my) = (0.25 * (x1 - x0) + 3.0, 0.12 * (y1 - y0) + 3.0);
        let clamp = |v: f64, most: usize| (v.max(0.0) as usize).min(most);
        for y in clamp(y0 - my, height)..clamp(y1 + my + 1.0, height) {
            for x in clamp(x0 - mx, width)..clamp(x1 + mx + 1.0, width) {
                background[y * width + x] = false;
            }
        }
    }
    Some(Small {
        width,
        height,
        grey,
        background,
        factor,
    })
}

/// The mean difference in brightness of the background that `to` shows at `(x, y)` and `from`
/// shows at `(x - dx, y - dy)`, over every `step`-th pixel; `None` with too few such pixels.
fn difference(from: &Small, to: &Small, (dx, dy): (i64, i64), step: usize) -> Option<f64> {
    let (w, h) = (to.width as i64, to.height as i64);
    let (mut sum, mut n) = (0.0_f64, 0_usize);
    for y in (dy.max(0)..(h + dy).min(h)).step_by(step) {
        for x in (dx.max(0)..(w + dx).min(w)).step_by(step) {
            let (a, b) = ((y * w + x) as usize, ((y - dy) * w + x - dx) as usize);
            if to.background[a] && from.background[b] {
                sum += f64::from((to.grey[a] - from.grey[b]).abs());
                n += 1;
            }
        }
    }
    (n * step * step >= FEWEST).then(|| sum / n as f64)
}

/// How far the background moved between two small pictures of the same size.
///
/// The shift with the least mean difference in brightness of the background is searched: first
/// every second shift up to 16 pixels around `near` on every third pixel, then every shift up to
/// 2 pixels around the best on every pixel. A parabola through the best and its neighbours gives
/// the part of a pixel.
///
/// # Parameters
///
/// - `from`, `to`: the two pictures.
/// - `near`: the shift to search around, in pixels of the small pictures.
///
/// # Returns
///
/// The shift `(dx, dy)` in pixels of the small pictures: what `from` shows at a place, `to`
/// shows `dx` to the right and `dy` down. `None` when the pictures differ in size or share too
/// little background.
pub fn shift_between(from: &Small, to: &Small, near: (i64, i64)) -> Option<(f64, f64)> {
    if from.width != to.width || from.height != to.height {
        return None;
    }
    let best_of = |around: (i64, i64), reach: i64, by: usize, step: usize| {
        (-reach..=reach)
            .step_by(by)
            .flat_map(|dy| (-reach..=reach).step_by(by).map(move |dx| (dx, dy)))
            .filter_map(|(dx, dy)| {
                let at = (around.0 + dx, around.1 + dy);
                difference(from, to, at, step).map(|d| (d, at))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let (_, rough) = best_of(near, 16, 2, 3)?;
    let (least, best) = best_of(rough, 2, 1, 1)?;
    let part = |before: (i64, i64), after: (i64, i64)| -> f64 {
        match (
            difference(from, to, before, 1),
            difference(from, to, after, 1),
        ) {
            (Some(l), Some(r)) if l - 2.0 * least + r > 1e-9 => {
                (0.5 * (l - r) / (l - 2.0 * least + r)).clamp(-0.5, 0.5)
            }
            _ => 0.0,
        }
    };
    Some((
        best.0 as f64 + part((best.0 - 1, best.1), (best.0 + 1, best.1)),
        best.1 as f64 + part((best.0, best.1 - 1), (best.0, best.1 + 1)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::{Point2, POINTS};

    /// A picture of a smooth pattern moved by `(dx, dy)` pixels, with a bright box (a person) at
    /// `person` that does not move with it.
    fn picture(size: (usize, usize), moved: (f64, f64), person: (usize, usize)) -> Vec<u8> {
        let mut pixels = Vec::with_capacity(size.0 * size.1 * 3);
        for y in 0..size.1 {
            for x in 0..size.0 {
                let (u, v) = (x as f64 - moved.0, y as f64 - moved.1);
                let wave = (u * 0.11).sin() + (v * 0.07).cos() + ((u + 2.0 * v) * 0.031).sin();
                let inside =
                    x >= person.0 && x < person.0 + 60 && y >= person.1 && y < person.1 + 200;
                let light = if inside { 250.0 } else { 128.0 + 40.0 * wave };
                pixels.extend([light as u8; 3]);
            }
        }
        pixels
    }

    /// Keypoints on the corners and the middle of the person's box.
    fn points(person: (usize, usize)) -> Points {
        let mut points = [Point2 {
            x: 0.0,
            y: 0.0,
            score: 0.0,
        }; POINTS];
        for (at, (x, y)) in [(0, 0), (60, 0), (0, 200), (60, 200), (30, 100), (30, 50)]
            .into_iter()
            .enumerate()
        {
            points[at] = Point2 {
                x: (person.0 + x) as f64,
                y: (person.1 + y) as f64,
                score: 1.0,
            };
        }
        points
    }

    #[test]
    fn the_shift_of_the_background_is_found_while_the_person_moves_the_other_way() {
        let size = (400, 800);
        let small = |moved, person| {
            small_picture(&picture(size, moved, person), size, 3, &points(person)).unwrap()
        };
        let (from, to) = (
            small((0.0, 0.0), (200, 300)),
            small((36.0, -12.0), (150, 320)),
        );
        let (dx, dy) = shift_between(&from, &to, (0, 0)).unwrap();
        // A quarter of the size: 9 pixels to the right, 3 up.
        assert!(
            (dx - 9.0).abs() < 0.2 && (dy + 3.0).abs() < 0.2,
            "{dx} {dy}"
        );
    }

    #[test]
    fn a_picture_that_shows_only_the_person_gives_no_shift() {
        let size = (400, 800);
        let mut all = points((0, 0));
        (all[1].x, all[3].x, all[2].y, all[3].y) = (400.0, 400.0, 800.0, 800.0);
        let small = small_picture(&picture(size, (0.0, 0.0), (0, 0)), size, 3, &all).unwrap();
        assert!(shift_between(&small, &small, (0, 0)).is_none());
    }
}
