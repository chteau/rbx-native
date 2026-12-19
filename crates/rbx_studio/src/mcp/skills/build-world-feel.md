---
name: build-world-feel
description: Making a Roblox place feel real, lived-in and comforting enough that a player immerses in it instead of seeing "an AI build": the story before the parts, how people and time leave marks, where comfort comes from (enclosure, warm light, invitation), imperfection, density, nature at the edges, ambient life, and the eye-level walk test. Pull it before building any place a player will stand in (towns, interiors, hubs, maps), together with build-modeling.
---

# Making a place feel real

Players don't judge a build by its part count. In the first seconds they feel whether the place could exist, whether someone lives there, and whether they want to stay. A build made of perfect boxes on a grid, evenly spread and evenly lit, reads as fake at once, however many parts it has. A build made of plain parts that tells a story reads as a world.

You don't see the world; you know it from descriptions. So reason about it on purpose. For every piece, ask the questions a person who lived there would answer without thinking: who made this, who uses it, how often, from where, what happens to it in rain, at night, after ten years?

## 0. The first rule: the world exists without the player

The places players love feel like they were already going on before the player arrived: the baker was baking, the bridge was rebuilt years ago, the path is worn because people walked it for a long time. The player is a guest in someone's world, not the reason it was spawned. A map that exists only for the player, with props placed to be looked at, everything evenly spread, nothing used and nothing old, feels like a stage set, and nobody settles into a stage set.

After that, two things decide whether a player stays:

- **Curiosity: a reason to walk on.** A path bending out of sight, a light on the hill, a door left open, smoke rising from somewhere not yet visible. Always show a little more than the player can reach.
- **A place that becomes theirs.** A spot that feels safe and warm, like the bench by the river, the lit corner of the tavern or their base. Somewhere they come back to and recognize. That's where comfort comes from, and it's why players come back.

Everything below serves these three. Detail is how a world proves it's real when looked at closely; it isn't the goal by itself.

## 1. Write the place before you build it

Before the first part, write a short brief and keep it next to the build:

- **Who lives or works here, and what did they do today?** "A miller and his daughter. He's been hauling flour sacks to the bridge all morning; she hung washing between the mill and the oak."
- **What happened here before?** "The old bridge burned; the new one is paler wood on the old stone piers."
- **Time of day, weather, season,** and the one feeling the player should get (cozy, uneasy, busy, lonely, grand).
- **The path:** where the player arrives, what they see first, the 3 places they'll want to walk to, and what pulls them there.

Every prop must trace back to that brief. A crate exists because someone ships something. A lantern hangs where someone needs to see at night: a door, steps, a crossing. If you can't say why a thing is there, remove it, or give it a reason. Random scatter is how an AI build gives itself away.

## 2. People leave marks

Use reshapes a place, and those marks are what make it read as lived-in:

- **Wear follows feet.** A dirt path worn into the grass from the gate to the door, wider where people stop, cut across corners the way people really walk. Stone steps darker in the middle. Grass thinner by benches.
- **Things get used, not displayed.** A broom leaning by the door, not centred on the wall. A bench angled toward the view. A cart with one sack fallen off. A chair pushed back from the table. Half a woodpile, its axe in the stump.
- **Repairs and additions.** A newer plank in an old fence, in a slightly different colour. A lean-to shed added later against the house. A patched roof section. A sign repainted over an old one.
- **Personal touches.** Flower boxes under one window but not all. Washing on a line. A cat on a wall. A child's ball in the yard. Light on in one room only.
- **Human scale everywhere.** Doors at least 7.5 studs, rails at 3, seats at 2, tables at 3, counters at 3.5, steps rising 1 and running 1.5 or more. A player compares everything to their own 5-stud body; one wrong scale breaks the spell.

## 3. Time and weather leave marks

- **Ground meets wall, never at a clean line.** Grass tufts, dirt, moss or a darker band where rain splashes up. Stone foundations show where wood would rot.
- **Shade and damp.** Moss and ivy on the shady side and low on walls. Darker streaks under windowsills and gutters. Puddles in dips, not on slopes.
- **Age is uneven.** Not every brick is the same colour. Old roofs sag a little in the middle. Fences lean a degree or two. Paint fades more on the sunny side.
- **Nature takes the edges back.** Flowers in sheltered corners, weeds between paving stones, roots lifting a path near a big tree, fallen leaves under it, a bird's nest. Water gathers reeds and stones at its banks.

## 4. Imperfection is deliberate (numbers)

Perfect alignment is the strongest "fake" signal. Use the helpers' jitter and these rules:

- Props: turn 1 to 4 degrees off-axis, vary size ±10%, never on a grid, never evenly spaced. Structure (walls, floors) stays straight; what people put down does not.
- Repeated things (bricks, shingles, planks, fence posts): vary colour ±5-8% value, offset rows, let a few stick out 0.05 to 0.15 studs.
- Group in odd numbers (1, 3, 5) and in clusters with a big, a medium and a small piece. Two identical things side by side look copied.
- No surface over about 6x6 studs stays plain: trim, beams, masonry, planks, a window, a sign, a plant, a stain. `C.build` reports `plain` faces.

### Measured against professional Roblox maps

