use crate::shared::linear_algebra::solve_linear;

use super::floor_motion_algorithm::{FloorCamera, Rigid};
use super::pan_shift_algorithm::Small;

/// The longer side of the grey picture that the floor is followed in, in pixels.
pub const FLOOR_SIDE: usize = 400;
/// Floor further from the camera than this is not used: a pixel covers too much of it. In metres.
const FAR: f64 = 8.0;
/// The fewest floor pixels that a motion is fitted to.
const FEWEST: usize = 400;
/// The most steps of one fit.
const ROUNDS: usize = 25;
/// A fit has settled when a step moves the camera less than this, in metres and in radians.
const SETTLED: f64 = 1e-4;
/// The least spread of brightness differences that the fit reckons with: the noise of a video.
const NOISE: f64 = 1.5;
/// A motion is believed when it leaves less than this share of the brightness differences that
/// no motion leaves.
const BETTER: f64 = 0.9;

/// One picture of a floor and how its camera was held.
#[derive(Debug, Clone, Copy)]
pub struct FloorView<'a> {
    /// The grey picture, with the person marked as not background.
    pub picture: &'a Small,
    /// How far the camera looks down, in radians.
    pub tilt: f64,
}

/// How a camera moved from one picture of a floor to another.
#[derive(Debug, Clone, Copy)]
pub struct FloorFit {
    /// The motion that takes a floor place around the camera of the second picture to the same
    /// place around the camera of the first.
    pub motion: Rigid,
    /// How far the camera looks down in the second picture, in radians.
    pub tilt: f64,
    /// The median distance that the floor pixels moved, in pixels of the grey pictures.
    pub moved: f64,
}

/// How the camera moved over the floor between two pictures, from every floor pixel at once.
///
/// Each background pixel of `key` from the row `top` down is put on the floor. The fit searches
/// the turn and the shift of the camera over the floor, and its tilt in `now`, for which `now`
/// shows those floor places with the same brightness (Gauss and Newton steps on the brightness
/// differences, as Lucas and Kanade did for one patch). One fit over the whole floor needs no
/// patch with texture in every direction: the edges of planks that run one way and the marks
/// that cross them are used together. The mean difference is taken out, because the light of a
/// phone video changes, and a pixel that differs much more than the others counts less (a
/// reflection, a shadow, a wall). The fit runs on pictures of half the size first. A motion that
/// does not make the pictures agree better than no motion is not believed: the noise of a video
/// and a person who walks past do not move a camera that stands. The fit then gives no motion
/// and the tilt of `key`.
///
/// # Parameters
///
/// - `camera`: the camera, for the pixels of the video itself.
/// - `drop`: how far the floor is below the camera, in metres.
/// - `key`: the first picture and the tilt of its camera.
/// - `now`: the second picture, of the same size.
/// - `top`: the first row of `key` that may show floor.
/// - `start`: the motion (as [`FloorFit::motion`]) and the tilt of `now` to search from.
///
/// # Returns
///
/// The fit; `None` when the pictures differ in size, show too little floor, or the floor does
/// not tell the motion (one colour, or lines of one direction only).
pub fn align_floor(
    camera: &FloorCamera,
    drop: f64,
    key: FloorView,
    now: &Small,
    top: usize,
    start: (Rigid, f64),
) -> Option<FloorFit> {
    if key.picture.width != now.width || key.picture.height != now.height {
        return None;
    }
    let halves = (halved(key.picture), halved(now));
    let from = (start.0.inverse(), start.1);
    let rough = fit(
        camera,
        drop,
        (&halves.0, key.tilt),
        &halves.1,
        (top / 2, 1),
        from,
    )
    .map_or(from, |found| (found.motion, found.tilt));
    let found = fit(camera, drop, (key.picture, key.tilt), now, (top, 2), rough)?;
    if found.apart > BETTER * found.apart_still {
        return Some(FloorFit {
            motion: Rigid::STILL,
            tilt: key.tilt,
            moved: 0.0,
        });
    }
    Some(FloorFit {
        motion: found.motion.inverse(),
        tilt: found.tilt,
        moved: found.moved,
    })
}

