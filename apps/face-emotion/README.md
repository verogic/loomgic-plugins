# face-emotion

Finds the **faces** in a video, follows each one from picture to picture, and says which **expression** it shows over time: angry, disgust, fear, happy, neutral, sad or surprise. It **never says who a face is**: faces are numbered `face-1`, `face-2`... in the order they show. No language model. A loomgic plugin written in Rust: one program, nothing to install. loomgic decodes two colour pictures a second, 640 pixels wide, and the plugin only looks at them.

## `find`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives `{ expressions, faces, samples, durationMs, device }`. An **expression** is a stretch where one face keeps one expression, so they show as labels on the timeline:

```json
{ "label": "happy", "face": "face-1", "startMs": 0, "endMs": 3000, "confidence": 1.0, "samples": 6,
  "box": { "x": 0.697, "y": 0.373, "width": 0.067, "height": 0.087 } }
```

`box` is where the face was when the stretch began, as shares of the picture's width and height. A **face** is `{ face, startMs, endMs, samples }`: when it first and last shows.

The expression names match those of [voice-tone](../voice-tone) where both have one (the expression model says `fearful` and `surprised`, and this plugin says `fear` and `surprise`). So a narrator can compare a face with its voice.

## What to expect

- **Tested on one picture only** (2026-11-10): a group selfie (OpenCV's YuNet example) made into a 3-second video. The plugin read the same expressions as a Python reference of the same models (`happy`, 1.0 for the three nearest faces), and found 54 faces where OpenCV found 48 in the picture (the video is compressed, and small faces at the edge of the score come and go). Real videos with people who move, turn away and change expression are not tested yet.
- **Faces that turn away** are lost until they turn back. A face not seen for more than 2 seconds that shows again counts as a new face.
- **Small faces.** Under 24 pixels wide (in a 640-wide picture), there are too few pixels to read an expression, so the face is followed but gets none.
- **Speed.** 3 seconds of video took under 3 s, with the start of the plugin, on a graphics card. The detector looks at every picture, and the expression model at every face of at least `minFaceWidth`.
- **The first call downloads the models** (230 kB and 4.8 MB) and keeps them in `~/.loomgic/models/face-emotion` (or in the folder `LOOMGIC_MODELS` names), after checking their size and sha256.

## Privacy

Faces are personal data. The plugin keeps nothing: no face picture, no face print. It gives only times, boxes and expression names, and it cannot tell who a face is or match a face across videos. An expression is what a face shows, not what a person feels.

## How it works

1. **Faces.** The picture is put in the top left of a 640 by 640 square (made smaller first when a side is longer) and given to [YuNet](https://github.com/ShiqiYu/libfacedetection) (2023). Its answer is decoded as OpenCV's `FaceDetectorYN` does (checked against it: the same 48 boxes). Faces sharing more than 30% of their boxes are one face.
2. **Expression.** Each face is turned and scaled so its five points (eyes, nose tip, mouth corners) sit on reference points, cut to 112 by 112, and given to the expression model of the OpenCV model zoo (MobileFaceNet trained with Progressive Teacher). Its 7 scores become probabilities.
3. **Following.** A face continues the face whose last sighting is nearest, if it moved at most three quarters of its width and changed size at most twice. Readings of one face with the same expression join into a stretch while the gaps are under `gapMs`.

## Licences

The plugin is MIT, like this repository. What it uses: YuNet is MIT (Shiqi Yu). The expression model is Apache-2.0 (OpenCV model zoo). The data it was trained on is to be confirmed before the plugin is distributed: facial expression collections are often for research only. ONNX Runtime is MIT. The Rust crates are listed in [docs/licences.md](../../docs/licences.md). The models are **not packaged**: they are downloaded.

## Try it

[`examples/read-expressions.loom`](examples/read-expressions.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run read-expressions.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "read-expressions",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Faces": {
      "type": "face-emotion.find",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "minFaceScore": 0.7 }
    }
  },
  "outputs": { "expressions": {"value": "@body('Faces').expressions"}, "faces": {"value": "@body('Faces').faces"} }
}
```

<!-- example:end -->

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Runs on | windows-x86_64, linux-x86_64, linux-aarch64, macos-aarch64 |
| Memory | about 600 MB |
| Network | only to download its models, from huggingface.co, us.aws.cdn.hf.co, cas-bridge.xethub.hf.co |
| Longest call | 60 minutes |

### `face-emotion.find`

Finds the faces in a video (two pictures a second), follows each one from picture to picture, and gives the stretches where a face keeps one expression: angry, disgust, fear, happy, neutral, sad or surprise. Faces are numbered face-1, face-2... in the order they show; the plugin never says who a face is.

loomgic decodes for it: `media`: colour pictures, 640 pixels wide, one every 500 ms.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video: a video as media.open gives it. loomgic decodes two colour pictures a second of it, 640 pixels wide. |
| `minFaceScore` | number, 0.3 to 1 | `0.7` | How sure the detector must be that it is a face. |
| `minFaceWidth` | whole number, 8 to 400 | `24` | Faces narrower than this, in pixels of the 640-wide picture, are followed but get no expression: too few pixels to read one. |
| `gapMs` | whole number, 0 to 600000 | `1000` | How long an expression can stop before it counts as over; if it comes back that is another stretch. |
| `minSamples` | whole number, 1 to 100 | `1` | In how few pictures (half a second apart) an expression is still reported. |
| `device` | `auto`, `cpu`, `gpu` | `auto` | Where the models run: auto (the default: what loomgic grants), cpu, or gpu. A card that cannot be used falls back to the processor; the result says what ran. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `expressions` | list of objects | The stretches where one face keeps one expression, in the order they start. |
| `expressions[].label` | `angry`, `disgust`, `fear`, `happy`, `neutral`, `sad`, `surprise` | Expression |
| `expressions[].face` | text | face-1, face-2...: the same face from picture to picture, never who it is. |
| `expressions[].startMs` | whole number | Start |
| `expressions[].endMs` | whole number | End |
| `expressions[].confidence` | number, 0 to 1 | The mean probability of the expression over its pictures. |
| `expressions[].samples` | whole number, 1 or more | Pictures |
| `expressions[].box` | object | x, y, width and height as shares of the picture (0 to 1), when the stretch began. |
| `faces` | list of objects | Each face followed: when it first and last shows, and in how many pictures. |
| `faces[].face` | text | Face |
| `faces[].startMs` | whole number | First seen |
| `faces[].endMs` | whole number | Last seen |
| `faces[].samples` | whole number, 1 or more | Pictures |
| `samples` | whole number | Pictures looked at |
| `durationMs` | whole number | Length |
| `device` | object, or null | What the face model really ran on: device, name (the graphics card, if one was used) and fallback (why not). Null when no picture was looked at. |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, or media is missing or not a video loomgic decoded for the plugin. |
| `422` | A file cannot be read or a model cannot be loaded. |
| `503` | A model could not be downloaded (they are fetched once, on first use). Trying again may work. |
| `CANCELLED` | The call was cancelled. |

<!-- reference:end -->
