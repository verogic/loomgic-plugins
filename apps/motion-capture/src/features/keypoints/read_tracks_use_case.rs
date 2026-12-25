use std::path::PathBuf;

use loomgicplugins_body_pose::models::{ModelPaths, ModelSpec};
use loomgicplugins_body_pose::people::{Keypoint, Person};
use loomgicplugins_body_pose::pose::{
    find_people, read_arms_again, read_person_again, FindSettings,
};
use loomgicplugins_body_pose::tracking::track_people;
use loomgicplugins_frame_reader::VideoRegion;
use loomgicplugins_onnx_device::{DeviceChoice, DeviceReport};
use loomgicplugins_plugin_sdk::{Cancel, Failure};

use crate::features::hand_state::open_or_closed;
use crate::features::skeleton::{point as p, Point2, Points, SEEN};

use super::choose_hand_algorithm::{choose_hand, fill_between};
use super::choose_reading_algorithm::choose_reading;
use super::clean_track_algorithm::{clean_track, to_halpe};
use super::read_hand_use_case::{read_hand, HandRead, HandSeen};

/// A track shorter than this many pictures is left out: it is a passer-by or a mistake.
const SHORTEST_TRACK: usize = 10;

/// The shortest time between two pictures in which the hands are read, in milliseconds: every
/// second picture of a video with 30 pictures a second.
const HAND_STEP_MS: u64 = 50;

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
    /// Whether the left and the right hand look open or closed, as all their reads in the picture
    /// say together (see [`open_or_closed`]).
    pub open: Vec<[Option<f64>; 2]>,
    /// The mean score of the body keypoints that the model saw, picture by picture (before
    /// cleaning), and the height of the person's box in pixels.
    pub sureness: Vec<(f64, f64)>,
}

/// One person in one picture with every reading of their keypoints, the first one in `person`.
#[derive(Debug, Clone)]
struct Seen {
    person: Person,
    readings: Vec<Vec<Keypoint>>,
}

/// Reads the people of every picture of `video` in several ways, follows each through the video,
/// chooses the reading to take in each picture, reads their hands there in several ways when
/// asked and chooses among those too, and cleans each track.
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
        mirrored: false,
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
        let (people, used) = find_people(settings.model, &settings.paths, rgb, size, &find)?;
        report = used.or(report);
        let mut people_seen = Vec::with_capacity(people.len());
        for mut person in people {
            let mut readings = read_person_again(
                settings.model,
                &settings.paths,
                settings.device,
                rgb,
                size,
                &person,
            )?;
            scale_person(&mut person, factor);
            for keypoint in readings.iter_mut().flatten() {
                scale_keypoint(keypoint, factor);
            }
            readings.insert(0, person.keypoints.clone());
            people_seen.push(Seen { person, readings });
        }
        frames.push((time, people_seen.iter().map(|s| s.person.clone()).collect()));
        seen.push(people_seen);
    }
    let mut tracks: Vec<TrackPoints> = Vec::new();
    for track in track_people(&frames) {
        if track.samples.len() < SHORTEST_TRACK {
            continue;
        }
        let first = track.samples[0].frame;
        let last = track.samples[track.samples.len() - 1].frame;
        let span = last - first + 1;
        let mut times_ms = Vec::with_capacity(span);
        let mut readings: Vec<Vec<Points>> = Vec::with_capacity(span);
        let mut sureness = Vec::with_capacity(span);
        let mut samples = track.samples.iter().peekable();
        for frame in first..=last {
            times_ms.push(frames[frame].0);
            let sample = samples.next_if(|sample| sample.frame == frame);
            let ways = sample
                .and_then(|sample| {
                    seen[frame]
                        .iter()
                        .find(|s| s.person.bbox == sample.person.bbox)
                })
                .map_or(&[][..], |s| &s.readings);
            readings.push(ways.iter().map(|way| to_halpe(&numbers(way))).collect());
            // The whole body, read plain and mirrored, says how sure the network is.
            let scores: Vec<f64> = ways
                .iter()
                .take(2)
                .flat_map(|way| way.iter().take(17).map(|k| f64::from(k.score)))
                .collect();
            let mean = scores.iter().sum::<f64>() / scores.len().max(1) as f64;
            sureness.push((
                mean,
                sample.map_or(0.0, |sample| f64::from(sample.person.height())),
            ));
        }
        // The arms are read once more, now that it is known where they are.
        let points = choose_reading(&times_ms, &readings);
        for at in 0..span {
            if readings[at].is_empty() {
                continue;
            }
            if cancel.is_cancelled() {
                return Err(Failure::named("CANCELLED", "cancelled"));
            }
            if at % 10 == 0 {
                cancel.progress(&format!("arms: {at} of {span} pictures"));
            }
            let (rgb, size, factor) = picture_at(video, enhanced, first + at, times_ms[at])?;
            let around = &points[at.saturating_sub(1)..(at + 2).min(span)];
            let mut arms = read_arms_again(
                settings.model,
                &settings.paths,
                settings.device,
                rgb,
                size,
                &arm_places(around, factor),
                (sureness[at].1 / factor) as f32,
            )?;
            for keypoint in arms.iter_mut().flatten() {
                scale_keypoint(keypoint, factor);
            }
            readings[at].extend(arms.iter().map(|way| to_halpe(&numbers(way))));
        }
        let points = choose_reading(&times_ms, &readings);
        let mut hands = vec![[None, None]; span];
        let mut open = vec![[None; 2]; span];
        if let Some(model) = &settings.hands {
            let mut read_ms: Vec<u64> = Vec::new();
            let mut reads: [Vec<Vec<HandRead>>; 2] = [Vec::new(), Vec::new()];
            for (at, (&time, points)) in times_ms.iter().zip(&points).enumerate() {
                if read_ms.last().is_some_and(|last| time - last < HAND_STEP_MS) {
                    continue;
                }
                read_ms.push(time);
                if cancel.is_cancelled() {
                    return Err(Failure::named("CANCELLED", "cancelled"));
                }
                if at % 10 == 0 {
                    cancel.progress(&format!("hands: {at} of {span} pictures"));
                }
                let (rgb, size, factor) = picture_at(video, enhanced, first + at, time)?;
                for (side, (wrist, elbow)) in [
                    (p::LEFT_WRIST, p::LEFT_ELBOW),
                    (p::RIGHT_WRIST, p::RIGHT_ELBOW),
                ]
                .into_iter()
                .enumerate()
                {
                    let limb = [points[wrist], points[elbow]];
                    let looks = reads_of(model, settings.device, rgb, size, limb, factor)?;
                    open[at][side] =
                        open_or_closed(looks.iter().map(|r| (r.hand.score, &r.hand.shape)));
                    reads[side].push(looks);
                }
            }
            for (side, reads) in reads.into_iter().enumerate() {
                let chosen = choose_hand(&read_ms, reads, side == 1);
                let filled = fill_between(&times_ms, &read_ms, &chosen);
                for (hands, hand) in hands.iter_mut().zip(filled) {
                    hands[side] = hand;
                }
            }
        }
        tracks.push(TrackPoints {
            person: track.id,
            frames: clean_track(&times_ms, &points),
            times_ms,
            hands,
            open,
            sureness,
        });
    }
    tracks.sort_by_key(|track| std::cmp::Reverse(track.frames.len()));
    Ok((tracks, report))
}

