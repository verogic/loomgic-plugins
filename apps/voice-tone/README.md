# voice-tone

How each stretch of speech in a video is said: **how loud** it is against the usual speech of the same video (`low`, `normal`, `loud`), and **which emotion** the voice has (angry, calm, disgust, fear, happy, neutral, sad, surprise). No language model. A loomgic plugin written in Rust: one program, nothing to install. loomgic decodes the sound (16 kHz, one channel) and the plugin only listens to it.

## `measure`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives `{ segments, referenceDb, durationMs, device }`. Each segment keeps its own fields and gains the tone:

```json
{ "label": "Alan", "voice": "voice-1", "startMs": 27553, "endMs": 31755,
  "loudnessDb": -7.5, "relativeDb": 7.0, "loudness": "loud",
  "emotion": "neutral", "emotionConfidence": 0.81,
  "emotions": { "angry": 0.0, "calm": 0.05, "disgust": 0.02, "fear": 0.0, "happy": 0.0, "neutral": 0.81, "sad": 0.11, "surprise": 0.0 } }
```

- `loudnessDb` is the level of the speech in dB below full scale. Pauses between words are left out, so a sentence with pauses is not quieter.
- `referenceDb` is the middle level of all the stretches with speech, and `relativeDb` is the difference from it. "Loud" means loud for this video: a whisper film and a shouting match each have their own normal.
- Without `segments`, the windows with no speech are left out. With `segments`, every one comes back, and what cannot be measured is null (silence, or under half a second for the emotion).

```json
{ "Who": { "type": "speakers.find", "runAfter": { "Open": ["Succeeded"] }, "inputs": { "media": "@body('Open')" } },
  "Tone": { "type": "voice-tone.measure", "runAfter": { "Who": ["Succeeded"] },
            "inputs": { "media": "@body('Open')", "segments": "@body('Who').turns" } } }
```

## What to expect

- **Loudness** is plain signal processing. A line made 10 dB louder in a test conversation came out `loud` (+7 dB against the usual level, because the louder line also raises the usual level a little), and every other line came out `normal`.
- **The emotion is not tested on real speech.** The model was trained on acted speech in English and Hindi. On the synthetic Piper voices of the tests it said mostly `neutral`, `sad` for an apology, and `happy` or `fear` for one calm voice. Real voices, other languages, children and noise will be less certain. Measure it on your own videos before relying on it, and read `emotionConfidence` and `emotions` rather than the label alone.
- **Speed.** About 0.25 s for each sentence on a laptop processor. A stretch longer than 10 s is heard in equal parts of at most 10 s, and their probabilities are averaged.
- **The first call downloads the model** (95 MB) and keeps it in `~/.loomgic/models/voice-tone` (or in the folder `LOOMGIC_MODELS` names), after checking its size and sha256. Without a network and without the file, the call fails with a 503 and can be tried again.

## How it works

