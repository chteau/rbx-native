---
name: build-3d-modeling
description: Modeling, rigging and animating 3D meshes (low-poly creatures, characters, props, buildings) in Blender for Roblox, at an art director's standard. Covers the look-measure-fix loop, rebuilding a model from a reference picture or a multi-view art sheet (checking the views agree, measuring, fitting with a solver, held-out views, class maps on a grid), low-poly style and facet budgets, rigging and walk cycles, and the Roblox export limits and checks. Pull it before making any MeshPart, creature or animated model outside Studio's parts.
---

# 3D modeling for Roblox

Goal: meshes an experienced 3D artist would sign off on, not a script that ran. Every decision here ends in an image you looked at. These rules come from rebuilding a low-poly dragon, a griffin and a marble bust from AI art sheets until they matched, then rigging, animating and exporting them for Roblox. Most of them were learned by getting it wrong first.

For anything made of Parts, use `build-modeling`. For getting a finished file into the place, use `build-importing-assets` (`import_model`).

## Before you start

- **Find out what tools you really have.** Is a Blender reachable (through a Blender MCP server or a `blender` on the command line)? Can you get images back, and can you open them? If you can't see renders, you can't do this job: say so instead of modeling blind.
- **Never install anything without asking.** No Blender addon, Python package, ML model (image-to-3D, segmentation, depth) or MCP server goes on the user's machine until they say yes. Ask with what it is, where it goes, its size and RAM, and the alternative that needs nothing. A no holds for the session.
- **Stay light.** The user may be on a low-end laptop. Prefer parametric building and 2D fitting (seconds on one core) over ML models (gigabytes, minutes per image on CPU). Run Blender without taking over their screen, and stop what you started.
- **Never save over, or delete, a file you didn't create.**

## The loop (never skip a step)

1. **Classify** the request: style (low-poly, stylized, realistic, hard-surface), use (prop, environment piece, creature, character, accessory), budget. Ask one question only when the style is ambiguous and changes the result.
2. **Read the references** into a written spec, measured facts apart from guesses. When the model must look like a given picture, measure it (see "Matching a reference").
3. **Plan:** big masses first, then secondary forms, then detail. Pick a technique per part.
4. **Build** from a script with one `build()` entry point, so every revision is reproducible and a refit is a rerun. Keep every number that defines the shape in tables at the top (rings, joints, radii); the rig and the fitter read the same tables.
5. **Look.** Render a contact sheet: front, side, back, top orthographic plus a 3/4 perspective, in solid (form), wireframe (topology) and colour. Open it.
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

Eyeballing doesn't work. The first dragon builds placed every point by reading the sheet by eye: each point looked plausible and was off by 10 to 30%, and the errors added up into wrong proportions. Measuring fixed it; fitting fixed it more.

### Check the views agree first

An AI-generated art sheet is not an orthographic drawing set. On the dragon sheet:
- the front view hung the wing tips at height 1.5 while the side view kept them at 2.6;
- the side view swept the wings far back while the top view spread them sideways;
- the back view was drawn from a raised camera, so no orthographic projection fit it;
- the top view, scaled to match the body's length, made the body half as wide as the front view did.

No single 3D model can match every view of a sheet like that. Before modeling:

1. **Calibrate each view:** units per pixel, ground line, centre line. Put a pixel grid over the picture before writing down any coordinate.
2. **Cross-check** heights, spans and part positions between views.
3. **Report every contradiction to the user and ask which view wins.** "1:1" then means the best compromise, with the views the user cares about weighted highest.
4. If two pictures are meant to show one object, check they really do. Two "views" of the marble bust were two different generated busts.

### Measure in classes, at the sheet's own scale

- Split each view into classes by colour (body, membrane, pale feathers, eye; background). Check the class image by eye before trusting any score built on it.
- Render the model with one flat colour per class, from the sheet's own camera, at the sheet's own pixel scale. Score each class with IoU (intersection over union) and make red/cyan difference images. "Looks off" becomes a number and a place.
- **Every material must map to a class.** A renamed material that fell out of the map made a class "drop" from 0.44 to 0.29. That was a measurement bug, not the model.
- **The sheet is lit; a flat render isn't.** Shadowed sides of pale plates count as dark in the sheet's class map, so that class tops out near 0.45 whatever the geometry. Also compare a shaded render (SSIM per region catches busy or flat surfaces), and compare the median colour of each class, not just its mask: back-lit wing membranes rendered navy where the sheet was violet, and a little emission fixed it.
- **Picture colours are sRGB; Blender base colours are linear.** Convert with `(c / 255) ^ 2.2` before typing a colour in, or it renders washed out.

### Landmarks and cameras (for a perspective picture)

