---
name: build-cinematic
description: Directing a long Roblox effect scene (ultimates, boss intros, transformations, a black hole, an eclipse, a supernova) where the world darkens, something huge builds up, bursts, and the world comes back. Covers the seven beats, camera cuts and shake, lighting and colour grade that restore exactly, silhouettes and rim light, mirror floors, motion paths (orbit, spiral, pull, burst), scrubbing by time so any moment can be checked, multiplayer rules, and phones. Pull it together with build-vfx for anything over about 3 seconds.
---

# Cinematic effect scenes

Goal: a scene of 5 to 25 seconds that feels directed. In the ones people share, particles are maybe a third of the work. The rest is darkness, timing, camera, and one simple huge shape.

`build-vfx` covers each single layer. This guide covers putting them on one timeline.

## 1. The seven beats

| Beat | Share of the time | What it does |
|---|---|---|
| 1. Darken | 5 to 10% | Daylight drops to near black. The world becomes a stage |
| 2. Promise | 15 to 20% | A few small things appear: stars, dust, a spark in the hand |
| 3. Build | 25 to 30% | The big shape forms and grows. Things lift, turn, get pulled in |
| 4. Hold | 5 to 10% | Everything at full size, nearly still. Let people look |
| 5. Collapse | 3 to 5% | It shrinks to a point. Almost silent, almost dark |
| 6. Burst | under 5% | The brightest frame of the whole scene, then streaks and debris |
| 7. Aftermath | 20 to 25% | Clouds, drifting sparks, slow camera. Then light and camera go back |

- Without beat 1 there's no contrast. Without beat 5 the burst is just another bright moment.
- **One hero shape,** readable as a black silhouette: a disc, a ring, a sphere. Everything else frames it.
- **One idea changes per beat.** If the camera cuts, the grade and the shape hold still for that moment.
- Two colours, one for the build and one for the burst, plus white and black.

Write the scene as a table first: time, what the camera sees, what moves, light, sound. Show it to the user before building when the scene is over 10 seconds.

## 2. Write the scene as a function of time

Never chain `task.wait` calls. You can't look at second 14 without sitting through 13 seconds, and one slow frame shifts everything after it. Give each layer a start and an end, and one function that puts the whole scene where it belongs at time `t`:

```lua
local Scene = {}
Scene.__index = Scene

function Scene.new(length)
	return setmetatable({ length = length, layers = {}, cues = {}, last = -1 }, Scene)
end

-- `at(k, t)` is called with k from 0 to 1 while the layer is running.
function Scene:layer(from, to, at)
	table.insert(self.layers, { from = from, to = to, at = at })
end

-- A cue happens once, when the clock passes it: an Emit, a sound, a cut.
function Scene:cue(when, act)
	table.insert(self.cues, { when = when, act = act })
end

function Scene:seek(t)
	for _, layer in self.layers do
		if t >= layer.from and self.last <= layer.to then
			layer.at(math.clamp((t - layer.from) / (layer.to - layer.from), 0, 1), t)
		end
	end
	for _, cue in self.cues do
		if cue.when > self.last and cue.when <= t then
			cue.act()
		end
	end
	self.last = t
end

local ease = {}
function ease.out(k) return 1 - (1 - k) ^ 3 end
function ease.into(k) return k ^ 3 end
function ease.both(k) return k * k * (3 - 2 * k) end

local orb = Instance.new("Part")
orb.Shape, orb.Anchored, orb.CanCollide = Enum.PartType.Ball, true, false
orb.Material, orb.Color = Enum.Material.Neon, Color3.fromRGB(255, 240, 220)
orb.Parent = workspace

local scene = Scene.new(6)
scene:layer(0, 3, function(k)
	orb.Size = Vector3.one * (0.5 + 11.5 * ease.out(k))
end)
scene:layer(3.6, 4, function(k)
	orb.Size = Vector3.one * (12 - 11.8 * ease.into(k))
end)
scene:layer(4, 4.25, function(k)
	orb.Size = Vector3.one * (0.2 + 40 * ease.out(k))
	orb.Transparency = k
end)

for t = 0, 6, 1 / 30 do
	scene:seek(t)
end
```

- In the game, a LocalScript calls `scene:seek(os.clock() - started)` from `RunService.PreRender`.
- To check a moment, `seek` there in small steps and take a picture. That's how you judge a scene without playing it all.
- A frame that arrives late still lands every layer in the right place, and a layer that ended in between still gets its last value (k = 1).
- Particles can't seek: they live on the engine's clock. Fire them as cues, and drive everything that must hit an exact frame with parts, meshes and beams.

