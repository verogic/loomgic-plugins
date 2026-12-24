use loomgicplugins_frame_reader::VideoRegion;
use loomgicplugins_plugin_sdk::{Cancel, Failure};

use crate::features::skeleton::{point as p, FloorSeen, Points, SEEN};

use super::floor_align_algorithm::{align_floor, FloorView, FLOOR_SIDE};
use super::floor_motion_algorithm::{tilt_from_feet, FloorCamera, Rigid};
use super::pan_shift_algorithm::{grey_copy, Small};

/// The floor of a picture is matched against a kept picture until its patches are this share of
/// the grey picture away; then the picture becomes the kept one.
const KEEP_WITHIN: f64 = 0.06;
/// A camera that stays within this of where it started is not carried: it stands, and the
/// background tells its turn. In metres.
const CARRIED: f64 = 0.25;
/// The floor is followed again when its tilts are further than this from where the person puts
/// them, in radians (half a degree).
const AGREE: f64 = 0.009;
/// The floor may show from this share of the person's height above their lowest keypoint.
const ABOVE_FEET: f64 = 0.25;
/// The height of an ankle over the floor, as a share of the height of the person.
const ANKLE: f64 = 0.039;

/// How a carried camera moved over the floor, for each picture of a track.
///
/// The camera is taken to stay `camera_height` over the floor and not to roll. The floor around
/// and below the person's feet is laid flat and matched against a kept picture (see
/// [`align_floor`]); from one picture to another it can only turn and shift, and that is the
/// camera's own motion. The same fit gives the change of the camera's tilt. The tilt itself
/// comes from the person (see [`tilt_from_feet`]): the tilts of the floor are moved, all by one
/// angle, to where the person puts them (the median), so the wobble of that reading from picture
/// to picture does not move the camera. A camera that stands still gives no motion at all and
/// does not drift.
///
/// # Parameters
///
/// - `video`: the decoded video.
/// - `times_ms`: the time of each picture of the track.
/// - `frames`: the keypoints of the person in each of those pictures, in pixels.
/// - `scale`: the pixels per metre of the person in each picture.
/// - `height`: the height of the person in metres.
/// - `camera_height`: how far the camera is over the floor, in metres.
/// - `focal`: the focal length of the camera in pixels.
/// - `cancel`: asked between pictures.
///
/// # Returns
///
/// The camera's place, turn and tilt and the person's ankles over the floor, for each picture.
/// `None` when the camera stays within 0.25 m of where it started (it stands; see
/// [`super::read_camera_pan`] for its turn), when the feet are seen in fewer than 10 pictures, or
/// when the floor could be followed in fewer than half of the pictures (a floor of one colour, a
/// person who fills the picture).
///
/// # Errors
///
/// `CANCELLED`.
#[allow(clippy::too_many_arguments)]
pub fn read_floor_motion(
    video: &VideoRegion,
    times_ms: &[u64],
    frames: &[Points],
    scale: &[f64],
    height: f64,
    camera_height: f64,
    focal: f64,
    cancel: &Cancel,
) -> Result<Option<FloorSeen>, Failure> {
    let camera = FloorCamera {
        centre: (video.width as f64 / 2.0, video.height as f64 / 2.0),
        focal,
    };
    let Some(by_feet) = tilt_from_feet(frames, scale, times_ms, &camera, camera_height) else {
        return Ok(None);
    };
    let median = |mut values: Vec<f64>| {
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    };
    let follow = |first: f64| {
        follow_floor(
            video,
            times_ms,
            frames,
            &camera,
            camera_height,
            first,
            cancel,
        )
    };
    let first = median(by_feet.clone());
    let mut followed = follow(first)?;
    // The floor gives how the tilt changes, the person where it is: when they are apart, the
    // floor is followed again from where the person puts the tilt.
    let apart = median(
        by_feet
            .iter()
            .zip(&followed.tilt)
            .map(|(a, b)| a - b)
            .collect(),
    );
    if apart.abs() > AGREE {
        followed = follow(first + apart)?;
    }
    let furthest = followed
        .poses
        .iter()
        .map(|pose| pose.shift.0.hypot(pose.shift.1))
        .fold(0.0, f64::max);
    if followed.count * 2 < frames.len() || furthest < CARRIED {
        return Ok(None);
    }
    let drop = camera_height - ANKLE * height;
    let feet = frames
        .iter()
        .enumerate()
        .map(|(t, frame)| {
            [p::LEFT_ANKLE, p::RIGHT_ANKLE].map(|i| {
                (frame[i].score >= SEEN)
                    .then(|| camera.flatten((frame[i].x, frame[i].y), followed.tilt[t], drop))
                    .flatten()
                    .map(|place| followed.poses[t].apply(place))
            })
        })
        .collect();
    Ok(Some(FloorSeen {
        place: followed.poses.iter().map(|pose| pose.shift).collect(),
        turn: followed.poses.iter().map(|pose| -pose.angle).collect(),
        tilt: followed.tilt,
        feet,
    }))
}

