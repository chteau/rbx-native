---
name: animate-with-poses
description: Making high quality animations with edit_animation, rbx-native's own animation tool, for R15, R6 and any model with bones made in edit_model, animals and monsters too. Covers the motion (poses, reach, mirror_half, loose, ease), which way turns go, tested walks for a person and an animal, an attack and an idle, reading the pictures and the notes, saving, playing it in the game with nothing uploaded, and giving a model bones. Pull it for any walk, run, idle, attack, emote, creature or prop animation made in the place. To match a video clip add animate-from-reference; for playback code use animation.
---

# Animating with poses

`edit_animation` takes a few poses and makes the animation: smooth curves between them, legs solved so feet stay where you put them on every frame, tails and ears that drag behind. You choose the poses and the timing. That is where the quality comes from.

## The loop

1. **Call it with only `rig`.** It lists every bone, what it hangs on, where it turns, which can `reach`, and shows the rig at rest. Use those names exactly.
2. **Write two to five key poses.** Body first, then feet, then the rest. No `save`.
3. **Read the notes before the pictures.** Sliding, sinking, out of reach and jumping loops can't be seen in stills. Fix every note.
4. **Look at each picture for one thing:** can you tell what it's doing from the outline alone? If not, push the poses further. First tries are nearly always too timid.
5. **Change with `pose_changes`,** not a new motion: `{"at": 0.25, "bones": {"Head": [12, 0, 0]}}`.
6. **Look at the fast parts:** `times` a few hundredths apart around a strike or a landing, and `view: "front"`.
7. `save: true`, and `playable: true` when the game should play it at once.

## Which way is which

The model's own axes as it stands at rest, whatever way its joints point: X to its right, Y up, -Z ahead.

| Turn | On something pointing ahead (head, snout) | Hanging down (arm, leg) | Pointing back (tail) | Standing up (torso) |
|---|---|---|---|---|
| +X | up | forward | down | leans back |
| +Y | to its left | twists to its left | to its right | twists to its left |
| +Z | tilts to its left | swings to its right | rolls | leans to its left |

- A bone carries everything after it. The turn of a forearm adds to the arm's.
- **Mirrored:** the other side's bone gets `[x, -y, -z]`. `mirror_half` does that for you.
- **Feet and hands: `reach`, not angles.** It's where they are, from where they are at rest: `[0, 0, -1]` a stud ahead, `[0, 0.5, 0]` lifted, `[0, 0, 0]` planted whatever the body does. The bones between follow, so leave them out. The foot stays level unless you turn it in `bones`, and then it rolls on its heel or toes.
- Whatever stands on the ground needs a `reach` in **every** pose, or its leg swings with the body.
- To crouch, land or breathe, `move` the lowest body bone down and keep the feet at 0. Legs can't get longer: lower the body a little (3 to 6% of its height) in anything with a stride.

## What makes it look good

- **The hips tell the story.** Move and turn them in every pose: down on contact, up as the legs pass, towards the foot that carries.
- **Opposites:** shoulders twist against hips, arms swing against legs, the head stays level and looks where it goes.
- **Wind up, go, settle.** Slow into the wind-up, one or two frames through the hit, past the target, then back. Give the wind-up `"ease": "in"` and the strike `"ease": "out"`.
- **Nothing starts at the same time.** Put arms a few hundredths after the chest, the head after that. `loose` does it for you: 0.3 for ears and hair, 0.5 to 0.7 for a tail, 0.9 for a rope.
- **Never the same twice in an idle:** breath, weight shift and a look around at different moments of a long loop.
- **Hold.** Two poses with the same numbers stay still between them. A hit held 0.08 s feels twice as heavy.

| Motion | Length |
|---|---|
| Walk | 0.9 to 1.1 s |
| Run | 0.55 to 0.7 s |
| Light attack | 0.4 to 0.5 s in all, the strike 0.05 to 0.08 |
| Heavy attack | 0.9 to 1.2 s in all, the strike 0.07 to 0.1 |
| Idle | 3 to 6 s |

Bigger bodies are slower: a dragon walks at 2 s, a mouse at 0.3.

## Motions that work

A walk for a person (R15). One step is written, the other is its mirror. On the ground from ahead to behind in half the loop, then lifted in the middle of the way back.

```json r15
{"length": 1.0, "loop": true, "priority": "Movement", "mirror_half": true, "loose": {"Head": 0.15}, "poses": [
  {"at": 0, "bones": {"LowerTorso": {"turn": [-3, 9, 0], "move": [0, -0.27, 0]}, "UpperTorso": [-3, -18, 0], "Head": [4, 9, 0],
     "LeftUpperArm": [28, 0, -6], "LeftLowerArm": [30, 0, 0], "RightUpperArm": [-32, 0, 6], "RightLowerArm": [14, 0, 0],
     "LeftFoot": [-28, 0, 0], "RightFoot": [22, 0, 0]},
   "reach": {"LeftFoot": [0.12, 0, 0.8], "RightFoot": [-0.12, 0, -0.8]}},
  {"at": 0.12, "bones": {"LowerTorso": {"turn": [-4, 5, -2], "move": [0.07, -0.28, 0]}, "RightFoot": [0, 0, 0], "LeftFoot": [-50, 0, 0]},
   "reach": {"LeftFoot": [0.12, 0.3, 0.6], "RightFoot": [-0.12, 0, -0.416]}},
  {"at": 0.3, "bones": {"LowerTorso": {"turn": [-3, -3, -3], "move": [0.1, -0.08, 0]}, "RightFoot": [0, 0, 0], "LeftFoot": [-8, 0, 0]},
   "reach": {"LeftFoot": [0.12, 0.35, -0.25], "RightFoot": [-0.12, 0, 0.16]}}]}
```

