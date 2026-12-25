---
name: build-vfx
description: Making Roblox visual effects (hits, muzzle flashes, explosions, fire, smoke, magic, auras, projectiles, portals, weather) that look designed. Covers splitting an effect into layers, the wind-up/hit/fade timing, which class does which job (ParticleEmitter, Beam, Trail, mesh, light, post effect), the ParticleEmitter settings that matter, flipbooks, recipes with numbers, budgets, and checking an effect at several moments. Pull it before making any effect. For a long scene with camera cuts, add build-cinematic.
---

# Visual effects for Roblox

Goal: an effect a player would clip and share, that still runs on a phone. A weak effect is one emitter with the default sparkle left on. A strong one is five or six simple layers, each with one job, all timed to one moment.

Every decision ends in pictures you looked at, at several moments. One still can't show timing, and timing is most of the effect.

## 1. Write it down first

Four lines, before any instance:

- **Moment:** what just happened, and what the player must understand (I hit it, stand back, this is charged).
- **Shape:** one word for the silhouette (ring, cone, spike burst, column, spiral, sphere). An effect without a shape is fog.
- **Palette:** a near-white core, one saturated main colour, one darker edge of a neighbouring hue. Three colours, no more.
- **Beats:** when each part starts and ends, in seconds.

If the user gave a reference, list its frames with times before building: what is on screen, what is brightest, what moves and which way. Copy the structure and timing, never someone's textures.

## 2. Three beats

| Beat | Length | What happens |
|---|---|---|
| Wind-up | 0.1 to 0.6 s, longer for something huge | Things gather: particles pulled in, light dims, the shape shrinks |
| Hit | 0.03 to 0.1 s | The brightest frame. Flash, shape at full size almost at once, shake |
| Fade | 0.3 to 2 s | Everything slows down and thins out: smoke last, sparks falling |

- **Fast out, slow to settle.** Sizes jump to about 80% in the first 20% of their life, then creep. A size that grows evenly looks like a balloon.
- **Contrast in time.** A dark or quiet moment just before the hit makes it look twice as bright. Raising `Brightness` does not do that.
- **Never end everything together.** Flash first, then core, sparks, smoke. The last thing to leave is what people remember.
- Small actions (a hit, a pickup) are done in 0.4 s. An effect that outlives its action gets in the way of the next one.

## 3. Layers

Build in this order, look after each one, and stop when the effect reads:

1. **Core:** a few large, soft, near-white particles or a Neon mesh. Short.
2. **Shape:** the ring, slash, cone or column. Often a mesh or a Beam, because particles alone don't hold an outline.
3. **Streaks:** thin fast particles along their own velocity. This is where energy comes from.
4. **Bits:** sparks, embers, debris that fall under gravity.
5. **Smoke:** big, slow, dark, low opacity. Gives the bright layers something to stand against.
6. **Light:** one `PointLight` that follows the core's brightness. It ties the effect to the world.
7. **Screen:** shake, a flash, a tint. Only for big moments, only for players close to it.

Vary size by a lot: one big shape, a few middle ones, many tiny. Everything the same size is the clearest sign of a beginner's effect.

## 4. Which class for what

| Need | Use |
|---|---|
| Many small things | `ParticleEmitter` |
| A line, ribbon, lightning, a light shaft between two points | `Beam` (two attachments) |
| The path something took: blade, tyre, projectile | `Trail` (two attachments on the moving part) |
| A crisp outline: shockwave, slash, dome, rune ring | A `MeshPart` or cylinder, scaled and faded |
| Glow with real depth | A Neon part plus `BloomEffect` |
| An outline round a character | `Highlight` (255 at most are shown on a client) |
| Light on the surroundings | `PointLight`, `SpotLight` |

## 5. The ParticleEmitter settings that matter