- Use only fixed points of the model as landmarks: eye centres, horn tips, beak tip, paw centres. Never silhouette extremes (top of a wing, edge of a mane): they are different surface points in each view. Fixed points agree to about 0.03 units across views; silhouette points disagree by 0.25 to 0.55.
- Fit the camera alone first, on four to six fixed points, then triangulate landmarks from every view and place parts on them. That fixed a body that was 40% too long and hind legs 65% too wide.
- A camera that drifts somewhere implausible (below the ground, steeply above a level shot) is compensating for a wrong model. Lock it and fix the model.
- Check which side a limb is on by projection, not by guess. When a label is doubtful, try both and keep the one with the smaller triangulation error.

### Fit with a solver, not by hand

- **Build a parametric template** for the creature type (biped, quadruped, winged, serpent): spine and tail rings, limb rings, wing joints, bone radii, plus lists of plates, claws and crest spikes. A solver can move every one of those numbers.
- **Fit it with 2D proxies, without Blender in the loop:** project the template's rings and bones, draw the convex hull of each consecutive pair, score IoU against every view, and run an optimizer (differential evolution, then Powell). It runs in 20 to 100 seconds on one core and beat every round of hand tuning. On the dragon, three solver passes (wings, body rings, bone radii and panel colours) took silhouette IoU from 0.70 to 0.80; hand edits gave about 0.01 a round.
- **One geometry definition.** The fitter and the builder must import the same shape code. Two copies drift apart (bone radii, scallop rules), and then the fit is for a model you're not building.
- **Constrain the anatomy:**
  - smoothness between rings;
  - tails taper;
  - widths a view can't see stay tied to heights (unconstrained, the fit flattened the tail into a ribbon, because the front view never sees its width);
  - limb chains run outward and fingers point away from the body;
  - bone radii capped at the drawn bar width (IoU will otherwise fatten a forearm into a slab and fill an open wing arch with membrane, because both cover silhouette).
- **Name your priors and pick them by reading the views.** "The wrist is the high point" was written for a swept wing, and it silently ruled out the bat-arch wing every other view showed. Keep alternatives (swept, bat, hanging) as named modes and choose one before fitting.
- **Fit geometry first, then discrete choices** (which panel is which colour, which parts exist), searched exhaustively when small (2^8 = 256 panel colourings took seconds), then refit.
- **When a parameter keeps running to its limit,** the part's shape is usually wrong: rebuild the shape. Sometimes the tilt is real; test the alternative and keep the better result.

### Keep a held-out view and look from other angles

- **Fitting only front and side overfits.** Both fitted views reached 0.80; the top view, never fitted, scored 0.46. Always score a view the fit never saw.
- **A better score can look worse.** Giving the wing solver more freedom took the silhouette to 0.825 and turned the wing into a crumpled fold from any other angle. Anatomy penalties cost 0.008 and fixed the look. Every fit needs a look from an angle it did not optimise.

### Read the class maps on a grid, not the mean score

The biggest late gains came from looking, not from the score. Put the sheet's class map and the model's side by side, both in flat class colours, on a 1-unit grid, and read them part by part: what is too long, too wide, too high, the wrong colour. One look at the dragon showed the wing's upper third should be solid dark, the bib ended too low, the eyes were three times too big and the mane didn't reach far enough. Four fixes, none of which the mean IoU asked for, and every one held or lowered the score while the model looked closer.

- **A class mask can't tell the near leg from the far one.** The fit covered both side-view legs with one fat leg (a "bear" look). Slim symmetric legs cost 0.02 and look right. Read legs from a close-up grid, not the fit.
- **The score can't see design.** Which wing panels are dark is a choice that reads differently from the front and from the side. Decide it by eye on both views.

### When two views disagree, use a part that is edge-on in one of them

A sheet that contradicts itself can often still be matched. The front view wanted the wing fingers hanging down to the knees; the side view wanted nothing hanging behind the hip. Splitting the difference satisfied neither. Hanging the fingers straight down at the wrist's depth puts their membrane strips face-on to the front camera and edge-on to the side camera, so both views were right at once. The same trick put pale feathers on the chest side: laid flat against the body (normal along X, very thin), they show from the side and vanish from the front, which is exactly what the two views drew.

### Image-to-3D models are a side tool, not the pipeline

A local image-to-3D model (TripoSR) gave slab wings on the whole creature and rocks on separate parts, even after fitting and re-faceting, and its head was worse than the procedural one. It also needs about 3.6 GB and 50 seconds per image on CPU, which is too heavy for a low-end laptop. Use one only behind the install question, for a starting blockout.

### The pipeline that worked

1. Segment each view into classes (colour thresholds on a plain background; a segmentation model only if the user agrees to install it).
2. Calibrate the views, cross-check them, report contradictions, ask which view wins.
3. Pick or extend a parametric template for the creature type.
4. Fit it to every view's silhouette and classes with 2D proxies sharing the builder's geometry, with anatomy penalties, weighted by the user's priorities. Geometry first, then discrete choices, then refit.
5. Style pass: facet budget per part to the reference's facet size; surface detail ray-cast onto the fitted skin.
6. Score the fitted views, a held-out view and a shaded render; then read the class maps on a grid and close-ups of each part next to the reference. The numbers find where it's wrong; the close-ups find why.
7. Rig from the fitted tables, animate, export, validate.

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
