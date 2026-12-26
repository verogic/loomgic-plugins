# video-upscale

Makes a video larger, two or four times on each side, with a [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN) network that adds detail, or with plain Lanczos scaling. A loomgic plugin written in Rust. It uses **no language model**. It runs on the graphics card when the host grants one.

## `upscale`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives `{ video, frames, width, height, model, device }`. `video` is the new MP4, stored in the result. `device` says what the network really ran on, as in the other plugins.

```json
{ "Up": { "type": "video-upscale.upscale", "runAfter": { "Open": ["Succeeded"] },
          "inputs": { "media": "@body('Open')", "model": "animevideo-v3", "scale": 2 } } }
```

## The models

| Model | Size | For | Piece size |
|---|---|---|---|
| `general-x4v3` | 4.9 MB | most video; small and fast | any (`tile`) |
| `animevideo-v3` | 2.5 MB | cartoons and anime | 256, fixed |
| `x4plus` | 67 MB | photographs; the most detail and the slowest | 128, fixed |
| `lanczos` | none | a baseline that adds no detail, and needs no download | |

Real-CUGAN, another network for anime, is not here: no ONNX file of it could be verified.

## What to know

- **No sound.** The plugin gets pictures, not the source file, so the new video is silent. Add the sound of the source in a later step of the flow.
- **Every picture is decoded.** A 1080p picture is 6 MB, so a minute of video is about 11 GB for the host to decode, and loomgic refuses a decode that is too large. Use a short clip, or a stretch of a video.
- **Slow.** A network makes four pixels for each pixel of the source: a 1080p picture becomes 4K. Use the graphics card (`device`), and a larger `tile` for `general-x4v3` if it has the memory.
- **Pieces.** A picture is cut into overlapping square pieces; each answer loses 16 pixels of edge, so no seam shows. Fixed-size networks (`animevideo-v3`, `x4plus`) have the size built in.
- **FFmpeg.** The plugin starts FFmpeg to write the file: it uses `LOOMGIC_FFMPEG` (a folder with `ffmpeg` in it, or the program) or the system path, and needs the `libx264` encoder. The frame rate is the average of the video's.
- **The first call downloads the model** from Hugging Face, checks its sum, and keeps it in `~/.loomgic/models/video-upscale` (or in the folder `LOOMGIC_MODELS` names).

## Where the models come from

They are ONNX conversions of the official Real-ESRGAN weights that other people made, not files of the Real-ESRGAN authors: `vlad-grig/realesr-general-x4v3-onnx`, `Tomoali/realesr-animevideov3-onnx` and `bukuroo/RealESRGAN-ONNX`. Anyone could change a file in those repositories, so the plugin pins the SHA-256 of each file and refuses a file that does not match. To use a different file, change the sum in [the catalogue](src/features/models/model_catalog_config.rs) after you check the file.

## Licences

The program is MIT. Real-ESRGAN code and weights are BSD-3-Clause; ONNX Runtime is MIT; FFmpeg is the user's own. The weights are **not packaged**: they are downloaded.

## Build

```sh
smith build -p video-upscale          # or: cargo build --release -p loomgicplugins-video-upscale
```

## The encoder

`encoder: "hardware"` writes the video with the encoder of the graphics card. Measured on an RX 7900 XT at the same picture quality (VMAF 97.5, 1080p, 241 pictures): 3 to 4 times faster than `libx264` medium, 98% less processor time, 133 MB of memory against 1.1 GB, and a file 60% larger (see the research page on the media pipeline in the loomgic repository). Only the AMD encoder (`h264_amf`) was measured and run here. The NVIDIA (`h264_nvenc`), Intel (`h264_qsv`) and macOS (`h264_videotoolbox`) encoders use the usual equivalent settings and were not run. The plugin starts each candidate on a few black pictures first, because FFmpeg lists encoders the computer has no card for. When none starts, or the graphics card is turned off for the run (`LOOMGIC_GPU=cpu` or `device: cpu`), `libx264` is used and `encoder.fallback` in the result says why.

