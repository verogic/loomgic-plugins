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
