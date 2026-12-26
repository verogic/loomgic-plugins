# music-sync

Finds where a music starts inside a video's sound, and how much faster or slower the video plays it. A loomgic plugin written in Rust, so it is one program with nothing to install.

The use it was made for: a video has its music in low quality, you have the same music in good quality. This plugin says how late the good copy has to start to line up with the video; `media.replaceAudio` (with its `offsetMs`, `speed` and `keep`) then makes a new video with the original pictures and the good music.

## Action `findOffset`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives:

```json
{
  "Where": { "type": "music-sync.findOffset", "inputs": { "video": "@body('Open')", "music": "C:/music/song.flac" } },
  "Better": { "type": "media.replaceAudio", "runAfter": { "Where": ["Succeeded"] },
    "inputs": { "video": "@body('Open')", "sound": "C:/music/song.flac", "offsetMs": "@body('Where').offsetMs", "speed": "@body('Where').speed", "keep": "video" } }
}
```

The music goes into the video from the original file at full quality; this plugin only listens, at 8 kHz mono, to find the number.

### Many videos and many musics

The flow starts once (`Once` trigger) and takes its files from two sources, each a `data.listFiles` step with its own folder and filter: the videos (`kinds: ["video"]`) and the musics (`kinds: ["audio"]`). `data.match` pairs them by name without extension, and a `Foreach` over the pairs works on each video with its music (`@item().left.path`, `@item().right.path`):

```json
"Videos": { "type": "data.listFiles", "inputs": { "from": ["videos"], "kinds": ["video"] } },
"Musics": { "type": "data.listFiles", "inputs": { "from": ["music"], "kinds": ["audio"] } },
"Pairs": { "type": "data.match", "runAfter": { "Videos": ["Succeeded"], "Musics": ["Succeeded"] },
  "inputs": { "left": "@body('Videos')", "right": "@body('Musics')", "by": "stem", "onMissing": "fail" } },
```

A video with no music of its name fails the step and says which (or is left out with `onMissing: "skip"`); two musics with the same name are an error, never a guess. Any other field can be matched the same way (`name`, `extension`...), and a source can have several folders, patterns and filters (`extensions`, `kinds`).

### Trying it

`examples/replace-music.json` is the whole flow: put the videos in `videos/` and the good-quality musics in `music/`, each music named like its video (`song.mkv` and `song.flac`), and run it from that folder:

```
loomgic run replace-music.json --out result.json --plugins <loomgic-plugins>/apps
```

The new videos are `<name>-better.mp4` next to `result.json`, and the result lists the offset, speed and score of each. In the editor, open the same file; the folders and filters are set in the two "List files" steps.

## Keeping the video's speed or the music's

When `speed` is not 1 the two cannot both keep their speed. `media.replaceAudio` takes `speed` and `keep`:

- `keep: "video"` (the default): the picture is untouched and the music is stretched to fit it (pitch kept, FFmpeg `atempo`).
- `keep: "audio"`: the music is untouched and the picture is sped up or slowed down to fit it. The picture is made again (H.264, CRF 18), so it takes longer.

## How it works

Both sounds are decoded by loomgic to 8 kHz mono and compared with phase correlation (every frequency counts the same, only its timing matters), which survives a copy with a different tone, volume or noise.

1. The best delay over the whole length, and a line through ten 10-second pieces of the music found in the video, which gives the speed when it is a little off 1.
2. When no line confirms the speed (the video runs at another speed, so the whole-length match is smeared), speeds from 0.85 to 1.25 in steps of 0.001 are tried: five pieces of the music are stretched by each and looked for in the video at a quarter of the rate, and the speed where most pieces agree on the start wins.
3. The music is stretched by the speed found and the speed is narrowed by golden-section search on the strength of the match over the whole length.

## What was measured

On a made-up 40 s music (synthetic notes and a beat; no real song was used), the same music through a 3.5 kHz low-pass, half the volume and a 24 kbps AAC, put in a video:

| Case | `offsetMs` | `speed` | `score` |
|---|---|---|---|
| 3.3 s late, same speed | 3300 | 1 | 1984 |
| the video starts 5 s into the music | -5000 | 1 | 415 |
| 2 s late and 5% slower (true values 2000 and 1.05) | 2000 | 1.049997 | 1865 |
| a different synthetic music | refused, 422 | | 14 |

