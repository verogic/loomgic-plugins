# coco-objects

Finds the things a video shows, from the 80 classes of the [COCO](https://cocodataset.org) set (person, cat, dog, car, bottle, chair...), with a detector and **no language model**. A loomgic plugin written in Rust: one program, nothing to install. loomgic decodes the pictures (colour, 640 pixels wide, one every half second) and the plugin only looks at them.

It is the fast, narrow kind of vision plugin: cheap on a CPU, precise on what it knows, and it knows only the 80 classes. A broader one (any phrase) or one that describes a picture would be another plugin.

## `find`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives `{ appearances, samples, model, durationMs }`. An **appearance** is

```json
{ "class": "cat", "startMs": 5000, "endMs": 7600, "confidence": 0.752, "peakCount": 2, "samples": 6,
  "picture": { "blob": "sha256:…", "mime": "image/png", "path": "blobs/6a8e….png", "bytes": 603970 } }
```

- A class that **stays** in the video is **one** appearance, reported when it first shows: `startMs` is the time of the first picture it is in and `picture` is that picture, with a box drawn round each thing of the class. A video that shows cats all the time gives one picture of cats.
- A class that **leaves and comes back** (out of the pictures for more than `gapMs`) gives a second appearance.
- `endMs` is when the last picture it is in stops being shown. `confidence` is the surest the detector was in any picture of the appearance; `peakCount` is the most of the class seen together in one picture.
- `picture` is a file in the result, like the ones other plugins hand over (the plugin writes it in its work folder with `workFile` and loomgic stores it).

```json
{ "Find": { "type": "coco-objects.find", "runAfter": { "Open": ["Succeeded"] },
            "inputs": { "media": "@body('Open')", "classes": ["cat", "dog"] } } }
```

## What to know

- **Half a second apart.** The plugin looks at two pictures a second. Something on screen for less than that can be missed, and `minSamples` (2 by default) asks for two pictures, so set it to 1 to report a thing seen once.
- **COCO is 80 classes** and no more: it knows "cat" and "dog" but not which breed, "person" but not who, and nothing outside the list.
- **Which model.** `nano` takes a few milliseconds a picture on a laptop CPU and misses small or partly hidden things; `s` is about eight times slower and finds more. Measured with ONNX Runtime on 16 cores: nano about 6 ms, s about 40 ms for one picture.
- **The first call downloads the model** (nano 3.6 MB, tiny 20 MB, s 36 MB) from the release of the detector's authors, checks its sum, and keeps it in `~/.loomgic/models/coco-objects` (or in the folder `LOOMGIC_MODELS` names). Without a network and without the file, the call fails with a 503 and can be tried again. The plugin declares the network hosts it uses in `permissions`.
- Whole videos only: it does not declare windows, because a thing that stays across two windows would be reported twice.

## How it works

The picture is shrunk to fit a square (416 or 640 pixels) with grey round it, given to a [YOLOX](https://github.com/Megvii-BaseDetection/YOLOX) detector run by [ONNX Runtime](https://onnxruntime.ai) (linked into the program), and the answer is turned into boxes, with overlapping boxes of the same class removed. Then the appearances are joined picture by picture, for each class.

## Graphics card

The detector runs where the host grants (`device: "auto"`, the default): on the discrete graphics card when the computer has one (on Windows, any DirectX 12 card), else on the processor. `cpu` always uses the processor. `gpu` uses the best card even if it is the integrated one, which can be slower than the processor. A card that cannot be used falls back to the processor. The `device` field of the result says what ran, and why a card was not used. The host can set the grant for a whole run with `LOOMGIC_GPU`.

## Licences

The plugin is MIT, like this repository. What it uses: the YOLOX code and weights are Apache-2.0; ONNX Runtime is MIT; the Rust crates are listed in [docs/licences.md](../../docs/licences.md). The weights are **not packaged**: they are downloaded from their authors.

## Build

```sh
smith build -p coco-objects          # or: cargo build --release -p loomgicplugins-coco-objects
```

## The three models, run end to end

All three models (`nano`, `tiny`, `s`) were run through loomgic, on the processor and on the graphics card (DirectML, an RX 7900 XT), on a 2-second video made from a street photo with about ten people. Each run is 4 pictures; the time includes starting the program, decoding and loading the model, so read it for the order and not for the size. The processor and the card gave the same things each time.

| Model | Processor | Graphics card | What it found |
|---|---|---|---|
| `nano` | 1.6 s | 1.5 s | 1 person |
| `tiny` | 2.1 s | 1.2 s | 1 person, 1 tennis racket |
| `s` | 2.8 s | 1.4 s | 1 person, 1 handbag, 1 tennis racket |

The card gives no gain for `nano` (too small to be worth sending the pictures), and about twice the speed for `tiny` and `s`. These are the numbers of one picture, not a benchmark. Not done: running on Linux and macOS (the continuous integration does that), the CUDA and CoreML providers, and a test on a real picture kept in the repository (the pictures that have a licence for it are not small, and the plugin has no picture decoder to read one).

## Try it

[`examples/find-objects.loom`](examples/find-objects.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run find-objects.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "find-objects",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Find": {
      "type": "coco-objects.find",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": {
        "media": "@body('Open')",
        "classes": ["person", "car", "cup", "book"],
        "model": "s",
        "minConfidence": 0.6
      }
    }
  },
  "outputs": { "appearances": {"value": "@body('Find').appearances"} }
}
```

<!-- example:end -->

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Runs on | windows-x86_64, linux-x86_64, linux-aarch64, macos-aarch64 |
| Memory | about 800 MB |
| Network | only to download its models, from github.com, release-assets.githubusercontent.com |
| Longest call | 30 minutes |

### `coco-objects.find`

Finds the things a video shows, from the 80 classes of the COCO set (person, cat, dog, car...), with a detector and no language model. Each time a class shows up it gives one appearance with the first picture it is in and the time; a class that stays on screen is reported once, when it first shows.

loomgic decodes for it: `media`: colour pictures, 640 pixels wide, one every 500 ms.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video: a stored file or a video as media.open gives it, or a path in text. loomgic decodes a colour picture of it every half second. |
| `classes` | list of names, from 80 |  | What to look for. Leave it out to look for every class. |
| `model` | `nano`, `tiny`, `s` | `nano` | The detector: nano is the fastest, s the most accurate. Downloaded once, on first use. |
| `device` | `auto`, `cpu`, `gpu` | `auto` | Where the detector runs: auto takes the graphics card when the computer has a discrete one (on Windows, any DirectX 12 card: AMD, NVIDIA or Intel Arc) and the processor otherwise; cpu always uses the processor; gpu uses the best graphics card even if it is the integrated one (which can be slower than the processor). A card that cannot be used falls back to the processor; the result says what ran. |
| `minConfidence` | number, 0.05 to 1 | `0.5` | How sure the detector must be of a thing. |
| `gapMs` | whole number, 0 to 600000 | `2000` | How long a class can be out of the pictures before it counts as gone; if it comes back that is another appearance. |
| `minSamples` | whole number, 1 to 100 | `2` | In how few pictures a thing is still reported, so a flicker is not. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `appearances` | list of objects | In the order they start. |
| `appearances[].class` | one of 80 names | Kind of thing |
| `appearances[].label` | text | The same as class, under the name every timed label has. |
| `appearances[].startMs` | whole number | When the picture where it first shows is shown, in the time of the video. |
| `appearances[].endMs` | whole number | When the last picture it is in stops being shown. |
| `appearances[].confidence` | number, 0 to 1 | The surest the detector was of it in any picture of the appearance. |
| `appearances[].peakCount` | whole number, 1 or more | The most of this class seen together in one picture. |
| `appearances[].samples` | whole number, 1 or more | In how many pictures it was seen. |
| `appearances[].picture` | stored file | The first picture of the appearance with the boxes of the class drawn on it: a stored PNG. |
| `samples` | whole number | How many pictures were looked at. |
| `model` | text | Model |
| `durationMs` | whole number | Time in view |
| `device` | object, or null | What the detector really ran on: device (cpu or directml:N), name (the graphics card, if one was used) and fallback (why the graphics card was not used, if it was asked for or could have been). |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, or media is missing or not a video loomgic decoded for the plugin. |
| `404` | A file is not there. |
| `422` | The video has no picture, a file cannot be read, or the model cannot be loaded. |
| `503` | The model could not be downloaded (it is fetched once, on first use). Trying again may work. |
| `CANCELLED` | The call was cancelled. |

### Every object it can find

The 80 classes of COCO, as `classes` takes them. Nothing outside this list is found.

| Group | Names |
|---|---|
| People | `person` |
| Vehicles | `bicycle`, `car`, `motorcycle`, `airplane`, `bus`, `train`, `truck`, `boat` |
| Street | `traffic light`, `fire hydrant`, `stop sign`, `parking meter`, `bench` |
| Animals | `bird`, `cat`, `dog`, `horse`, `sheep`, `cow`, `elephant`, `bear`, `zebra`, `giraffe` |
| Things people carry | `backpack`, `umbrella`, `handbag`, `tie`, `suitcase` |
| Sport | `frisbee`, `skis`, `snowboard`, `sports ball`, `kite`, `baseball bat`, `baseball glove`, `skateboard`, `surfboard`, `tennis racket` |
| Kitchen and table | `bottle`, `wine glass`, `cup`, `fork`, `knife`, `spoon`, `bowl` |
| Food | `banana`, `apple`, `sandwich`, `orange`, `broccoli`, `carrot`, `hot dog`, `pizza`, `donut`, `cake` |
| Furniture | `chair`, `couch`, `potted plant`, `bed`, `dining table`, `toilet` |
| Electronics | `tv`, `laptop`, `mouse`, `remote`, `keyboard`, `cell phone` |
| Appliances | `microwave`, `oven`, `toaster`, `sink`, `refrigerator` |
| Around the house | `book`, `clock`, `vase`, `scissors`, `teddy bear`, `hair drier`, `toothbrush` |

<!-- reference:end -->
