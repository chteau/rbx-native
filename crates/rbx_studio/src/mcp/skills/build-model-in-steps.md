---
name: build-model-in-steps
description: Making 3D models with edit_model, rbx-native's own modeling tool, no Blender and no upload. Covers the step recipe (shapes, push, inset, bevel, slice, mirror, repeat, carve, bend, rough, paint, and body, spike, wing and scale steps for animals and monsters), baked soft shadows, picking faces by rule, reading the six-side picture sheet, tested recipes for a mug, a sword, a barrel and a fox, budgets, collision and saving. Pull it for any prop, weapon, furniture, rock, crystal, vehicle, building piece, animal or monster that parts can't make well. Also gives a model bones so it can be animated (animate-with-poses). For baked textures and skinned meshes use build-3d-modeling.
---

# Modeling in steps

`edit_model` takes a list of steps, builds the model from nothing and answers six pictures of it. The list is the model: change step 3 and everything after it follows. Saved, it is an ordinary union in the place, with nothing uploaded, and Roblox Studio draws it the same.

## The loop

1. **Write the plan as numbers:** overall size in studs (a character is 5 tall), three to six masses, three to six colours.
2. **Big masses only,** first call, without `save`. Judge the outline in the sheet. A model that isn't recognisable now won't be saved by detail.
3. **Refine with `add_steps` and `step_changes`,** a few at a time, looking after each call. A wrong width is `{"step": 4, "width": 0.05}`, not a new recipe.
4. **Finish edges and colour,** then call with `save: true`.
5. Look at it once in the place, next to something of known size.

## Steps that do the most

| Want | Steps |
|---|---|
| A panel, a screen, a lid's rim | `inset`, then `push` the `last` faces in or out |
| A hollow (cup, pot, box) | `inset` the top, `push` it down with a negative `by` |
| A leg, a branch, a horn from a body | `push` a face several times with `scale` under 1 |
| A taller or bent middle | `slice` first, so there are edges there to move |
| Bottles, wheels, bells, columns | `lathe` with a profile |
| Blades, signs, brackets, gears | `outline`, then `bevel` |
| Pipes, handles, cables, roots | `tube` along a path, one radius per point to taper it |
| A window, a hole, a notch | a shape named for it, then `carve` with it as `tool` |
| Rocks, gems, skulls, snouts | `hull` round 8 to 20 points |
| Bodies, necks, legs, tails, boats | `loft` over 3 to 8 cross-sections |
| Horns, claws, teeth, feathers, leaves | `spike`, with a `tip` colour |
| Wings, fins, sails, flags | `sheet` through its corners |
| Scales, fur tufts, roof tiles | one small shape, `cover` a surface with it |
| Both sides alike | `"mirror": "x"` on the shape itself, or the `mirror` step |
| Something that will move | `bone` steps after its shapes, one for each part that moves (`animate-with-poses`) |
| Spokes, planks, teeth, stairs | build one, `repeat` it (`turn` with `about` goes round) |

- **Bevel nearly everything a camera gets close to:** 1 to 3% of the size, `rounds` 2. The line of light along an edge is what makes a model look finished.
- **Overlap, don't just touch.** Shapes pushed into each other read as built; `join` only when the inside must go.
- **Name every shape.** `part` then picks it: `{"part": "lid", "facing": [0, 1, 0]}`.
- **Pick faces by rule** (`part`, `facing`, `min`/`max`, `last`), not by `ids`. Numbers change when an earlier step does.
- `carve` needs both shapes closed and really crossing. Let the tool stick out past both sides of what it cuts; faces lying exactly on each other cut badly.
- `smooth: 40` shades edges bent under 40 degrees round. Use 0 for a faceted low-poly look.
- `shade: 0.6` bakes soft shadows into the colours: pieces under and between others get darker. On a low-poly model it does more for the look than any extra detail. Leave it on unless the model is flat on purpose.
- **Never one flat colour on a big area.** `paint` with `vary: 0.07` makes neighbouring faces differ a little, `to` fades a colour along an axis.

## Recipes that work

A mug: hollowed with inset and push, the handle a tube.

```json
{"steps": [
  {"do": "cylinder", "name": "cup", "radius": 1, "top": 1.08, "height": 2.2, "sides": 32, "color": [226, 92, 72]},
  {"do": "inset", "faces": {"facing": [0, 1, 0]}, "by": 0.13},
  {"do": "push", "faces": {"last": true}, "by": -1.95, "scale": 0.92},
  {"do": "bevel", "faces": {"part": "cup"}, "width": 0.05, "rounds": 2},
  {"do": "tube", "name": "handle", "sides": 12, "radius": 0.15, "color": [226, 92, 72],
   "path": [[0.95, 0.6, 0], [1.4, 0.62, 0], [1.72, 0.4, 0], [1.8, 0, 0], [1.72, -0.4, 0], [1.4, -0.62, 0], [0.92, -0.6, 0]]}
]}
```

