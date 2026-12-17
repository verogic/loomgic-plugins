use std::path::PathBuf;

use loomgicplugins_body_pose::models::{ModelPaths, ModelSpec};
use loomgicplugins_body_pose::people::Person;
use loomgicplugins_body_pose::pose::{find_people, FindSettings};
use loomgicplugins_body_pose::tracking::track_people;
use loomgicplugins_frame_reader::VideoRegion;
use loomgicplugins_onnx_device::{DeviceChoice, DeviceReport};
use loomgicplugins_plugin_sdk::{Cancel, Failure};

use crate::features::skeleton::{point as p, Points};

use super::clean_track_algorithm::{clean_track, to_halpe};
use super::read_hand_use_case::{read_hand, HandSeen};

/// A track shorter than this many pictures is left out: it is a passer-by or a mistake.
const SHORTEST_TRACK: usize = 10;

/// What the keypoints are read with.
#[derive(Debug, Clone)]
pub struct ReadSettings {
    pub model: &'static ModelSpec,
    pub paths: ModelPaths,
    /// The hand model, when the hands are read.
    pub hands: Option<PathBuf>,
    pub device: DeviceChoice,
    pub min_score: f32,
    pub most_people: usize,
}

/// A clearer copy of part of the video (for example from video-upscale), read in place of the
/// video between `from_ms` and `to_ms` where `use_ms` says.
pub struct Enhanced<'a> {
    pub video: &'a VideoRegion,
    /// Where the copy starts in the video, in milliseconds.
    pub from_ms: u64,
    /// The stretches of the video to read from the copy, `(from, to)` in milliseconds.
    pub use_ms: Vec<(u64, u64)>,
}

/// The keypoints of one person followed through the video, cleaned.
#[derive(Debug, Clone)]
pub struct TrackPoints {
    /// The number of the person in this run (never an identity).
    pub person: usize,
    pub times_ms: Vec<u64>,
    pub frames: Vec<Points>,
    /// The left and the right hand in each picture, when the hands are read.
    pub hands: Vec<[Option<HandSeen>; 2]>,
    /// The mean score of the body keypoints that the model saw, picture by picture (before
    /// cleaning), and the height of the person's box in pixels.
    pub sureness: Vec<(f64, f64)>,
}

/// One person in one picture with the hands read for them.
#[derive(Debug, Clone)]
struct Seen {
    person: Person,
    hands: [Option<HandSeen>; 2],
}

/// Reads the people of every picture of `video`, follows each through the video, reads their
/// hands when asked, and cleans each track.
///
/// # Returns
///
/// The tracks of at least ten pictures, the longest first, and what the networks ran on.
///
/// # Errors
///
/// A failure of a network, or `CANCELLED`.
pub fn read_tracks(
    video: &VideoRegion,
    enhanced: Option<&Enhanced<'_>>,
    settings: &ReadSettings,
    cancel: &Cancel,
) -> Result<(Vec<TrackPoints>, Option<DeviceReport>), Failure> {
    let find = FindSettings {
        device: settings.device,
        min_score: settings.min_score,
        most: settings.most_people,
        mirrored: true,
    };
    let mut frames: Vec<(u64, Vec<Person>)> = Vec::with_capacity(video.frames.len());
    let mut seen: Vec<Vec<Seen>> = Vec::with_capacity(video.frames.len());
    let mut report = None;
    for index in 0..video.frames.len() {
        if cancel.is_cancelled() {
            return Err(Failure::named("CANCELLED", "cancelled"));
        }
        if index % 10 == 0 {
            cancel.progress(&format!("{index} of {} pictures", video.frames.len()));
        }
        let time = video.frames[index].pts_ms;
        let (rgb, size, factor) = picture_at(video, enhanced, index, time)?;
        let (mut people, used) = find_people(settings.model, &settings.paths, rgb, size, &find)?;
        report = used.or(report);
        let mut with_hands = Vec::with_capacity(people.len());
        for person in &mut people {
            let hands = match &settings.hands {
                Some(model) => [
                    hand_of(model, settings.device, rgb, size, person, p::LEFT_WRIST, p::LEFT_ELBOW)?,
                    hand_of(model, settings.device, rgb, size, person, p::RIGHT_WRIST, p::RIGHT_ELBOW)?,
                ],
                None => [None, None],
            };
            scale_person(person, factor);
            let hands = hands.map(|hand| hand.map(|h| scale_hand(h, factor)));
            with_hands.push(Seen {
                person: person.clone(),
                hands,
            });
        }
        frames.push((time, people));
        seen.push(with_hands);
    }
    let mut tracks: Vec<TrackPoints> = track_people(&frames)
        .into_iter()
        .filter(|track| track.samples.len() >= SHORTEST_TRACK)
        .map(|track| {
            let first = track.samples[0].frame;
            let last = track.samples[track.samples.len() - 1].frame;
            let span = last - first + 1;
            let mut times_ms = Vec::with_capacity(span);
            let mut points = Vec::with_capacity(span);
            let mut hands = Vec::with_capacity(span);
            let mut sureness = Vec::with_capacity(span);
            let mut samples = track.samples.iter().peekable();
            for frame in first..=last {
                times_ms.push(frames[frame].0);
                match samples.next_if(|sample| sample.frame == frame) {
                    Some(sample) => {
                        let keypoints: Vec<(f64, f64, f64)> = sample
                            .person
                            .keypoints
                            .iter()
                            .map(|k| (f64::from(k.x), f64::from(k.y), f64::from(k.score)))
                            .collect();
                        let mean = keypoints.iter().take(17).map(|k| k.2).sum::<f64>() / 17.0;
                        sureness.push((mean, f64::from(sample.person.height())));
                        points.push(to_halpe(&keypoints));
                        let hand = seen[frame]
                            .iter()
                            .find(|s| s.person.bbox == sample.person.bbox)
                            .map(|s| s.hands.clone())
                            .unwrap_or([None, None]);
                        hands.push(hand);
                    }
                    None => {
                        sureness.push((0.0, 0.0));
                        points.push(to_halpe(&[]));
                        hands.push([None, None]);
                    }
                }
            }
            TrackPoints {
                person: track.id,
                frames: clean_track(&times_ms, &points),
                times_ms,
                hands,
                sureness,
            }
        })
        .collect();
    tracks.sort_by_key(|track| std::cmp::Reverse(track.frames.len()));
    Ok((tracks, report))
}

