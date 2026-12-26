# sound-clean

Takes steady noise out of a sound and hands the cleaned sound to the next plugin. A loomgic plugin written in Rust: one program, nothing to install.

## `reduceNoise`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives `{ audio, reducedDb }`. `audio` is **a description of the cleaned sound**, not the sound: the plugin writes the samples in the folder loomgic gave it and describes the file the way loomgic describes decoded sound. Give it to the next action that works on sound, which gets the file as it is, with nothing decoded again:

```json
{ "Clean": { "type": "sound-clean.reduceNoise", "inputs": { "audio": "@body('Open')" } },
  "Speech": { "type": "speech-to-text.transcribe", "runAfter": { "Clean": ["Succeeded"] },
              "inputs": { "media": "@body('Clean').audio" } } }
```

The cleaned sound is good for the run only (loomgic empties the folder when it ends). `reducedDb` says how much quieter the quietest tenth of the sound became: about the noise.

## Windows

`window` in the manifest says `mediaAt: audio`: the action only makes a sound for the next one. When the next action can be run a window at a time too (speech-to-text can), loomgic runs both together on each window of the video, so a two hour video is cleaned and listened to a few minutes at a time and never decoded whole. Each window measures its own noise, so noise that changes slowly through the video is followed.

## How it works

Spectral subtraction. The sound is cut into overlapping frames of 32 ms, the noise is measured as the average spectrum of the quietest tenth of the frames (the places where only the noise is heard), and every frame is turned down, frequency by frequency, by what the noise would add, never under `floorDb`. The overlap puts the sound back together exactly wherever nothing was turned down. Noise that comes and goes (a door, a dog, music) is not steady and stays. It is a plain method that helps with hum, fans and hiss; it is not a model and does not separate voices from music.

## Build

```sh
smith build -p sound-clean          # or: cargo build --release -p loomgicplugins-sound-clean
```

## Try it

[`examples/clean-a-recording.loom`](examples/clean-a-recording.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run clean-a-recording.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugins are not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "clean-a-recording",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Clean": {
      "type": "sound-clean.reduceNoise",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "audio": "@body('Open')", "strength": 0.7, "floorDb": -24 }
    },
    "After": {
      "type": "sound-graph.waveform",
      "runAfter": { "Clean": ["Succeeded"] },
      "inputs": { "audio": "@body('Clean').audio", "title": "After" }
    }
  },
  "outputs": {
    "cleaned": { "value": "@body('Clean').audio" },
    "reducedDb": { "value": "@body('Clean').reducedDb" },
    "picture": { "value": "@body('After').svg" }
  }
}
```

<!-- example:end -->

Run on 20 seconds of a voice with pink noise added. The cleaned sound is a decoded track other plugins read as it is, here the drawing:

```json
{
  "cleaned": {
    "bytes": 1280000,
    "channels": 1,
    "durationMs": 20000,
    "endMs": 20000,
    "file": "…/reduce-noise-0.f32le",
    "format": "f32le",
    "kind": "audio",
    "offsetBytes": 0,
    "sampleCount": 320000,
    "sampleRate": 16000,
    "startMs": 0,
    "startSample": 0
  },
  "picture": "<svg …>",
  "reducedDb": 23.509
}
```

(Long lists are cut to two items here.)

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Runs on | windows-x86_64, linux-x86_64, linux-aarch64, macos-aarch64, macos-x86_64 |
| Network | none of its own |
| Longest call | 5 minutes |

### `sound-clean.reduceNoise`

Takes steady noise (a hum, a fan, hiss) out of a sound and hands the cleaned sound to the next plugin.

loomgic decodes for it: `audio`: sound at 16000 Hz, one channel.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `audio` | file or path | **required** | The sound: a video or a stored file (an object with an absolute file path) or a path in text. |
| `strength` | number, 0 to 1 | `0.5` | How much of the noise is taken out, 0 to 1. More also takes a little of the voice. |
| `floorDb` | number, -60 to -3 | `-20` | The quietest a frequency is made, in dB, so the sound does not turn into bubbles. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `audio` | object | The cleaned sound, described as loomgic describes decoded sound (kind audio, f32le, file, sampleRate, channels, sampleCount, startMs...). Give it to an action that wants sound; it is good for this run only. |
| `reducedDb` | number | How much quieter the quietest tenth of the sound became, in dB. |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong or audio is missing. |
| `404` | The file is not there. |
| `422` | The file is not a sound this plugin can read. |
| `503` | loomgic gave the plugin no place to write the cleaned sound (it does not offer the outputs feature). |
| `CANCELLED` | The call was cancelled. |

<!-- reference:end -->