A sword: an outline given a ridge on both sides, a guard bent by moving its ends, a lathed grip.

```json
{"steps": [
  {"do": "outline", "name": "blade", "depth": 0.1, "color": [206, 214, 226], "points": [[-0.3, 0], [0.3, 0], [0.26, 4.2], [0, 5], [-0.26, 4.2]]},
  {"do": "inset", "faces": {"facing": [0, 0, 1]}, "by": 0.12},
  {"do": "push", "faces": {"last": true}, "by": 0.07},
  {"do": "inset", "faces": {"facing": [0, 0, -1], "part": "blade"}, "by": 0.12},
  {"do": "push", "faces": {"last": true}, "by": 0.07},
  {"do": "box", "name": "guard", "size": [1.9, 0.28, 0.4], "at": [0, -0.1, 0], "color": [214, 164, 58]},
  {"do": "slice", "faces": {"part": "guard"}, "axis": "x", "at": [-0.6, -0.25, 0.25, 0.6]},
  {"do": "move", "faces": {"part": "guard", "facing": [1, 0, 0]}, "by": [0.05, 0.25, 0]},
  {"do": "move", "faces": {"part": "guard", "facing": [-1, 0, 0]}, "by": [-0.05, 0.25, 0]},
  {"do": "bevel", "faces": {"part": "guard"}, "width": 0.05, "rounds": 2},
  {"do": "lathe", "name": "grip", "sides": 12, "color": [58, 34, 26], "profile": [[0.15, -1.6], [0.19, -1.3], [0.15, -1.0], [0.19, -0.7], [0.15, -0.2]]},
  {"do": "ball", "name": "pommel", "size": [0.55, 0.55, 0.55], "at": [0, -1.8, 0], "color": [214, 164, 58]}
]}
```

A barrel: a bulging profile, a sunk lid, one hoop mirrored.

```json
{"steps": [
  {"do": "lathe", "name": "wood", "sides": 24, "color": [122, 78, 44], "profile": [[1.35, -2], [1.62, -1.2], [1.75, 0], [1.62, 1.2], [1.35, 2]]},
  {"do": "inset", "faces": {"facing": [0, 1, 0]}, "by": 0.16},
  {"do": "push", "faces": {"last": true}, "by": -0.18},
  {"do": "paint", "faces": {"last": true}, "color": [96, 60, 33]},
  {"do": "lathe", "name": "hoop", "sides": 24, "at": [0, -1.1, 0], "color": [74, 76, 82], "profile": [[1.5, -0.16], [1.74, -0.16], [1.8, 0.16], [1.5, 0.16]]},
  {"do": "mirror", "axis": "y", "part": "hoop"}
]}
```

A fox, which is how any animal goes: lofts for body, neck, legs and tail, hulls for the head, spikes for what sticks out, colour by height at the end.

