# sound-graph

Draws the waves of a sound as an SVG picture. A loomgic plugin written in Rust: one program, nothing to install. It reads mp3, wav, flac, ogg, aac and alac (and the sound of an mp4) by itself.

## `waveform`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives `{ svg, width, height, durationMs, sampleRate }`. `svg` is the text of an SVG file: save it with loomgic's `data.saveText` action, or put it in a page.

```json
{ "type": "sound-graph.waveform",
  "inputs": { "audio": "@body('Audio')", "width": 1200, "height": 160,
              "regions": "@body('Speech').sentences" } }
```

## How it is drawn

The sound is divided into one column for each pixel of the width, and the lowest and highest sample of each column become the bottom and the top of the wave there, mirrored around a middle line. So the picture shows the real shape of the sound however long it is. Long labels are cut to fit their region, and everything that comes from outside (labels, colors, the title) is escaped, so a label cannot break the picture.

## Build

```sh
smith build -p sound-graph          # or: cargo build --release -p loomgicplugins-sound-graph
```

`plugin.json` starts `dist/cargo/release/loomgicplugins-sound-graph` from this folder. Give loomgic the `apps` folder with `--plugins`.

## Try it

[`examples/draw-the-sound.loom`](examples/draw-the-sound.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run draw-the-sound.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugins are not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "draw-the-sound",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Speech": {
      "type": "speech-to-text.transcribe",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "model": "base.en", "language": "en" }
    },
    "Draw": {
      "type": "sound-graph.waveform",
      "runAfter": { "Speech": ["Succeeded"] },
      "inputs": {
        "audio": "@body('Open')",
        "width": 1200,
        "height": 240,
        "title": "What was said, and when",
        "regions": "@body('Speech').sentences"
      }
    }
  },
  "outputs": { "picture": {"value": "@body('Draw').svg"} }
}
```

<!-- example:end -->

Run on a 74-second narrated video:

```json
{ "picture": "<svg …>" }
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

### `sound-graph.waveform`

Draws the waves of a sound as an SVG picture, with the stretches you give marked behind them and a time axis under them.

loomgic decodes for it: `audio`: sound at 16000 Hz, one channel.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `audio` | file or path | **required** | The sound: a stored file (an object with an absolute file path) or a path in text. |
| `width` | whole number, 100 to 10000 | `1200` | Width of the picture in pixels. |
| `height` | whole number, 40 to 2000 | `200` | Height in pixels. |
| `color` | text | `#2b6cb0` | Color of the waves. |
| `background` | text | `#ffffff` | Background color, or none. |
| `normalize` | true or false | `false` | Stretch the waves so the loudest point touches the edge. |
| `showTime` | true or false | `true` | Draw the time axis. |
| `title` | text |  | Title of the picture, for people who cannot see it. |
| `regions` | list of objects, at most 5000 |  | Stretches to mark. The sentences of a transcript work as they are: their text is the label. |
| `regions[].startMs` | whole number | **required** | Start |
| `regions[].endMs` | whole number | **required** | End |
| `regions[].label` | text |  | Label |
| `regions[].text` | text |  | Used as the label when there is none. |
| `regions[].color` | text |  | Colour of the waves |
| `sampleRate` | whole number, 4000 to 192000 |  | Rate to listen at |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `svg` | text | The picture, as the text of an SVG file. |
| `width` | whole number | Width in pixels |
| `height` | whole number | Height in pixels |
| `durationMs` | whole number | Length |
| `sampleRate` | whole number | Rate to listen at |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong or audio is missing. |
| `404` | The sound file is not there. |
| `422` | The file is not a sound this plugin can read. |

<!-- reference:end -->
