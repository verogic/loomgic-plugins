# motion-capture-clearer

Captures the motion of a person in two passes. A loomgic **plugin made of a flow**: it has no program of its own. Its [flow](flow.loom) runs:

1. `media.open` on the video.
2. [motion-capture](../motion-capture) `capture`: the first pass. Its `needsDetail` says where the person was small, the keypoints were unsure, or a hand was missed.
3. When `needsDetail.any` is true: `media.range` on the span `needsDetail.fromMs` to `toMs`, [video-upscale](../video-upscale) `upscale` on that stretch (`scale`, 4 by default), and `capture` again with the larger copy as `enhanced`, from `enhancedFromMs`.
4. The files of the second pass when it ran, else those of the first.

loomgic flows go one way, so the loop "the modeller asks the enhancer for a clearer copy" is written as two passes.

It needs a loomgic core that runs plugins made of flows (verogic/loomgic#107), and motion-capture and video-upscale installed, at the version in `requires` of [plugin.json](plugin.json) or later.

## Limits

- One span is made clearer: from the first unclear stretch to the last. Many stretches far apart make a long span to enlarge.
- video-upscale is slow on the processor; a graphics card helps.

## Try it

[`examples/capture-clearer.loom`](examples/capture-clearer.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run capture-clearer.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugins are not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "capture-clearer",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Capture": {
      "type": "motion-capture-clearer.capture",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@triggerBody().path", "detail": "body-feet", "height": 1.7, "scale": 4 }
    }
  },
  "outputs": {
    "animation": { "value": "@body('Capture').animation" },
    "enhanced": { "value": "@body('Capture').enhanced" }
  }
}
```

<!-- example:end -->

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.1.0 |
| Needs the plugins | [motion-capture](../motion-capture) 0.1.0, [video-upscale](../video-upscale) 0.1.0 |
| Network | none of its own |

### `motion-capture-clearer.capture`

Captures the motion of the main person in two passes. The first pass says where the person was hard to read (small, unsure, or a hand missed). That stretch is cut out, made larger with video-upscale, and the second pass reads it from the clearer copy. Without an unclear stretch, the first pass is the result.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | text | **required** | The video file of the person. |
| `detail` | `body`, `body-feet`, `whole-body` | `body-feet` | body: 17 keypoints (head, arms, legs); the feet stay flat. body-feet: 26 keypoints with the heels and the toes, so the feet turn. whole-body: the body, the feet and 21 points of each hand, so the fingers move (slower; the hands need the person close to the camera or a clearer copy). |
| `model3d` | object, or null |  | A rigged model as a .glb file (glTF 2.0 with everything inside). Its bones are found by their Mixamo names (any prefix), by a VRM humanoid, or by boneMapping. It may stand in a T-pose or an A-pose and face any way. Leave it out for a simple body. |
| `height` | number, 0.5 to 2.5 | `1.7` | In metres. The bones are sized from it, and the depth of each joint is worked out from their lengths, so a closer guess gives a better animation. |
| `quality` | `small`, `medium` | `medium` | medium: the most exact keypoints (about 145 MB to download). small: about three times faster and a little less exact (about 40 MB). |
| `boneMapping` | object, or null |  | Our joint names to the model's node names, when the names do not say: {"Hips": "pelvis", "LeftArm": "upperarm_l"}. Our names are the Mixamo ones (Hips, Spine, Chest, Neck, Head, LeftShoulder, LeftArm, LeftForeArm, LeftHand, LeftUpLeg, LeftLeg, LeftFoot, LeftToeBase, LeftHandIndex1 and so on). |
| `scale` | `2`, `4` | `4` | How much video-upscale enlarges the unclear stretch before the second pass. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `animation` | stored file | The motion on a simple body of boxes, as a GLB with one animation: opens in any glTF viewer or 3D tool. |
| `bvh` | stored file | The same motion as a BVH file (centimetres, Y up), for Blender, MotionBuilder and other animation tools. |
| `model` | stored file | The given model with the motion as its animation (its own animations replaced). Only when model3d was given. |
| `enhanced` | true or false | True when a stretch was unclear, made larger with video-upscale and read again. |
| `needsDetail` | object | Where the person was small, unsure or (whole-body) a hand was missed: any, ranges [{fromMs, toMs}], and the span fromMs to toMs that holds them all. Give that stretch, made clearer, back as enhanced. |
| `needsDetail.any` | true or false | Any |
| `needsDetail.ranges` | list of objects | Stretches |
| `needsDetail.fromMs` | whole number, or null | From |
| `needsDetail.toMs` | whole number, or null | To |

**Failures**

| Code | When |
|---|---|
| `400` | An input is wrong. A failure of a step inside the flow fails the step that called the plugin, with the name of the inner step and its error. |

<!-- reference:end -->