## 3. Darken the world, and give it back

Read every value you touch before the first change and write back exactly those. A scene that forgets one leaves the server at midnight for that player.

```lua
local Lighting = game:GetService("Lighting")
local KEYS = { "Ambient", "OutdoorAmbient", "Brightness", "ExposureCompensation", "ClockTime",
	"EnvironmentDiffuseScale", "EnvironmentSpecularScale" }

local function keep()
	local saved = {}
	for _, key in KEYS do
		saved[key] = Lighting[key]
	end
	return function()
		for key, value in saved do
			Lighting[key] = value
		end
	end
end

local restore = keep()
local grade = Instance.new("ColorCorrectionEffect") -- its own, so removing it is the whole undo
grade.Name = "SceneGrade"
grade.Parent = Lighting

local dark = 1 -- 0 to 1, from the scene's clock
Lighting.Ambient = Color3.new(0.02, 0.02, 0.05)
Lighting.OutdoorAmbient = Color3.new(0.02, 0.02, 0.06)
Lighting.Brightness = 2 * (1 - dark)
grade.Contrast = 0.15 * dark
grade.TintColor = Color3.new(1, 1, 1):Lerp(Color3.fromRGB(205, 210, 255), dark)

restore()
grade:Destroy()
```

- Do it on the client, so only the players watching see it. If the game's own scripts drive a day cycle, pause them locally or they will fight you.
- Restore in one place, called on the normal end, on a skip, on death and on leaving. Test all four.
- Keep a thin bright line at the horizon. It separates ground from sky, and silhouettes need something to stand on.
- Near black isn't black: figures at about 3% brightness with a lit edge still read.

## 4. Silhouettes and rim light

In a dark scene characters are shapes, not faces.

- Put the bright thing **behind** the character as seen from the camera. That alone draws a rim.
- Add a `Highlight` with `FillTransparency` 1 and a thin warm outline for a guaranteed edge, in the colour of the light source.
- One strong light near the hero shape, `Shadows` on. Turn off everything else.
- Give the character a pose that reads as a cutout: arms away from the body, legs apart.

## 5. Camera

- Three to six shots. Each has one job: where we are (wide), who does it (medium, low, from behind), what it is (wide, hero shape centred), what it did (wide, slow pull back).
- **Low camera, big thing.** At 2 or 3 studs from the ground, looking up, everything grows.
- Cut on movement, never in the middle of a hold. Move slowly inside a shot, 2 to 6 studs over its length. A camera that never moves looks like a bug.
- **Field of view** says speed: 70 is normal, 50 to 55 makes the hero shape loom, a jump to 85 or 90 at the burst that settles back over half a second sells the blast.
- **Shake** is short: strongest at the burst, gone within 0.6 s, mostly rotation (up to 1.5 degrees), smooth noise rather than random jumps. None when `GuiService.ReducedMotionEnabled` is on.
- Take over with `CameraType` `Scriptable` and put the old type and field of view back in the same restore function. Shots must not go through walls: raycast from subject to camera and come closer when it hits.

## 6. A mirror floor

Roblox has no planar reflection, and a mirror doubles the size of any scene. Fake it:

1. A large flat floor, dark, smooth, about 0.15 to 0.3 transparent.
2. A copy of the hero shape below it, flipped over the floor's height. Position `(x, 2h - y, z)`; for a tilted ring, mirror the orientation too.
3. Dim the copy to 40 to 60%, and update it from the same `seek` call.
4. Add a faint ripple: two slowly scrolling, very transparent textures on the floor. Small sideways offsets on slices of the copy break it up like water.

Mirror only the hero shape, the brightest layer and the characters. Reflecting everything doubles the cost and nobody sees the difference.

## 7. Motion paths

Positions computed from `t` look designed; physics looks random. Use physics for debris only.

