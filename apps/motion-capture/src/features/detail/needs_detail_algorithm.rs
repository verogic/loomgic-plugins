/// Where the video was too unclear to read a person well, as stretches of time: a flow can make a
/// clearer copy of them (video-upscale) and give it back as `enhanced`.
#[derive(Debug, Clone, PartialEq)]
pub struct NeedsDetail {
    /// The stretches, `(from, to)` in milliseconds, in order and apart.
    pub ranges: Vec<(u64, u64)>,
}

/// A picture is unclear when the mean score of the body's keypoints is under this...
const UNSURE: f64 = 0.55;
/// ...or when the person is smaller than this many pixels tall...
const SMALL: f64 = 160.0;
/// ...or, when hands are read, when a hand was not found for a seen wrist this often in a stretch.
const STRETCH_MS: u64 = 1000;
/// Stretches closer than this are one.
const JOIN_MS: u64 = 1500;
/// Each stretch is widened by this either side.
const PAD_MS: u64 = 250;

/// The stretches where the person's keypoints were unsure or the person was small, from the
/// pictures of the longest track.
///
/// # Parameters
///
/// - `times_ms`: when each picture is shown.
/// - `sureness`: for each picture the mean keypoint score and the box height in pixels (0, 0 when
///   the person was not seen in it).
/// - `hands_missing`: for each picture, whether a hand was asked for and not found.
///
/// # Returns
///
/// The stretches, each at least a second long, joined and padded.
pub fn needs_detail(
    times_ms: &[u64],
    sureness: &[(f64, f64)],
    hands_missing: &[bool],
) -> NeedsDetail {
    let unclear: Vec<bool> = sureness
        .iter()
        .zip(hands_missing.iter().chain(std::iter::repeat(&false)))
        .map(|(&(score, height), &hand)| {
            (score > 0.0 && score < UNSURE) || (height > 0.0 && height < SMALL) || hand
        })
        .collect();
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    let mut start: Option<usize> = None;
    for at in 0..=unclear.len() {
        let on = unclear.get(at).copied().unwrap_or(false);
        match (on, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                let (a, b) = (times_ms[from], times_ms[at - 1]);
                if b.saturating_sub(a) + 1 >= STRETCH_MS / 2 {
                    ranges.push((a.saturating_sub(PAD_MS), b + PAD_MS));
                }
                start = None;
            }
            _ => {}
        }
    }
    let mut joined: Vec<(u64, u64)> = Vec::new();
    for range in ranges {
        match joined.last_mut() {
            Some(last) if range.0 <= last.1 + JOIN_MS => last.1 = last.1.max(range.1),
            _ => joined.push(range),
        }
    }
    let end = times_ms.last().copied().unwrap_or(0);
    for range in &mut joined {
        range.1 = range.1.min(end);
        if range.1 - range.0 < STRETCH_MS {
            range.1 = (range.0 + STRETCH_MS).min(end.max(range.0 + STRETCH_MS));
        }
    }
    NeedsDetail { ranges: joined }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsure_and_small_stretches_are_joined_and_padded_and_flickers_are_ignored() {
        let times: Vec<u64> = (0..100).map(|t| t * 100).collect();
        let sureness: Vec<(f64, f64)> = (0..100)
            .map(|t| match t {
                20..=29 => (0.4, 300.0),
                35..=40 => (0.8, 100.0),
                70 => (0.3, 300.0),
                _ => (0.8, 300.0),
            })
            .collect();
        let found = needs_detail(&times, &sureness, &[]);
        assert_eq!(found.ranges, vec![(1750, 4250)]);
        assert!(needs_detail(&times, &vec![(0.9, 400.0); 100], &[]).ranges.is_empty());
    }
}
