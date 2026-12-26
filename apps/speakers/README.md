# speakers

Finds who speaks when in a video, and which voice each one is, with **no language model**. A loomgic plugin written in Rust: one program, nothing to install. loomgic decodes the sound (16 kHz, one channel) and the plugin only listens to it.

Each voice gets an id (`voice-1`, `voice-2`...), a **pattern** (`voice.json`) and a **sample** to listen to. Type a name in a pattern and give the pattern back the next time: the turns of that voice then carry the name, and the pattern learns from the new speech.

## `find`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives `{ turns, voices, durationMs, device }`.

A **turn** is when a voice speaks. Two voices can speak at once. `label` is the name of a known voice or its id, so the turns show as labels on the timeline:

```json
{ "label": "Ryan", "voice": "voice-3", "startMs": 12553, "endMs": 15709, "confidence": 0.97 }
```

A **voice** is one for each voice heard, in the order they first speak:

```json
{ "voice": "voice-3", "name": "Ryan", "known": true, "similarity": 0.924, "learned": true, "seconds": 6.4,
  "pattern": { "kind": "loomgic-voice", "format": 1, "model": "wespeaker-voxceleb-resnet34-LM",
               "id": "voice-3", "name": "Ryan", "seconds": 13.8, "print": [0.0123, "... 256 numbers"] },
  "patternFile": { "blob": "sha256:…", "mime": "application/json", "path": "blobs/….json" },
  "sample": { "blob": "sha256:…", "mime": "audio/wav", "path": "blobs/….wav" } }
```

- `known` says whether the voice matched a pattern given in `voices`, and `similarity` says how closely (cosine similarity of the prints, from -1 to 1).
- `seconds` is the speech of this video. `pattern.seconds` is all the speech the pattern was learned from.
- A new voice gets the first `voice-N` after the highest one given, so ids do not clash with known ones.

## Naming voices

1. Run a flow that keeps a folder for each voice (below). You get `voices/voice-1/voice.json` and `voices/voice-1/sample.wav`, and the same for each voice.
2. Listen to `sample.wav` and type the name in `voice.json` (`"name": "John"`).
3. Give the folders to the next run in `voices`. A voice that matches takes the name. A voice that matches none is a new `voice-N`.
4. Keep the new folders: the pattern of a matched voice has learned from the new video (when `learnSimilarity` was reached). The plugin never writes over the files you gave it.

```json
{ "Who": { "type": "speakers.find", "runAfter": { "Open": ["Succeeded"] },
           "inputs": { "media": "@body('Open')", "voices": "@parameters('voices')" } },
  "Keep": { "type": "Foreach", "foreach": "@body('Who').voices", "runAfter": { "Who": ["Succeeded"] },
            "actions": {
              "Pattern": { "type": "data.saveText", "inputs": { "text": "@string(item().pattern)",
                           "saveAs": "@concat('voices/', item().voice, '/voice.json')" } },
              "Sample": { "type": "media.saveSound", "inputs": { "sound": "@item().sample",
                          "saveAs": "@concat('voices/', item().voice, '/sample.wav')" } } } } }
```

**Guards.** A pattern learns only from a voice at least `learnSimilarity` alike, so one doubtful match does not move John's pattern towards Paul. A pattern weighs at most 600 seconds against new speech, so it still follows a voice that changes. A pattern made by another model is refused with a 400: prints of two models cannot be compared.

**Privacy.** A voice print is biometric data (a special category of personal data under the GDPR). The plugin keeps prints only in its result. They are stored where the flow saves them, and the plugin sends nothing anywhere. Keep patterns only of people who agreed, and delete a person's folder when they ask.

## What to expect

- **Tested on synthetic speech only** (2026-11-10): two conversations of 36 s and 20 s made with four Piper voices (two men, two women), each line a single speaker, half a second apart. Every turn went to the right voice, and on the second conversation the patterns named from the first gave Ryan (similarity 0.92) and Sue (0.79), with the new woman as `voice-4`. Real recordings (noise, people talking over each other, a voice far from the microphone, children) are not tested yet: try your own before relying on it.
- **Real calls and meetings** (2026-11-28): 14 recordings of 2 to 6 people, 438 minutes in all. Each gave 2 to 6 voices, where an earlier version gave 19 to 131 (most of them stretches of a second or two of a known person). Two clips under 2 minutes still gave 7 and 14 voices: with so little speech no voice has enough of it to collect the short stretches, so a clip that short needs `maxSpeakers`.
- **Short speech.** A stretch under one second gets no print of its own. Its frames take the voice of the nearest longer stretch of the same speaker in that window. So a person who only says "yes" once may be put with someone else, or left out.
- **Speed.** 36 s of sound took 4 s on a laptop processor, including starting the plugin. Most of the time goes on the voice prints (one for each stretch of speech in each window).
- **The first call downloads the models** (6 MB and 27 MB) and keeps them in `~/.loomgic/models/speakers` (or in the folder `LOOMGIC_MODELS` names), after checking their size and sha256. Without a network and without the files, the call fails with a 503 and can be tried again.

## How it works