- **Loudness.** The stretch is cut into frames of 50 ms. Frames quieter than -50 dB below full scale count as pauses. The level is the mean energy of the other frames, in dB.
- **Emotion.** The stretch is scaled to zero mean and unit variance and given to a wav2vec2 base classifier (`prithivMLmods/Speech-Emotion-Classification`, as the 8-bit ONNX file of `onnx-community`), run by [ONNX Runtime](https://onnxruntime.ai). The plugin turns its 8 scores into probabilities.

## Licences

The plugin is MIT, like this repository. What it uses: the emotion model is Apache-2.0, fine-tuned from `facebook/wav2vec2-base-960h` (Apache-2.0) on `stapesai/ssi-speech-emotion-recognition` (listed as MIT). Where that dataset's recordings come from, and so what their terms are, is to be confirmed before the plugin is distributed. ONNX Runtime is MIT. The Rust crates are listed in [docs/licences.md](../../docs/licences.md). The model is **not packaged**: it is downloaded.

## Try it

[`examples/measure-the-tone.loom`](examples/measure-the-tone.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run measure-the-tone.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugins are not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "measure-the-tone",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Speech": {
      "type": "speech-to-text.transcribe",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "model": "base.en", "language": "en" }
    },
    "Tone": {
      "type": "voice-tone.measure",
      "runAfter": { "Speech": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "segments": "@body('Speech').sentences" }
    }
  },
  "outputs": { "segments": {"value": "@body('Tone').segments"} }
}
```

<!-- example:end -->

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Runs on | windows-x86_64, linux-x86_64, linux-aarch64, macos-aarch64 |
| Memory | about 1000 MB |
| Network | only to download its models, from huggingface.co, us.aws.cdn.hf.co, cas-bridge.xethub.hf.co |
| Longest call | 60 minutes |

### `voice-tone.measure`

How each stretch of speech is said: its loudness against the usual speech of the video (low, normal, loud) and the emotion of the voice. Give the sentences of speech-to-text or the turns of speakers in segments to measure them as they are; with none, the sound is measured in windows.

loomgic decodes for it: `media`: sound at 16000 Hz, one channel.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video or sound: a stored file or a video as media.open gives it, or a path in text. loomgic decodes its sound to 16 kHz, one channel. |
| `segments` | list of objects, at most 20000 |  | The stretches of speech to measure, each with startMs and endMs: the sentences of speech-to-text or the turns of speakers, as they are (their other fields are kept). Leave it out to measure the sound in windows. |
| `segments[].startMs` | whole number | **required** |  |
| `segments[].endMs` | whole number | **required** |  |
| `windowMs` | whole number, 1000 to 30000 | `3000` | How long each window is when no segments are given. |
| `loudDb` | number, 2 to 20 | `6` | How many dB above the usual speech of the video counts as loud, and below as low. |
| `emotions` | true or false | `true` | Tell the emotion of each stretch. Without it only the loudness is measured and no model is downloaded. |
| `device` | `auto`, `cpu`, `gpu` | `cpu` | Where the emotion model runs: cpu (the default), or gpu / auto, which use the graphics card (on Windows, any DirectX 12 card). A card that cannot be used falls back to the processor; the result says what ran. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `segments` | list of objects | The stretches given, with their fields and the tone added, or the windows with speech when none were given. A value that cannot be measured is null. |
| `segments[].startMs` | whole number | Start |
| `segments[].endMs` | whole number | End |
| `segments[].loudnessDb` | number, or null | How loud the speech is, in dB below full scale (pauses between words left out); null for silence. |
| `segments[].relativeDb` | number, or null | loudnessDb less referenceDb. |
| `segments[].loudness` | `low`, `normal`, `loud`, or null | Loudness |
| `segments[].emotion` | `angry`, `calm`, `disgust`, `fear`, `happy`, `neutral`, `sad`, `surprise`, or null | The likeliest emotion; null for silence or a stretch under half a second. Left out when emotions is false. |
| `segments[].emotionConfidence` | number, 0 to 1, or null | Emotion confidence |
| `segments[].emotions` | object, or null | The probability of each emotion. |
| `referenceDb` | number, or null | The middle level of the stretches with speech: what normal is for this video. |
| `durationMs` | whole number | Length |
| `device` | object, or null | What the emotion model really ran on: device, name (the graphics card, if one was used) and fallback (why not). Null when it did not run. |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, a segment has no valid startMs and endMs, or media is missing or not sound loomgic decoded for the plugin. |
| `422` | A file cannot be read or the model cannot be loaded. |
| `503` | The model could not be downloaded (it is fetched once, on first use). Trying again may work. |
| `CANCELLED` | The call was cancelled. |

### Every emotion

`emotion` is one of `angry`, `calm`, `disgust`, `fear`, `happy`, `neutral`, `sad`, `surprise`. `emotions` gives the probability of all eight.

<!-- reference:end -->