/// A picture as rgb24 bytes, its size (width, height) and the factor to the video's pixels.
type Picture<'a> = (&'a [u8], (usize, usize), f64);

/// The picture to read at `index`: from the clearer copy when one covers this time, else from the
/// video; and the factor that brings its pixels back to the video's.
fn picture_at<'a>(
    video: &'a VideoRegion,
    enhanced: Option<&Enhanced<'a>>,
    index: usize,
    time: u64,
) -> Result<Picture<'a>, Failure> {
    if let Some(copy) = enhanced {
        let wanted = copy.use_ms.iter().any(|&(from, to)| (from..=to).contains(&time));
        if wanted && time >= copy.from_ms {
            let inside = time - copy.from_ms;
            let nearest = copy
                .video
                .frames
                .iter()
                .enumerate()
                .min_by_key(|(_, frame)| frame.pts_ms.abs_diff(inside + copy.video.frames[0].pts_ms));
            if let Some((at, frame)) = nearest {
                if frame.pts_ms.abs_diff(inside + copy.video.frames[0].pts_ms) <= 50 {
                    if let Some(rgb) = copy.video.pixels(at) {
                        let factor = video.width as f64 / copy.video.width as f64;
                        return Ok((rgb, (copy.video.width, copy.video.height), factor));
                    }
                }
            }
        }
    }
    let rgb = video
        .pixels(index)
        .ok_or_else(|| Failure::status(500, "a picture of the video went missing"))?;
    Ok((rgb, (video.width, video.height), 1.0))
}

/// The hand of `person` at `wrist`, when the wrist and the elbow are seen.
fn hand_of(
    model: &std::path::Path,
    device: DeviceChoice,
    rgb: &[u8],
    size: (usize, usize),
    person: &Person,
    wrist: usize,
    elbow: usize,
) -> Result<Option<HandSeen>, Failure> {
    match (person.joint(wrist), person.joint(elbow)) {
        (Some(w), Some(e)) => read_hand(
            model,
            device,
            rgb,
            size,
            (f64::from(w.x), f64::from(w.y)),
            (f64::from(e.x), f64::from(e.y)),
        ),
        _ => Ok(None),
    }
}

/// The person in the video's pixels, when it was read in a clearer copy of another size.
fn scale_person(person: &mut Person, factor: f64) {
    if (factor - 1.0).abs() < 1e-9 {
        return;
    }
    let f = factor as f32;
    for keypoint in &mut person.keypoints {
        keypoint.x *= f;
        keypoint.y *= f;
    }
    for value in &mut person.bbox {
        *value *= f;
    }
}

/// The hand in the video's pixels (its shape in metres does not change).
fn scale_hand(mut hand: HandSeen, factor: f64) -> HandSeen {
    for point in &mut hand.picture {
        point.0 *= factor;
        point.1 *= factor;
    }
    hand
}
