---
name: build-3d-modeling
description: Modeling, rigging and animating 3D meshes (low-poly creatures, characters, props, buildings) in Blender for Roblox, at an art director's standard. Covers choosing between Parts, an in-editor mesh and Blender, the look-measure-fix loop, blocking out a silhouette, low-poly style and facet budgets, shading and bevels, rigging and walk cycles, and the Roblox export limits and checks. Pull it before making any MeshPart, creature or animated model outside Studio's parts; to match a picture or art sheet, add build-match-reference.
---

# 3D modeling for Roblox

Goal: meshes an experienced 3D artist would sign off on, not a script that ran. Every decision here ends in an image you looked at. These rules come from rebuilding a low-poly dragon, a griffin and a marble bust from AI art sheets until they matched, then rigging, animating and exporting them for Roblox. Most of them were learned by getting it wrong first.

## Pick the way first

| The thing | Way | Guide |
|---|---|---|
| Walls, rooms, furniture, anything blocky | Parts | `build-modeling`, `build-modular-kits` |
| Props, weapons, furniture, rocks, vehicles, building pieces: anything with a solid shape | `edit_model`, rbx-native's step-by-step modeling tool: pictures after every call, saved in the place with no upload | `build-model-in-steps` |
| A shape a script changes while the game runs, or an open sheet (a slash, a flag) | A mesh built by script in the editor | `build-mesh-in-place` |
| Creatures, characters, sculpted or skinned things, baked textures | Blender, if the user has it | this one |
| It exists already as a file | Import | `build-importing-assets` (`import_model`) |

No Blender and no yes to installing one? Say what `edit_model` can and can't do for this request, then do the best version of that. Don't stop at "I can't".

## Before you start

- **Find out what tools you really have.** Is a Blender reachable (through a Blender MCP server or a `blender` on the command line)? Can you get images back, and can you open them? If you can't see renders, you can't do this job: say so instead of modeling blind.
- **Never install anything without asking.** No Blender addon, Python package, ML model (image-to-3D, segmentation, depth) or MCP server goes on the user's machine until they say yes. Ask with what it is, where it goes, its size and RAM, and the alternative that needs nothing. A no holds for the session.
- **Stay light.** The user may be on a low-end laptop. Prefer parametric building and 2D fitting (seconds on one core) over ML models (gigabytes, minutes per image on CPU). Run Blender without taking over their screen, and stop what you started.
- **Never save over, or delete, a file you didn't create.**

## The loop (never skip a step)