/// A grey picture of half the size: each pixel is the mean of four, and background only when
/// all four are.
fn halved(picture: &Small) -> Small {
    let (width, height) = (picture.width / 2, picture.height / 2);
    let mut grey = Vec::with_capacity(width * height);
    let mut background = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let at = 2 * y * picture.width + 2 * x;
            let four = [at, at + 1, at + picture.width, at + picture.width + 1];
            grey.push(four.iter().map(|&i| picture.grey[i]).sum::<f32>() / 4.0);
            background.push(four.iter().all(|&i| picture.background[i]));
        }
    }
    Small {
        width,
        height,
        grey,
        background,
        factor: picture.factor / 2.0,
    }
}

/// The brightness of a grey picture and its slope to the right and down, at a place between its
/// pixel middles; `None` at the rim, outside the picture or on the person.
fn brightness(picture: &Small, x: f64, y: f64) -> Option<(f64, f64, f64)> {
    if x < 1.0 || y < 1.0 {
        return None;
    }
    let (left, upper) = (x as usize, y as usize);
    if left + 2 >= picture.width || upper + 2 >= picture.height {
        return None;
    }
    let (w, at) = (picture.width, upper * picture.width + left);
    if !picture.background[at] || !picture.background[at + w + 1] {
        return None;
    }
    let (fx, fy) = (x - left as f64, y - upper as f64);
    let grey = |i: usize| f64::from(picture.grey[i]);
    let mix = |a: f64, b: f64, c: f64, d: f64| {
        (1.0 - fy) * ((1.0 - fx) * a + fx * b) + fy * ((1.0 - fx) * c + fx * d)
    };
    let corners = [at, at + 1, at + w, at + w + 1];
    let value = |get: &dyn Fn(usize) -> f64| {
        mix(
            get(corners[0]),
            get(corners[1]),
            get(corners[2]),
            get(corners[3]),
        )
    };
    Some((
        value(&grey),
        value(&|i| (grey(i + 1) - grey(i - 1)) / 2.0),
        value(&|i| (grey(i + w) - grey(i - w)) / 2.0),
    ))
}

/// A pixel of the first picture that shows floor: its brightness, where it is in the picture and
/// the place on the floor that it shows.
type FloorPixel = (f64, (f64, f64), (f64, f64));

/// What one fit at one size found.
struct Found {
    /// What takes a floor place around the camera of the first picture to the same place around
    /// the camera of the second.
    motion: Rigid,
    /// The tilt of the second camera, in radians.
    tilt: f64,
    /// The median distance that the floor pixels moved, in pixels.
    moved: f64,
    /// The median brightness difference that is left with this motion, and with no motion.
    apart: f64,
    apart_still: f64,
}

