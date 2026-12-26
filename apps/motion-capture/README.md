# motion-capture

Turns a person in an ordinary video into a **3D animation**. One camera is enough, and two to four still cameras that film at the same time are more exact. It gives a skeleton as a GLB and a BVH file, or animates a rigged model of your own. A loomgic plugin written in Rust: one program, nothing to install. The models are downloaded once, the first time.

It reads **bodies, never faces or names**. Only the person seen longest is animated; `person` is a number for this run, never an identity.

## How it works

1. **Keypoints.** A detector (YOLOX) finds the people in each picture, and a pose network (RTMPose) reads each one. `detail` sets how much: `body` (17 points), `body-feet` (26 points: the heels and the toes too) or `whole-body` (the feet, and 21 points of each hand from the MediaPipe hand model, read in a square turned along the forearm). loomgic gives up to thirty pictures a second (every picture of an ordinary video), so a fast move is not lost between two pictures. Each person is read six times: the whole body, a closer crop of the upper body, and, once it is known where the arms are, a crop that fits round the arms and the hips, each in the picture and in its mirror. In the last crop the arms are at their largest, which helps where they cross, are blurred or go behind the body. Where the readings agree, they are averaged. Where they drift apart, their mean is a place where no reading saw the point, so one of them is taken: a sure one, which others confirm, which does not jump away from the pictures before and after, and which does not put the left and the right wrist (elbow, knee, ankle) on one spot where another reading tells them apart: where two arms cross, a reading often gives the place of the arm in front to both. The choice is made for the whole video at once, and the same video always gives the same choice. This takes six times as long as one reading. The hands are read after the choice, at the wrist that was chosen, in every second picture. Each hand is read ten times: along the forearm and bent 30° and 60° to each side, each in the picture and in its mirror. Then one read, or none, is taken in each picture, again for the whole video at once: a sure one, of the right hand and not the other, at the wrist, which other reads confirm, and which does not turn the hand over and back between two pictures. Whether the hand is open or a fist is decided apart from that, by all the reads together, the more by a read the surer the model is of it: the read with the best place and turn can have the wrong fingers, and a read too poor to give a shape still tells a fist from a flat hand. On 58 labelled hands of a kung fu video this raised the right answers from 50 to 54. A hand that was not read gets the fingers of the nearest picture in which it was open or closed as it is now, and goes with the forearm.
2. **Tracks.** Each person is followed from picture to picture. A point missing for up to a second is drawn between the pictures around it, and every point is smoothed with a One Euro filter, run forwards and then backwards so that a fast move does not lag. The filter opens within one picture of a fast move, because a strike is over in three or four pictures. On marker data (OpenCap, 80 clips), the four readings and the quicker filter cut the pictures with a joint that jumps from 6.9% to 4.9%, the elbow error from 19.0° to 18.0° and the joint error from 17.9 cm to 17.6 cm.
3. **Depth.** The common 3D pose networks are not used: they are trained on data for non-commercial use only. The depth of each joint comes from the lengths of the bones, and a small network made for this plugin helps to choose its sign (see below). The bones are sized from `height`. A pose model's keypoints are not where anatomy tables put the joints (its neck sits higher, its knees and ankles closer together), so the torso and the legs are measured from the video, in the pictures where the person stands upright: the spine, the hip line, the shoulder line and the legs against the standing height. A picture counts for this only when the legs are not shorter against the spine than a person's are: a phone that is close and looks down shows short legs under a long spine, and lengths from such a picture would tip the torso in every other picture. The arms and the head keep fixed proportions, the ones between the keypoints of the pose model (the upper arm 0.155 of the height, the forearm 0.135): the longer table lengths made a flat arm point at the camera. The picture is taken as a far, flat (scaled orthographic) camera. A bone that looks short points towards or away from the camera. The way it points is chosen over the whole video (Viterbi), so that the knees bend forwards, the hips and the shoulders do not twist apart, the toes point forwards, the spine bends towards the front of the body and not back (a squat, a bow, a landing), and the motion stays smooth. A depth map of every second picture (Depth Anything V2 Small, `depthMap`, on by default) says which end of each arm, head and foot bone is nearer to the camera, and a depth that contradicts it costs more, the more so the clearer the map is. The torso and the legs do not use it: the floor and the balance decide them better. A second, small network (the depth model for keypoints, 3.6 MB) reads the keypoints of the whole track at 30 pictures a second and gives the depth of each keypoint against the middle of the hips. It was trained only on the CMU Graphics Lab Motion Capture Database (free for research and commercial use): each motion was seen by a camera at a random place, and the network learned the depths from the flat keypoints. Its answer never places a joint: a bone of the torso, a leg, an arm, the head or a foot that points against it costs more, the more so the larger the depth difference it gives, and the bone lengths and the picture still decide how deep. The network runs on the processor with fixed weights, so the same video gives the same result. Against marker data (OpenCap, one subject, 80 clips, replayed keypoints), it brought the joint error from 19.0 to 17.9 cm, the knee angle error from 18.0° to 15.6°, the elbow angle error from 25.6° to 19.2° and the slide of a planted foot from 61 to 49 cm/s; the pictures where a joint moved 2 m/s faster than the markers rose from 5.5% to 6.4%. Each arm is chosen as one piece, the upper arm with the forearm: an elbow or a wrist over the torso in the picture stays in front of it or behind it, and a choice that takes an arm bone through the body costs more than any other. The two legs are chosen together, and a choice that puts the centre of mass beyond the feet costs more. So does a choice that puts the foot that is higher in the picture in front of the other one: the camera is above the floor, so of two feet that stand, the farther one is higher. A foot more than 20 to 30 cm higher counts as lifted and tells nothing. Against the same marker data, the order of ankles that cross in the picture is right in 95% of the pictures (38% without this), and that of the knees in 99% (92%). A phone that points down shows a foot further away higher in the picture: the slope of the floor comes from the two feet of wide stances, the legs are chosen against that floor, and the body is levelled with it. Of two depths the picture allows, a leg bone that stays nearer to the plane facing the camera costs a little less, so the legs of a person standing still do not open like scissors in depth. A bone that lies nearly flat in the picture moves far in depth with a pixel of noise, and could change its depth sign there at no cost. So a leg bone pays to change its sign from one picture to the next, and the depth of every limb bone is averaged over a fifth of a second (the square of the depth with its sign, so a true swing through the flat stays). Against marker data (OpenCap, one subject, 80 clips), the pictures where a joint moved 2 m/s faster than the markers fell from 10.9% to 5.5%, and the slide of a planted foot from 72 to 62 cm/s. The scale of each picture comes from the second largest of the bones' pixels per metre, so that one bone whose keypoints sit a little close does not tip every other bone. A depth that would bend a joint past its range costs more too: a knee past 160°, an elbow past 150°, a thigh across the other leg by more than 30°, or the head more than 60° from the spine.
4. **Rotations.** The 3D points turn the joints of a Mixamo-style skeleton (22 joints, 62 with the fingers). The skeleton gets the person's own proportions first: the length of the back, the width of the hips and of the shoulders, the thighs and the shins are the median of what the lifted points show. The arms and the head keep the proportions of the anatomy tables. The secondary direction of each bone comes from the body: the knee bends in the plane of the leg, the elbow in the plane of the arm, the head faces the nose. A limb that is nearly straight does not show its plane, and a little noise would spin it about its own line, with its hand: the plane is the mean over 0.1 s, in which a bent picture counts for more than a straight one, and the body's front decides for a straight limb. A limb bent by more than about 24° uses the plane of its own picture alone, so that a strike does not take the plane of the pictures around it. A hand read pointing more than 100° away from its forearm is left out (the hand model read something else), a hand missed for up to 0.4 s is drawn between the pictures around it, and the hand landmarks are smoothed the same way. The hand model reads a far hand in some pictures only, and sometimes takes the palm for the back of the hand. A read that the reads within 0.5 s do not confirm is left out. Whether a hand is open or a fist is decided from how far the fingertips reach, over the whole video: a hand does not open and close between two pictures. A closed hand gets the bend of a real fist (the hand model bends one only half way), and an open hand keeps the fingers that were read. Two hands that come together and then move together in the picture are joined, and are kept within 12 cm of each other in depth: with one camera each arm gets its depth by itself, and hands that touch came apart. Seen from the side, arms that are only one behind the other are not joined. Between two reads the hand and the fingers keep their turn against the forearm, along the shortest arc from one read to the next, and each turn is the mean over 0.2 s: the hand moves with its forearm and does not jump to the forearm's line when it is missed. Before that, an arm that goes into the torso, or a leg into the other leg, is moved in front of it or behind it, along the depth only, so the pose still matches the picture. The torso is an oval column as wide as the chest, turned as the body is; the elbow, the wrist and the middles of the upper arm and of the forearm stay out of it. A limb keeps the side it passed on while it is over the torso in the picture, but an elbow or a wrist that the camera sees and whose depth is clear in front is in front. Then each joint's turn against its parent is kept within the body's range of motion (clinical tables, a little wider): the knees and the elbows are hinges that bend one way only, and no joint twists too far. A wrist, a finger, an ankle and a thigh have a range of their own each way, with 10° more for a flexible person: a wrist bends 80° to the palm and 70° back, but 20° to the thumb and 30° to the little finger, and less of each when it does both; a finger closes, hardly opens past flat, and only its knuckle moves sideways; a thigh goes 25° back. On the phone video, 55 to 62% of the finger joints past the knuckles were bent sideways by more than 12° before, and none is now. A hand that would have to be brought back by more than 30° was read wrong, and that read is left out. The shoulder still has a wide range the same each way, because how far an arm goes back depends on where it is. With one camera, a last fit then brings the joints back onto the picture, because each step before (bones of another length, smoothing) moves them a little, and the moves add up along a limb. It goes down each arm and leg from where the skeleton has the shoulder or the hip, and puts the joint where its bone can reach nearest to the keypoint, with depth free to give more than the place in the picture. An arm goes to the keypoint before the second smoothing, a leg to the smoothed point, so that a foot that stands does not shake. An elbow or a wrist that the network was not sure of (below 0.5) keeps the correction of the clear pictures before and after it. On a phone video of 80 s, the finished shoulders came from 9 cm to 2 cm of their keypoints (median), and the elbows and the hands from 12 cm and 13 cm to 3 cm. On marker data (80 clips), the joint error fell from 17.6 cm to 15.5 cm, the arms from 20.3 cm to 17.1 cm and the elbow from 18.0° to 15.6°. The pictures with a joint that jumps rose from 4.9% to 5.9%. These steps run one after the other, and each can undo a part of the one before: an arm that goes back to its keypoint can go back into the torso. So, with one camera, one fit over the whole video starts from their result and holds everything together (least squares, solved a dozen times): the elbows, the wrists, the knees and the ankles stay near their keypoints across the picture and near their lifted points in depth, the bones keep their lengths, no part of an arm is in the torso or in a leg (an arm that the camera sees over the middle of a leg comes out in front of it), and no joint speeds up without a reason (a real strike or kick is smoothed less). On the same 80 clips the pictures with a jump fell from 5.9% to 2.5%, the elbow error from 15.6° to 14.1° and the slide of a planted foot from 53 to 50 cm/s; the joint error stayed at 15.4 cm and the knee error rose from 16.6° to 17.2°. On 128 clips of four other people, which were not used to set the fit, the jumps fell from 6.4% to 3.3% and the joint error stayed at 15.1 cm. On the phone video of 80 s, the pictures with a part of an arm in the torso fell from 9.1% to 2.3%.
5. **Floor and path.** The lowest foot is put on the floor. With several cameras, the hips move so that the foot that carries the weight stays still. With one camera, the path comes from the picture: where the hips are in it gives the place sideways, and how large the body is gives the distance (a phone's main camera is taken, with a focal length of 0.71 of the longer side of the video). The distance is smoothed below 1 Hz. The camera's own motion is taken out first: the shift of the background (all but the box around the person) is measured in a small grey copy of each picture against a kept picture, and a shift sideways is read as a camera that turns where it stands. The path and the body turn back by as much. A camera that stands still gives no shift at all. A camera that is carried (it leaves a circle of 0.25 m) is followed over the floor instead: it is taken to stay at `cameraHeight` (1.45 m, a phone at the chest) and not to roll, and the floor around and below the person's feet is laid flat. Laid flat, the floor can only turn and shift from one picture to the next. The turn, the shift and the change of tilt that make its brightness agree over every floor pixel are the camera's own motion (a direct fit, coarse then fine, against a kept picture, so that a floor of planks with few marks is enough). A motion that does not explain the pictures better than no motion is not believed, so noise and a person who walks past do not move a camera that stands. The floor gives only how the tilt changes: where it is comes from the row of the person's feet and their size, as one angle for the whole video. The place of the hips in the camera frame is then levelled with the tilt of its picture, turned, and moved with the camera. On a phone video of 80 s whose camera walks about 21 m around the person, the slower foot of the animation slid 0.20 m/s before and slides less with the walk taken out; no marker data with a carried camera was at hand to say how exact the path is. While both ankles stay still in the picture for a second (a squat, a person who stands), the size says little and the hips stay over the feet instead. Where the picture shows the hips more than 4 cm higher than the feet allow (a jump, a step up), the height follows the picture. With a carried camera, "higher" is measured against the second and a half before and after: the tilt of such a camera is never known to the degree, one degree is 6 cm at 3.5 m, and over a minute the error grew until the person floated 30 cm over the floor for seconds. A foot that does not move and is only a little over the floor (up to 12 cm for a person of 1.70 m, less and less up to 20 cm) is put down on it and held on one spot, and the knee bends to match: the depth of each leg is a guess, so one of two standing feet can come out too high. The camera's tilt is taken out with the lean of the person where they stand straight. Against marker data (OpenCap, one subject, 26 clips), the error of the path over the floor fell from 43 cm to 11 cm and the lean from 11° to 6°. Both come from the feet of the animated skeleton itself, so its feet never go into the floor. Your own model has other proportions: its shoulders and hands are where its own bones put them, a few centimetres from the picture, and in each picture its body is raised or lowered until its lowest foot node is as high as in its rest pose. Its feet are turned by their soles, not by the line from the ankle to the toes: that line slopes down (39° on a Mixamo model), and a foot aimed by it stood with the toes up and the heel in the floor.
6. **Natural check.** With one camera, how far a limb is from it is the part that can be wrong. A small network made for this plugin reads the finished movement (the hips, knees, ankles, shoulders, elbows and wrists, with how sure the pose model was of each) and gives the place where each limb of a person who moves like this naturally is. Only the distance from the camera is taken from it. Steps 4 and 5 then run once more on the corrected points, so the joint ranges, the body rules and the picture have the last word. The network runs on the processor, so the same video always gives the same movement. It learned to repair recorded human motion that was damaged on purpose, in the ways this plugin goes wrong. Against marker data (OpenCap), the error of the joints fell from 15.4 cm to 13.4 cm over 80 clips, and from 15.1 cm to 13.4 cm over 128 clips of four other people. The pictures with a sudden jump fell from 2.6% to 0.7% and from 3.3% to 2.0%, and the planted foot slid 33 cm/s instead of 50 cm/s over the 80 clips. Very fast movements get a little slower: in a video of kung fu, the hands kept 90% to 95% of their top speed and the feet 85% to 94%.
7. **Files.** `animation` is a GLB with a simple body of boxes and one animation. `bvh` is the same motion for animation tools (centimetres, Y up, ZXY rotations). With `model3d`, `model` is your model with the motion as its animation.

## Several cameras

Give the same moments filmed by other still cameras as `camera2`, `camera3` and `camera4` (each decoded like `media`). The first camera (`media`) sets the frame, the pictures and the time of the result. Each keypoint that two cameras or more see is placed where their views agree, so its depth is measured instead of chosen. An arm or leg point that any camera sees is held at its bone's length from its parent. A keypoint that no camera places keeps the direction the lift from the first camera gave it.

1. **Time.** Each clip is read like the first one. A clip is lined up with the first clip or with another clip that already is, whichever agrees best, so a camera that shares little with the first one still finds its moment. The clips can start at different moments: the speed at which the arm and leg bones turn (from the lift of each clip, with the depth folded to the near side so that a wrong choice of depth does not matter) is the same in every view, and the best few offsets for it are tried. A person seen from the front in one clip and from the back in the other can match badly, so the offsets are also scanned every 200 ms with a rough placing of the camera, and the best three where the views agree are tried as well. At each offset tried, the two cameras are placed fully, the offset follows the agreement in 3D to where it is best (to 4 ms, as far as it goes, so a scan step does not limit it), and the pair is placed again there while the two agree better. Once all the cameras are placed, the offset is made finer where the views agree best. `offsetsMs` gives the offsets when they are known.
2. **Cameras.** No chart is filmed: the person is the chart. The lift of each clip alone gives the torso in metres in the frame of its camera, and the turn that carries one torso onto the other, over the moments where both lifts agree (random trials), is the first guess of where each camera stands. Then the cameras (where they stand, which way they point, the focal length) and the points are moved together to where the views miss least, a bundle adjustment (Levenberg-Marquardt, the points solved out by the Schur complement). Views that miss by much count less, and a view that swapped the left and right keypoints is read swapped back. The size of the world is set last, from the long bones of the limbs and `height`. A camera whose focal length no lens has (under 0.2 or over 4 times the larger side of its pictures) means the person could not decide the placing, and the call fails with a 422.
3. **Points.** In each picture each keypoint is placed from the views that see it (the direct linear method, then the least miss in pixels). A view that misses by more than 8 cm is left out when two others remain, and two views that disagree place nothing. Each view reads the left and right of a whole part (the face, the arms, the legs) as it is or swapped, whichever the views agree on best, so that a knee is never read as the other side's while its hip is not. Two cameras that stand close together see a point along almost the same line and tell its depth badly, so then each arm and leg point is placed again on the sphere around its parent: its radius is the bone's length (the median over the pictures, the same on both sides), and the point goes where the views fit best on it, from one view or more. The line of sight meets the sphere twice, in front of the parent and behind it; the place kept is the one where the bone points the way the surest view's own lift points it, without a jump from the picture before.

`cameras` gives each camera as found (its offset, how well it agrees with the first camera, the share of pictures it saw the person in, its focal length and where it stands), and `placedFromViews` the share of the keypoints that several cameras placed. On made-up cameras with keypoints a pixel off, the cameras are found within 0.02° and the body within 6 mm (the median, from the middle of the hips). On a real four-camera recording of one person who walks along a corridor (12 s, 480 pictures wide), the clips were lined up within 40 ms of the truth from the views alone (within 80 ms with the keypoints shaken by a pixel), and 97% of the keypoints were placed. Held to their lengths, the thighs and the shins keep 0.42 and 0.40 m in every picture, where the views alone gave anything from 0.16 to 3.7 m, and the knees or the ankles cross in 18 of 280 pictures instead of 67.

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

## Does the figure agree with the picture?

With one camera, the finished figure is turned back into the view of the camera, and every upper arm, forearm, thigh and shin is compared with its keypoints. `pictureCheck` gives `agrees`, the share of them that point within 20° of what the picture shows, and `moments`, the stretches where one does not: `limb` (the joint its bone starts at), `fromMs`, `toMs` and the largest angle in `degrees`. There the rules of the body or the smoothing pulled the limb away from the keypoints, so these are the moments to look at first. A limb that points at the camera is not checked, and neither are the hands. The check compares with the keypoints that were read: it does not find a keypoint that was read at a wrong place.

## Limits

- **A camera that zooms** is not taken out: a zoom reads as a step towards the camera. With one camera, a camera that turns or is carried is taken out. A carried camera needs a floor with some texture in view around the person's feet, is taken to stay at one height (`cameraHeight`) without roll, and its tilt is set once for the video from where the person's feet are. With several cameras, every camera must stay still. A lens much wider or longer than a phone's main camera stretches or shortens the path in depth and the turn.
- **Depth can flip** for a bone that points straight at the camera, where its length says little (unless another camera sees it). The rules, the joint ranges and the smoothing catch most of these, not all. A joint brought back within its range can move a little away from the picture. The last fit brings a joint to its place across the picture, not in depth.
- **An arm that the body hides** is a guess. When only the hand shows beside the head, the network often puts the arm in front of the body.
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
| The depth model for keypoints (3.6 MB, made for this plugin, downloaded once), and the natural-motion model (3.6 MB, the same) | MIT. Both are trained only on the CMU Graphics Lab Motion Capture Database, as converted to BVH by B. Hahne (cgspeed): free for research and commercial use. The data used in this project was obtained from mocap.cs.cmu.edu. The database was created with funding from NSF EIA-0196217. |

The 133-point whole-body models (RTMW, DWPose) are not used: COCO-WholeBody, which they are trained on, is for non-commercial use only. See [docs/licences.md](../../docs/licences.md).

## Try it

[`examples/capture-a-person.loom`](examples/capture-a-person.loom) is a whole flow. Put a video named `video.mp4` next to it, and run it from that folder:

```sh
loomgic run capture-a-person.loom --out out/result.json
```

Add `--plugins <loomgic-plugins>/apps` when the plugin is not installed. The files it makes are in `out/blobs`.

<!-- example:start -->

```json
{
  "name": "capture-a-person",
  "triggers": { "videos": {"type": "Videos", "inputs": {"start": [{"path": "video.mp4"}]}} },
  "actions": {
    "Open": { "type": "media.open", "inputs": {"path": "@triggerBody().path"} },
    "Capture": {
      "type": "motion-capture.capture",
      "runAfter": { "Open": ["Succeeded"] },
      "inputs": { "media": "@body('Open')", "detail": "body-feet", "height": 1.7 }
    }
  },
  "outputs": {
    "animation": { "value": "@body('Capture').animation" },
    "bvh": { "value": "@body('Capture').bvh" },
    "pictureCheck": { "value": "@body('Capture').pictureCheck" }
  }
}
```

<!-- example:end -->

Run on a ten-second video of a computer-made figure that does jumping jacks (motion data from the CMU Graphics Lab, mocap.cs.cmu.edu). `agrees` says that 99.6% of the limbs it could check lie where the picture shows them:

```json
{
  "animation": { "blob": "sha256:ea2cae…", "mime": "model/gltf-binary", "path": "blobs/ea2cae….glb", "bytes": 121176 },
  "bvh": { "blob": "sha256:6020e2…", "mime": "text/plain", "path": "blobs/6020e2….bvh", "bytes": 162879 },
  "pictureCheck": {
    "agrees": 0.996,
    "moments": [
      { "degrees": 38.0, "fromMs": 6200, "limb": "RightArm", "toMs": 6267 },
      { "degrees": 34.0, "fromMs": 8467, "limb": "LeftArm", "toMs": 8533 }
    ]
  }
}
```

(Long lists are cut to two items here.)

<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->

## Reference

| | |
|---|---|
| Version | 0.2.0 |
| Runs on | windows-x86_64, linux-x86_64, linux-aarch64, macos-aarch64 |
| Memory | about 2000 MB |
| Network | only to download its models, from huggingface.co, us.aws.cdn.hf.co, cdn-lfs.hf.co, download.openmmlab.com |
| Longest call | 120 minutes |

### `motion-capture.capture`

Reads the main person in a video (the one seen longest) and gives their motion as a 3D animation. It finds the keypoints of the body in every picture (the feet with body-feet, the fingers with whole-body), fills short gaps and smooths them, lifts them into 3D from the lengths of the bones (a person of the given height, seen by one camera) or, with camera2 to camera4, places each keypoint where two cameras or more see it (the clips are lined up in time from the motion and the cameras placed from the person alone, with no chart to film), turns them into the rotations of a Mixamo-style skeleton, and keeps a planted foot still on the floor. It gives a GLB on a simple body, a BVH, and with model3d your own model animated. needsDetail says where the person was hard to read, so a flow can make that stretch clearer and run it again with enhanced. Limits: with one camera, a camera that turns or is carried is taken out (its walk is read from the floor it shows), a zoom is not (the body is right, the path over the floor is not); a joint hidden for long is held; depth can flip for a bone that points at the camera, unless another camera sees it; the cameras must stay still.

loomgic decodes for it: `media`: colour pictures, 480 pixels wide, one every 33 ms; `enhanced`: colour pictures, 960 pixels wide, one every 33 ms; `camera2`: colour pictures, 480 pixels wide, one every 33 ms; `camera3`: colour pictures, 480 pixels wide, one every 33 ms; `camera4`: colour pictures, 480 pixels wide, one every 33 ms.

**Input**

| Name | Takes | Default | What it is |
|---|---|---|---|
| `media` | file or path | **required** | The video of the person: a video as media.open gives it, or a stored file. loomgic decodes up to thirty colour pictures a second of it (every picture of an ordinary video), 480 pixels wide, so that a fast move is not missed between two pictures. |
| `camera2` | file or path, or null |  | Optional: a video of the same moments from another still camera (camera 2). Each keypoint that two cameras or more see is placed where they agree, so the depth is measured, not guessed. The clips may start at different times: they are lined up from the motion (or give offsetsMs). Stand the cameras well apart (60 to 90 degrees around the person is best), each seeing the whole body. |
| `camera3` | file or path, or null |  | Optional: a video of the same moments from another still camera (camera 3). Each keypoint that two cameras or more see is placed where they agree, so the depth is measured, not guessed. The clips may start at different times: they are lined up from the motion (or give offsetsMs). Stand the cameras well apart (60 to 90 degrees around the person is best), each seeing the whole body. |
| `camera4` | file or path, or null |  | Optional: a video of the same moments from another still camera (camera 4). Each keypoint that two cameras or more see is placed where they agree, so the depth is measured, not guessed. The clips may start at different times: they are lined up from the motion (or give offsetsMs). Stand the cameras well apart (60 to 90 degrees around the person is best), each seeing the whole body. |
| `detail` | `body`, `body-feet`, `whole-body` | `body-feet` | body: 17 keypoints (head, arms, legs); the feet stay flat. body-feet: 26 keypoints with the heels and the toes, so the feet turn. whole-body: the body, the feet and 21 points of each hand, so the fingers move (slower; the hands need the person close to the camera or a clearer copy). |
| `model3d` | object, or null |  | A rigged model as a .glb file (glTF 2.0 with everything inside). Its bones are found by their Mixamo names (any prefix), by a VRM humanoid, or by boneMapping. It may stand in a T-pose or an A-pose and face any way. Leave it out for a simple body. |
| `height` | number, 0.5 to 2.5 | `1.7` | In metres. The bones are sized from it, and the depth of each joint is worked out from their lengths, so a closer guess gives a better animation. |
| `cameraHeight` | number, 0.3 to 3 | `1.45` | In metres over the floor. Used only when one camera is carried while it films: its walk is read from the floor it shows, and this height sets how far a floor pixel is. The default is a phone held at the chest. |
| `depthMap` | true or false | `true` | Read a depth map of every second picture (Depth Anything V2 Small, about 100 MB to download) to tell which way each bone points: towards the camera or away. Slower, and more exact where the body alone cannot say. |
| `quality` | `small`, `medium` | `medium` | medium: the most exact keypoints (about 145 MB to download). small: about three times faster and a little less exact (about 40 MB). |
| `enhanced` | file or path, or null |  | A clearer copy of one stretch of the video (from video-upscale, for example), read in place of the video there. The flow 'capture motion, clearer where needed' fills it from needsDetail. |
| `enhancedFromMs` | whole number, 0 to 86400000 | `0` | Where the clearer copy starts in the video, in milliseconds. |
| `offsetsMs` | list, at most 3, or null |  | Optional, for cameras 2, 3 and 4 in order: the time in that camera's video of the moment at 0 ms in the first video, in milliseconds (negative when that camera started later). A null or a missing entry is found from the motion. |
| `boneMapping` | object, or null |  | Our joint names to the model's node names, when the names do not say: {"Hips": "pelvis", "LeftArm": "upperarm_l"}. Our names are the Mixamo ones (Hips, Spine, Chest, Neck, Head, LeftShoulder, LeftArm, LeftForeArm, LeftHand, LeftUpLeg, LeftLeg, LeftFoot, LeftToeBase, LeftHandIndex1 and so on). |
| `minPersonScore` | number, 0.05 to 1 | `0.5` | A person counts when the detector is at least this sure of them. |
| `maxPeople` | whole number, 1 to 30 | `4` | No more people than this are read in a picture, the surest first. Only the person seen longest is animated. |
| `device` | `auto`, `cpu`, `gpu` | `auto` | Where the networks run: auto takes what loomgic grants (the graphics card when it found a discrete one, else the processor), cpu always uses the processor, gpu uses the best card even if it is the integrated one. A card that cannot be used falls back to the processor; the result says what ran. Not measured on a card. |

**Output**

| Name | Gives | What it is |
|---|---|---|
| `animation` | stored file | The motion on a simple body of boxes, as a GLB with one animation: opens in any glTF viewer or 3D tool. |
| `bvh` | stored file | The same motion as a BVH file (centimetres, Y up), for Blender, MotionBuilder and other animation tools. |
| `model` | stored file | The given model with the motion as its animation (its own animations replaced). Only when model3d was given. |
| `person` | whole number | The number of the person animated, for this run only (never an identity). |
| `people` | whole number | People followed |
| `pictures` | whole number | How many pictures the animation has. |
| `fromMs` | whole number | From |
| `toMs` | whole number | To |
| `pictureCheck` | object | With one camera: how well the arms and legs of the finished figure point as the picture shows them. agrees is the share that does (0 to 1); moments [{limb, fromMs, toMs, degrees}] are the stretches where one does not, to look at first. |
| `pictureCheck.agrees` | number | Share that agrees |
| `pictureCheck.moments` | list of objects | Moments to look at |
| `needsDetail` | object | Where the person was small, unsure or (whole-body) a hand was missed: any, ranges [{fromMs, toMs}], and the span fromMs to toMs that holds them all. Give that stretch, made clearer, back as enhanced. |
| `needsDetail.any` | true or false | Any |
| `needsDetail.ranges` | list of objects | Stretches |
| `needsDetail.fromMs` | whole number, or null | From |
| `needsDetail.toMs` | whole number, or null | To |
| `matched` | `names`, `vrm`, `mapping` | Bones matched by |
| `driven` | list of texts | Joints that move the model |
| `missing` | list of texts | Joints the model lacks |
| `detail` | text | Detail |
| `depthMap` | true or false | Depth map read |
| `poseModel` | text | Pose networks used |
| `device` | object, or null | What the networks really ran on: device (cpu or directml:N), name (the graphics card, if one was used) and fallback (why the card was not used, if it was asked for or could have been). Null when nobody was found. |
| `placedFromViews` | number | With other cameras: the share of the keypoints the first camera saw that two cameras or more placed (the rest are lifted from the first camera). |
| `cameras` | list of objects | With other cameras: each camera as it was found, the first one first. |
| `cameras[].offsetMs` | number | The time in this camera's video of the moment at 0 ms in the first video, in milliseconds. |
| `cameras[].agreement` | number, or null | How well this camera and the first one place the person at that offset: 1 when they agree perfectly, 0 at a miss of 8 cm; null when the offset was given. |
| `cameras[].seen` | number | The share of the first video's pictures this camera saw the person in. |
| `cameras[].focalPixels` | number | The focal length found, in pixels of the decoded picture. |
| `cameras[].position` | list | Where the camera stands in metres, in the frame of the first camera (x to the right, y down, z away from it). |

**Failures**

| Code | When |
|---|---|
| `400` | A param is wrong, the media is not a video loomgic decoded for this plugin, or the model file cannot be read. |
| `422` | Nobody was followed through the video, a network could not be read, the model cannot be animated (not a .glb with everything inside, or no hips found), or another camera could not be lined up in time or placed (too little shared view of the person). |
| `503` | A model could not be downloaded (no network the first time). |

### Every joint

The names `boneMapping` takes, and the ones `driven` and `missing` give.

| Part | Joints |
|---|---|
| Middle | `Hips`, `Spine`, `Chest`, `Neck`, `Head` |
| Left arm | `LeftShoulder`, `LeftArm`, `LeftForeArm`, `LeftHand` |
| Right arm | `RightShoulder`, `RightArm`, `RightForeArm`, `RightHand` |
| Left leg | `LeftUpLeg`, `LeftLeg`, `LeftFoot`, `LeftToeBase` |
| Right leg | `RightUpLeg`, `RightLeg`, `RightFoot`, `RightToeBase` |
| Fingers (`whole-body` only) | `LeftHandThumb1` to `4`, `LeftHandIndex1` to `4`, `LeftHandMiddle1` to `4`, `LeftHandRing1` to `4`, `LeftHandPinky1` to `4`, and the same with `RightHand` |

<!-- reference:end -->