```json
{"shade": 0.7, "smooth": 0, "steps": [
  {"do": "loft", "name": "body", "sides": 8, "color": [214, 112, 48], "sections": [[0, 1.75, -1.15, 0.5, 0.75], [0, 1.6, -0.7, 0.85, 1.05], [0, 1.5, 0.1, 0.8, 0.85], [0, 1.55, 0.8, 0.8, 0.9], [0, 1.6, 1.2, 0.35, 0.45]]},
  {"do": "loft", "name": "neck", "sides": 8, "color": [214, 112, 48], "sections": [[0, 1.6, -0.75, 0.7, 0.8], [0, 2.1, -1.2, 0.6, 0.6], [0, 2.4, -1.35, 0.5, 0.5]]},
  {"do": "hull", "name": "head", "color": [222, 120, 52], "points": [[-0.5, 2.55, -1.2], [0.5, 2.55, -1.2], [-0.42, 2.95, -1.25], [0.42, 2.95, -1.25], [-0.28, 2.3, -1.15], [0.28, 2.3, -1.15], [-0.3, 2.75, -1.75], [0.3, 2.75, -1.75], [0, 2.9, -0.95]]},
  {"do": "hull", "name": "snout", "color": [246, 236, 222], "points": [[-0.27, 2.62, -1.55], [0.27, 2.62, -1.55], [-0.22, 2.3, -1.45], [0.22, 2.3, -1.45], [-0.09, 2.52, -2.12], [0.09, 2.52, -2.12], [-0.08, 2.36, -2.1], [0.08, 2.36, -2.1]]},
  {"do": "ball", "name": "nose", "size": [0.17, 0.13, 0.14], "detail": 2, "at": [0, 2.52, -2.14], "color": [34, 28, 32]},
  {"do": "ball", "name": "eye", "size": [0.14, 0.2, 0.16], "detail": 2, "at": [0.35, 2.74, -1.55], "color": [34, 28, 32], "mirror": "x"},
  {"do": "spike", "name": "ear", "length": 0.62, "width": 0.46, "thick": 0.16, "base": 0.9, "belly": 0.1, "cuts": 2, "at": [0.3, 2.85, -1.2], "turn": [-8, 12, -14], "color": [222, 120, 52], "tip": [50, 36, 38], "mirror": "x"},
  {"do": "loft", "name": "foreleg", "sides": 6, "color": [196, 98, 42], "mirror": "x", "sections": [[0.3, 1.5, -0.75, 0.34, 0.5], [0.32, 0.8, -0.8, 0.22, 0.24], [0.32, 0.18, -0.78, 0.2, 0.22], [0.32, 0, -0.86, 0.26, 0.36]]},
  {"do": "loft", "name": "hind leg", "sides": 6, "color": [196, 98, 42], "mirror": "x", "sections": [[0.3, 1.6, 0.75, 0.4, 0.75], [0.36, 1, 0.7, 0.3, 0.42], [0.36, 0.6, 1.05, 0.2, 0.22], [0.36, 0.15, 0.95, 0.2, 0.2], [0.36, 0, 0.85, 0.26, 0.38]]},
  {"do": "loft", "name": "tail", "sides": 8, "color": [214, 112, 48], "sections": [[0, 1.7, 1.05, 0.2, 0.2], [0, 1.75, 1.6, 0.5, 0.5], [0.05, 1.95, 2.3, 0.72, 0.72], [0.1, 2.35, 2.85, 0.5, 0.5], [0.12, 2.75, 3.1, 0.05, 0.05]]},
  {"do": "paint", "faces": {"part": "tail", "min": [-1, 1, 2.35], "max": [1, 4, 4]}, "color": [246, 236, 222]},
  {"do": "paint", "faces": {"min": [-1, -1, -3], "max": [1, 0.75, 3]}, "color": [52, 38, 40]},
  {"do": "spike", "name": "tuft", "length": 0.6, "width": 0.36, "thick": 0.14, "cuts": 2, "bend": 25, "at": [0, 2.0, -1.38], "turn": [160, 0, 0], "color": [246, 236, 222]},
  {"do": "repeat", "part": "tuft", "count": 3, "by": [0, -0.22, 0.1]},
  {"do": "paint", "faces": {}, "vary": 0.07}
]}
```

## Animals and monsters

1. **Trace the reference as numbers first.** From the side view read each part's middle line as (z, y) and its thickness every quarter of its length; those are the `loft` sections. The front view gives `wide`. Pick one length for the whole and measure everything in it.
2. **Order:** torso, neck, head, legs, tail, then wings, and look at the outline before any feather goes on. Legs go up into the torso, a neck starts inside it.
3. **Heads are two or three hulls,** skull, snout or beak, jaw. Turn sharp planes towards the camera: a brow over the eye gives more character than the eye itself. Then check that the eye really sticks out of the head.
4. **Joints:** give a leg a section just above and just below every bend, and thin it there. Paws are a wide last section, with a `spike` for each claw.
5. **Feathers and scales in rows, from the tip up,** each row covering the feet of the one before: bigger ones low, `bend` 15 to 30, a `tip` colour so they don't melt together. By hand with `repeat` where they matter (mane, chest), with `cover` everywhere else.
6. **Wings:** a `tube` for the arm and each finger, a `sheet` for the skin between two fingers with its lower edge cut in. A wing that folds or flaps is a model of its own.
7. **Compare beside the reference** from the same side every few steps, and fix the largest difference first.

## Judging the sheet

Read it in this order and fix the first thing that is wrong before looking at the next: outline from the front and the side, proportion, do the pieces go into each other, edges, colour. Then ask what the object is for: can a hand hold it, can the door open, which side does the player see.

## Budget and use

- 20,000 triangles is Roblox's limit for one model. A small prop needs 100 to 800, a hero prop up to 3,000. `sides` and `smooth` are what eats them: 12 to 16 sides for something held, 24 to 32 only for something big and close.
- One model is one part in the game. Make things that move on their own (a lid, a wheel) separate models and weld or hinge them.
- Colours are per face and there is one material for the whole model. Set `Material` on the union after saving: `Metal`, `Wood` and so on take the painted colours.
- Collision follows the shape. Set `CollisionFidelity` to `Box` or `Hull` for small props nobody walks in.
- The model stays editable as long as its `RbxnModel` attribute stays on it. A person can open it in the 3D Modeling tab (a beta feature in Settings) and carry on from your last step.

## Checklist

- [ ] Recognisable from the front and the side without colour.
- [ ] Edges bevelled where the camera gets close.
- [ ] Every shape named, faces picked by rule.
- [ ] `shade` on, and no big area in one flat colour.
- [ ] No note about a model that isn't closed; triangles within budget.
- [ ] Saved, then seen once in the place.
