# narrate-video

Narrates a video, or a sound with people talking, in one step: who said what, how loud and in what tone, and how their face looked. A loomgic **plugin made of a flow**: it has no program of its own. Its [flow](flow.loom) runs five other plugins, and loomgic runs the flow when a step calls the plugin.

```
Person A asked "What is this doing here?"
Person B said in a sad voice: "And I wanted to remind myself to ask you to fix it."
Person C said in an angry voice: "Calm down, both of you."
```

It needs a loomgic core that runs plugins made of flows (verogic/loomgic#107), and these plugins installed, at the version in `requires` of [plugin.json](plugin.json) or later:

| Plugin | Does |
|---|---|
| [speech-to-text](../speech-to-text) | the sentences and when they were said |
| [speakers](../speakers) | who speaks when, and the names of known voices |
| [voice-tone](../voice-tone) | how loud each sentence is, and the emotion of the voice |
| [face-emotion](../face-emotion) | the faces in view and their expressions |
| [narrator](../narrator) | the sentences of the narration |

## `narrate`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives what [narrator](../narrator) gives: `lines` (timed text, one for each sentence), `text` (the lines one after another) and `people` (each speaker, what the narration calls them, and their face).

```json
{ "Narrate": { "type": "narrate-video.narrate", "inputs": { "media": "@triggerBody().path" } } }
```

## How it works

The flow opens the file. When it has sound, it runs speech-to-text, speakers and voice-tone. When it has a picture, it runs face-emotion. Then narrator joins what they found. A file with no sound gives no lines, because the narrator writes a line for each thing said. To change what it does, edit the flow, or copy it, and make your own plugin with `loomgic plugins assemble <flow> --name <name> --version <version>`.

## What to expect

- The limits are those of the five plugins: read their pages.
- A face is given to a speaker only when one face is in view for most of the time they talk. In a picture with many people, no face is named.
- **Tested** (2026-11-10) on a synthetic conversation of three Piper voices, as a sound, as a video of a still group picture with that sound, and on a short video with no sound. Not tried on real recordings.

## Failures

`400` an input is wrong. Any failure of a step inside fails the step that called the plugin, with the name of the inner step (`Words`, `Who`, `Tone`, `Faces`, `Tell`) and its error.

## Try it

[`examples/narrate-a-video.loom`](examples/narrate-a-video.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run narrate-a-video.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugins are not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "narrate-a-video",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Narrate": {
      "type": "narrate-video.narrate",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@triggerBody().path", "model": "base.en", "language": "en" }
    }
  },
  "outputs": { "narration": {"value": "@body('Narrate').text"} }
}
```

<!-- example:end -->

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Needs the plugins | [face-emotion](../face-emotion) 0.1.0, [narrator](../narrator) 0.1.0, [speakers](../speakers) 0.1.0, [speech-to-text](../speech-to-text) 0.1.0, [voice-tone](../voice-tone) 0.1.0 |
| Network | none of its own |

### `narrate-video.narrate`

Writes what happens in a video as plain sentences: who said what, how loud and in what tone, and how their face looked. Made of the speech-to-text, speakers, voice-tone, face-emotion and narrator plugins.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | text | **required** | The file to narrate: a video, or a sound with people talking. |
| `model` | `tiny`, `tiny.en`, `base`, `base.en`, `small`, `small.en`, `medium`, `medium.en`, `large-v3`, `large-v3-turbo` | `base.en` | The speech-to-text model (base.en, small, medium...). |
| `language` | one of 100 names | `en` | The language people speak, as a code (en, pt...). |
| `voices` | list |  | Voice folders or patterns of speakers, so known people are named (see the speakers plugin). |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `lines` | list of objects | The narration, one line for each thing said or happening, in the order they start. |
| `lines[].startMs` | whole number | Start |
| `lines[].endMs` | whole number | End |
| `lines[].text` | text | Line |
| `lines[].speaker` | text, or null | Who speaks in the line, as the narration names them; null for a line of what happened while nobody spoke. |
| `text` | text | The lines one after another, a line each. |
| `people` | list of objects | Each speaker: speaker (the label of the turns), name (as the narration calls them: a name given, or Person A, Person B...) and face (the face of face-emotion taken for theirs, or null). |

**Failures**

| Code | When |
|---|---|
| `400` | An input is wrong. A failure of a step inside the flow fails the step that called the plugin, with the name of the inner step and its error. |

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