1. **Classify** the request: style (low-poly, stylized, realistic, hard-surface), use (prop, environment piece, creature, character, accessory), budget. Ask one question only when the style is ambiguous and changes the result.
2. **Read the references** into a written spec, measured facts apart from guesses. When the model must look like a given picture, measure it (see `build-match-reference`).
3. **Plan:** big masses first, then secondary forms, then detail. Pick a technique per part.
4. **Build** from a script with one `build()` entry point, so every revision is reproducible and a refit is a rerun. Keep every number that defines the shape in tables at the top (rings, joints, radii); the rig and the fitter read the same tables.
5. **Look.** Render a contact sheet: front, side, back, top orthographic plus a 3/4 perspective, in solid (form), wireframe (topology) and colour. Open it. Once the model is in the place, `render_sheet` (rbx-native's MCP tool) gives six sides of it in the engine's own light, which is the one players see.
6. **Critique and fix at least once,** in this order: silhouette, proportion, parts connecting, then surface. Write what was wrong in the build script as a comment.
7. **Validate** geometry: non-manifold edges, flipped normals, loose vertices, zero-area faces, coplanar faces of two objects (they z-fight and render as black patches in Cycles), transforms applied, triangle count per mesh.
8. **Export** and read the file back (see "Roblox export").
9. **Report** what you checked by eye, what you measured, and what you did not verify. Give numbers as they came out, failures included.

Never say you looked at something you didn't receive as an image.

## Reading a sheet: render, then look

- Orthographic views show true proportions; perspective views show whether it reads as an object.
- Light by purpose: a neutral studio light to judge colour, a sun for creatures and buildings, overcast to judge form without hard shadows.
- Read in this order and write findings down before fixing anything: silhouette; proportion against the spec; do parts connect (a tail that starts outside the body floats); is it usable (doors open, handles reachable); surface (black faces, washed-out colour); does it look finished or like a blockout (big, medium and small forms all present).
- Images can't show non-manifold edges, flipped normals on closed meshes or triangle counts. Run the geometry checks every time too.
- Judge detail in close-up crops at full resolution. At whole-model size a buried eye or a nose swallowed by a beard is invisible.
- To find what a wrong patch of the render is, ray-cast from the camera through that pixel and read the object's name. Don't guess.

## Blockout: get it right in ten shapes

- **Ten to fifteen plain masses first,** nothing else. If it isn't recognisable as solid black shapes at thumbnail size, no detail will save it.
- **Exaggerate the one thing it's about.** A heavy hammer has a head too big for its handle. Real proportions look weak from a game camera.
- **Avoid even splits.** Divide a shape about 70/30, not 50/50; a cluster is one big, two middle, several small.
- **Rest for the eye.** Keep detail in 20 to 30% of the surface (the face, the working end) and leave the rest calm.
- **Taper and lean.** Few real things are perfectly parallel. A few degrees on table legs, walls and barrels removes the "made of boxes" look.
- **Show how it's built:** a handle goes into something, a plank sits on a beam, a strap goes round. Parts that only touch look like toys.
- Put a 5-stud character next to it from the first blockout on.

## Edges and shading

- **No edge is perfectly sharp.** A small bevel (1 to 3% of the part's size, one or two segments) catches a line of light, and that line is most of what makes a hard-surface model look finished. Skip it on things under 20 pixels on screen.
- **Bevel, then weighted normals:** big faces stay flat, only the bevel is rounded. Without them the whole panel looks puffy.
- **Mark an edge hard where the angle passes about 30 to 45 degrees** and split the UVs there too.
- **Long thin triangles shade badly** on curved surfaces. Keep them on flat faces.
- **Curves need sides where they show:** 6 for a chair leg, 12 to 16 for a barrel, 24 or more for something the camera sits next to.

## Low-poly style

Low-poly is a style, not a shortage. Every face is visible, so every face is a decision.

- **Budget by read distance:** a background prop 50 to 300 triangles, a creature or hero prop 300 to 1,500, a character 1,000 to 3,000. A detailed creature with wings, crest and plates landed at about 3,400 and read well. Spend triangles on the silhouette (ears, snout, spikes, handles); flat interior faces cost nothing to remove.
- **Noise is not detail.** Remesh plus noise displacement plus a high decimate budget gives many small random facets, and that reads as a rock. The style is a few big, clean, planar facets. Lowering the budget per part (torso 150, legs 80, tail 90 triangles) looked closer to the reference, not further.
- **Primitives:** icospheres at subdivision 1 or 2 for round masses (a UV sphere gives ugly poles), 5 to 8 sided cylinders and cones for limbs, 3 or 4 sided cones for ears and spikes. Or model smooth masses and collapse-decimate them into facets.
- **Facets must look chosen:** flat shading, faces of different sizes catching light at different angles. Uniform facets look like a default mesh.
- **Intersect, don't weld,** separate masses: closed shells pushed into each other, joined into one object. Fewer triangles and no shading seams.
- **Colour:** 3 to 6 flat colours, one dominant, one accent, one dark. Bake them into one material and one tiny palette texture before export (Roblox takes one material per mesh).
- **Proportion carries the charm:** big head, short thick limbs. Keep the smallest feature above 3% of the asset's height; thinner parts vanish at distance.
- **Convex hulls can't make concave shapes.** A single hull can't hold a hooked beak or a curved talon. Chain hulls between cross-sections instead.
- **Surface detail goes on the skin, not at fixed coordinates.** Plates, feathers and scales placed at hard-coded points float or sink as soon as the body changes. Ray-cast each one onto the body surface so it follows every refit.
- **Flat pieces face the viewer.** A feather or shard whose flat side points away shows only its dark edge.

## Matching a reference picture

Eyeballing a picture puts every point 10 to 30% off, and the errors add up. When the model has to look like a given picture or art sheet, pull `build-match-reference` and follow it: check the views agree, measure, fit with a solver, keep a view the fit never saw. For a loose "in this style" reference, the written spec from step 2 is enough.

## Realistic and sculpted forms

- Metaballs or blobs give base masses only: they melt muscles into one shape. Remesh, then sculpt each muscle as strokes (bulges and grooves along the normals, smooth falloff).
- Wrap cloth onto the body (shrinkwrap outside with a small offset, then solidify) instead of guessing ring radii; guessed rings sank into the face.
- Keep big masses clear of features: move the beard below the nose rather than carving the nose back out.
- Carving along normals can't make undercuts, and the dark undercut is what makes sculpted curls read. Build curls as swept, tapering hook volumes in overlapping rows, most turning the same way.
- Breaks and cracks: keep cutters off the main form; mask crack networks with coarse noise so only a few long cracks remain.

## Rigging and animation

- **Bones follow the anatomy:** head at the pivot, tail toward the child. Root at the origin on the ground, everything parented to it, names without spaces, left/right as a suffix.
- **As few bones as the motion needs:** a tail 2 to 4, a simple creature 5 to 15, a humanoid 15 to 25 without fingers. The dragon used 28 with wings.
- **Read bone positions from the same tables that built the mesh,** so the bones always sit inside it after a refit.
- **Build in parts that match rig parts** (body, tail, legs, head, wings). Rigid low-poly skinning weights each vertex (or better, each whole shell) to one bone: no stretching, and shells that straddle two bones don't tear. Smooth skinning: automatic weights, then fix shoulders, hips and tail roots by hand, normalize, at most 4 influences.
- **Test by posing, not by reading weights:** render each action at its first frame, quarter, half and three quarters, and read the extremes (wings fully up and down, legs at full reach) for collapsing joints and stray vertices.
- **Legs walk on IK, not FK.** Keyed FK rotations made paws slide and sink 0.35 below the floor. Put each foot on an IK target, move the targets (flat on the ground during stance, an arc during swing, diagonal pairs for a four-legged walk), let the hips bob, then bake to plain keys and delete the helper bones. Check paw height frame by frame: it must stay constant during stance. For flying or tucked poses, move the IK targets with the hips.
- **Key rotations about world axes** (conjugate by the bone's rest rotation) so a motion reads the same whatever the bone's roll.
- **Old actions survive a rebuild.** Making an action with an existing name gives "Name.001", and anything looking it up by name plays the old one (a flap played upside down). Remove same-named actions first.
- Loops have identical first and last keys. Anticipation before a move, overshoot and settle after, a tail lagging the body by 2 to 4 frames, arcs not straight lines, ease in and out.

## Roblox export

Limits from Roblox's creator documentation; re-check the avatar pages before any marketplace submission.

| | Limit |
| --- | --- |
| Any single mesh | 20,000 triangles |
| Materials | one per mesh, one UV set, UVs inside 0 to 1 |
| Textures | png/jpg/tga/bmp up to 4096; about 256 for a 2-stud object, 1024 for 8 studs |
| Normal maps | OpenGL tangent space |
| Skinning | 4 influences per vertex, none on the root, transforms frozen, root at the origin |
| Animation | one clip per FBX file (a GLB can carry several) |
| Avatar body | head 4,000 triangles, torso 1,750, each arm or leg 1,248 |
| Rigid accessory | 4,000 triangles, one watertight mesh, inside the type's size box |
| Layered clothing | 4,000 triangles, one watertight mesh, `_InnerCage` and `_OuterCage`, skinned to R15 |

- **Scale:** one Blender unit = one stud (unit system None). A character is about 5 studs tall. Blender is Z-up, Roblox Y-up; FBX and glTF exporters convert. FBX: apply scalings "FBX Unit Scale", scale 1.0. In Studio's importer keep Scale Unit on Stud. The first time on a new setup, import a known-size cube and check it lands at the right size.
- **Before exporting:** zero geometry errors; one material per mesh (bake the palette: flat-colour materials without UVs import grey); image textures only (procedural shader nodes don't export); emission is lost, so glowing parts need a Neon part or a SurfaceAppearance emissive map; pivot where it's used (bottom centre for props, the hinge for doors, the grip for tools).
- **Export from baked copies,** never by applying modifiers on the working objects. Props: triangulated, transforms applied, merged by material. Environment pieces: kept separate so repeats instance. Rigged: FBX, leaf bones off, deform bones only, animation baked only when the file should carry it, one file per clip.
- **Read every exported file back** and compare: triangle count, materials, bones, clips actually in the file. "The exporter ran" is not a result.
- **Collision:** set `CollisionFidelity` on the MeshPart (Box cheapest, Hull, Default, PreciseConvexDecomposition most expensive). For big or complex meshes, invisible box Parts as collision are cheaper and more predictable.
- **R15 characters** need the standard part names (`LowerTorso`, `UpperTorso`, `LeftUpperArm`, ...) and Roblox's bone names. Custom creatures can use any names and import as a custom rig.
- **Avatar items** (accessories, bodies, dynamic heads, layered clothing) have cage, attachment and FACS requirements: read the avatar specification pages in full first and tell the user this path is less tested.
- Don't upload anything to the user's inventory without asking. Hand the file to `import_model` only when they want it in the place.

## Hard rules

- Look at an image of every significant step. Never claim to have seen what you didn't receive.
- Never override an explicit requirement (style, budget, scale) silently. Say what conflicts and ask.
- Generated or inferred views are guesses. Label them.
- Checks report; they don't repair. Decide what's intentional before changing geometry.
- Ask before installing anything. Keep it light enough for a low-end machine.
- State results as they came out: a lower score that looks closer is reported as both.