From 15 screenshots of well-built games (villages, towns, horror, sci-fi) compared with our first demos. Noise and edge counts did *not* separate us from the pros: "too smooth" is not about texture. What did:

- **Palette.** Pros use about 5 hue bins in 2–3 families, median saturation 0.45 or lower. Ours had 8 bins at 0.55: the saturated grass and candy colours read as cheap. Pull the ground and foliage towards olive, mix 2–3 ground materials.
- **Long straight lines.** In pro interiors 13 % of edges lie on long unbroken lines (6–23 %); ours had 40–50 %. Break every long line: skirting, casings, mouldings, plinths, a damaged patch, clutter at the wall foot, a change of floor.
- **Light across a surface.** Flat surfaces in pro shots vary by 8 or more L* units (falloff, shadow, occlusion); ours were almost uniform. Place lights so walls get gradients, let shadows fall across floors.
- **Warm darkness in horror.** Pro horror is warm-lit (red minus blue +40 or more) with about half the frame near black. Neutral grey-green light reads as a test scene.
- **Props on the floor.** Pros cover roughly 30–50 % of walkable floor in view with props, edges and variation; our aerials were half featureless.

### Scale facts

1 stud = 28 cm. A character is 5–6.5 studs tall. Doors 8 studs tall and 5–6 wide (Roblox community practice), steps rise 0.6–1 stud, railings 3–3.5 studs high.

## 5. Comfort and invitation

A comforting place is one the player feels safe and welcome in:

- **Enclosure.** People relax with something at their back: alcoves, porches, a courtyard, a bench against a wall, a tree canopy overhead. Open plains with nothing around feel exposed.
- **Invitation.** Open doors with warm light inside, a path that bends out of sight (curiosity), steps up to a porch, a lit window at dusk, a seat facing a view. Give the player somewhere to go and somewhere to sit.
- **Warm against cool.** Cool ambient light with warm pools from lanterns and windows is the classic cozy look; golden hour and dusk sell it best. Each light should have a visible source (a lantern, a window, a fire), never a light coming from nowhere.
- **Soft over sharp.** Rounded shapes, bevels, overhangs, plants softening corners. Hard, bare, symmetric spaces feel institutional (good for horror, bad for a hub).
- **Readable and safe.** The player can see where to go: landmarks (a tower, a big tree, a mill wheel) for orientation, paths that read as paths, edges with fences or rails where falls would hurt.

## 6. Density follows attention

- Detail gathers where people gather: doors, stalls, the well, the bridge. It thins toward the edges, where nature and quiet take over. Uniform density everywhere reads as procedural.
- Leave calm spaces too: a bare patch of lawn or a quiet stretch of wall lets the busy parts read. Contrast is what makes detail visible.
- Frame views: from the arrival point, the path, a gap between buildings, or a tree's branches should frame the focal point. Check it in the screenshot.

## 7. Life and motion

A still world feels like a photo. Add a few slow, calm movements:

- Chimney smoke (`Smoke` or a soft `ParticleEmitter`), leaves or petals drifting, fireflies at dusk, dust in light shafts indoors, birds, a turning water wheel, flowing water, a flag or banner, a lantern flickering slightly.
- People: use `insert_rig` (the Rig Builder's dummy), never a figure built from parts. Give each NPC a job that fits the brief: sweeping, sitting on the bench, at the stall, fishing on the dock. Facing something, not the camera.
- Sound sells it as much as sight: a `Sound` for the river, birds, wind or the crackling fire, looped and quiet, placed at its source.

## 8. Style is a set of rules, kept everywhere

Pick the style and write its rules before building, then never break them: shape language (blocky, faceted low-poly, studded, realistic), proportions (chunky stylized vs real), palette (one main hue family, one accent), materials per role (roofs, walls, trim, ground), and the detail motif (timber framing, studs, rivets, panel lines). A consistent motif repeated across every piece is what makes a stylized build look designed (a studded set, a timber-framed village, a greebled station).

## 9. The walk test (before you call it done)

Screenshots from above hide everything that matters. Walk the place as a player:

1. Put the camera at eye height (about 5 studs up) at the spawn, looking where the player looks first. Then 4 or 5 more stops along the path, each looking at the next destination.
2. At each stop, answer honestly in writing: What is the first thing I notice? Is there a reason to walk on? What's the nearest surface I'd touch, and is it detailed? Does anything float, clip, repeat obviously, or have no reason to exist? Where's the light coming from? Would a player screenshot this?
3. Fix the weakest stop first and walk again. Then show the user the eye-level shots, not only the overview.

## Checklist

- [ ] A written brief: who, what happened, time, feeling, the path.
- [ ] Every prop has a reason from the brief; nothing is random scatter.
- [ ] Wear, repairs and personal touches; nature at the edges.
- [ ] Imperfection by the numbers; no plain face; odd-number clusters.
- [ ] Enclosure, invitation, warm light pools with visible sources.
- [ ] Detail gathered where people gather, calm space elsewhere.
- [ ] Slow motion and quiet sound; NPCs from `insert_rig` doing a job.
- [ ] Style rules written and kept.
- [ ] Walk test at eye level done; `C.build` clean.
