# example-hits

A reference plugin. It pretends to find something in a video, so recipes and hosts can be tried and tested without a model. Copy it to start a plugin of your own: [src/serve](src/serve) is the whole protocol, [src/methods](src/methods) is the work.

## Methods

| Method | Params | Result |
|---|---|---|
| `find` | `durationMs`, `everyMs` (default 1000), `lengthMs` (default 500), `label` (default `hit`) | `{ "hits": [{ "startMs", "endMs", "label" }] }`, one hit every `everyMs`, the last cut at the end of the video |
| `size` | `audio`: a stored file as loomgic passes it (an object with an absolute `file`) | `{ "bytes": <size of the file> }`; a missing parameter is a 400 and a file that is not there a 404 |
| `sleep` | `ms` | waits that long and answers `{ "waitedMs" }`; answers the error `cancelled` as soon as the call is cancelled |
| `pid` | none | `{ "pid" }`, the number of the program's process, so a host can tell copies apart |
| `interpret` | `response`: what a service answered | decides what the answer means, as a plugin must: `"error": true` is a failure even with `"status": 200` (code: the service's own name for it, or `SERVICE_ERROR`), a status of 400 or more is one whose code is that status (the host knows 429 and 503 can be retried and 400 cannot), `null` is a 502, anything else is the result. The failure carries the answer as `details` |
| `fail` | none | always an error, with the name `ALWAYS_FAILS` |
| `crash` | none | the program exits without answering |
| `hang` | none | never answers, and ignores a cancel |

`crash`, `hang` and `fail` exist so a host can test how it copes with a plugin that misbehaves. Every call runs on its own thread, so the plugin takes as many calls at once as the host sends: its `plugin.json` can declare a `concurrency` above 1.

## The manifest

[plugin.json](plugin.json) describes every action with input and output schemas and the failures it reports (`actions`): copy the shape for your own. The tests of loomgic check that what this program really gives fits what the manifest says.

## Build and use

```sh
smith build -p example-hits
loomgic run recipes/ --out out/result.json --plugins apps
```

`plugin.json` starts the release build in `dist/cargo/release`, relative to this folder. This plugin needs nothing installed beyond the binary.

## Try it

This plugin finds nothing real. It is there to test loomgic and to copy from.

[`examples/find-hits.loom`](examples/find-hits.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run find-hits.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "find-hits",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Hits": {
      "type": "example-hits.find",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "durationMs": "@body('Open').durationMs", "everyMs": 10000, "lengthMs": 1000, "label": "hit" }
    }
  },
  "outputs": { "hits": {"value": "@body('Hits').hits"} }
}
```

<!-- example:end -->

Run on a 74-second narrated video:

```json
{
  "hits": [{"endMs": 1000, "label": "hit", "startMs": 0}, {"endMs": 11000, "label": "hit", "startMs": 10000}]
}
```

(Long lists are cut to two items here.)

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Network | none of its own |
| Longest call | 1 minutes |

### `example-hits.find`

Pretends to find something every everyMs, lasting lengthMs, in a video of durationMs.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `durationMs` | whole number | **required** | Length of the video in milliseconds. |
| `everyMs` | whole number, 1 or more |  | A hit every this many milliseconds. |
| `lengthMs` | whole number |  | How long a hit lasts. |
| `label` | text |  | The label of every hit. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `hits` | list of objects | Hits |
| `hits[].startMs` | whole number | Start |
| `hits[].endMs` | whole number | End |
| `hits[].label` | text | Label of each hit |

### `example-hits.size`

The size in bytes of a stored file.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `audio` | object | **required** | Sound |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `bytes` | whole number | Size in bytes |

**Failures**

| Code | When |
|---|---|
| `400` | audio has no file. |
| `404` | The file is not there. |

### `example-hits.sleep`

Waits, and ends with the error cancelled when the call is cancelled.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `ms` | whole number | **required** | Time to wait |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `waitedMs` | whole number | Time waited |

### `example-hits.pid`

The number of the program's process, so a host can tell copies apart.

**Output**

| Name | Gives | What it is |
|---|---|---|
| `pid` | whole number | Process number |

### `example-hits.interpret`

Decides what a wrapped service's answer means: a failure (with a code) or the result.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `response` | any value | **required** | What the service answered. |

**Failures**

| Code | When |
|---|---|
| `SERVICE_ERROR` | The answer is flagged error although its status is below 400. |
| `429` | The service answered 429 (can be tried again). |
| `502` | The service answered nothing. |

### `example-hits.fail`

Always fails, for testing how a host copes.

**Failures**

| Code | When |
|---|---|
| `ALWAYS_FAILS` | Always. |

### `example-hits.crash`

Ends the program without answering, for testing how a host copes.

### `example-hits.hang`

Never answers and ignores a cancel, for testing how a host copes.

<!-- reference:end -->