## Try it

[`examples/make-it-larger.loom`](examples/make-it-larger.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run make-it-larger.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "make-it-larger",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Larger": {
      "type": "video-upscale.upscale",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "model": "general-x4v3", "scale": 4 }
    }
  },
  "outputs": {
    "video": { "value": "@body('Larger').video" },
    "width": { "value": "@body('Larger').width" },
    "height": { "value": "@body('Larger').height" }
  }
}
```

<!-- example:end -->

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Runs on | windows-x86_64, linux-x86_64, linux-aarch64, macos-aarch64 |
| Memory | about 2000 MB |
| Network | only to download its models, from huggingface.co, us.aws.cdn.hf.co |
| Longest call | 240 minutes |

### `video-upscale.upscale`

Makes a video larger. loomgic decodes every picture of it; the plugin makes each one four times larger with the network you choose (cut in pieces, so large pictures fit in the memory of the graphics card), scales to the size you ask for and encodes an MP4 with FFmpeg. The new video has no sound: the plugin sees pictures only, so add the sound of the source again in a later step.

loomgic decodes for it: `media`: colour pictures, every picture.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video: a stored file or a video as media.open gives it, or a path in text. loomgic decodes every colour picture of it, so use a short clip or a stretch of a video. |
| `model` | `general-x4v3`, `animevideo-v3`, `x4plus`, `lanczos` | `general-x4v3` | How the detail is made: general-x4v3 is small and fast and good for most video; animevideo-v3 is tuned for cartoons and anime; x4plus is the largest and slowest and gives the most detail on photographs; lanczos adds no detail and needs no download. A network is downloaded once, on first use. |
| `scale` | `2`, `4` | `4` | How many times larger the video is, on each side. A network always makes four; with 2 the result is scaled down to half of that. |
| `device` | `auto`, `cpu`, `gpu` | `auto` | Where the network runs: auto takes the graphics card the host grants (on Windows, any DirectX 12 card: AMD, NVIDIA or Intel Arc) and the processor otherwise; cpu always uses the processor; gpu uses the best graphics card even if it is the integrated one. A card that cannot be used falls back to the processor; the result says what ran. |
| `tile` | whole number, 64 to 1024 | `256` | The side of the square pieces a picture is cut in, in pixels, for a network that takes any size. Larger pieces are faster and need more memory on the card. animevideo-v3 and x4plus take one size only and ignore this. |
| `encoder` | `x264`, `hardware` | `x264` | How the new video is written. x264 uses the processor and makes the smallest file (the default). hardware uses the encoder of the graphics card (AMD, NVIDIA or Intel): about 3 to 4 times faster with almost no processor use and little memory, at the same picture quality, but the file is about 60% larger. When no graphics card encoder works here, or the card is turned off for the run, x264 is used and the result says why. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `video` | stored file | The new video, a stored MP4 with no sound. |
| `frames` | whole number, 1 or more | How many pictures were made larger. |
| `width` | whole number, 2 or more | Width |
| `height` | whole number, 2 or more | Height |
| `model` | text | Model |
| `device` | object, or null | What the network really ran on: device (cpu or directml:N), name (the graphics card, if one was used) and fallback (why the graphics card was not used, if it was asked for or could have been). Null for lanczos. |
| `encoder` | object | The encoder really used (used), the one asked for (requested), and why the one asked for was not used (fallback), if it was not. |
| `encoder.used` | text | Encoder used |
| `encoder.requested` | text | Encoder asked for |
| `encoder.fallback` | text, or null | Why not the one asked for |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, the new video would be too large, or media is missing or not a video loomgic decoded for the plugin. |
| `404` | A file is not there. |
| `422` | The video has no picture, a file cannot be read, the model cannot be loaded, or FFmpeg is missing or failed. |
| `503` | The model could not be downloaded (it is fetched once, on first use). Trying again may work. |
| `CANCELLED` | The call was cancelled. |

<!-- reference:end -->