/// One fit of [`align_floor`] at one size, on every `every`-th pixel from the row `top` down.
/// The motion of `start` is as [`Found::motion`].
fn fit(
    camera: &FloorCamera,
    drop: f64,
    (key, key_tilt): (&Small, f64),
    now: &Small,
    (top, every): (usize, usize),
    start: (Rigid, f64),
) -> Option<Found> {
    // The floor that the key picture shows: the brightness, the pixel and the place.
    let mut floor: Vec<FloorPixel> = Vec::new();
    for y in (top.max(1)..key.height.saturating_sub(1)).step_by(every) {
        for x in (1..key.width.saturating_sub(1)).step_by(every) {
            let at = y * key.width + x;
            if !key.background[at] {
                continue;
            }
            let pixel = ((x as f64 + 0.5) / key.factor, (y as f64 + 0.5) / key.factor);
            if let Some(place) = camera
                .flatten(pixel, key_tilt, drop)
                .filter(|place| place.0.hypot(place.1) <= FAR)
            {
                floor.push((f64::from(key.grey[at]), (x as f64, y as f64), place));
            }
        }
    }
    if floor.len() < FEWEST {
        return None;
    }
    let (mut motion, mut tilt) = start;
    // For each floor pixel that `now` shows: the difference and how it changes with the turn,
    // the two shifts and the tilt.
    let mut seen: Vec<(f64, [f64; 4])> = Vec::with_capacity(floor.len());
    let mut far: Vec<f64> = Vec::with_capacity(floor.len());
    let mut apart_still = 0.0;
    // The first round only looks at what no motion leaves.
    for round in 0..=ROUNDS {
        seen.clear();
        far.clear();
        let (here, tilted_by) = if round == 0 {
            (Rigid::STILL, key_tilt)
        } else {
            (motion, tilt)
        };
        let (sin, cos) = tilted_by.sin_cos();
        for &(grey, from, place) in &floor {
            let at = here.apply(place);
            let Some(pixel) = camera.pixel_of(at, tilted_by, drop) else {
                continue;
            };
            let (x, y) = (pixel.0 * now.factor - 0.5, pixel.1 * now.factor - 0.5);
            let depth = drop * sin + at.1 * cos;
            let below = drop * cos - at.1 * sin;
            let scale = camera.focal * now.factor / depth;
            let Some((value, right, down)) = brightness(now, x, y) else {
                continue;
            };
            // How the brightness changes when the place moves to the right, and ahead.
            let across = right * scale;
            let ahead = -right * scale * at.0 * cos / depth - down * scale * drop / depth;
            let turned = (-(at.1 - here.shift.1), at.0 - here.shift.0);
            let tilted = -right * scale * at.0 * below / depth
                - down * scale * (depth * depth + below * below) / depth;
            seen.push((
                value - grey,
                [across * turned.0 + ahead * turned.1, across, ahead, tilted],
            ));
            far.push((x - from.0).hypot(y - from.1));
        }
        if seen.len() < FEWEST {
            return None;
        }
        let mut sorted: Vec<f64> = seen.iter().map(|v| v.0).collect();
        sorted.sort_by(f64::total_cmp);
        let light = sorted[sorted.len() / 2];
        for v in sorted.iter_mut() {
            *v = (*v - light).abs();
        }
        sorted.sort_by(f64::total_cmp);
        let apart = sorted[sorted.len() / 2];
        if round == 0 {
            apart_still = apart;
            continue;
        }
        let limit = 1.345 * (1.4826 * apart).max(NOISE);
        let mut normal = [[0.0_f64; 4]; 4];
        let mut pull = [0.0_f64; 4];
        for (differs, change) in &seen {
            let differs = differs - light;
            let weight = if differs.abs() <= limit {
                1.0
            } else {
                limit / differs.abs()
            };
            for i in 0..4 {
                pull[i] += weight * change[i] * differs;
                for j in 0..4 {
                    normal[i][j] += weight * change[i] * change[j];
                }
            }
        }
        let step = solve_linear(normal, pull)?;
        motion = Rigid {
            angle: motion.angle - step[0],
            shift: (motion.shift.0 - step[1], motion.shift.1 - step[2]),
        };
        tilt -= step[3];
        if step.iter().all(|v| v.abs() < SETTLED) {
            far.sort_by(f64::total_cmp);
            return Some(Found {
                motion,
                tilt,
                moved: far[far.len() / 2],
                apart,
                apart_still,
            });
        }
    }
    // A fit that still moves after all its steps did not find the floor.
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAMERA: FloorCamera = FloorCamera {
        centre: (120.0, 200.0),
        focal: 300.0,
    };
    const DROP: f64 = 1.4;

    /// The brightness of the floor at a place: planks along one way, with marks across them
    /// when `marks` is set.
    fn pattern(place: (f64, f64), marks: bool) -> f64 {
        let planks = 40.0 * (place.1 * 9.0).sin();
        let across = if marks {
            35.0 * (place.0 * 7.0 + place.1 * 2.0).sin() + 20.0 * (place.0 * 3.1).cos()
        } else {
            0.0
        };
        128.0 + planks + across
    }

    /// What a camera that looks down by `tilt` shows of the floor, in a picture of 240 by 400,
    /// after the camera moved: `camera_at` takes a place around the camera to the floor.
    fn view(tilt: f64, camera_at: Rigid, marks: bool) -> Small {
        let (width, height) = (240, 400);
        let mut grey = vec![200.0_f32; width * height];
        for y in 0..height {
            for x in 0..width {
                if let Some(place) = CAMERA.flatten((x as f64 + 0.5, y as f64 + 0.5), tilt, DROP) {
                    grey[y * width + x] = pattern(camera_at.apply(place), marks) as f32;
                }
            }
        }
        Small {
            width,
            height,
            grey,
            background: vec![true; width * height],
            factor: 1.0,
        }
    }

    #[test]
    fn a_camera_that_steps_turns_and_tips_over_a_floor_is_followed() {
        let moved = Rigid {
            angle: 0.03,
            shift: (0.06, 0.04),
        };
        let (key, now) = (view(0.3, Rigid::STILL, true), view(0.32, moved, true));
        let found = align_floor(
            &CAMERA,
            DROP,
            FloorView {
                picture: &key,
                tilt: 0.3,
            },
            &now,
            200,
            (Rigid::STILL, 0.3),
        )
        .unwrap();
        assert!(
            (found.motion.angle - moved.angle).abs() < 0.002,
            "{found:?}"
        );
        assert!(
            (found.motion.shift.0 - moved.shift.0).abs() < 0.005,
            "{found:?}"
        );
        assert!(
            (found.motion.shift.1 - moved.shift.1).abs() < 0.005,
            "{found:?}"
        );
        assert!((found.tilt - 0.32).abs() < 0.002, "{found:?}");
        assert!(found.moved > 1.0, "{found:?}");
    }

    #[test]
    fn a_camera_that_stands_still_is_found_still() {
        let key = view(0.3, Rigid::STILL, true);
        let still = FloorView {
            picture: &key,
            tilt: 0.3,
        };
        let found = align_floor(&CAMERA, DROP, still, &key, 200, (Rigid::STILL, 0.3)).unwrap();
        assert!(found.motion.angle.abs() < 1e-6, "{found:?}");
        assert!(
            found.motion.shift.0.hypot(found.motion.shift.1) < 1e-6,
            "{found:?}"
        );
        assert!(
            (found.tilt - 0.3).abs() < 1e-6 && found.moved < 1e-3,
            "{found:?}"
        );
    }

    #[test]
    fn the_noise_of_a_video_does_not_move_a_camera_that_stands() {
        let key = view(0.3, Rigid::STILL, true);
        let mut now = key.clone();
        // A noise of a few grey levels, the same at every run.
        let mut state = 7_u32;
        for grey in now.grey.iter_mut() {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *grey += (state >> 24) as f32 / 255.0 * 6.0 - 3.0;
        }
        let stands = FloorView {
            picture: &key,
            tilt: 0.3,
        };
        let found = align_floor(&CAMERA, DROP, stands, &now, 200, (Rigid::STILL, 0.3)).unwrap();
        assert_eq!(found.motion.shift, (0.0, 0.0), "{found:?}");
        assert_eq!(
            (found.motion.angle, found.tilt, found.moved),
            (0.0, 0.3, 0.0)
        );
    }

    #[test]
    fn a_floor_of_one_colour_or_a_person_who_fills_the_picture_tells_nothing() {
        let mut plain = view(0.3, Rigid::STILL, true);
        plain.grey.fill(90.0);
        let flat = FloorView {
            picture: &plain,
            tilt: 0.3,
        };
        assert!(align_floor(&CAMERA, DROP, flat, &plain, 200, (Rigid::STILL, 0.3)).is_none());
        let mut person = view(0.3, Rigid::STILL, true);
        person.background.fill(false);
        let hidden = FloorView {
            picture: &person,
            tilt: 0.3,
        };
        assert!(align_floor(&CAMERA, DROP, hidden, &person, 200, (Rigid::STILL, 0.3)).is_none());
    }

    #[test]
    fn planks_with_no_mark_across_them_do_not_tell_the_motion() {
        // The floor looks the same all along the planks: a step along them cannot be seen.
        let key = view(0.3, Rigid::STILL, false);
        let along = FloorView {
            picture: &key,
            tilt: 0.3,
        };
        assert!(align_floor(&CAMERA, DROP, along, &key, 200, (Rigid::STILL, 0.3)).is_none());
    }
}
