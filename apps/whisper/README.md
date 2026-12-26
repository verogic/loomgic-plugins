# whisper

Writes down **what is said** in a video or a sound, with the time each sentence starts and ends, using [whisper.cpp](https://github.com/ggml-org/whisper.cpp). It does the same job as [speech-to-text](../speech-to-text) and takes and gives the same things, so a flow can use either. The difference is where it runs: this plugin uses a **graphics card through Vulkan**, from AMD, NVIDIA or Intel, and the processor when there is no card. speech-to-text uses an NVIDIA card or the processor only. A loomgic plugin written in Rust: one program, no Python.

## `transcribe`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives `{ language, durationMs, model, text, sentences, device }`. A sentence is `{ startMs, endMs, text, confidence }`, with `words` when asked. Its end is always after its start, so the sentences can go straight to [voice-tone](../voice-tone). `device` says what ran: `cpu` or `vulkan:N`, and in `fallback` why a card asked for was not used.

```json
{ "Words": { "type": "whisper.transcribe",
             "inputs": { "media": "@body('Open')", "model": "large-v3-turbo", "language": "pt", "device": "gpu" } } }
```

## Silence and noise

Whisper writes words in silence and in noise ("Thank you.", "Subtitles by..."). The plugin stops this in three ways:

1. With `vad`, Silero finds the speech, and Whisper hears only the speech, with 0.1 s of silence between two stretches. The times are moved back to the source, words included.
2. Each window is heard on its own (no text carried from the window before), blank starts are suppressed, and so are tags such as `[Music]`.
3. A sentence the model thinks is silence and whose words it is unsure of is left out, as Whisper itself does.

`cargo test -p loomgicplugins-whisper -- --ignored` downloads the Silero model and checks that silence, noise at -50 and -30 dBFS and a 440 Hz tone are not speech. With `WHISPER_SPEECH_WAV` set to a short synthesised spoken clip (16 kHz, 16-bit mono), it also checks that the clip at -37 dBFS, between noise at -50 dBFS, is kept.

## Which model

Measured on 2026-11-11, on a video of 3 min 44 s in Portuguese, with people talking over music, on an AMD Radeon RX 7900 XT and a 16-thread processor. The times include loading the model:

| Model | Where | Time | What it heard |
|---|---|---|---|
| `base` | the card | 4.4 s | music only (`[Música]`) |
| `large-v3-turbo` | the card | 9.8 s | the speech, correctly, with a few repeated shouts |
| `base` | the processor | 14.9 s | music only |
| `base.en` in speech-to-text | the processor | 22 s | English words that were not said |

On 36 s of clear English speech with `base.en` on the processor, it takes 3.5 s, and speech-to-text 7.4 s.

So, for a language other than English or for speech over noise, use `large-v3-turbo` on a card (1.6 GB, downloaded once). The small models are fast but miss speech under music. Always give `language` when you know it.

## Building

The processor build is a normal `cargo build --release -p loomgicplugins-whisper`. It needs CMake, a C++ compiler and libclang (on Windows, LLVM: `winget install LLVM.LLVM`, then `LIBCLANG_PATH` set to its `bin` folder). On Windows, `.cargo/config.toml` gives CMake the toolchain file `tools/whisper-msvc.cmake`: without it, the `cmake` crate compiles whisper.cpp with no optimisation, and it runs about ten times slower.

The graphics card build needs the Vulkan SDK too (`winget install KhronosGroup.VulkanSDK`). Make it with:

```sh
sh tools/build-whisper.sh
```

On Windows, the folders whisper.cpp makes inside `dist/cargo` pass the 260-character limit of the compiler, so the script builds in a short folder (`C:/lw`, or `WHISPER_TARGET_DIR`). It then copies the program to `dist/cargo/release`, where `plugin.json` starts it. `sh tools/build-whisper.sh --cpu` builds without Vulkan, in `dist/cargo`.

## What to expect

- **Repetition.** Whisper can repeat a word or a shout many times in a long, noisy stretch. Read the confidence of each sentence.
- **Threads.** On the processor it uses one thread for each physical core (half the logical processors, at most 8). With every logical processor it was four times slower.
- **The card's name** is not given yet (`device.name` is null). whisper.cpp writes it in its log.
- **Tested** only on Windows, with an AMD card. Not tried on Linux, on NVIDIA or Intel cards, or on macOS.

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
    "Speech": {
      "type": "whisper.transcribe",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": {
        "media": "@body('Open')",
        "model": "large-v3-turbo",
        "language": "en",
        "prompt": "verogic, pargic, loomgic"
      }
    }
  },
  "outputs": { "sentences": {"value": "@body('Speech').sentences"}, "text": {"value": "@body('Speech').text"} }
}
```

<!-- example:end -->

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.2.0 |
| Runs on | windows-x86_64, linux-x86_64 |
| Memory | about 1500 MB |
| Network | only to download its models, from huggingface.co, us.aws.cdn.hf.co, cas-bridge.xethub.hf.co |
| Longest call | 60 minutes |

### `whisper.transcribe`

Writes down the sentences said in a video or a sound, with the time each starts and ends. The core may run it a window of the media at a time and join the result: the sentences are joined, text is put together from them and durationMs is the whole media's; language and model are the first window's.

loomgic decodes for it: `media`: sound at 16000 Hz, one channel.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video or sound: an object with an absolute file path (a stored file, or a video as media.open gives it) or a path in text. |
| `model` | `tiny`, `tiny.en`, `base`, `base.en`, `small`, `small.en`, `medium`, `medium.en`, `large-v3`, `large-v3-turbo` | `base` | The speech model: tiny, base, small, medium, large-v3 or large-v3-turbo, with .en for English only on the first four. Downloaded once, on first use. |
| `language` | one of 100 names |  | The language as a code such as en or pt (default: found out from the first seconds). |
| `skipSilence` | true or false | `false` | Leave out every stretch the model thinks is most likely silence, even when it is sure of its words. It can drop quiet speech. Without it, a stretch is still left out when the model thinks it is silence and is unsure of its words (see noSpeechThreshold). |
| `vad` | true or false | `true` | Find where someone speaks first (Silero voice activity detection, a 0.9 MB model downloaded once) and give Whisper only the speech, so it does not write words in silence or noise. |
| `vadThreshold` | number, 0.05 to 0.95 | `0.5` | How sure the voice activity detection must be that a moment is speech, 0.05 to 0.95. Lower keeps quieter speech and more noise. |
| `noSpeechThreshold` | number, 0 to 1 | `0.6` | A sentence the model thinks is silence more often than this, 0 to 1, and whose words are under logprobThreshold, is left out as invented. |
| `logprobThreshold` | number, -10 to 0 | `-1` | The mean log probability of a sentence's words, -10 to 0, under which a likely silent sentence is left out. |
| `words` | true or false | `false` | Give each sentence its words, with their own start and end time and confidence. |
| `prompt` | text |  | Names or words the model should expect, such as ones it gets wrong ("daygic, Ana Souza"). Given to Whisper as its initial prompt; it steers the spelling, it does not force it. Empty for none. |
| `beamSize` | whole number, 1 to 10 | `5` | How many alternatives are weighed: more is slower and a little better. |
| `device` | `auto`, `cpu`, `gpu` | `auto` | Where the speech model runs: auto takes what loomgic grants (else the first graphics card); cpu always uses the processor; gpu asks for a graphics card through Vulkan (AMD, NVIDIA and Intel). A build without Vulkan runs on the processor and says so in device.fallback. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `language` | text | Language |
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
| `device` | object, or null | What the model ran on: device (cpu or vulkan:N), name (null: not known) and fallback (why a card was not used, if one was asked for or granted). |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, or media is not sound loomgic decoded at 16 kHz. |
| `422` | The model cannot be downloaded or kept (no network, no room). |
| `500` | whisper.cpp could not load the model or failed while it listened. |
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
