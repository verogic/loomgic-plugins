# sound-events

Finds the sounds a video has, from the 521 classes of [AudioSet](https://research.google.com/audioset/) (speech, music, cat, meow, dog, bark, siren, door...), with a small neural tagger and **no language model**. A loomgic plugin written in Rust: one program, nothing to install. loomgic decodes the sound (16 kHz, one channel) and the plugin only listens to it.

It is the fast, narrow kind of sound plugin, the counterpart of [coco-objects](../coco-objects) for pictures: cheap on a CPU, good on what it knows, and it knows only the 521 classes. Measured with ONNX Runtime on a laptop CPU, 8 seconds of sound take 11 ms and 70 seconds 65 ms, so an hour of video is a few seconds of listening.

## `find`

Every input, with its type, its default and what it does, is in the [reference](#reference).

It gives `{ events, frames, durationMs }`. An **event** is

```json
{ "label": "Meow", "startMs": 4567, "endMs": 6007, "confidence": 0.928, "frames": 3,
  "clip": { "blob": "sha256:…", "mime": "audio/wav", "path": "blobs/2471….wav", "bytes": 61484 } }
```

- A sound that goes on is **one** event, from the first frame that heard it to the last. One that stops for longer than `gapMs` and comes back is another.
- `confidence` is the surest the tagger was in any frame of the event; `frames` is in how many it heard it.
- `clip` is a WAV file in the result, like the pictures other plugins hand over (the plugin writes it in its work folder with `workFile` and loomgic stores it).
- The classes overlap: a meow is also *Cat*, *Animal* and *Domestic animals, pets*, and gives an event for each. Name only the ones you want.

```json
{ "Hear": { "type": "sound-events.find", "runAfter": { "Open": ["Succeeded"] },
            "inputs": { "media": "@body('Open')", "labels": ["Meow", "Cat"] } } }
```

## What to know

- **About half a second.** The tagger scores a frame of about a second every half second, and a sound is heard in every frame it touches. Each frame is taken as the half second round its middle, so an event starts and ends within about half a second of the sound. On a meow that really lasts from 5.0 to 6.15 s it gave 4.6 to 6.0 s.
- **521 classes** and no more. It tells a meow from a bark, not one cat from another, nor what is said (that is a speech plugin).
- **A pure tone is not silence to it**: a steady 440 Hz sine was tagged *Alarm*, *Telephone*, *Dial tone* and *Busy signal* for its four seconds. A tagger gives its best guess among the classes it has.
- **The first call downloads the model** (16 MB) and keeps it in `~/.loomgic/models/sound-events` (or in the folder `LOOMGIC_MODELS` names), after checking its size and sha256. Without a network and without the file, the call fails with a 503 and can be tried again. The plugin declares the network hosts it uses in `permissions`.
- Whole videos only: it does not declare windows, because a sound that goes on across two windows would be reported twice. A long sound is scored five minutes at a time, so its memory does not grow with the video.

## How it works

The model is [YAMNet](https://github.com/tensorflow/models/tree/master/research/audioset/yamnet), Google's tagger (MobileNet v1 on a log-mel spectrogram, 3.7 million parameters), as an ONNX file converted by someone else from the original and run by [ONNX Runtime](https://onnxruntime.ai) (linked into the program). It takes the raw waveform; the spectrogram is computed inside the model. For each frame it scores the 521 classes from 0 to 1, independently, so several can be heard at once. Then the frames are joined into events for each class.

## Graphics card

`device` (`cpu` by default, `auto` or `gpu`) says where the tagger runs; `auto` takes the card the host grants. Measured on an RX 7900 XT, the card was no faster than the processor (about 0.9 s for 219 s of sound on both), and the events are the same, so the default is `cpu`. The result's `device` says what ran.

## Licences

The plugin is MIT, like this repository. What it uses: YAMNet is Apache-2.0 (the ONNX conversion says the same); ONNX Runtime is MIT; the Rust crates are listed in [docs/licences.md](../../docs/licences.md). The model is **not packaged**: it is downloaded.

## Build

```sh
smith build -p sound-events          # or: cargo build --release -p loomgicplugins-sound-events
```

## Try it

[`examples/hear-sounds.loom`](examples/hear-sounds.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run hear-sounds.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "hear-sounds",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Hear": {
      "type": "sound-events.find",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": {
        "media": "@body('Open')",
        "labels": ["Speech", "Music", "Typing", "Clicking"],
        "minConfidence": 0.4
      }
    }
  },
  "outputs": { "events": {"value": "@body('Hear').events"} }
}
```

<!-- example:end -->

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Runs on | windows-x86_64, linux-x86_64, linux-aarch64, macos-aarch64 |
| Memory | about 600 MB |
| Network | only to download its models, from huggingface.co, us.aws.cdn.hf.co |
| Longest call | 30 minutes |

### `sound-events.find`

Finds the sounds a video has, from the 521 classes of AudioSet (speech, music, cat, meow, dog, bark, siren, door...), with a small neural tagger and no language model. Each time a sound is heard it gives one event with its start and end and a clip of it; a sound that goes on is one event.

loomgic decodes for it: `media`: sound at 16000 Hz, one channel.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video or sound: a stored file or a video as media.open gives it, or a path in text. loomgic decodes its sound to 16 kHz, one channel. |
| `labels` | list of names, from 521 |  | What to listen for. Leave it out to listen for every class (speech and music are everywhere, so a flow usually names some). |
| `minConfidence` | number, 0.05 to 1 | `0.5` | How sure the tagger must be of a sound. |
| `gapMs` | whole number, 0 to 600000 | `1000` | How long a sound can stop before it counts as gone; if it comes back that is another event. |
| `minFrames` | whole number, 1 to 100 | `1` | In how few frames (about half a second apart) a sound is still reported. |
| `clips` | true or false | `true` | Give a clip of each event. |
| `clipPadMs` | whole number, 0 to 5000 | `250` | How much sound before and after an event goes in its clip. |
| `maxClipMs` | whole number, 1000 to 60000 | `10000` | The longest a clip can be; a longer event is cut short from its start. |
| `device` | `auto`, `cpu`, `gpu` | `cpu` | Where the tagger runs: cpu (the default) or gpu / auto, which use the graphics card (on Windows, any DirectX 12 card). The card was no faster here (this model is small and the sound is scored in chunks), so the processor is the default; the scores are the same on both. A card that cannot be used falls back to the processor; the result says what ran. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `events` | list of objects | In the order they start. |
| `events[].label` | one of 521 names | Kind of sound |
| `events[].startMs` | whole number | When the sound starts, in the time of the video (to about half a second: a frame of the tagger is a second long and a sound is heard in every frame it touches). |
| `events[].endMs` | whole number | When it ends. |
| `events[].confidence` | number, 0 to 1 | The surest the tagger was of it in any frame of the event. |
| `events[].frames` | whole number, 1 or more | In how many frames it was heard. |
| `events[].clip` | stored file | The sound of the event: a stored WAV. Left out when clips is false. |
| `frames` | whole number | How many frames of sound were scored. |
| `durationMs` | whole number | Length of the event |
| `device` | object, or null | What the tagger really ran on: device (cpu or directml:N), name (the graphics card, if one was used) and fallback (why the graphics card was not used, if it was asked for or could have been). Null when there was no sound to score. |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, or media is missing or not sound loomgic decoded for the plugin. |
| `404` | A file is not there. |
| `422` | The video has no sound, a file cannot be read, or the model cannot be loaded. |
| `503` | The model could not be downloaded (it is fetched once, on first use). Trying again may work. |
| `CANCELLED` | The call was cancelled. |

### Every sound it can find

The 521 classes of AudioSet, as `labels` takes them, with the capitals as written here. They overlap: a meow is also `Cat`, `Animal` and `Domestic animals, pets`.

| Group | Names |
|---|---|
| Speech and voices | `Speech`, `Child speech, kid speaking`, `Conversation`, `Narration, monologue`, `Babbling`, `Speech synthesizer`, `Shout`, `Bellow`, `Whoop`, `Yell`, `Children shouting`, `Screaming`, `Whispering` |
| Laughing, crying and other voice sounds | `Laughter`, `Baby laughter`, `Giggle`, `Snicker`, `Belly laugh`, `Chuckle, chortle`, `Crying, sobbing`, `Baby cry, infant cry`, `Whimper`, `Wail, moan`, `Sigh` |
| Singing | `Singing`, `Choir`, `Yodeling`, `Chant`, `Mantra`, `Child singing`, `Synthetic singing`, `Rapping`, `Humming` |
| Breath and body | `Groan`, `Grunt`, `Whistling`, `Breathing`, `Wheeze`, `Snoring`, `Gasp`, `Pant`, `Snort`, `Cough`, `Throat clearing`, `Sneeze`, `Sniff` |
| Movement and hands | `Run`, `Shuffle`, `Walk, footsteps`, `Chewing, mastication`, `Biting`, `Gargling`, `Stomach rumble`, `Burping, eructation`, `Hiccup`, `Fart`, `Hands`, `Finger snapping`, `Clapping`, `Heart sounds, heartbeat`, `Heart murmur` |
| Groups of people | `Cheering`, `Applause`, `Chatter`, `Crowd`, `Hubbub, speech noise, speech babble`, `Children playing` |
| Pets | `Animal`, `Domestic animals, pets`, `Dog`, `Bark`, `Yip`, `Howl`, `Bow-wow`, `Growling`, `Whimper (dog)`, `Cat`, `Purr`, `Meow`, `Hiss`, `Caterwaul` |
| Farm animals | `Livestock, farm animals, working animals`, `Horse`, `Clip-clop`, `Neigh, whinny`, `Cattle, bovinae`, `Moo`, `Cowbell`, `Pig`, `Oink`, `Goat`, `Bleat`, `Sheep`, `Fowl`, `Chicken, rooster`, `Cluck`, `Crowing, cock-a-doodle-doo`, `Turkey`, `Gobble`, `Duck`, `Quack`, `Goose`, `Honk` |
| Wild animals, birds and insects | `Wild animals`, `Roaring cats (lions, tigers)`, `Roar`, `Bird`, `Bird vocalization, bird call, bird song`, `Chirp, tweet`, `Squawk`, `Pigeon, dove`, `Coo`, `Crow`, `Caw`, `Owl`, `Hoot`, `Bird flight, flapping wings`, `Canidae, dogs, wolves`, `Rodents, rats, mice`, `Mouse`, `Patter`, `Insect`, `Cricket`, `Mosquito`, `Fly, housefly`, `Buzz`, `Bee, wasp, etc.`, `Frog`, `Croak`, `Snake`, `Rattle`, `Whale vocalization` |
| Music and strings | `Music`, `Musical instrument`, `Plucked string instrument`, `Guitar`, `Electric guitar`, `Bass guitar`, `Acoustic guitar`, `Steel guitar, slide guitar`, `Tapping (guitar technique)`, `Strum`, `Banjo`, `Sitar`, `Mandolin`, `Zither`, `Ukulele` |
| Keyboards | `Keyboard (musical)`, `Piano`, `Electric piano`, `Organ`, `Electronic organ`, `Hammond organ`, `Synthesizer`, `Sampler`, `Harpsichord` |
| Drums and percussion | `Percussion`, `Drum kit`, `Drum machine`, `Drum`, `Snare drum`, `Rimshot`, `Drum roll`, `Bass drum`, `Timpani`, `Tabla`, `Cymbal`, `Hi-hat`, `Wood block`, `Tambourine`, `Rattle (instrument)`, `Maraca`, `Gong`, `Tubular bells`, `Mallet percussion`, `Marimba, xylophone`, `Glockenspiel`, `Vibraphone`, `Steelpan` |
| Orchestra, brass and wind | `Orchestra`, `Brass instrument`, `French horn`, `Trumpet`, `Trombone`, `Bowed string instrument`, `String section`, `Violin, fiddle`, `Pizzicato`, `Cello`, `Double bass`, `Wind instrument, woodwind instrument`, `Flute`, `Saxophone`, `Clarinet`, `Harp` |
| Bells and other instruments | `Bell`, `Church bell`, `Jingle bell`, `Bicycle bell`, `Tuning fork`, `Chime`, `Wind chime`, `Change ringing (campanology)`, `Harmonica`, `Accordion`, `Bagpipes`, `Didgeridoo`, `Shofar`, `Theremin`, `Singing bowl`, `Scratching (performance technique)` |
| Kinds of music | `Pop music`, `Hip hop music`, `Beatboxing`, `Rock music`, `Heavy metal`, `Punk rock`, `Grunge`, `Progressive rock`, `Rock and roll`, `Psychedelic rock`, `Rhythm and blues`, `Soul music`, `Reggae`, `Country`, `Swing music`, `Bluegrass`, `Funk`, `Folk music`, `Middle Eastern music`, `Jazz`, `Disco`, `Classical music`, `Opera`, `Electronic music`, `House music`, `Techno`, `Dubstep`, `Drum and bass`, `Electronica`, `Electronic dance music`, `Ambient music`, `Trance music`, `Music of Latin America`, `Salsa music`, `Flamenco`, `Blues`, `Music for children`, `New-age music`, `Vocal music`, `A capella`, `Music of Africa`, `Afrobeat`, `Christian music`, `Gospel music`, `Music of Asia`, `Carnatic music`, `Music of Bollywood`, `Ska`, `Traditional music`, `Independent music` |
| Uses and moods of music | `Song`, `Background music`, `Theme music`, `Jingle (music)`, `Soundtrack music`, `Lullaby`, `Video game music`, `Christmas music`, `Dance music`, `Wedding music`, `Happy music`, `Sad music`, `Tender music`, `Exciting music`, `Angry music`, `Scary music` |
| Weather, water and fire | `Wind`, `Rustling leaves`, `Wind noise (microphone)`, `Thunderstorm`, `Thunder`, `Water`, `Rain`, `Raindrop`, `Rain on surface`, `Stream`, `Waterfall`, `Ocean`, `Waves, surf`, `Steam`, `Gurgling`, `Fire`, `Crackle` |
| Road vehicles | `Vehicle`, `Boat, Water vehicle`, `Sailboat, sailing ship`, `Rowboat, canoe, kayak`, `Motorboat, speedboat`, `Ship`, `Motor vehicle (road)`, `Car`, `Vehicle horn, car horn, honking`, `Toot`, `Car alarm`, `Power windows, electric windows`, `Skidding`, `Tire squeal`, `Car passing by`, `Race car, auto racing`, `Truck`, `Air brake`, `Air horn, truck horn`, `Reversing beeps`, `Ice cream truck, ice cream van`, `Bus`, `Emergency vehicle`, `Police car (siren)`, `Ambulance (siren)`, `Fire engine, fire truck (siren)`, `Motorcycle`, `Traffic noise, roadway noise` |
| Trains, aircraft and others | `Rail transport`, `Train`, `Train whistle`, `Train horn`, `Railroad car, train wagon`, `Train wheels squealing`, `Subway, metro, underground`, `Aircraft`, `Aircraft engine`, `Jet engine`, `Propeller, airscrew`, `Helicopter`, `Fixed-wing aircraft, airplane`, `Bicycle`, `Skateboard` |
| Engines | `Engine`, `Light engine (high frequency)`, `Dental drill, dentist's drill`, `Lawn mower`, `Chainsaw`, `Medium engine (mid frequency)`, `Heavy engine (low frequency)`, `Engine knocking`, `Engine starting`, `Idling`, `Accelerating, revving, vroom` |
| Doors and the house | `Door`, `Doorbell`, `Ding-dong`, `Sliding door`, `Slam`, `Knock`, `Tap`, `Squeak`, `Cupboard open or close`, `Drawer open or close`, `Dishes, pots, and pans`, `Cutlery, silverware`, `Chopping (food)`, `Frying (food)`, `Microwave oven`, `Blender`, `Water tap, faucet`, `Sink (filling or washing)`, `Bathtub (filling or washing)`, `Hair dryer`, `Toilet flush`, `Toothbrush`, `Electric toothbrush`, `Vacuum cleaner`, `Zipper (clothing)`, `Keys jangling`, `Coin (dropping)`, `Scissors`, `Electric shaver, electric razor`, `Shuffling cards`, `Typing`, `Typewriter`, `Computer keyboard`, `Writing` |
| Alarms, telephones and signals | `Alarm`, `Telephone`, `Telephone bell ringing`, `Ringtone`, `Telephone dialing, DTMF`, `Dial tone`, `Busy signal`, `Alarm clock`, `Siren`, `Civil defense siren`, `Buzzer`, `Smoke detector, smoke alarm`, `Fire alarm`, `Foghorn`, `Whistle`, `Steam whistle` |
| Machines and tools | `Mechanisms`, `Ratchet, pawl`, `Clock`, `Tick`, `Tick-tock`, `Gears`, `Pulleys`, `Sewing machine`, `Mechanical fan`, `Air conditioning`, `Cash register`, `Printer`, `Camera`, `Single-lens reflex camera`, `Tools`, `Hammer`, `Jackhammer`, `Sawing`, `Filing (rasp)`, `Sanding`, `Power tool`, `Drill` |
| Explosions and gunshots | `Explosion`, `Gunshot, gunfire`, `Machine gun`, `Fusillade`, `Artillery fire`, `Cap gun`, `Fireworks`, `Firecracker`, `Burst, pop`, `Eruption`, `Boom` |
| Wood, glass and liquid | `Wood`, `Chop`, `Splinter`, `Crack`, `Glass`, `Chink, clink`, `Shatter`, `Liquid`, `Splash, splatter`, `Slosh`, `Squish`, `Drip`, `Pour`, `Trickle, dribble`, `Gush`, `Fill (with liquid)`, `Spray`, `Pump (liquid)`, `Stir`, `Boiling` |
| Knocks, hits and other noises | `Sonar`, `Arrow`, `Whoosh, swoosh, swish`, `Thump, thud`, `Thunk`, `Electronic tuner`, `Effects unit`, `Chorus effect`, `Basketball bounce`, `Bang`, `Slap, smack`, `Whack, thwack`, `Smash, crash`, `Breaking`, `Bouncing`, `Whip`, `Flap`, `Scratch`, `Scrape`, `Rub`, `Roll`, `Crushing`, `Crumpling, crinkling`, `Tearing`, `Beep, bleep`, `Ping`, `Ding`, `Clang`, `Squeal`, `Creak`, `Rustle`, `Whir`, `Clatter`, `Sizzle`, `Clicking`, `Clickety-clack`, `Rumble`, `Plop`, `Jingle, tinkle`, `Hum`, `Zing`, `Boing`, `Crunch` |
| Silence and tones | `Silence`, `Sine wave`, `Harmonic`, `Chirp tone`, `Sound effect`, `Pulse` |
| Place, noise and recording | `Inside, small room`, `Inside, large room or hall`, `Inside, public space`, `Outside, urban or manmade`, `Outside, rural or natural`, `Reverberation`, `Echo`, `Noise`, `Environmental noise`, `Static`, `Mains hum`, `Distortion`, `Sidetone`, `Cacophony`, `White noise`, `Pink noise`, `Throbbing`, `Vibration`, `Television`, `Radio`, `Field recording` |

<!-- reference:end -->