A walk for an animal (the fox starter, or any model with these bones). Four legs go left back, left front, right back, right front, a quarter apart: with `mirror_half`, back at 0 and front a quarter later.

```json fox
{"length": 0.9, "loop": true, "priority": "Movement", "mirror_half": true, "loose": {"Tail": 0.55, "TailTip": 0.7, "LeftEar": 0.25, "RightEar": 0.25}, "poses": [
  {"at": 0, "bones": {"Body": {"turn": [1, 3, 2], "move": [0, -0.07, 0]}, "Neck": [2, -2, -1], "Head": [-3, -1, -1], "Tail": [-6, 14, 0]},
   "reach": {"LeftBackPaw": [0, 0, -0.45], "RightBackPaw": [0, 0, 0.45], "LeftFrontPaw": [0, 0.3, -0.05], "RightFrontPaw": [0, 0, 0]}},
  {"at": 0.225, "bones": {"Body": {"turn": [-1, 0, 2], "move": [0, -0.03, 0]}, "Neck": [-1, 0, -1], "Head": [1, 0, -1], "Tail": [-3, 0, 0]},
   "reach": {"LeftBackPaw": [0, 0, 0], "RightBackPaw": [0, 0.28, -0.05], "LeftFrontPaw": [0, 0, -0.45], "RightFrontPaw": [0, 0, 0.45]}}]}
```

A heavy punch: down and away, through, past, back. Feet stay planted from the first pose to the last, the back heel comes up.

```json r15
{"length": 1.0, "priority": "Action", "poses": [
  {"at": 0, "ease": "in_out", "bones": {"LowerTorso": {"turn": [0, 0, 0], "move": [0, -0.2, 0]}, "UpperTorso": [0, 0, 0], "Head": [0, 0, 0],
     "RightUpperArm": [20, 0, 8], "RightLowerArm": [60, 0, 0], "LeftUpperArm": [20, 0, -8], "LeftLowerArm": [60, 0, 0], "RightFoot": [0, 0, 0]},
   "reach": {"LeftFoot": [0, 0, -0.5], "RightFoot": [0, 0, 0.5]}},
  {"at": 0.38, "ease": "in", "bones": {"LowerTorso": {"turn": [-4, -28, 0], "move": [0.1, -0.4, 0.3]}, "UpperTorso": [-6, -34, 0], "Head": [6, 58, 0],
     "RightUpperArm": [-42, -10, 24], "RightLowerArm": [118, 0, 0], "LeftUpperArm": [62, 0, -14], "LeftLowerArm": [70, 0, 0], "RightFoot": [0, 0, 0]},
   "reach": {"LeftFoot": [0, 0, -0.5], "RightFoot": [0, 0, 0.5]}, "marker": "Swing"},
  {"at": 0.47, "ease": "out", "bones": {"LowerTorso": {"turn": [-10, 24, 0], "move": [0, -0.5, -0.55]}, "UpperTorso": [-10, 34, 0], "Head": [10, -50, 0],
     "RightUpperArm": [98, 20, 0], "RightLowerArm": [6, 0, 0], "LeftUpperArm": [-30, 0, -22], "LeftLowerArm": [95, 0, 0], "RightFoot": [-45, 0, 0]},
   "reach": {"LeftFoot": [0, 0, -0.5], "RightFoot": [0, 0, 0.5]}, "marker": "Hit"},
  {"at": 0.58, "ease": "in_out", "bones": {"LowerTorso": {"turn": [-12, 30, 0], "move": [0, -0.52, -0.62]}, "UpperTorso": [-12, 40, 0], "Head": [12, -58, 0],
     "RightUpperArm": [92, 26, 0], "RightLowerArm": [14, 0, 0], "LeftUpperArm": [-34, 0, -24], "LeftLowerArm": [95, 0, 0], "RightFoot": [-50, 0, 0]},
   "reach": {"LeftFoot": [0, 0, -0.5], "RightFoot": [0, 0, 0.5]}},
  {"at": 1.0, "bones": {"LowerTorso": {"turn": [0, 0, 0], "move": [0, -0.2, 0]}, "UpperTorso": [0, 0, 0], "Head": [0, 0, 0],
     "RightUpperArm": [20, 0, 8], "RightLowerArm": [60, 0, 0], "LeftUpperArm": [20, 0, -8], "LeftLowerArm": [60, 0, 0], "RightFoot": [0, 0, 0]},
   "reach": {"LeftFoot": [0, 0, -0.5], "RightFoot": [0, 0, 0.5]}}]}
```

