# thumbnail

Chooses the pictures of a video that show it best. A loomgic plugin written in Rust: one program, nothing to install, and no decoder of its own: loomgic decodes the pictures (grey, 320 pixels wide, one a second) and the plugin only scores them.

## `pick`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives `{ picks, candidates, durationMs }`. `picks` is `[{ timeMs, score, sharpness, brightness }]`, best first; `timeMs` is when to take the picture, in the time of the video, so a flow can ask loomgic for it:

```json
{ "Pick": { "type": "thumbnail.pick", "runAfter": { "Open": ["Succeeded"] },
            "inputs": { "media": "@body('Open')", "count": 3 } },
  "Each": { "type": "Foreach", "foreach": "@body('Pick').picks", "runAfter": { "Pick": ["Succeeded"] },
            "actions": { "Shot": { "type": "media.frame",
                          "inputs": { "from": "@body('Open')", "atMs": "@item().timeMs", "width": 640 } } } } }
```

## `sheet`

One picture that shows the video as a grid of small pictures from along it, spread from the start to the end: a contact sheet, to see a video at a glance.

Every input, with its type, its default and what it does, is in the [reference](#reference).

loomgic decodes a colour picture of the video every five seconds (240 pixels wide), so a short video gives fewer pictures than `count`. It gives `{ sheet, columns, rows, pictureWidth, pictureHeight, pictures, durationMs }`: `sheet` is the stored PNG, and `pictures` is `[{ timeMs }]` in the order they are on the sheet, row by row, so a flow can say what is where. The sheet has no text on it.

```json
{ "Sheet": { "type": "thumbnail.sheet", "runAfter": { "Open": ["Succeeded"] },
             "inputs": { "media": "@body('Open')", "columns": 4, "count": 12 } } }
```

## How a picture is scored

- **Sharpness** is the variance of the Laplacian (each pixel against its four neighbours): a picture with edges and texture has a large one, a blur, a fade or a flat colour a small one.
- **Exposure** is 1 at middle grey and falls to 0 at black and at white, so a black frame or a washed out one never wins however sharp its noise is.
- **Score** is the sharpness squeezed into 0 to 1 times the exposure.

The picks are the best scores, with no two closer than `minGapMs`. It does not know faces, text or what is shown; it only avoids the bad pictures. A model that knows what matters in a picture would be another plugin.

## Build

```sh
smith build -p thumbnail          # or: cargo build --release -p loomgicplugins-thumbnail
```

## Try it

[`examples/pick-and-sheet.loom`](examples/pick-and-sheet.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run pick-and-sheet.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "pick-and-sheet",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Pick": {
      "type": "thumbnail.pick",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "count": 3, "minGapMs": 10000 }
    },
    "Sheet": {
      "type": "thumbnail.sheet",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "columns": 4, "count": 12 }
    }
  },
  "outputs": { "picks": {"value": "@body('Pick').picks"}, "sheet": {"value": "@body('Sheet').sheet"} }
}
```

<!-- example:end -->

Run on a 74-second narrated video:

```json
{
  "picks": [
    { "brightness": 0.209, "score": 0.389, "sharpness": 1312.943, "timeMs": 38000 },
    { "brightness": 0.109, "score": 0.189, "sharpness": 647.881, "timeMs": 5000 }
  ],
  "sheet": { "blob": "sha256:4507d2…", "mime": "image/png", "path": "blobs/4507d2….png", "bytes": 100844 }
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
| Longest call | 10 minutes |

### `thumbnail.pick`

Chooses the pictures that show a video best: sharp, well exposed, not a black or washed out frame, and not all from the same scene. Gives the times to take them at.

loomgic decodes for it: `media`: grey pictures, 320 pixels wide, one every 1000 ms.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video: a stored file or a video as media.open gives it, or a path in text. loomgic decodes a grey picture of it every second. |
| `count` | whole number, 1 to 50 | `5` | How many pictures to pick. |
| `minGapMs` | whole number, 0 to 3600000 | `2000` | How far apart two picks must be, in milliseconds. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `picks` | list of objects | The best pictures, best first. |
| `picks[].timeMs` | whole number | When to take the picture, in the time of the video. |
| `picks[].score` | number, 0 to 1 | Match strength |
| `picks[].sharpness` | number | Sharpness |
| `picks[].brightness` | number, 0 to 1 | Brightness |
| `candidates` | whole number | How many pictures were looked at. |
| `durationMs` | whole number | Length |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, or media is missing or not a video loomgic decoded for the plugin. |
| `404` | A file is not there. |
| `422` | The video has no picture, or a file cannot be read. |
| `CANCELLED` | The call was cancelled. |

### `thumbnail.sheet`

Makes one picture that shows a video as a grid of small pictures from along it, spread from the start to the end, and says when each one is from. Use it to see a video at a glance.

loomgic decodes for it: `media`: colour pictures, 240 pixels wide, one every 5000 ms.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video: a stored file or a video as media.open gives it, or a path in text. loomgic decodes a colour picture of it every five seconds. |
| `columns` | whole number, 1 to 12 | `4` | How many pictures in a row. A video with fewer pictures than this makes one row. |
| `count` | whole number, 1 to 100 | `12` | How many pictures on the sheet, spread from the start to the end of the video. A short video has one picture every five seconds, so it may give fewer. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `sheet` | stored file | The sheet: a stored PNG. |
| `columns` | whole number, 1 or more | Columns |
| `rows` | whole number, 1 or more | Rows |
| `pictureWidth` | whole number, 1 or more | Width of a picture |
| `pictureHeight` | whole number, 1 or more | Height of a picture |
| `pictures` | list of objects | When each picture is from, in the order they are on the sheet (row by row). |
| `pictures[].timeMs` | whole number | Moment |
| `durationMs` | whole number | Length |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, or media is missing or not a video loomgic decoded for the plugin. |
| `404` | A file is not there. |
| `422` | The video has no picture, or a file cannot be read. |
| `CANCELLED` | The call was cancelled. |

<!-- reference:end -->
