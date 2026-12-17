# motion-capture

Turns a person in an ordinary video into a **3D animation**. One camera is enough, and two to four still cameras that film at the same time are more exact. It gives a skeleton as a GLB and a BVH file, or animates a rigged model of your own. A loomgic plugin written in Rust: one program, nothing to install. The models are downloaded once, the first time.

It reads **bodies, never faces or names**. Only the person seen longest is animated; `person` is a number for this run, never an identity.

## How it works

1. **Keypoints.** A detector (YOLOX) finds the people in each picture, and a pose network (RTMPose) reads each one. `detail` sets how much: `body` (17 points), `body-feet` (26 points: the heels and the toes too) or `whole-body` (the feet, and 21 points of each hand from the MediaPipe hand model, read in a square turned along the forearm). loomgic gives up to thirty pictures a second (every picture of an ordinary video), so a fast move is not lost between two pictures. Each person is read twice, in the picture and in its mirror, and the two readings are averaged: this takes twice as long and steadies the points the network is unsure of.
2. **Tracks.** Each person is followed from picture to picture. A point missing for up to a second is drawn between the pictures around it, and every point is smoothed with a One Euro filter, run forwards and then backwards so that a fast move does not lag or land short.
3. **Depth.** There is no 3D network: the common ones are trained on data for non-commercial use only. The depth of each joint comes from the lengths of the bones. The bones are sized from `height`. A pose model's keypoints are not where anatomy tables put the joints (its neck sits higher, its knees and ankles closer together), so the torso and the legs are measured from the video, in the pictures where the person stands upright: the spine, the hip line, the shoulder line and the legs against the standing height. The other bones keep standard body proportions. The picture is taken as a far, flat (scaled orthographic) camera. A bone that looks short points towards or away from the camera. The way it points is chosen over the whole video (Viterbi), so that the knees bend forwards, the hips and the shoulders do not twist apart, the toes point forwards and the motion stays smooth. A depth map of every second picture (Depth Anything V2 Small, `depthMap`, on by default) says which end of each arm, head and foot bone is nearer to the camera, and a depth that contradicts it costs more, the more so the clearer the map is. The torso and the legs do not use it: the floor and the balance decide them better. Each arm is chosen as one piece, the upper arm with the forearm: an elbow or a wrist over the torso in the picture stays in front of it or behind it, and a choice that takes an arm bone through the body costs more than any other. The two legs are chosen together, and a choice that puts the centre of mass beyond the feet costs more. A phone that points down shows a foot further away higher in the picture: the slope of the floor comes from the two feet of wide stances, the legs are chosen against that floor, and the body is levelled with it. Of two depths the picture allows, a leg bone that stays nearer to the plane facing the camera costs a little less, so the legs of a person standing still do not open like scissors in depth. The scale of each picture comes from the second largest of the bones' pixels per metre, so that one bone whose keypoints sit a little close does not tip every other bone. A depth that would bend a joint past its range costs more too: a knee past 160°, an elbow past 150°, a thigh across the other leg by more than 30°, or the head more than 60° from the spine.
4. **Rotations.** The 3D points turn the joints of a Mixamo-style skeleton (22 joints, 62 with the fingers). The secondary direction of each bone comes from the body: the knee bends in the plane of the leg, the elbow in the plane of the arm, the head faces the nose. A hand read pointing more than 100° away from its forearm is left out (the hand model read something else), a hand missed for up to 0.4 s is drawn between the pictures around it, and the hand landmarks are smoothed the same way. Before that, an arm that goes into the torso, or a leg into the other leg, is moved in front of it or behind it, along the depth only, so the pose still matches the picture. Then each joint's turn against its parent is kept within the body's range of motion (clinical tables, a little wider): the knees and the elbows are hinges that bend one way only, and no joint twists too far.
5. **Floor.** The lowest foot is put on the floor, and the hips move so that the foot that carries the weight stays still. Both come from the feet of the animated skeleton itself, whose bones keep table lengths, so its feet never go into the floor. Your own model has other proportions: in each picture its body is raised or lowered until its lowest foot node is as high as in its rest pose.
6. **Files.** `animation` is a GLB with a simple body of boxes and one animation. `bvh` is the same motion for animation tools (centimetres, Y up, ZXY rotations). With `model3d`, `model` is your model with the motion as its animation.

## Several cameras

Give the same moments filmed by other still cameras as `camera2`, `camera3` and `camera4` (each decoded like `media`). The first camera (`media`) sets the frame, the pictures and the time of the result. Each keypoint that two cameras or more see is placed where their views agree, so its depth is measured instead of chosen. A keypoint that only one camera sees keeps the direction the lift from the first camera gave it.