An idle for the fox: it breathes, looks round, pants. Paws at 0 in every pose.

```json fox
{"length": 4, "loop": true, "priority": "Idle", "loose": {"Tail": 0.8, "TailTip": 0.9}, "poses": [
  {"at": 0, "bones": {"Body": {"move": [0, -0.02, 0]}, "Neck": [0, 0, 0], "Head": [0, 0, 0], "Jaw": [0, 0, 0], "Tail": [0, 12, 0], "LeftEar": [0, 0, 0]},
   "reach": {"LeftFrontPaw": [0, 0, 0], "RightFrontPaw": [0, 0, 0], "LeftBackPaw": [0, 0, 0], "RightBackPaw": [0, 0, 0]}},
  {"at": 1.0, "bones": {"Body": {"move": [0, -0.09, 0.02]}, "Neck": [3, 10, 0], "Head": [4, 22, 6], "Jaw": [-14, 0, 0], "Tail": [-4, -10, 0]},
   "reach": {"LeftFrontPaw": [0, 0, 0], "RightFrontPaw": [0, 0, 0], "LeftBackPaw": [0, 0, 0], "RightBackPaw": [0, 0, 0]}},
  {"at": 1.6, "bones": {"Neck": [3, 11, 0], "Head": [4, 24, 7], "Jaw": [-9, 0, 0], "LeftEar": [0, 0, 24]},
   "reach": {"LeftFrontPaw": [0, 0, 0], "RightFrontPaw": [0, 0, 0], "LeftBackPaw": [0, 0, 0], "RightBackPaw": [0, 0, 0]}},
  {"at": 2.6, "bones": {"Body": {"move": [0, -0.02, 0]}, "Neck": [-5, -10, 0], "Head": [-8, -14, -4], "Jaw": [0, 0, 0], "Tail": [4, 14, 0], "LeftEar": [0, 0, 0]},
   "reach": {"LeftFrontPaw": [0, 0, 0], "RightFrontPaw": [0, 0, 0], "LeftBackPaw": [0, 0, 0], "RightBackPaw": [0, 0, 0]}}]}
```

## Feet that don't slide

While a foot is on the ground it goes straight back at an even speed, as long as both ends of that part of the way have height 0. The tool answers the travel speed that fits. Then either:

- set `Humanoid.WalkSpeed` to it, or
- play the track at `WalkSpeed / thatSpeed`.

A pose in the middle of a ground part has to be on the line: at a third of the time, a third of the way. Longer strides or a shorter loop make it faster. In a run no foot is down for part of the loop: each foot is on the ground for a third of it, and the body is highest between.

## In the game

- `save` puts a `KeyframeSequence` in `ServerStorage.RBX_ANIMSAVES.<rig>`, where Roblox's own Animation Editor keeps them. It opens there and in rbx-native's Animation Editor, to adjust by hand. Read it back after with `show_motion`.
- **Finished games publish it:** the Animation Editor's Publish button gives an id for `Animator:LoadAnimation`. It goes on the user's account, so it is theirs to press.
- **To play it now, nothing uploaded,** save with `playable: true` and use the module it adds, from a LocalScript. Only that player sees it, so it suits creatures and props animated on each client:

```text
local Animations = game:GetService("ReplicatedStorage"):WaitForChild("Animations")
local Player = require(Animations.Player)
local track = Player.play(workspace.Fox, Animations.Fox.Walk, 0.2)
track.speed = 1.2
track.onMarker = function(name) print(name) end
```

## Giving a model bones

A model made with `edit_model` moves once it has `bone` steps, put after its shapes (`build-model-in-steps`). The first takes everything; each next one names the shapes that move with it.

```json
[{"do": "bone", "name": "Body", "at": [0, 2, 0]},
 {"do": "bone", "name": "Head", "at": [0, 2.8, -1], "faces": {"parts": ["skull", "nose"]}},
 {"do": "bone", "name": "Jaw", "at": [0, 2.7, -1.2], "faces": {"part": "jaw"}, "parent": "Head"},
 {"do": "bone", "name": "RightLeg", "at": [0.5, 2, 0.8], "faces": {"part": "thigh"}, "mirror": "x"},
 {"do": "bone", "name": "RightFoot", "at": [0.5, 0.3, 0.9], "faces": {"part": "foot"}, "parent": "RightLeg", "mirror": "x"}]
```

- **Model it standing straight,** legs under it, mouth closed. A pose built into the model can't be taken out.
- **Joints go inside the body,** where the bone would really turn: a hip well up in the thigh, a jaw at the back by the ears, a neck at the shoulders.
- **Two bones above a foot make it reach.** Bend the leg a little at rest, the way it should bend: that is how the tool knows a knee from an elbow.
- Shapes that overlap at a joint hide it. One skin across a joint needs `cut: true`: it is cut there and both ends rounded off.
- Bones worth having: hips or body, neck, head, jaw, every leg in two or three and its foot, tail in two or more, ears, wings in two or three. Eyes and teeth go with the head.
