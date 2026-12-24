# Capture the motion of a person

Give a video of a person, and get a **3D animation** of their motion: a skeleton as GLB and BVH files, or your own rigged model animated. One ordinary camera is enough.

- **How much of the body**: the body, the body and the feet, or the hands too.
- **Height**: the height of the person. The bones are sized from it, so a close guess gives a better animation.
- **Model to animate**: a rigged `.glb`. Mixamo and VRM models are matched by themselves; for others, give the bone names.

It reads bodies, never faces or names. One camera may turn or be carried: its own motion is read from the background and the floor and taken out of the path. A zoom is not taken out. Where the person is hard to read, **Capture motion, clearer where needed** reads that stretch again from a larger copy.
