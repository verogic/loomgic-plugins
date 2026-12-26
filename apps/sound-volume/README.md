# sound-volume

How loud a sound is, over time, and in which frequencies. A loomgic plugin written in Rust, so it is one program with nothing to install: it reads mp3, wav, flac, ogg, aac and alac (and the sound of an mp4) by itself.

## Actions

### `map`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives the sound's `sampleRate`, `durationMs` and `windowMs`, a list of `windows` and a `summary`:

```json
{
  "sampleRate": 16000,
  "durationMs": 2000,
  "windowMs": 1000,
  "bandsHz": { "lowBelow": 250, "highFrom": 4000 },
  "windows": [
    { "startMs": 0, "endMs": 1000, "rmsDb": -9.0, "peakDb": -6.0, "bands": { "low": -9.1, "mid": -100.0, "high": -100.0 } },
    { "startMs": 1000, "endMs": 2000, "rmsDb": -29.0, "peakDb": -26.0, "bands": { "low": -100.0, "mid": -29.1, "high": -100.0 } }
  ],
  "summary": {
    "averageRmsDb": -15.0, "peakDb": -6.0,
    "loudest": { "startMs": 0, "endMs": 1000, "rmsDb": -9.0 },
    "quietest": { "startMs": 1000, "endMs": 2000, "rmsDb": -29.0 }
  }
}
```

Levels are in **dB relative to full scale**: 0 is the loudest a sound can be, every 6 dB less is half the amplitude, -100 is silence (and everything quieter). `rmsDb` is how loud the window sounds on average, `peakDb` its loudest instant. The three bands add up to the level of the window: a bass-heavy second shows in `low`, speech in `mid`, hiss and cymbals in `high`.

### `silences`

`audio`, `thresholdDb` (quieter than this is silence, default -50), `minMs` (shorter stretches are ignored, default 500), `windowMs` (default 100) and `sampleRate`. It gives `silences`, a list of `{ startMs, endMs, durationMs }`, and `totalSilenceMs`.

## Notes

- The windows follow one another with none missing or overlapping. A last window shorter than a quarter of the others is left out.
- Resampling is a simple average when going down and a straight line when going up: good enough to measure a sound, not for music production.
- The whole sound is read into memory (a 10 minute stereo mp3 is about 100 MB of samples).

## Build

```sh
smith build -p sound-volume          # or: cargo build --release -p loomgicplugins-sound-volume
```

`plugin.json` starts `dist/cargo/release/loomgicplugins-sound-volume` from this folder. Give loomgic the `apps` folder with `--plugins`.

## Try it

[`examples/measure-the-volume.loom`](examples/measure-the-volume.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run measure-the-volume.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "measure-the-volume",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Levels": {
      "type": "sound-volume.map",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "audio": "@body('Open')", "windowMs": 5000 }
    },
    "Quiet": {
      "type": "sound-volume.silences",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "audio": "@body('Open')", "thresholdDb": -40, "minMs": 300 }
    }
  },
  "outputs": {
    "summary": { "value": "@body('Levels').summary" },
    "windows": { "value": "@body('Levels').windows" },
    "silences": { "value": "@body('Quiet').silences" }
  }
}
```

<!-- example:end -->

Run on a 74-second narrated video:

```json
{
  "silences": [{"durationMs": 370, "endMs": 73770, "startMs": 73400}],
  "summary": {
    "averageRmsDb": -24.0,
    "loudest": { "endMs": 30000, "rmsDb": -23.2, "startMs": 25000 },
    "peakDb": -4.1,
    "quietest": { "endMs": 73770, "rmsDb": -27.3, "startMs": 70000 }
  },
  "windows": [
    {
      "bands": { "high": -42.0, "low": -28.5, "mid": -26.2 },
      "endMs": 5000,
      "peakDb": -7.1,
      "rmsDb": -24.1,
      "startMs": 0,
      "value": -24.1
    },
    {
      "bands": { "high": -43.3, "low": -29.1, "mid": -24.6 },
      "endMs": 10000,
      "peakDb": -8.0,
      "rmsDb": -24.7,
      "startMs": 5000,
      "value": -24.7
    }
  ]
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

### `sound-volume.map`

How loud the sound is over time: level and peak per window, and the level of the low, mid and high bands.

loomgic decodes for it: `audio`: sound at 44100 Hz, one channel.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `audio` | file or path | **required** | The sound: a stored file (an object with an absolute file path) or a path in text. |
| `windowMs` | whole number, 10 to 60000 | `1000` | How long each window is. |
| `sampleRate` | whole number, 4000 to 192000 |  | The rate to listen at; the highest frequency that can be told is half of it. Default: the sound's own. |
| `bands` | true or false | `true` | Split each window into low, mid and high. |
| `lowMidHz` | number, 1 or more | `250` | Below this is low. |
| `midHighHz` | number, 1 or more | `4000` | From this up is high. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `sampleRate` | whole number | Rate listened at |
| `durationMs` | whole number | Length of the sound |
| `windowMs` | whole number | Window length |
| `bandsHz` | object, or null | Band limits |
| `bandsHz.lowBelow` | number | Low below |
| `bandsHz.highFrom` | number | High from |
| `windows` | list of objects | Windows |
| `windows[].startMs` | whole number | Start of the window |
| `windows[].endMs` | whole number | End of the window |
| `windows[].rmsDb` | number | How loud it sounds on average, in dB relative to full scale (0 is the loudest, -100 is silence). |
| `windows[].value` | number | The same as rmsDb, under the name every series has. |
| `windows[].peakDb` | number | The loudest single instant, in dB. |
| `windows[].bands` | object | Split into bands |
| `windows[].bands.low` | number | Low |
| `windows[].bands.mid` | number | Middle |
| `windows[].bands.high` | number | High |
| `summary` | object | Summary |
| `summary.averageRmsDb` | number | Average loudness |
| `summary.peakDb` | number | Loudest instant |
| `summary.loudest` | object, or null | Loudest moment |
| `summary.loudest.startMs` | whole number | Start of the window |
| `summary.loudest.endMs` | whole number | End of the window |
| `summary.loudest.rmsDb` | number | Average loudness |
| `summary.quietest` | object, or null | Quietest moment |
| `summary.quietest.startMs` | whole number | Start of the window |
| `summary.quietest.endMs` | whole number | End of the window |
| `summary.quietest.rmsDb` | number | Average loudness |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong or audio is missing. |
| `404` | The sound file is not there. |
| `422` | The file is not a sound this plugin can read. |

### `sound-volume.silences`

The stretches where the sound stays below a level for at least a time.

loomgic decodes for it: `audio`: sound at 44100 Hz, one channel.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `audio` | file or path | **required** | Sound |
| `thresholdDb` | number, -100 to 0 | `-50` | Quieter than this is silence. |
| `minMs` | whole number | `500` | Shorter stretches are ignored. |
| `windowMs` | whole number, 10 to 10000 | `100` | How finely the sound is looked at. |
| `sampleRate` | whole number, 4000 to 192000 |  | Rate to listen at |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `durationMs` | whole number | Length of the silence |
| `thresholdDb` | number | Silence below |
| `minMs` | whole number | Shortest silence |
| `silences` | list of objects | Quiet stretches |
| `silences[].startMs` | whole number | Start of the silence |
| `silences[].endMs` | whole number | End of the silence |
| `silences[].durationMs` | whole number | Length of the silence |
| `totalSilenceMs` | whole number | Total silence |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong or audio is missing. |
| `404` | The sound file is not there. |
| `422` | The file is not a sound this plugin can read. |

<!-- reference:end -->
