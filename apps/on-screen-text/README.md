# on-screen-text

Reads the **text a video shows**: titles, subtitles burnt into the picture, signs, captions. It says what is written, when it is on the screen and where. A loomgic plugin written in Rust: one program, nothing to install. It uses the PaddleOCR networks, which run on the computer, so the video goes nowhere. The networks are downloaded once, the first time.

It is the other half of "media to text": [speech-to-text](../speech-to-text) writes down what is said, and this writes down what is shown.

## `find`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives:

```json
{
  "texts": [
    { "startMs": 0, "endMs": 3040, "text": "Atenção: saída de emergência", "confidence": 0.996, "samples": 4,
      "box": { "x": 0.063, "y": 0.159, "width": 0.611, "height": 0.077 } }
  ],
  "samples": 4, "durationMs": 4000, "language": "latin",
  "device": { "device": "directml:0", "name": "AMD Radeon RX 7900 XT", "fallback": null }
}
```

- A text that stays on the screen is **one entry**, with `startMs` where it is first read and `endMs` where the last picture that has it stops. Pictures that read it a little differently (a letter wrong in one of them) are joined when the texts are at least 80% alike and their boxes overlap; the reading kept is the one the networks were surest of.
- `texts` is typed as timed text (`startMs`, `endMs`, `text`), so a flow can use it where it uses the sentences of `speech-to-text`: filter them with `data.filter`, merge them into events with `data.mergeEvents`.
- `box` is where the text first appears, as shares of the picture from 0 to 1 (`x` and `y` of the top left corner, then `width` and `height`).
- A video with no text is a success with no texts.

## Scripts

One script is read at a time, because each recognizer knows the characters of one script. A video with two scripts (an English title and Korean subtitles) needs two calls.

| `language` | Reads | Download |
|---|---|---|
| `latin` | Latin letters: Portuguese, Spanish, French, German, Italian, Dutch, Polish, Turkish and about forty more | 7.5 MB |
| `english` | English only (a little more exact on English than the Latin model) | 7.5 MB |
| `chinese` | Chinese, Japanese and English | 80.6 MB |
| `korean` | Korean and English | 12.8 MB |
| `arabic` | Arabic, Persian and Urdu | 8.6 MB |
| `eslav` | Cyrillic: Russian, Ukrainian, Belarusian, Bulgarian and others | 7.5 MB |
| `greek` | Greek | 7.4 MB |
| `hindi` | Devanagari: Hindi, Marathi, Nepali | 8.6 MB |
| `thai` | Thai | 7.5 MB |
| `tamil` | Tamil | 8.6 MB |
| `telugu` | Telugu | 8.6 MB |

The Latin dictionary spells some letters as two characters (the UTF-8 of `í` read as Latin-1), and the network sometimes writes a letter that way. The plugin puts such pairs back as the letter.

## Finding the text

| `detector` | Download | Good at | Weak at |
|---|---|---|---|
| `fast` (default) | 2.4 MB | the lines of text in clean pictures: titles, subtitles, signs. About 1.1 s for 4 pictures on the processor | small, blurred, low-contrast or busy text |
| `accurate` | 88 MB | more text in busy, small or low-contrast pictures | about 2.5 times slower on the processor (2.9 s for the same 4 pictures); a bigger download |

The graphics card is slower than the processor for the fast detector on small test pictures (1.6 s against 1.1 s: sending the pictures costs more than it saves) and faster for the accurate one (1.9 s against 2.9 s). The times include starting the program, decoding and loading the networks, so use them for the order and not for the size.

## Be honest about what it cannot do

- **One picture a second.** A text on the screen for less than a second can be missed.
- **Printed text in straight lines.** Handwriting, text on a curve and text turned on its side are read badly. The boxes of the lines are upright rectangles.
- **Small, blurred or low-contrast text** is missed or misread. The `accurate` detector finds more of it.
- **A mix of scripts in one line** is read with the characters of the one script you chose, so the other script comes out as wrong characters.
- **Chinese lines can be split** where there is a wide gap (after a comma), into two entries with the same times.
- **Tested on made-up pictures only:** lines of Portuguese, English, Chinese and Korean text on a plain background, which it read exactly. It was not tested on real videos, so how often it is wrong on a real subtitle track, a news ticker or a street sign is not known.

## The networks

| File | Licence | From |
|---|---|---|
| PaddleOCR text detectors (the small one and the large one) | Apache-2.0 | Baidu, as ONNX that `monkt` converted |
| PaddleOCR text recognizers and their dictionaries, one for each script | Apache-2.0 | the same |