/// Where the arms and the hips are in a picture and in those beside it (a fast hand is elsewhere
/// in the next one), in the picture's pixels. `factor` brings them to the video's.
fn arm_places(frames: &[Points], factor: f64) -> Vec<(f32, f32)> {
    let arms = p::LEFT_SHOULDER..=p::RIGHT_HIP;
    frames
        .iter()
        .flat_map(|points| &points[arms.clone()])
        .filter(|point| point.score > 0.0)
        .map(|point| ((point.x / factor) as f32, (point.y / factor) as f32))
        .collect()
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
        let wanted = copy
            .use_ms
            .iter()
            .any(|&(from, to)| (from..=to).contains(&time));
        if wanted && time >= copy.from_ms {
            let inside = time - copy.from_ms;
            let nearest = copy
                .video
                .frames
                .iter()
                .enumerate()
                .min_by_key(|(_, frame)| {
                    frame.pts_ms.abs_diff(inside + copy.video.frames[0].pts_ms)
                });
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

/// The reads of the hand at the end of `limb` (its wrist and its elbow, in the video's pixels),
/// when both are seen, in the video's pixels. `factor` brings the picture's pixels to the video's.
fn reads_of(
    model: &std::path::Path,
    device: DeviceChoice,
    rgb: &[u8],
    size: (usize, usize),
    limb: [Point2; 2],
    factor: f64,
) -> Result<Vec<HandRead>, Failure> {
    if limb.iter().any(|point| point.score < SEEN) {
        return Ok(Vec::new());
    }
    let [wrist, elbow] = limb.map(|point| (point.x / factor, point.y / factor));
    let mut reads = read_hand(model, device, rgb, size, wrist, elbow)?;
    for read in &mut reads {
        scale_hand(&mut read.hand, factor);
    }
    Ok(reads)
}

/// The keypoints as `(x, y, score)`.
fn numbers(keypoints: &[Keypoint]) -> Vec<(f64, f64, f64)> {
    keypoints
        .iter()
        .map(|k| (f64::from(k.x), f64::from(k.y), f64::from(k.score)))
        .collect()
}

/// The person in the video's pixels, when it was read in a clearer copy of another size.
fn scale_person(person: &mut Person, factor: f64) {
    for keypoint in &mut person.keypoints {
        scale_keypoint(keypoint, factor);
    }
    for value in &mut person.bbox {
        *value *= factor as f32;
    }
}

/// The keypoint in the video's pixels, when it was read in a clearer copy of another size.
fn scale_keypoint(keypoint: &mut Keypoint, factor: f64) {
    keypoint.x *= factor as f32;
    keypoint.y *= factor as f32;
}

/// Brings the hand to the video's pixels (its shape in metres does not change).
fn scale_hand(hand: &mut HandSeen, factor: f64) {
    for point in &mut hand.picture {
        point.0 *= factor;
        point.1 *= factor;
    }
}
