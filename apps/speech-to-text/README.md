# speech-to-text

The sentences said in a video or a sound, with the time each one starts and ends. A loomgic plugin written in **Python**, because that is where the speech recognition is: it uses [faster-whisper](https://github.com/SYSTRAN/faster-whisper) (the Whisper models on CTranslate2), which runs on an ordinary processor and reads the sound of most video and audio files by itself.

## `detectLanguage`

Says which language is spoken, from the first seconds, before you decide what to do with the video (transcribe it with that language, or sort videos by language).

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives:

```json
{ "language": "pt", "languageProbability": 0.97,
  "candidates": [{ "language": "pt", "probability": 0.97 }, { "language": "es", "probability": 0.02 }],
  "model": "tiny" }
```

`candidates` has up to five languages, the most likely first. A sound with no speech still gets an answer, with a low `languageProbability`: decide how sure is sure enough. The failures are those of `transcribe`.

## `transcribe`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives:

```json
{
  "language": "en",
  "languageProbability": 0.99,
  "durationMs": 125430,
  "model": "tiny",
  "text": "Hello and welcome. Today we look at sound.",
  "sentences": [
    { "startMs": 480, "endMs": 2150, "text": "Hello and welcome.", "confidence": 0.93 },
    { "startMs": 2600, "endMs": 5900, "text": "Today we look at sound.", "confidence": 0.88 }
  ]
}
```

A sentence ends at a full stop, a question mark or an exclamation mark (not after an abbreviation such as "Dr."), after a pause of more than two seconds, or after 60 words. Its times are those of its first and last word, from the word timestamps of the model, and `confidence` is the average sureness of its words. A recording with no speech is a success with no sentences.

## The graphics card

`transcribe` and `detectLanguage` take a `device` and answer with a `device` field that says what ran: `{ device: "cpu" | "cuda:0", name, fallback }`. With `auto` the plugin takes the device loomgic grants (`LOOMGIC_GPU`, see the manual page on the graphics card). The speech library, CTranslate2, runs on the processor and on NVIDIA cards (CUDA), and nowhere else. So on an NVIDIA card the model runs there with 16-bit numbers, and on an AMD or Intel card, or when the card cannot start, it runs on the processor and `fallback` says why. The run does not fail. This route is built and tested with stand-ins, and has not been measured on an NVIDIA card.

## Install

This plugin brings its own runtime, as third-party plugins do: it needs Python 3.12 or newer with the package installed.

```sh
python -m venv .venv
.venv/Scripts/activate            # Linux and macOS: source .venv/bin/activate
pip install -e apps/speech-to-text
```

`plugin.json` starts `python -m loomgicplugins_speech_to_text`, so run loomgic from a shell where that `python` is the one with the package (the environment above, activated). In this repository, smith's own `.venv` at the root works the same way.

The first call downloads the model (once; it goes to the Hugging Face cache folder of the user) and loads it, which takes a while; later calls in the same run reuse it. Nothing leaves the machine except that download: the recording is never uploaded.

## Notes

- Only one call is served at a time (`concurrency` 1): a model uses all the processor cores already.
- The speech is recognised on the processor with 8-bit numbers (`int8`). An NVIDIA card is used when there is one: see [the graphics card](#the-graphics-card).
- To try it on a real recording, set `LOOMGICPLUGINS_SPEECH_SAMPLE` to a video or sound with English speech and run `smith test -p speech-to-text`: one test then runs a real model (it is skipped otherwise).
- Names, numbers and punctuation are what the model writes; check anything that matters.

## Try it

[`examples/write-the-speech.loom`](examples/write-the-speech.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run write-the-speech.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "write-the-speech",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Language": {
      "type": "speech-to-text.detectLanguage",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "model": "base" }
    },
    "Speech": {
      "type": "speech-to-text.transcribe",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "model": "base.en", "language": "en" }
    }
  },
  "outputs": {
    "language": { "value": "@body('Language').language" },
    "sentences": { "value": "@body('Speech').sentences" },
    "text": { "value": "@body('Speech').text" }
  }
}
```

<!-- example:end -->

Run on a 74-second narrated video:

```json
{
  "language": "en",
  "sentences": [
    {
      "startMs": 0,
      "endMs": 6100,
      "text": "Your data lives in websites, APIs and documents and getting it out is slow and expensive.",
      "confidence": 0.911
    },
    {
      "startMs": 7240,
      "endMs": 11980,
      "text": "You can write a passer by hand for each source and hope the sites don't change and break it.",
      "confidence": 0.959
    }
  ],
  "text": "Your data lives in websites, APIs and documents and getting it out is slow and expensive. You can write a passer by hand for each source and hope the …"
}
```

(Long lists are cut to two items here.)

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Memory | about 1500 MB |
| Network | only to download its models, from huggingface.co |
| Longest call | 60 minutes |

### `speech-to-text.transcribe`

Writes down the sentences said in a video or a sound, with the time each starts and ends. The core may run it a window of the media at a time and join the result: the sentences are joined, text is put together from them and durationMs is the whole media's; language and model are the first window's.

loomgic decodes for it: `media`: sound at 16000 Hz, one channel.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video or sound: an object with an absolute file path (a stored file, or a video as media.open gives it) or a path in text. |
| `model` | `tiny`, `tiny.en`, `base`, `base.en`, `small`, `small.en`, `medium`, `medium.en`, `large-v3`, `large-v3-turbo` | `tiny` | The speech model: tiny, base, small, medium or large-v3, with .en for English only. Downloaded once, on first use. |
| `language` | one of 100 names |  | The language as a code such as en or pt (default: found out from the first seconds). |
| `skipSilence` | true or false | `false` | Skip the stretches with no speech. It stops the model from inventing words in silence, but it can drop speech that sits over loud music. |
| `words` | true or false | `false` | Give each sentence its words, with their own start and end time and confidence. |
| `beamSize` | whole number, 1 to 10 | `5` | How many alternatives are weighed: more is slower and a little better. |
| `device` | `auto`, `cpu`, `gpu` | `auto` | Where the speech model runs: auto takes what loomgic grants (the graphics card when it found a discrete one, else the processor); cpu always uses the processor; gpu asks for the best card. The speech library (CTranslate2) uses NVIDIA cards only, so on an AMD or Intel card the processor is used and the result says why. A card that cannot be used falls back to the processor. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `language` | text | Language |
| `languageProbability` | number, 0 to 1 | Language certainty |
| `durationMs` | whole number | Length of the sound |
| `model` | text | Model |
| `text` | text | Everything said, the sentences joined. |
| `sentences` | list of objects | Sentences |
| `sentences[].startMs` | whole number | Start of the sentence |
| `sentences[].endMs` | whole number | End of the sentence |
| `sentences[].text` | text | Sentence |
| `sentences[].confidence` | number, 0 to 1 | Confidence |
| `sentences[].words` | list of objects | Only when words is true: the words of the sentence, in order. |
| `sentences[].words[].startMs` | whole number | Start of the sentence |
| `sentences[].words[].endMs` | whole number | End of the sentence |
| `sentences[].words[].text` | text | Sentence |
| `sentences[].words[].confidence` | number, 0 to 1 | Confidence |
| `device` | object, or null | What the model really ran on: device (cpu or cuda:N), name (the card, when one was used and its name is known) and fallback (why a card was not used, if it was asked for or granted). |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong or media is missing. |
| `404` | The file is not there. |
| `422` | No speech could be read from the file (it is damaged or has no audio). |
| `503` | The model could not be loaded: usually no network the first time, or a name that is not a model. |
| `CANCELLED` | The call was cancelled. |

### `speech-to-text.detectLanguage`

Says which language is spoken in a video or a sound, from its first seconds, with how sure it is and the next most likely languages. Use it before transcribe when the language is not known, or to sort videos by language.

loomgic decodes for it: `media`: sound at 16000 Hz, one channel.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video or sound: an object with an absolute file path (a stored file, or a video as media.open gives it) or a path in text. |
| `model` | `tiny`, `tiny.en`, `base`, `base.en`, `small`, `small.en`, `medium`, `medium.en`, `large-v3`, `large-v3-turbo` | `tiny` | The speech model: tiny, base, small, medium or large-v3, with .en for English only. Downloaded once, on first use. |
| `device` | `auto`, `cpu`, `gpu` | `auto` | Where the speech model runs: auto takes what loomgic grants (the graphics card when it found a discrete one, else the processor); cpu always uses the processor; gpu asks for the best card. The speech library (CTranslate2) uses NVIDIA cards only, so on an AMD or Intel card the processor is used and the result says why. A card that cannot be used falls back to the processor. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `language` | text | The code of the most likely language, such as en or pt. |
| `languageProbability` | number, 0 to 1 | How sure the model is of that language. A sound with no speech gives a low number. |
| `candidates` | list of objects | Up to five languages, the most likely first. |
| `candidates[].language` | text |  |
| `candidates[].probability` | number, 0 to 1 |  |
| `model` | text | Model |
| `device` | object, or null | What the model really ran on: device (cpu or cuda:N), name (the card, when one was used and its name is known) and fallback (why a card was not used, if it was asked for or granted). |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong or media is missing. |
| `404` | The file is not there. |
| `422` | No speech could be read from the file (it is damaged or has no audio). |
| `503` | The model could not be loaded: usually no network the first time, or a name that is not a model. |
| `CANCELLED` | The call was cancelled. |

### Every language

The 100 codes `language` takes.

| Group | Names |
|---|---|
| A to C | `af` Afrikaans, `sq` Albanian, `am` Amharic, `ar` Arabic, `hy` Armenian, `as` Assamese, `az` Azerbaijani, `ba` Bashkir, `eu` Basque, `be` Belarusian, `bn` Bengali, `bs` Bosnian, `br` Breton, `bg` Bulgarian, `my` Burmese, `yue` Cantonese, `ca` Catalan, `zh` Chinese, `hr` Croatian, `cs` Czech |
| D to G | `da` Danish, `nl` Dutch, `en` English, `et` Estonian, `fo` Faroese, `fi` Finnish, `fr` French, `gl` Galician, `ka` Georgian, `de` German, `el` Greek, `gu` Gujarati |
| H to K | `ht` Haitian Creole, `ha` Hausa, `haw` Hawaiian, `he` Hebrew, `hi` Hindi, `hu` Hungarian, `is` Icelandic, `id` Indonesian, `it` Italian, `ja` Japanese, `jw` Javanese, `kn` Kannada, `kk` Kazakh, `km` Khmer, `ko` Korean |
| L to N | `lo` Lao, `la` Latin, `lv` Latvian, `ln` Lingala, `lt` Lithuanian, `lb` Luxembourgish, `mk` Macedonian, `mg` Malagasy, `ms` Malay, `ml` Malayalam, `mt` Maltese, `mr` Marathi, `mn` Mongolian, `mi` Māori, `ne` Nepali, `no` Norwegian, `nn` Norwegian Nynorsk |
| O to S | `oc` Occitan, `ps` Pashto, `fa` Persian, `pl` Polish, `pt` Portuguese, `pa` Punjabi, `ro` Romanian, `ru` Russian, `sa` Sanskrit, `sr` Serbian, `sn` Shona, `sd` Sindhi, `si` Sinhala, `sk` Slovak, `sl` Slovenian, `so` Somali, `es` Spanish, `su` Sundanese, `sw` Swahili, `sv` Swedish |
| T to Y | `tl` Tagalog, `tg` Tajik, `ta` Tamil, `tt` Tatar, `te` Telugu, `th` Thai, `bo` Tibetan, `tr` Turkish, `tk` Turkmen, `uk` Ukrainian, `ur` Urdu, `uz` Uzbek, `vi` Vietnamese, `cy` Welsh, `yi` Yiddish, `yo` Yoruba |

<!-- reference:end -->