1. **Time.** Each clip is read like the first one. The clips can start at different moments: the speed at which the arm and leg bones turn (from the lift of each clip, with the depth folded to the near side so that a wrong choice of depth does not matter) is the same in every view, and the best few offsets for it are tried. A person seen from the front in one clip and from the back in the other can match badly, so the offsets are also scanned every 200 ms with a rough placing of the camera, and the best three where the views agree are tried as well. At each offset tried, the two cameras are placed fully, and the offset where they agree best in 3D is kept. Once the cameras are placed, the offset is made finer (to 8 ms) where the views agree best. `offsetsMs` gives the offsets when they are known.
2. **Cameras.** No chart is filmed: the person is the chart. The lift of each clip alone gives the torso in metres in the frame of its camera, and the turn that carries one torso onto the other, over the moments where both lifts agree (random trials), is the first guess of where each camera stands. Then the cameras (where they stand, which way they point, the focal length) and the points are moved together to where the views miss least, a bundle adjustment (Levenberg-Marquardt, the points solved out by the Schur complement). Views that miss by much count less, and a view that swapped the left and right keypoints is read swapped back. The size of the world is set last, from the long bones of the limbs and `height`. A camera whose focal length no lens has (under 0.2 or over 4 times the larger side of its pictures) means the person could not decide the placing, and the call fails with a 422.
3. **Points.** In each picture each keypoint is placed from the views that see it (the direct linear method, then the least miss in pixels). A view that misses by more than 8 cm is left out when two others remain, and two views that disagree place nothing. Each left and right pair is read as it is or swapped in each view, whichever the views agree on best.

`cameras` gives each camera as found (its offset, how well it agrees with the first camera, the share of pictures it saw the person in, its focal length and where it stands), and `placedFromViews` the share of the keypoints that several cameras placed. On made-up cameras with keypoints a pixel off, the cameras are found within 0.02° and the body within 6 mm (the median, from the middle of the hips). On a real four-camera recording of one person who walks along a corridor (12 s, 480 pictures wide), the clips were lined up within 32 ms of the truth from the views alone, and 97% of the keypoints were placed from two views or more.

The cameras must stay still. Stand them well apart (60 to 90° around the person is best), each seeing the whole body, and film a few seconds in which both see the person. The person must move: a person who sits still at a desk does not show the cameras where they stand. With several people in view, each camera follows the first person it finds, which may not be the same person; give clips with one person. A person who walks straight on at an even pace looks much the same a moment later from a camera a little further along, so give `offsetsMs` when the clips line up badly. Each camera adds the time of one more clip.

## Animating your model

Give a rigged `.glb` (glTF 2.0 with its buffer inside) as `model3d`. The bones are found in this order:

| How | When |
|---|---|
| `boneMapping` | you give our joint names to your node names: `{ "Hips": "pelvis", "LeftArm": "upperarm_l" }` |
| VRM | the model has a VRM 1.0 (`VRMC_vrm`) or 0.x (`VRM`) humanoid |
| Names | the nodes have the Mixamo names, with any prefix (`mixamorig:Hips`, `mixamorig_LeftArm`) |

The model may stand in a T-pose or an A-pose and face any way about the vertical. Each matched bone is turned so that it points where ours points, and its rest twist is kept. A bone that is not matched keeps its rest turn. The hips move as ours do, scaled by the height of the model's hips. `matched`, `driven` and `missing` say how it went.

## Clearer where needed

`needsDetail` gives the stretches where the person was small, the keypoints were unsure, or (with `whole-body`) a hand was missed. The [motion-capture-clearer](../motion-capture-clearer) flow cuts that stretch out, makes it larger with [video-upscale](../video-upscale), and runs `capture` again with the clearer copy as `enhanced` (from `enhancedFromMs`). The keypoints read in the copy are brought back to the size of the video.

## Limits

- **A camera that pans or zooms** is not taken out. With several cameras, every camera must stay still. The body moves right, but its path over the floor follows the camera.
- **Depth can flip** for a bone that points straight at the camera, where its length says little (unless another camera sees it). The rules, the joint ranges and the smoothing catch most of these, not all. A joint brought back within its range can move a little away from the picture.
- **A joint hidden for long** (behind the body) is held where it was last seen.
- **Fingers** need the hands large in the picture. Far away, use the clearer flow or `body-feet`.
- **One person** is animated: the one seen longest.
- No face, no expressions, no texture or mesh of the person.

## Licences

| Model | Licence |
|---|---|
| YOLOX and RTMPose (OpenMMLab) | Apache-2.0 |
| RTMPose with the feet (Body7, 26 Halpe keypoints) | Apache-2.0 for the model. **Open question:** the Halpe-FullBody annotations, one of the seven sets it was trained on, state no licence. Settle this before the plugin is distributed. |
| MediaPipe hand landmarks (Google), ONNX conversion by the OpenCV model zoo | Apache-2.0 |
| Depth Anything V2 Small, ONNX conversion by onnx-community (about 100 MB, downloaded once with `depthMap`) | Apache-2.0 (the Base and Large sizes are for non-commercial use only and are not used) |

The 133-point whole-body models (RTMW, DWPose) are not used: COCO-WholeBody, which they are trained on, is for non-commercial use only. See [docs/licences.md](../../docs/licences.md).
