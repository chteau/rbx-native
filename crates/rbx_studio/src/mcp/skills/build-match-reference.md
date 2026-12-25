---
name: build-match-reference
description: Rebuilding a 3D model so it matches a reference picture or a multi-view art sheet, measured instead of eyeballed. Covers checking that the views agree, calibrating them, class maps and IoU scores, landmarks and cameras for a perspective picture, fitting a parametric template with a solver, held-out views, and reading differences part by part. Pull it with build-3d-modeling when the user gives a picture and wants the model to look like it.
---

# Matching a reference picture

Goal: the model and the picture side by side, and nobody can say which part is wrong. `build-3d-modeling` covers how to model; this is how to know it matches. The rules come from rebuilding a dragon, a griffin and a marble bust from AI art sheets.

For one simple object, a short version does: calibrate the picture (units per pixel, ground line), measure ten sizes, build, set the same view of your model next to the picture and fix the three worst differences. Use the rest for creatures, characters and sheets with several views.

Eyeballing doesn't work. The first dragon builds placed every point by reading the sheet by eye: each point looked plausible and was off by 10 to 30%, and the errors added up into wrong proportions. Measuring fixed it; fitting fixed it more.

## Check the views agree first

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

## Measure in classes, at the sheet's own scale

- Split each view into classes by colour (body, membrane, pale feathers, eye; background). Check the class image by eye before trusting any score built on it.
- Render the model with one flat colour per class, from the sheet's own camera, at the sheet's own pixel scale. Score each class with IoU (intersection over union) and make red/cyan difference images. "Looks off" becomes a number and a place.
- **Every material must map to a class.** A renamed material that fell out of the map made a class "drop" from 0.44 to 0.29. That was a measurement bug, not the model.
- **The sheet is lit; a flat render isn't.** Shadowed sides of pale plates count as dark in the sheet's class map, so that class tops out near 0.45 whatever the geometry. Also compare a shaded render (SSIM per region catches busy or flat surfaces), and compare the median colour of each class, not just its mask: back-lit wing membranes rendered navy where the sheet was violet, and a little emission fixed it.
- **Picture colours are sRGB; Blender base colours are linear.** Convert with `(c / 255) ^ 2.2` before typing a colour in, or it renders washed out.

## Landmarks and cameras (for a perspective picture)

- Use only fixed points of the model as landmarks: eye centres, horn tips, beak tip, paw centres. Never silhouette extremes (top of a wing, edge of a mane): they are different surface points in each view. Fixed points agree to about 0.03 units across views; silhouette points disagree by 0.25 to 0.55.
- Fit the camera alone first, on four to six fixed points, then triangulate landmarks from every view and place parts on them. That fixed a body that was 40% too long and hind legs 65% too wide.
- A camera that drifts somewhere implausible (below the ground, steeply above a level shot) is compensating for a wrong model. Lock it and fix the model.
- Check which side a limb is on by projection, not by guess. When a label is doubtful, try both and keep the one with the smaller triangulation error.

## Fit with a solver, not by hand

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

## Keep a held-out view and look from other angles

- **Fitting only front and side overfits.** Both fitted views reached 0.80; the top view, never fitted, scored 0.46. Always score a view the fit never saw.
- **A better score can look worse.** Giving the wing solver more freedom took the silhouette to 0.825 and turned the wing into a crumpled fold from any other angle. Anatomy penalties cost 0.008 and fixed the look. Every fit needs a look from an angle it did not optimise.

## Read the class maps on a grid, not the mean score

The biggest late gains came from looking, not from the score. Put the sheet's class map and the model's side by side, both in flat class colours, on a 1-unit grid, and read them part by part: what is too long, too wide, too high, the wrong colour. One look at the dragon showed the wing's upper third should be solid dark, the bib ended too low, the eyes were three times too big and the mane didn't reach far enough. Four fixes, none of which the mean IoU asked for, and every one held or lowered the score while the model looked closer.

- **A class mask can't tell the near leg from the far one.** The fit covered both side-view legs with one fat leg (a "bear" look). Slim symmetric legs cost 0.02 and look right. Read legs from a close-up grid, not the fit.
- **The score can't see design.** Which wing panels are dark is a choice that reads differently from the front and from the side. Decide it by eye on both views.

## When two views disagree, use a part that is edge-on in one of them

A sheet that contradicts itself can often still be matched. The front view wanted the wing fingers hanging down to the knees; the side view wanted nothing hanging behind the hip. Splitting the difference satisfied neither. Hanging the fingers straight down at the wrist's depth puts their membrane strips face-on to the front camera and edge-on to the side camera, so both views were right at once. The same trick put pale feathers on the chest side: laid flat against the body (normal along X, very thin), they show from the side and vanish from the front, which is exactly what the two views drew.

## Image-to-3D models are a side tool, not the pipeline

A local image-to-3D model (TripoSR) gave slab wings on the whole creature and rocks on separate parts, even after fitting and re-faceting, and its head was worse than the procedural one. It also needs about 3.6 GB and 50 seconds per image on CPU, which is too heavy for a low-end laptop. Use one only behind the install question, for a starting blockout.

## The pipeline that worked

1. Segment each view into classes (colour thresholds on a plain background; a segmentation model only if the user agrees to install it).
2. Calibrate the views, cross-check them, report contradictions, ask which view wins.
3. Pick or extend a parametric template for the creature type.
4. Fit it to every view's silhouette and classes with 2D proxies sharing the builder's geometry, with anatomy penalties, weighted by the user's priorities. Geometry first, then discrete choices, then refit.
5. Style pass: facet budget per part to the reference's facet size; surface detail ray-cast onto the fitted skin.
6. Score the fitted views, a held-out view and a shaded render; then read the class maps on a grid and close-ups of each part next to the reference. The numbers find where it's wrong; the close-ups find why.
7. Rig from the fitted tables, animate, export, validate.

## Checklist

- [ ] Views calibrated and cross-checked; contradictions told to the user.
- [ ] Sizes measured on a grid, not guessed.
- [ ] Every material belongs to a class; the class image was looked at.
- [ ] Fitted with anatomy limits, then scored on a view the fit never saw.
- [ ] Looked at from angles nobody drew.
- [ ] Close-ups of each part next to the reference, differences written down.
- [ ] Scores reported as they came out, with what still differs.
