# video-audio

The sound of a video as an audio file, in the format, the sample rate and the loudness another step needs. A loomgic plugin written in Rust: one program, nothing to install besides **FFmpeg**, which loomgic already looks for (`loomgic doctor`). The plugin starts the FFmpeg on the system path, or the one `LOOMGIC_FFMPEG` names.

## `extract`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives `{ audio, format, sampleRate, channels, track }`: `audio` is the stored file (`sampleRate` and `channels` are `null` when they are the source's).

```json
{ "Speech": { "type": "video-audio.extract", "runAfter": { "Open": ["Succeeded"] },
              "inputs": { "media": "@body('Open')", "format": "wav", "sampleRate": 16000, "channels": 1 } } }
```

## `normalize`

The same, at a loudness you set. The plugin measures the sound first and then changes it by a straight gain, so the dynamics stay.

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives what `extract` gives, and `targetLufs`, `inputLufs`, `inputTruePeakDb` and `inputLoudnessRange`: how loud the source was, which is also a way to compare videos. A silent sound is a 422: its loudness cannot be changed.

## Failures

400 for a param that is wrong or a missing `media`; 404 when the file is not there; 422 when FFmpeg cannot be started (install it, or set `LOOMGIC_FFMPEG`) or cannot read the audio (a damaged file, a track the media does not have, a media with no sound); `CANCELLED` when the call was cancelled (FFmpeg is stopped).

The encoders `libopus` and `libmp3lame` come with most FFmpeg builds; with a build that lacks one, that format is a 422 that says so.

## What it uses

Only FFmpeg, as the user's own installation: nothing is bundled and nothing is downloaded. Its licence is the user's to know; the plugin does not link it.

## Try it

[`examples/take-the-sound-out.loom`](examples/take-the-sound-out.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run take-the-sound-out.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "take-the-sound-out",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Sound": {
      "type": "video-audio.extract",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "format": "flac", "startMs": 0, "endMs": 30000 }
    },
    "Even": {
      "type": "video-audio.normalize",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "format": "mp3", "targetLufs": -16 }
    }
  },
  "outputs": {
    "sound": { "value": "@body('Sound').audio" },
    "normalised": { "value": "@body('Even').audio" },
    "loudnessBefore": { "value": "@body('Even').inputLufs" }
  }
}
```

<!-- example:end -->

Run on a 74-second narrated video:

```json
{
  "loudnessBefore": -21.44,
  "normalised": { "blob": "sha256:f769b5…", "mime": "audio/mpeg", "path": "blobs/f769b5….mp3", "bytes": 1672898 },
  "sound": { "blob": "sha256:8b2436…", "mime": "audio/flac", "path": "blobs/8b2436….flac", "bytes": 4963219 }
}
```

(Long lists are cut to two items here.)

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Runs on | windows-x86_64, linux-x86_64, linux-aarch64, macos-aarch64, macos-x86_64 |
| Memory | about 300 MB |
| Network | none of its own |
| Longest call | 60 minutes |

### `video-audio.extract`

Writes the sound of a video, or a stretch of it, as an audio file in the format, sample rate and channels you choose, from the audio track you choose. Use it when another step needs a particular kind of audio, such as 16 kHz mono for speech models.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video or sound: an object with an absolute file path (a stored file, or a video as media.open gives it) or a path in text. |
| `format` | `wav`, `flac`, `opus`, `mp3` | `wav` | The kind of file: wav (plain, the default), flac (smaller, no loss), opus or mp3 (much smaller). |
| `sampleRate` | whole number, 8000 to 192000 |  | Samples a second. Left out, the source's (48000 for normalize). Speech models read 16000. |
| `channels` | `1`, `2` |  | 1 for mono, 2 for stereo. Left out, the source's. |
| `startMs` | whole number |  | Where the stretch starts, in milliseconds (default: the start). |
| `endMs` | whole number, 1 or more |  | Where the stretch ends, in milliseconds (default: the end). It must be after the start. |
| `track` | whole number, 0 to 31 | `0` | Which sound of a video that has more than one, counting from 0. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `audio` | stored file | The audio: a stored file. |
| `format` | text | Format |
| `sampleRate` | whole number, or null | The rate asked for; null when it is the source's. |
| `channels` | whole number, or null | The channels asked for; null when they are the source's. |
| `track` | whole number | Audio track |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong or media is missing. |
| `404` | The file is not there. |
| `422` | FFmpeg could not be started, or could not read the audio (the file is damaged, has no such track, or has no audio). |
| `CANCELLED` | The call was cancelled. |

### `video-audio.normalize`

Writes the sound of a video, or a stretch of it, at a loudness you set, so videos can be compared and heard at one level. It measures the sound first and then changes it by a straight gain, so the dynamics stay. A silent sound cannot be normalised.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video or sound: an object with an absolute file path (a stored file, or a video as media.open gives it) or a path in text. |
| `format` | `wav`, `flac`, `opus`, `mp3` | `wav` | The kind of file: wav (plain, the default), flac (smaller, no loss), opus or mp3 (much smaller). |
| `sampleRate` | whole number, 8000 to 192000 |  | Samples a second. Left out, the source's (48000 for normalize). Speech models read 16000. |
| `channels` | `1`, `2` |  | 1 for mono, 2 for stereo. Left out, the source's. |
| `startMs` | whole number |  | Where the stretch starts, in milliseconds (default: the start). |
| `endMs` | whole number, 1 or more |  | Where the stretch ends, in milliseconds (default: the end). It must be after the start. |
| `track` | whole number, 0 to 31 | `0` | Which sound of a video that has more than one, counting from 0. |
| `targetLufs` | number, -70 to -5 | `-16` | The integrated loudness to reach, in LUFS. |
| `truePeakDb` | number, -9 to 0 | `-1.5` | The highest peak allowed, in dB. |
| `loudnessRange` | number, 1 to 20 | `11` | The loudness range allowed, in LU. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `audio` | stored file | The audio: a stored file. |
| `format` | text | Format |
| `sampleRate` | whole number, or null | The rate asked for; null when it is the source's. |
| `channels` | whole number, or null | The channels asked for; null when they are the source's. |
| `track` | whole number | Audio track |
| `targetLufs` | number | The loudness aimed for, in LUFS. |
| `inputLufs` | number | How loud the source was, in LUFS. |
| `inputTruePeakDb` | number | The highest peak of the source, in dB. |
| `inputLoudnessRange` | number | The loudness range of the source, in LU. |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong or media is missing. |
| `404` | The file is not there. |
| `422` | FFmpeg could not be started, or could not read the audio (the file is damaged, has no such track, or has no audio). |
| `CANCELLED` | The call was cancelled. |

<!-- reference:end -->
