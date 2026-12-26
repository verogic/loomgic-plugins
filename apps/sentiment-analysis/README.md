# sentiment-analysis

Says how **positive, neutral or negative** each sentence of a transcript is, with a model that runs on the computer and **no language model**. A loomgic plugin written in Rust: one program, nothing to install. loomgic loads the plugin when a flow calls it; the model is downloaded once, the first time.

It rates the **words**. It does not hear the voice, and it does not know what the words mean to the person who said them: read "Be honest about what it cannot do" below before you build on it.

## `analyze`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives:

```json
{
  "segments": [
    { "startMs": 0, "endMs": 2000, "text": "I love this, it is wonderful!", "label": "positive",
      "confidence": 0.91, "score": 0.85, "probabilities": { "positive": 0.88, "neutral": 0.04, "negative": 0.09 } }
  ],
  "overall": { "label": "neutral", "score": 0.246, "segments": 7, "positive": 5, "neutral": 0, "negative": 2 },
  "skipped": 1,
  "model": "standard",
  "device": { "device": "cpu", "name": null, "fallback": null }
}
```

- `label` is the most likely of `positive`, `neutral` and `negative`. `confidence` is how likely that label is. `score` is the chance of positive minus the chance of negative, from -1 to 1, so a flow can use a number.
- `segments` is typed as timed labels (`label` is there), so it goes into `data.mergeEvents` as one more source next to the sounds and the words.
- `overall` is one value for the whole transcript: the mean score weighted by how long each sentence lasts, and the label it comes to (above 0.25 positive, below -0.25 negative, else neutral), with the number of sentences of each label. `score` is `null` when there was nothing to rate.
- A sentence with no words is left out and counted in `skipped`. No sentences is a success with an empty list.
- Times are as they were given. The plugin never changes them.

## The model

[`lxyuan/distilbert-base-multilingual-cased-sentiments-student`](https://huggingface.co/lxyuan/distilbert-base-multilingual-cased-sentiments-student) (**Apache-2.0**): a small DistilBERT that learned from a larger model to tell the three apart in 12 languages: English, Portuguese, Spanish, French, German, Italian, Arabic, Hindi, Indonesian, Malay, Japanese and Chinese. It is used as Xenova converted it to ONNX (`standard` is the 8-bit version, `full` the one with 32-bit numbers). Both files are checked against a sum before they are used. The ONNX file in the repository of the author gives the answer "negative" for every text, so it is not used.

## Be honest about what it cannot do

- **It rates wording, not distress.** On the test below "Me ajuda, por favor, estou com muito medo!" ("Help me, please, I am very afraid!") is rated **positive** (0.90): the polite words weigh more than the fear. A sentiment model is not a way to find a person in danger. The `crisis-moments` plugin does not use it for that.
- **Sarcasm and irony are not understood.** "Great, another Monday" reads as positive.
- **It was trained on short texts** (reviews and posts). Spoken language, with its pauses and its mistakes in the transcript, is harder, and the transcript's own mistakes pass straight into the rating.
- **Neutral is weak.** A plain statement ("The table is in the room") gets a low `confidence` (0.44) and may come out positive. Treat a low `confidence` as "no opinion".
- **The model rates one sentence at a time.** It does not know what was said before. A text of more than 512 pieces is cut.

Tested on seven sentences (English and Portuguese) on a Windows computer: the clear ones were right (positive 0.91 and 0.97, negative 0.99), the fear sentence and the plain statement were not, as said above. The seven sentences took 7.5 s the first time on the processor, including loading the model. This is a small test, not a measurement of accuracy. It was not run on a graphics card.

## Install

Nothing to install. The first call downloads the model into `~/.loomgic/models/sentiment-analysis` (or the folder `LOOMGIC_MODELS` names) and checks its sum.

## Try it

[`examples/rate-sentences.loom`](examples/rate-sentences.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run rate-sentences.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugins are not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "rate-sentences",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Speech": {
      "type": "speech-to-text.transcribe",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "model": "base.en", "language": "en" }
    },
    "Mood": {
      "type": "sentiment-analysis.analyze",
      "runAfter": { "Speech": ["Succeeded"] },
      "inputs": { "segments": "@body('Speech').sentences" }
    }
  },
  "outputs": { "overall": {"value": "@body('Mood').overall"}, "segments": {"value": "@body('Mood').segments"} }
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
| Longest call | 30 minutes |

### `sentiment-analysis.analyze`

Rates each sentence of a transcript as positive, neutral or negative, with a score from -1 to 1, and gives an overall value. Connect the sentences of "Speech to text". It reads the words only: sarcasm, irony and a tone of voice that does not match the words are not understood. The model was trained on short texts such as reviews and social posts, so it is less sure on spoken language, and it was built for English, Portuguese, Spanish, French, German, Italian, Arabic, Hindi, Indonesian, Malay, Japanese and Chinese.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `segments` | list of objects | **required** | The sentences to rate, each with startMs, endMs and text: connect the sentences of "Speech to text". |
| `model` | `standard`, `full` | `standard` | standard is the 8-bit version (about 136 MB to download, a little less exact); full has 32-bit numbers (about 541 MB) and is a little more sure of itself. Both are downloaded once and kept. |
| `device` | `auto`, `cpu`, `gpu` | `cpu` | Where the model runs: cpu (the default: the model is small and the texts are short, so a card gains little), auto takes what loomgic grants (the graphics card when it found a discrete one), gpu uses the best card. A card that cannot be used falls back to the processor; the result says what ran. Not measured on a card. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `segments` | list of objects | The sentences that were given, in the same order, each with its label, confidence, score and the chance of each of the three. A sentence with no words is left out. |
| `segments[].startMs` | whole number | Where the text starts, as it was given. |
| `segments[].endMs` | whole number | Where the text ends, as it was given. |
| `segments[].text` | text | The text that was rated. |
| `segments[].label` | `positive`, `neutral`, `negative` | Which of the three the model finds most likely. |
| `segments[].confidence` | number, 0 to 1 | How likely the label is, from 0 to 1. |
| `segments[].score` | number, -1 to 1 | From -1 (certainly negative) to 1 (certainly positive): the chance of positive minus the chance of negative. |
| `segments[].probabilities` | object | The chance of each of the three, which add up to 1. |
| `segments[].probabilities.positive` | number, 0 to 1 | Positive |
| `segments[].probabilities.neutral` | number, 0 to 1 | Neutral |
| `segments[].probabilities.negative` | number, 0 to 1 | Negative |
| `overall` | object | The whole transcript in one value: the label that the mean score comes to (above 0.25 positive, below -0.25 negative, else neutral), the mean score weighted by how long each sentence lasts (null when there is nothing to rate), and how many sentences have each label. |
| `overall.label` | text | Label |
| `overall.score` | number, or null | Mean score |
| `overall.segments` | whole number | Sentences |
| `overall.positive` | whole number | Positive |
| `overall.neutral` | whole number | Neutral |
| `overall.negative` | whole number | Negative |
| `skipped` | whole number | How many sentences had no words and were not rated. |
| `model` | text | Model |
| `device` | object, or null | What the model really ran on: device (cpu or directml:N), name (the graphics card, if one was used) and fallback (why the card was not used, if it was asked for or could have been). Null when there was nothing to rate. |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, or a sentence has no time or no text. |
| `422` | The model or its tokenizer could not be read. |
| `503` | The model could not be downloaded (no network the first time). |

<!-- reference:end -->