```lua
-- Where a piece is, k from 0 to 1. `i` is its number, so each one differs but never changes.
local GOLDEN = 2.399963
local path = {}
function path.orbit(i, k, radius, tilt)
	local a = i * GOLDEN + k * 6.28318
	return CFrame.Angles(tilt, 0, 0):VectorToWorldSpace(Vector3.new(math.cos(a), 0, math.sin(a)) * radius)
end
-- A galaxy arm: angle grows with distance from the middle, and the inside turns faster.
function path.spiral(i, k, count, arms, radius)
	local out = math.sqrt(i / count)
	local a = (i % arms) * 6.28318 / arms + out * 4.5 + k * (2.5 - 1.7 * out) * 6.28318
	local lift = (math.noise(i * 0.71, 3.3) * 0.06) * radius * (1 - out)
	return Vector3.new(math.cos(a) * out * radius, lift, math.sin(a) * out * radius)
end
-- Pulled into a point: slow at first, then very fast, turning more the closer it gets.
function path.pull(from, k)
	local s = 1 - k ^ 4
	return CFrame.Angles(0, k * k * 7, 0):VectorToWorldSpace(from * s)
end
-- Thrown outward: full speed at once, then drag.
function path.burst(i, k, radius)
	local y = 1 - 2 * ((i * 0.618034) % 1)
	local r = math.sqrt(1 - y * y)
	return Vector3.new(math.cos(i * GOLDEN) * r, y, math.sin(i * GOLDEN) * r) * radius * (1 - (1 - k) ^ 4)
end

for i = 1, 40 do
	local star = Instance.new("Part")
	star.Anchored, star.CanCollide, star.CanQuery, star.CanTouch = true, false, false, false
	star.CastShadow, star.Material = false, Enum.Material.Neon
	star.Size = Vector3.new(0.15, 0.15, 0.6 + (i % 5) * 0.3)
	local here, ahead = path.spiral(i, 0.2, 40, 2, 30), path.spiral(i, 0.21, 40, 2, 30)
	star.CFrame = CFrame.lookAt(here, ahead) + Vector3.new(0, 20, 0)
	star.Parent = workspace
end
```

- Point long thin pieces along their own path (as above): it reads as motion blur.
- For hundreds of moving parts use `workspace:BulkMoveTo` once a frame, not one `CFrame` write each. For thousands use emitters locked to a spinning attachment.
- Victims and debris follow the same pull, a little late, each with its own spin.

## 8. Hero shapes

- **Black hole:** a pure black, unlit ball. All the effect is around it: a thin white-hot ring, a wide tilted disc of streaks, a second ring bent up over the top. Keep the ball clean; one bright pixel inside kills it.
- **Planet:** a sphere with a swirling surface: two textures scrolling at different speeds, a brighter edge, a soft halo behind. It rises slowly, cut by the floor line.
- **Rune ring:** thin gold rings, two or three, turning against each other at different speeds, with tick marks. Reveal by sweeping round, not by fading in.
- **Eclipse:** the planet goes black while its rim burns. Change over 0.3 s, and dim everything else at the same time.
- **Supernova:** 0.1 s of white core filling a third of the frame, long thin rays, then layered clouds in two colours drifting outward for 3 to 5 s.

## 9. Playing it in a real game

- The server decides who is hit and when, and tells clients to play the scene with a start time (`workspace:GetServerTimeNow()`). Clients seek to the right place, so someone arriving late joins in the middle.
- Players it isn't about must be able to keep playing. Full camera and lighting only for the caster, the victims and people close by; everyone else sees the hero shape in the world.
- Always skippable on the second viewing. Never lock controls for longer than the scene.
- **Phones:** keep the beats, camera and grade, which cost nothing. Drop the mirror, halve the streaks, use one cloud layer. Choose by `UserInputService.TouchEnabled` and measured frame time.
- No more than 3 flashes a second. Offer a reduced version when `ReducedMotionEnabled` is on: no shake, no field of view jump, a soft flash.

## 10. Check it

1. Take a picture of the middle of each beat from the scene's own camera: `render_effect` (rbx-native's MCP tool) with the beats' times and no `camera_position`, so it sees what your camera code shows. In Studio, seek there and use `screen_capture`. Put them side by side with the reference's frames if there is one.
2. Look at them small, thumbnail size. Each beat must be told apart at a glance, and the burst must be the brightest.
3. Convert to grey in your head: does the hero shape still stand out?
4. Play once at full speed. Count seconds: does any beat feel long? Cut it by a third.
5. After the end, compare `Lighting`, camera and instance count with before. Nothing may be left over.

## Checklist

- [ ] The scene table (time, camera, movement, light, sound) was written first.
- [ ] Everything runs from one clock with `seek`; no chained waits.
- [ ] Dark before, quiet just before the burst, one brightest frame.
- [ ] One hero shape that reads as a silhouette.
- [ ] Lighting, camera and controls restored on end, skip, death and leaving.
- [ ] Mirror and paths only on what's visible; parts moved in bulk.
- [ ] Reduced motion and phone versions exist.
- [ ] A picture of every beat was looked at.
