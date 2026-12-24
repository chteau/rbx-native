---
name: build-model-in-steps
description: Making 3D models with edit_model, rbx-native's own modeling tool, no Blender and no upload. Covers the step recipe (shapes, push, inset, bevel, slice, mirror, repeat, carve, bend, rough, paint), picking faces by rule, reading the six-side picture sheet, tested recipes for a mug, a sword and a barrel, budgets, collision and saving. Pull it for any prop, weapon, furniture, rock, crystal, vehicle or building piece that parts can't make well. For skinned creatures and baked textures use build-3d-modeling.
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
| Rocks and crystals | `ball` or `cylinder` with few sides, `rough`, `scale` |
| Both sides alike | build one, `mirror` it |
| Spokes, planks, teeth, stairs | build one, `repeat` it (`turn` with `about` goes round) |

- **Bevel nearly everything a camera gets close to:** 1 to 3% of the size, `rounds` 2. The line of light along an edge is what makes a model look finished.
- **Overlap, don't just touch.** Shapes pushed into each other read as built; `join` only when the inside must go.
- **Name every shape.** `part` then picks it: `{"part": "lid", "facing": [0, 1, 0]}`.
- **Pick faces by rule** (`part`, `facing`, `min`/`max`, `last`), not by `ids`. Numbers change when an earlier step does.
- `carve` needs both shapes closed and really crossing. Let the tool stick out past both sides of what it cuts; faces lying exactly on each other cut badly.
- `smooth: 40` shades edges bent under 40 degrees round. Use 0 for a faceted low-poly look.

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
- [ ] No note about a model that isn't closed; triangles within budget.
- [ ] Saved, then seen once in the place.