Each file is checked against a sum before it is used. ONNX Runtime has no binary for Intel Macs, so the plugin runs on Windows, on Linux (x86-64 and arm64) and on Macs with Apple silicon.

## Install

Nothing to install. The first call downloads the networks it needs into `~/.loomgic/models/on-screen-text` (or the folder `LOOMGIC_MODELS` names) and checks their sums.

## Try it

[`examples/read-the-screen.loom`](examples/read-the-screen.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run read-the-screen.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "read-the-screen",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Read": {
      "type": "on-screen-text.find",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "language": "english", "detector": "fast", "minConfidence": 0.8 }
    }
  },
  "outputs": { "texts": {"value": "@body('Read').texts"} }
}
```

<!-- example:end -->

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Runs on | windows-x86_64, linux-x86_64, linux-aarch64, macos-aarch64 |
| Memory | about 1500 MB |
| Network | only to download its models, from huggingface.co, us.aws.cdn.hf.co, cdn-lfs.hf.co |
| Longest call | 60 minutes |

### `on-screen-text.find`

Reads the text a video shows and lists each text with when it is on the screen, where it is and how sure the reading is. A text that stays on the screen is one entry, even when one picture reads a letter wrong. loomgic gives it one picture a second, so a text that is on the screen for less than a second can be missed. It reads printed text in lines of one script at a time: pick the script with language. Handwriting, text on a curve or turned on its side, and very small or blurred text are read badly.

loomgic decodes for it: `media`: colour pictures, 960 pixels wide, one every 1000 ms.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video: a video as media.open gives it, or a stored file. loomgic decodes a colour picture of it every second. |
| `language` | `latin`, `english`, `chinese`, `korean`, `arabic`, `eslav`, `greek`, `hindi`, `thai`, `tamil`, `telugu` | `latin` | Which script the text is written in. One script is read at a time, so a video with two scripts needs two calls. latin reads Portuguese, Spanish, French, German, Italian and about forty more languages. Each script is a download of 2 to 85 MB, once. |
| `detector` | `fast`, `accurate` | `fast` | fast is small (2.4 MB) and finds the lines of text in clean pictures: titles, subtitles, signs. accurate is a large network (88 MB, about 4 times slower on the processor) that finds more text in busy, small or low-contrast pictures. |
| `minConfidence` | number, 0 to 1 | `0.6` | Text read with less confidence than this is left out. Lower finds more, and more nonsense. |
| `minChars` | whole number, 1 to 100 | `2` | Text with fewer letters or digits than this is left out: a single mark is usually noise. |
| `gapMs` | whole number, 0 to 600000 | `2500` | A text that is not read for longer than this has ended. Raise it for text that flickers or is hidden for a moment. |
| `device` | `auto`, `cpu`, `gpu` | `auto` | Where the networks run: auto takes what loomgic grants (the graphics card when it found a discrete one, else the processor), cpu always uses the processor, gpu uses the best card even if it is the integrated one. A card that cannot be used falls back to the processor; the result says what ran. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `texts` | list of objects | In the order they start. |
| `texts[].startMs` | whole number | When the picture where it is first read is shown, in the time of the video. |
| `texts[].endMs` | whole number | When the last picture it is read in stops being shown. |
| `texts[].text` | text | What is written. When several pictures read it a little differently, the reading the networks were surest of. |
| `texts[].confidence` | number, 0 to 1 | The mean chance of its characters over the pictures it was read in. |
| `texts[].samples` | whole number, 1 or more | In how many pictures it was read. |
| `texts[].box` | object | Where it first appears, as shares of the picture from 0 to 1: x and y of the top left corner, then width and height. |
| `texts[].box.x` | number, 0 to 1 | x |
| `texts[].box.y` | number, 0 to 1 | y |
| `texts[].box.width` | number, 0 to 1 | width |
| `texts[].box.height` | number, 0 to 1 | height |
| `samples` | whole number | Pictures looked at |
| `durationMs` | whole number | How much of the video was looked at, in milliseconds. |
| `language` | text | Script |
| `device` | object, or null | What the networks really ran on: device (cpu or directml:N), name (the graphics card, if one was used) and fallback (why the card was not used, if it was asked for or could have been). Null when no text was found. |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, or the media is not a video loomgic decoded for this plugin. |
| `422` | A network or a dictionary could not be read. |
| `503` | A model could not be downloaded (no network the first time). |

<!-- reference:end -->