1. **Who speaks when, in each window.** The sound is cut into windows of 10 s, 5 s apart. [pyannote segmentation-3.0](https://huggingface.co/pyannote/segmentation-3.0) (as the ONNX file of `onnx-community`) says, for each frame of about 17 ms, which of up to three local speakers of that window talk. The window does not know who they are.
2. **A print for each stretch.** Each run of a local speaker's speech (split at pauses longer than half a second) of at least one second gets a voice print. The print uses the frames where that speaker talks alone when there is enough of them. The print is 256 numbers from [WeSpeaker ResNet34](https://huggingface.co/Wespeaker/wespeaker-voxceleb-resnet34-LM), the model pyannote 3.1 uses, fed 80 Kaldi filter-bank features computed in the plugin (checked against torchaudio).
3. **Group the prints into voices**, in two passes. First, agglomerative clustering: the two groups whose mean prints are most alike join, while their cosine similarity is at least 0.6. Prints of one voice measured 0.56 to 0.87, and the mean prints of two people at most 0.47 on real recordings. pyannote's own threshold kept one voice in three groups when a voice has only a few stretches. Then each stretch of a group with less than about 10 seconds of speech moves to the most alike voice that has more. The print of a stretch of one or two seconds is too rough to reach 0.6 with its own voice, so without this pass it made a voice of its own. The local speakers of a window do not keep two stretches apart: the speech model often gives one person two of them in a window.
4. **Turns.** Each window speaks for the middle half of its time. The frames of each voice join into turns when a pause is shorter than 300 ms, and turns shorter than 250 ms are dropped.
5. **Names.** The mean print of each voice is compared with the patterns given. The most alike pairs match first, and each pattern names one voice at most.

## Licences

The plugin is MIT, like this repository. What it uses: pyannote segmentation-3.0 is MIT (the ONNX conversion says the same). The WeSpeaker ResNet34 model is **CC-BY-4.0**, by the WeSpeaker project (Wang et al., [arXiv:2210.17016](https://arxiv.org/abs/2210.17016)): any distribution must credit it. ONNX Runtime is MIT. The Rust crates are listed in [docs/licences.md](../../docs/licences.md). The models are **not packaged**: they are downloaded.

## Try it

[`examples/who-speaks-when.loom`](examples/who-speaks-when.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run who-speaks-when.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "who-speaks-when",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Who": {
      "type": "speakers.find",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "maxSpeakers": 0 }
    }
  },
  "outputs": { "turns": {"value": "@body('Who').turns"}, "voices": {"value": "@body('Who').voices"} }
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
| Network | only to download its models, from huggingface.co, us.aws.cdn.hf.co, cas-bridge.xethub.hf.co |
| Longest call | 60 minutes |

### `speakers.find`

Finds who speaks when in a video, with no language model. Each voice gets an id (voice-1, voice-2...), a pattern (voice.json) and a sample to listen to. Type a name in a pattern and give it back in voices the next time: the turns of that voice then carry the name, and the pattern learns from the new speech.

loomgic decodes for it: `media`: sound at 16000 Hz, one channel.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video or sound: a stored file or a video as media.open gives it, or a path in text. loomgic decodes its sound to 16 kHz, one channel. |
| `voices` | list, at most 100 |  | Voice patterns from earlier runs: the folder of a voice (with its voice.json), the voice.json itself, or its content. A voice that matches one takes its name. |
| `maxSpeakers` | whole number, 0 to 50 | `0` | The most voices to report; 0 lets the plugin decide. |
| `minSimilarity` | number, 0.1 to 1 | `0.5` | How similar a voice must be to a known pattern to take its name, from 0.1 to 1. |
| `learn` | true or false | `true` | Let a known pattern learn from the new speech of its voice. The pattern you gave is not changed: the result has the learned copy. |
| `learnSimilarity` | number, 0.1 to 1 | `0.65` | How similar a voice must be to its pattern for the pattern to learn from it; at least minSimilarity. Higher keeps a doubtful match from changing a pattern. |
| `files` | true or false | `true` | Write voice.json and a sample WAV for each voice. |
| `sampleMs` | whole number, 2000 to 30000 | `8000` | The longest sample of a voice. |
| `device` | `auto`, `cpu`, `gpu` | `cpu` | Where the models run: cpu (the default), or gpu / auto, which use the graphics card (on Windows, any DirectX 12 card). A card that cannot be used falls back to the processor; the result says what ran. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `turns` | list of objects | When each voice speaks, in the order the turns start. Two voices can speak at once. |
| `turns[].label` | text | The name of a known voice, or its id. |
| `turns[].voice` | text | Voice id |
| `turns[].startMs` | whole number | Start |
| `turns[].endMs` | whole number | End |
| `turns[].confidence` | number, 0 to 1 | How sure the speech model was, on average over the turn. |
| `voices` | list of objects | One for each voice heard, in the order they first speak. |
| `voices[].voice` | text | Voice id |
| `voices[].name` | text, or null | The name of its pattern, or null for a voice nobody named yet. |
| `voices[].known` | true or false | Whether it matched a pattern given in voices. |
| `voices[].similarity` | number, or null | How similar it was to its pattern, or null. |
| `voices[].learned` | true or false | Whether its pattern learned from this video. |
| `voices[].seconds` | number | Seconds heard |
| `voices[].pattern` | object | The content of its voice.json: kind, format, model, id, name, seconds, print. |
| `voices[].patternFile` | object | voice.json as a stored file. Left out when files is false. |
| `voices[].sample` | object | A WAV of the voice to listen to. Left out when files is false. |
| `durationMs` | whole number | Length |
| `device` | object, or null | What the voice print model really ran on: device, name (the graphics card, if one was used) and fallback (why not). Null when there was no sound. |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, a voice pattern is not one (or comes from another model), or media is missing or not sound loomgic decoded for the plugin. |
| `404` | A voice pattern file is not there. |
| `422` | A file cannot be read, the model cannot be loaded, or there is no folder for the voice files. |
| `503` | A model could not be downloaded (they are fetched once, on first use). Trying again may work. |
| `CANCELLED` | The call was cancelled. |

<!-- reference:end -->