With the 5% slower video, `keep: "video"` gave a video of the original length with the music stretched to fit it, and `keep: "audio"` gave a video 1.05 times shorter with the music at its own speed (durations checked with ffprobe; not listened to).

## Limits

- One speed for the whole video. A video that cuts the music and joins it again is not handled.
- The speed search is slow: it took 13 s on this 40 s video and grows with the video's length, so a 4-minute video may take a minute or two. It only runs when the plain match is not confirmed.
- The default `minScoreSigma` 30 and the speed search were set from these few synthetic cases, not from a collection of real songs. The first versions of the speed search failed on the degraded copy (steps of 0.003 and the beat of the music did not find it), so a heavily degraded real copy at an odd speed may still be missed: check the result by listening.
- Sounds up to 30 minutes each; it needs memory in proportion (about 1.5 GB at the limit).
- Speech or effects over the music lower the score but rarely move the offset.

## Licences

Rust crates only (`rustfft`, MIT or Apache-2.0, and the shared sound reader), see `docs/licences.md`.

## Try it

[`examples/find-the-music.loom`](examples/find-the-music.loom) is a whole flow. Put a video named `video.mp4` and a music named `music.mp3` next to it, and run it from that folder:

```sh
loomgic run find-the-music.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "replace-the-music",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Music": { "type": "media.open", "inputs": {"path": "music.mp3"} },
    "Sync": {
      "type": "music-sync.findOffset",
      "runAfter": { "Open": ["Succeeded"], "Music": ["Succeeded"] },
      "inputs": { "video": "@body('Open')", "music": "@body('Music')" }
    }
  },
  "outputs": {
    "offsetMs": { "value": "@body('Sync').offsetMs" },
    "speed": { "value": "@body('Sync').speed" },
    "score": { "value": "@body('Sync').score" }
  }
}
```

<!-- example:end -->

Run on a 74-second video and a 40-second piece of its own sound, taken from 8 seconds in (`music.mp3`), so 8000 is the right answer:

```json
{ "offsetMs": 8000, "score": 751.9, "speed": 1.0 }
```

(Long lists are cut to two items here.)

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Runs on | windows-x86_64, linux-x86_64, linux-aarch64, macos-aarch64, macos-x86_64 |
| Memory | about 1500 MB |
| Network | none of its own |
| Longest call | 10 minutes |

### `music-sync.findOffset`

Tells how the music lies on a video's timeline by comparing the two sounds, however different their quality: how late it starts and, when the video runs at another speed, how much slower or faster. Give offsetMs and speed to media.replaceAudio to put a high-quality copy of the music in the video.

loomgic decodes for it: `video`: sound at 8000 Hz, one channel; `music`: sound at 8000 Hz, one channel.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `video` | file or path | **required** | The video, or any sound, that carries the music in low quality. |
| `music` | file or path | **required** | The music in good quality: a sound file or a video. |
| `minScoreSigma` | number, 2 to 100 | `30` | How far the best match over the whole length must stand out from chance. Below it the call still succeeds if three or more pieces of the music agree on a speed, and fails with 422 (no match) otherwise, so a wrong music is never put in a video. |
| `minOverlapMs` | whole number, 500 to 1800000 | `5000` | The least the two sounds must share. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `offsetMs` | whole number | Where the music's start falls on the video's timeline, in milliseconds. Negative when the video starts partway into the music. Give it to media.replaceAudio as offsetMs. |
| `score` | number | How far the match over the whole length stands out from chance, in standard deviations (a real copy at the same speed scores in the hundreds or more; unrelated music can reach about 15). 0 when only pieces of the music matched, as with a video at another speed. |
| `overlapMs` | whole number | How much of the music lies inside the video. |
| `speed` | number | How much longer the video takes than the music for the same stretch: 1 for the same speed, 1.05 when the video plays the music 5% slower. Give it to media.replaceAudio as speed, with keep to say which one keeps its speed. |
| `piecesOnLine` | whole number, or null | How many pieces of the music agreed on the speed; null when too few were found to tell (the speed is then 1). |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong or video or music is missing. |
| `404` | A file is not there. |
| `413` | A sound is longer than 30 minutes. |
| `422` | No match (not the same music), the sounds are silent, or a file is not a sound this plugin can read. |
| `CANCELLED` | The call was cancelled. |

<!-- reference:end -->