- **`Size` and `Transparency` are curves. Never leave them flat.** Fade in over the first 5 to 10% so particles don't pop, fade out over the last 40%.
- **`LightEmission`:** 1 adds light (fire, magic, sparks), 0 covers what's behind (smoke, dust). Dark smoke must be 0, or it disappears.
- **`LightInfluence`:** 0 glows in the dark, 1 is lit by the scene. Smoke and dust want 1. A new instance from a script starts at 0, one inserted by hand in Studio starts at 1, so always set it.
- **`Brightness`** above 1 drives bloom. Prefer it over piling up more particles.
- **`Drag`** halves the speed that many times a second. 3 to 8 with a high `Speed` gives the burst that stops short. It's the setting that most often turns a leaf blower into an explosion. How far a particle goes is about `Speed / (0.69 * Drag)`.
- **`Orientation`:** `VelocityParallel` for streaks, `VelocityPerpendicular` for rings, `FacingCamera` for the rest.
- **`Squash`:** 1 makes a particle twice as tall and half as wide, -1 the reverse. With `VelocityParallel` the picture's width lies along the path, so a streak out of a round dot needs a **negative** `Squash` (-1.5 to -3); a positive one stretches it across.
- **`Shape`, `ShapeStyle`, `ShapeInOut`, `ShapePartial`:** measured in Studio, as the reference page has the disc backwards. `Disc`: `ShapePartial` 1 is full, 0 is the rim only (a ring), and particles leave along `EmissionDirection`, not outwards. `Sphere` sends them away from its centre; 0.5 is a dome. `Cylinder` sends them away from its axis, which lies sideways (the part's X for `Top`); 0 makes it a cone. `Inward` on a sphere pulls particles to the middle: that's the charge-up.
- **`Rotation` 0 to 360 and a little `RotSpeed`** on anything soft, or the same picture repeats visibly.
- **`ZOffset`** settles which layer is in front, without changing its size on screen.
- **`LockedToPart`** for auras that must stay with the body. **`VelocityInheritance`** for things thrown off a moving object.
- **`TimeScale`** slows an emitter down, for slow motion.

**Flipbooks** (`FlipbookLayout` 2x2, 4x4, 8x8 or a custom grid, 30 frames a second at most) make smoke and fire look simulated. `OneShot` plays the sheet once over the particle's life, right for explosions and puffs; `Loop` for fire. Turn on `FlipbookStartRandom` when looping. The image's size must be an exact multiple of the grid.

**Textures.** A soft round dot, a soft streak, a ring and one smoke sheet cover most effects. Draw them white on transparent and colour them with `Color`. Uploading an image puts it on the user's account: ask first, naming each file.

## 6. Burst, don't leak

A one-time effect uses `Enabled = false` and `Emit(count)`. Turning `Enabled` on for a tenth of a second gives a different count every time.

```lua
-- One hit: flash, streaks, sparks, smoke and a light, all from one attachment.
local function curve(points)
	local keys = {}
	for i, p in points do
		keys[i] = NumberSequenceKeypoint.new(p[1], p[2], p[3] or 0)
	end
	return NumberSequence.new(keys)
end

local function emitter(parent, name, props)
	local e = Instance.new("ParticleEmitter")
	e.Name, e.Enabled = name, false
	e.Rotation = NumberRange.new(0, 360)
	for key, value in props do
		e[key] = value
	end
	e.Parent = parent
	return e
end

local anchor = Instance.new("Part")
anchor.Name = "HitEffect"
anchor.Anchored, anchor.CanCollide, anchor.CanQuery, anchor.CanTouch = true, false, false, false
anchor.Transparency, anchor.Size, anchor.Position = 1, Vector3.one, Vector3.new(0, 6, 0)
local at = Instance.new("Attachment")
at.Parent = anchor

local hot = ColorSequence.new({
	ColorSequenceKeypoint.new(0, Color3.fromRGB(255, 250, 235)),
	ColorSequenceKeypoint.new(0.35, Color3.fromRGB(255, 176, 74)),
	ColorSequenceKeypoint.new(1, Color3.fromRGB(190, 44, 20)),
})
emitter(at, "Flash", {
	Color = ColorSequence.new(Color3.fromRGB(255, 244, 220)),
	Size = curve({ { 0, 1 }, { 0.2, 7 }, { 1, 8 } }),
	Transparency = curve({ { 0, 0 }, { 1, 1 } }),
	Lifetime = NumberRange.new(0.08, 0.12),
	Speed = NumberRange.new(0),
	LightEmission = 1,
	Brightness = 4,
	ZOffset = 1,
})
emitter(at, "Streaks", {
	Color = hot,
	Size = curve({ { 0, 0.9, 0.3 }, { 1, 0 } }),
	Squash = curve({ { 0, -2 }, { 1, -0.5 } }),
	Transparency = curve({ { 0, 0 }, { 0.6, 0.1 }, { 1, 1 } }),
	Lifetime = NumberRange.new(0.15, 0.35),
	Speed = NumberRange.new(40, 75),
	Drag = 6,
	SpreadAngle = Vector2.new(180, 180),
	Orientation = Enum.ParticleOrientation.VelocityParallel,
	Rotation = NumberRange.new(0),
	LightEmission = 1,
	Brightness = 3,
})
emitter(at, "Sparks", {
	Color = hot,
	Size = curve({ { 0, 0.18, 0.08 }, { 1, 0 } }),
	Lifetime = NumberRange.new(0.5, 1.1),
	Speed = NumberRange.new(14, 34),
	Drag = 1,
	Acceleration = Vector3.new(0, -60, 0),
	SpreadAngle = Vector2.new(180, 180),
	LightEmission = 1,
	Brightness = 3,
})
emitter(at, "Smoke", {
	Color = ColorSequence.new(Color3.fromRGB(70, 64, 62)),
	Size = curve({ { 0, 1.5 }, { 0.2, 4 }, { 1, 6.5, 1 } }),
	Transparency = curve({ { 0, 1 }, { 0.1, 0.55 }, { 0.5, 0.75 }, { 1, 1 } }),
	Lifetime = NumberRange.new(0.8, 1.5),
	Speed = NumberRange.new(4, 10),
	Drag = 4,
	SpreadAngle = Vector2.new(180, 180),
	RotSpeed = NumberRange.new(-30, 30),
	LightInfluence = 1,
	ZOffset = -1,
})
local light = Instance.new("PointLight")
light.Color, light.Range, light.Brightness, light.Enabled = Color3.fromRGB(255, 180, 90), 18, 0, false
light.Parent = at
anchor.Parent = workspace

local COUNTS = { Flash = 1, Streaks = 16, Sparks = 14, Smoke = 7 }
local function play()
	for name, count in COUNTS do
		at[name]:Emit(count)
	end
end
play()
```

In the game, also fade the light from about 8 to 0 over 0.15 s, and give the part to `Debris` once the longest lifetime is over.

## 7. Recipes

Numbers to start from. Look, then change them.

- **Muzzle flash** (0.06 s): 1 core at 1.5 studs, 3 to 5 streaks in a 15 degree cone, a light for two frames, a wisp of smoke. A different `Rotation` each shot.
- **Explosion** (2 s): dark beat 0.05 s, flash 0.08 s, a fireball of 12 to 20 `OneShot` flipbook particles, a shockwave ring on the ground scaled up over 0.35 s, 30 sparks, 6 real debris parts, dark smoke rising for 2 s.
- **Fire:** three emitters stacked (white-yellow base, orange middle, thin red tips), `Acceleration` upward, sizes shrinking. Embers rare, about 3 a second. Light flickers 10 to 15% at uneven moments.
- **Charge-up:** a sphere shape, `Surface`, with `Inward`, speed rising, core growing, light brightening, then 0.05 s of nothing before release.
- **Slash:** a crescent mesh, turned 120 to 160 degrees in 0.12 s and faded in the last third, plus a few streaks along the edge. Not a Trail alone: at low frame rates it turns into straight pieces.
- **Projectile:** Neon core, two Trails (short white, long coloured), a few bits left behind. The impact matters more than the flight.
- **Aura:** a slow ring at the feet, few rising particles, a rim `Highlight`. Below 30 particles, since it's always on.
- **Portal or galaxy:** particles from a disc's rim, turned by spinning the attachment they are locked to, plus an inward pull. Two layers at different speeds give depth.
- **Rain:** a wide flat box above the camera that follows it, long thin streaks, splashes on the ground only near the player.

## 8. Budget

Fill rate kills phones, not particle counts. Ten particles filling the screen cost more than five hundred dots.

| Effect | Particles alive | Notes |
|---|---|---|
| Common hit, footstep | 5 to 25 | It may play ten times at once |
| Ability | 40 to 120 | |
| Boss or ultimate, one at a time | 200 to 600 | |
| Always on (aura, torch) | under 30 each | |

- Count alive particles as `Rate` times average lifetime, plus bursts.
- Big soft particles: few, short, and not in front of the camera.
- Play effects on each client. The server says what happened (a RemoteEvent with position and kind), and damage never waits for an effect.
- Reuse: keep a pool of the common ones, don't build instances on every hit.
- Skip or thin out effects beyond about 150 studs.
- Avoid full-screen flashes more than 3 times a second: they can trigger seizures. Respect `GuiService.ReducedMotionEnabled` for shake.

## 9. The quick way in rbx-native: `edit_effect`

With rbx-native's MCP tool `edit_effect` you write the layers as a recipe and get pictures of the moments back. With `save` it becomes ordinary instances under `ReplicatedStorage.Effects.<name>` and one ModuleScript, played with `require(path.Play).play(cframe)`. The user can open the same effect in the VFX Editor tab. Build by hand (section 6) when the effect has to follow something in the game.

```json
{"name": "Ice hit", "length": 0.8, "layers": [
  {"name": "Flash", "kind": "part", "start": 0, "length": 0.15, "shape": "Ball",
   "size": [[0, 1], [1, 9, "out"]], "transparency": [[0, 0], [1, 1]], "color": "#eefaff"},
  {"name": "Shards", "kind": "part", "start": 0, "length": 0.7, "count": 16, "shape": "Wedge",
   "material": "Ice", "vary": 0.6, "aim": true, "size": [[0, [0.4, 0.4, 2]], [0.7, [0.4, 0.4, 2]], [1, 0]],
   "color": "#a8e4ff", "path": {"type": "burst", "radius": 9}},
  {"name": "Mist", "kind": "particles", "start": 0, "length": 0.1, "burst": 14,
   "texture": "rbxasset://textures/particles/smoke_main.dds",
   "props": {"Lifetime": [0.4, 0.7], "Speed": [6, 16], "Drag": 5, "SpreadAngle": [180, 180],
    "Size": [[0, 1], [1, 5]], "Transparency": [[0, 0.5], [1, 1]], "Color": "#d8f4ff"}},
  {"name": "Light", "kind": "light", "start": 0, "length": 0.3, "color": "#8fdcff",
   "brightness": [[0, 8], [1, 0, "out"]], "range": 20}
]}
```

- `start` and `length` are seconds. A setting that moves is a list of keys `[when, value, ease]`, `when` from 0 to 1 over the layer, `ease` one of linear, in, out, inout, step.
- Kinds: `particles` (`burst`, `rate`, `area`), `part` (`shape` or `mesh`, `count`, `stagger`), `beam` (`from`, `to`, `width`), `trail`, `light`, `sound`, `camera` (`from` and `look_at`, or only `shake`), `lighting` (`lighting`, `grade`, `bloom`; a key of `null` is what the place had), `figure` (a blocky body: `pose` holds a track per limb over one cycle, `cycles`, `smear`, `outline`).
- `path` moves the copies of a layer: `orbit` (`arc` degrees of it), `spiral` (`arms`), `pull`, `burst`, `sphere` (spread over a ball, a starry sky) or `scatter` (over a disc, up to `height`). A spiral's inside turns faster than its edge, except in a `looped` effect, where it turns whole: give it whole `turns` and the loop has no seam. `radius` and `tilt` take keys, `tilt` also `[x, y, z]`. `props` takes any other property by its Roblox name, sequences as `[[time, value]]` and colours as `"#rrggbb"`.
- A blast is layers, not one white ball: a flash of a tenth of a second, two or three `ForceField` balls of different colours growing at different speeds, thin blocks on a `burst` path with `"aim": true`, a few sparkles, then coloured smoke with dark smoke (`LightEmission` 0) in front of it. The dark is what gives a cloud its shape.
- Rings, runes and cuts are copies of a block with `"along": true` on an `orbit`: a ring is `count` blocks each `2 * pi * radius / count` long in z, a triangle is 3 long ones, a crescent is an `arc` with `"taper": 1` and a little `stagger`. A shockwave is a ring whose `radius` runs outwards while its blocks get thin.
- Lightning is a `beam` with `jag` (how far it strays), `count` bolts and `spread`. `flicker` makes a light or a beam burn unevenly.
- Rubble takes `tumble`, a galaxy or a crowd of sparks a `palette`. `mirror` is the height of a glossy floor: put a dark SmoothPlastic disc with `transparency` 0.3 there and every copy gets its reflection.
- The effect's origin is chest height, so the ground is at y -5. The starters are there to read: call with a `starter` and `show_recipe`. `supernova` and `eclipse` are whole cutscenes: dark, build, hold, collapse to a point, white flash, clouds, light back.
- Dim the world with the `lighting` group (`Brightness`, `Ambient`, `ClockTime`), not with a dark `grade`: what glows then stays bright.
- Change one thing at a time with `layer_changes`: `[{"name": "Mist", "burst": 8}]`. A wrong setting is refused with the list of what that layer takes.

## 10. Look at it

1. **`render_effect`** (rbx-native's MCP tool) runs your code in a scratch copy of the place and answers one sheet of pictures at the seconds you list. The place isn't touched, so try as often as you like and write the effect into the place only when it's right. `empty_stage` gives a plain floor. In Studio, use `screen_capture`. Take the wind-up, the hit, 0.1 s after, halfway through the fade and near the end. With a reference, set the same moments side by side.
2. Look on a dark background and on a bright one. Additive layers vanish against a daytime sky; if yours does, it needs a darker edge layer or smoke behind it.
3. Look from the player's camera distance, not from 5 studs away.
4. Ask in this order: is the shape clear in one frame? Is there one brightest moment? Three colours or fewer? Big, middle and small? Does it leave cleanly?
5. Change one thing at a time. Fix the timing before the colours, and both before adding a layer.

## Checklist

- [ ] Moment, shape, palette and beats written first.
- [ ] One brightest frame, with something darker just before it.
- [ ] Size and transparency are curves; nothing pops in or ends all at once.
- [ ] Big, middle and small elements; three colours or fewer.
- [ ] `LightEmission` and `LightInfluence` set on every emitter.
- [ ] Bursts use `Emit`; everything is cleaned up afterwards.
- [ ] Particles alive counted and within budget.
- [ ] Looked at in at least five moments, on dark and on bright.
