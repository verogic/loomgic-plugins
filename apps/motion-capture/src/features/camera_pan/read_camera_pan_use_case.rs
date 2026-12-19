use loomgicplugins_frame_reader::VideoRegion;
use loomgicplugins_plugin_sdk::{Cancel, Failure};

use crate::features::skeleton::Points;

use super::pan_shift_algorithm::{shift_between, small_picture, Small, SMALL_SIDE};

/// The background of a picture is measured against a kept picture until it is this share of the
/// small picture away from it; then the picture becomes the kept one.
const KEEP_WITHIN: f64 = 0.06;

/// How far the camera's picture moved over the background, for each picture of a track.
///
/// The background (all but the box around the person) of each picture is measured against a
/// kept picture, so a camera that stands still gives no shift at all and does not drift. The
/// kept picture changes when the background is 6% of the picture away from it. A zoom is not
/// measured.
///
/// # Parameters
///
/// - `video`: the decoded video.
/// - `times_ms`: the time of each picture of the track.
/// - `frames`: the keypoints of the person in each of those pictures, in pixels.
/// - `cancel`: asked between pictures.
///
/// # Returns
///
/// For each picture, how far the background moved in the picture since the first one, in
/// pixels: `(to the right, down)`. A picture that is missing or shows too little background
/// keeps the shift of the picture before it.
///
/// # Errors
///
/// `CANCELLED`.
pub fn read_camera_pan(
    video: &VideoRegion,
    times_ms: &[u64],
    frames: &[Points],
    cancel: &Cancel,
) -> Result<Vec<(f64, f64)>, Failure> {
    let bytes = video.format.bytes_per_pixel();
    let mut pan = Vec::with_capacity(frames.len());
    // The kept picture, where it is, and the last shift against it.
    let mut kept: Option<(Small, (f64, f64))> = None;
    let mut last = (0.0_f64, 0.0_f64);
    let mut now = (0.0, 0.0);
    for (at, (&time, points)) in times_ms.iter().zip(frames).enumerate() {
        if cancel.is_cancelled() {
            return Err(Failure::named("CANCELLED", "cancelled"));
        }
        if at % 100 == 0 {
            cancel.progress(&format!("camera motion: {at} of {} pictures", frames.len()));
        }
        let small = video
            .frames
            .binary_search_by_key(&time, |frame| frame.pts_ms)
            .ok()
            .and_then(|index| video.pixels(index))
            .and_then(|rgb| small_picture(rgb, (video.width, video.height), bytes, points));
        if let Some(small) = small {
            let near = (last.0.round() as i64, last.1.round() as i64);
            let found = kept
                .as_ref()
                .and_then(|(key, from)| shift_between(key, &small, near).map(|by| (by, *from)));
            // Far from the kept picture, or no background in common with it: keep this one.
            let mut keep = true;
            if let Some((shift, from)) = found {
                last = shift;
                now = (
                    from.0 + shift.0 / small.factor,
                    from.1 + shift.1 / small.factor,
                );
                keep = shift.0.abs().max(shift.1.abs()) > KEEP_WITHIN * SMALL_SIDE as f64;
            }
            if keep {
                kept = Some((small, now));
                last = (0.0, 0.0);
            }
        }
        pan.push(now);
    }
    Ok(pan)
}
