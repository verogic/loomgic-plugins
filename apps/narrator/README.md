# narrator

Writes what other plugins found in a video as a **timeline of plain sentences**: who said what, how they said it (loud, quiet, the emotion of the voice), how their face looked, what moved, and what was in view. **No model of any kind**: the narrator only joins the findings by time and fills templates, so the same findings always give the same text. A loomgic plugin written in Rust: one program, nothing to install, nothing to download.

```
Person A asked in a sad voice: "What is this doing here?"
Person B said "I left it there yesterday because it ripped."
Person A shouted in an angry voice, looking angry: "I already told you not to leave this mess in the house!" At the same time, a person moves an arm fast. On screen: a person holding trousers.
A person falls.
```

## `narrate`

Every list is optional. Give each one as its plugin gives it.

| Input | From | Read |
|---|---|---|
| `sentences` | [speech-to-text](../speech-to-text) `sentences` | `startMs`, `endMs`, `text` |
| `turns` | [speakers](../speakers) `turns` | `startMs`, `endMs`, `label` |
| `tones` | [voice-tone](../voice-tone) `segments` | `startMs`, `endMs`, `loudness`, `emotion`, `emotionConfidence` |
| `expressions` | [face-emotion](../face-emotion) `expressions` | `startMs`, `endMs`, `face`, `label`, `confidence` |
| `movements` | [movement](../movement) `movements` | `startMs`, `endMs`, `label` |
| `scenes` | [visual-phrases](../visual-phrases) or [coco-objects](../coco-objects) `appearances` | `startMs`, `endMs`, `phrase` or `class` |
| `minConfidence` | | an emotion or expression less sure than this is not written, 0 to 1 (default 0.5) |
| `answerWithinMs` | | how soon after another person's question a line counts as its answer (default 3000) |

It gives `{ lines, text, people }`:

- `lines` are `{ startMs, endMs, text, speaker }`, so they show as text on the timeline. There is one line for each sentence, or for each turn when there are no sentences. There is also one for each movement or thing in view while nobody speaks (`speaker` is null for those).
- `text` is the lines, one after another.
- `people` gives, for each speaker, what the narration calls them and which face was taken for theirs: `{ "speaker": "voice-1", "name": "Person A", "face": "face-1" }`.

```json
{ "Tell": { "type": "narrator.narrate",
            "runAfter": { "Who": ["Succeeded"], "Tone": ["Succeeded"], "Faces": ["Succeeded"] },
            "inputs": { "sentences": "@body('Words').sentences", "turns": "@body('Who').turns",
                        "tones": "@body('Tone').segments", "expressions": "@body('Faces').expressions" } } }
```

## How it writes

- **Who.** The speaker of a sentence is the turn that shares most of its time. A name given in `speakers` stays. The ids `voice-1`, `voice-2`... become "Person A", "Person B"... in the order they first speak. A sentence with no turn is said by "Someone".
- **The verb.** A sentence that ends in `?` is *asked*. One right after another person's question is *answered*. Anything else is *said*. A `loud` voice makes *said* into *shouted* and the others *asked loudly* or *answered loudly*. A `low` voice gives *whispered*, or *asked quietly* and *answered quietly*.
- **The voice.** The emotion of the tone that shares most time with the sentence: "in an angry voice", "in a sad voice"... Neutral and calm are not written, and neither is anything under `minConfidence`.
- **The face.** A speaker's face is the face of `face-emotion` in view for at least half the time they talk. When two faces are in view about as long, there is no face, because the narrator does not guess. Then the expression of that face during the sentence: "looking angry"... Neutral is not written.
- **Movements.** The `movement` plugin does not know whose body moved belongs to which voice, so a movement is always "a person": "At the same time, a person moves an arm fast."
- **In view.** Up to three phrases or classes that share time with the sentence: "On screen: a person holding trousers." The words are the plugin's own: write the phrases of `visual-phrases` the way you want them read.

## What to expect

- **Timing decides everything.** A person who talks off screen while another face is in view can be given that face. A sentence cut across two speakers goes to the one who said most of it.
- **English only.** The templates are English, whatever the language of the sentences.
- **Tested** (2026-11-10) on unit examples and on a whole chain over a synthetic conversation of three Piper voices: `speech-to-text`, then `speakers`, then `voice-tone` and the narrator. Every line went to the right person, and the line made 10 dB louder came out *shouted*. The emotions of the synthetic voices are not reliable, so the voice phrases of that test say little.

## Try it

[`examples/narrate-from-parts.loom`](examples/narrate-from-parts.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run narrate-from-parts.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugins are not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "narrate-from-parts",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Speech": {
      "type": "speech-to-text.transcribe",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "model": "base.en", "language": "en" }
    },
    "Who": { "type": "speakers.find", "runAfter": {"Open": ["Succeeded"]}, "inputs": {"media": "@body('Open')"} },
    "Tell": {
      "type": "narrator.narrate",
      "runAfter": { "Speech": ["Succeeded"], "Who": ["Succeeded"] },
      "inputs": { "sentences": "@body('Speech').sentences", "turns": "@body('Who').turns" }
    }
  },
  "outputs": { "narration": {"value": "@body('Tell').text"}, "lines": {"value": "@body('Tell').lines"} }
}
```

<!-- example:end -->

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Runs on | windows-x86_64, linux-x86_64, linux-aarch64, macos-aarch64 |
| Memory | about 100 MB |
| Network | none of its own |
| Longest call | 5 minutes |

### `narrator.narrate`

Joins the findings of other plugins by time and writes one line for each sentence (or each turn when there are no sentences), and one for each movement or thing in view while nobody speaks. Give each list as its plugin gives it; every list is optional.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `sentences` | list of objects |  | What was said: the sentences of speech-to-text (startMs, endMs, text). |
| `turns` | list of objects |  | Who spoke when: the turns of speakers (startMs, endMs, label). |
| `tones` | list of objects |  | How it was said: the segments of voice-tone (startMs, endMs, loudness, emotion, emotionConfidence). |
| `expressions` | list of objects |  | How the faces looked: the expressions of face-emotion (startMs, endMs, face, label, confidence). |
| `movements` | list of objects |  | What moved: the movements of movement (startMs, endMs, label). |
| `scenes` | list of objects |  | What was in view: the appearances of visual-phrases (phrase) or coco-objects (class), with startMs and endMs. |
| `minConfidence` | number, 0 to 1 | `0.5` | An emotion of a voice or an expression of a face less sure than this is not written. |
| `answerWithinMs` | whole number, 0 to 60000 | `3000` | How soon after another person's question a line counts as its answer. |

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
| `400` | A param is wrong, or an item of a list lacks startMs, endMs or the field the narrator reads. |

<!-- reference:end -->