/// What one pass over the floor of a video gives.
struct Followed {
    /// For each picture, what takes a floor place around the camera to the floor of the first
    /// picture.
    poses: Vec<Rigid>,
    /// For each picture, how far the camera looks down, in radians.
    tilt: Vec<f64>,
    /// In how many pictures the floor could be followed.
    count: usize,
}

/// One pass of [`read_floor_motion`] over the video, with the camera's tilt in the first
/// picture taken as `first`.
fn follow_floor(
    video: &VideoRegion,
    times_ms: &[u64],
    frames: &[Points],
    camera: &FloorCamera,
    camera_height: f64,
    first: f64,
    cancel: &Cancel,
) -> Result<Followed, Failure> {
    let bytes = video.format.bytes_per_pixel();
    let mut poses = Vec::with_capacity(frames.len());
    let mut tilts = Vec::with_capacity(frames.len());
    // The kept picture, which picture it is, where the camera was then and how it was tilted.
    let mut kept: Option<(Small, usize, Rigid, f64)> = None;
    // The motion of the last picture against the kept one, and the camera now.
    let (mut step, mut pose, mut tilt) = (Rigid::STILL, Rigid::STILL, first);
    let mut count = 0_usize;
    for (at, (&time, points)) in times_ms.iter().zip(frames).enumerate() {
        if cancel.is_cancelled() {
            return Err(Failure::named("CANCELLED", "cancelled"));
        }
        if at % 100 == 0 {
            cancel.progress(&format!("floor: {at} of {} pictures", frames.len()));
        }
        let small = video
            .frames
            .binary_search_by_key(&time, |frame| frame.pts_ms)
            .ok()
            .and_then(|index| video.pixels(index))
            .and_then(|rgb| grey_copy(rgb, (video.width, video.height), bytes, points, FLOOR_SIDE));
        if let Some(small) = small {
            let mut keep = true;
            if let Some((key, from, start, key_tilt)) = &kept {
                let found = align_floor(
                    camera,
                    camera_height,
                    FloorView {
                        picture: key,
                        tilt: *key_tilt,
                    },
                    &small,
                    floor_top(&frames[*from], key),
                    (step, tilt),
                );
                if let Some(fit) = found {
                    step = fit.motion;
                    pose = start.after(&fit.motion);
                    tilt = fit.tilt;
                    count += 1;
                    keep = fit.moved > KEEP_WITHIN * FLOOR_SIDE as f64;
                }
            }
            if keep {
                kept = Some((small, at, pose, tilt));
                step = Rigid::STILL;
            }
        }
        poses.push(pose);
        tilts.push(tilt);
    }
    Ok(Followed {
        poses,
        tilt: tilts,
        count,
    })
}

/// The first row of a grey picture that may show floor around the person: a quarter of the
/// person's height above their lowest keypoint, or 0.6 of the picture when no person is seen.
fn floor_top(person: &Points, picture: &Small) -> usize {
    let rows = person
        .iter()
        .filter(|point| point.score >= SEEN)
        .map(|point| point.y * picture.factor)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| {
            (lo.min(y), hi.max(y))
        });
    let top = if rows.0.is_finite() {
        rows.1 - ABOVE_FEET * (rows.1 - rows.0)
    } else {
        0.6 * picture.height as f64
    };
    top.clamp(0.0, picture.height as f64) as usize
}
