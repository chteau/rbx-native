---
name: animate-from-reference
description: Making a Roblox character or creature move well (runs, walks, attacks, idles, dashes, emotes), alone or matched to a reference clip. Covers reading a clip into key poses, matching pose by pose from the same camera, timing and spacing, contact and passing poses, overlap, smear frames for fast limbs, building a KeyframeSequence by script, loops without a hitch, and side-by-side checks. Pull it before animating a rig by hand or from a video. For tweens and playback code use animation.
---

# Animating from a reference

Goal: motion that looks intended at full speed and holds up frame by frame. Poses carry it, then timing, then detail. Curves can't save a weak pose.

`animation` covers tweens, tracks, priorities and replication. This guide covers the motion itself.

## 1. Read the clip before touching the rig

You need frames as images. If you can't get them, ask the user for a few stills or a contact sheet, and never describe a clip you haven't seen.

1. **Find the loop or the action:** first frame, last frame, frames per second. Clips posted online are often slowed down or repeated; note both, or you'll copy the wrong speed.
2. **Lay out 12 to 20 frames** evenly over one cycle, with times written on them.
3. **Pick the key poses,** the ones where direction changes. A run has four per step: contact, down, passing, up. An attack has anticipation, strike, overshoot, settle.
4. **Write each pose as angles** in a table: torso lean, torso twist, head, each upper arm and leg (forward/back, out), each elbow and knee, height of the hips. Estimate to about 10 degrees.
5. **Note the camera:** side, front, three-quarter. Angles pointing at the camera can't be read from one view. Say which ones you are guessing.

A reference is for learning the motion. If it's another creator's animation, make the user their own version of it unless they have the right to a copy, and say who made the original.

## 2. Pose first

Set the key poses with no in-betweens (constant easing) and fix them before anything else.

- **Line of action:** one curve from the head through the spine to the back foot. A run leans 10 to 25 degrees, a sprint more. A straight vertical spine is why most Roblox runs look stiff.
- **Hips lead.** Move and turn the hips first; chest turns the opposite way; head looks where it's going.
- **Opposites:** left arm forward with the right leg. Shoulders twist against hips.
- **No twins:** the two arms never do exactly the same thing mirrored at the same moment.
- **Silhouette:** fill the figure with black in your head. If an arm vanishes into the body, move it out.
- **Weight:** the hips drop just after contact and rise at the passing pose. No height change means no weight.
- **Feet that touch the ground stay on it.** A planted foot moves back at exactly the ground's speed. Work out the ground speed: stride length divided by cycle time, and compare with `WalkSpeed`.

**Blocky R6-style bodies** have no elbows or knees to help. Push the angles 20 to 30% further, use the torso and whole-limb swings, and move limbs slightly out of their sockets when the pose needs it. On an R15 rig with blocky parts, bend elbows and knees less than feels right, because the blocks cut into each other past about 90 degrees.

## 3. Timing and spacing

| Motion | One cycle |
|---|---|
| Walk | 0.9 to 1.1 s |
| Run | 0.55 to 0.7 s |
| Sprint, cartoon run | 0.35 to 0.5 s |
| Light attack | 0.1 s wind-up, 0.05 s strike, 0.25 s settle |
| Heavy attack | 0.35 s wind-up, 0.07 s strike, 0.5 s settle |
| Idle breath | 2.5 to 4 s |

- **Spacing is speed.** Poses close together are slow, far apart are fast. A strike crosses most of its distance in one or two frames.
- **Hold the extremes.** One or two frames at the furthest point give the eye time to read it.
- **Hit stop:** freeze both bodies 0.04 to 0.08 s at impact. Nothing sells a hit more cheaply.
- Use linear or cubic between contact frames, ease out into holds, never the same easing on everything.

## 4. Overlap

After the poses work, shift the followers later:

- Hips, then chest 1 to 2 frames later, then shoulders, upper arm, lower arm, hand. The same for head, hair, tail, cape.
- Whatever stops last overshoots a little (5 to 10% of its travel) and comes back.
- Do it by moving keys in time, not by adding new ones.

## 5. Smear frames

At 24 to 30 frames a second a fast limb jumps from place to place. A smear fills the gap for a frame or two and reads as speed.

- **When:** a limb that moves more than its own length between two frames. Never on slow motion, and never held for more than 2 frames (3 at 60 a second).
- **How, from simple to strong:**
  1. Stretch the limb along its path, 1.3 to 2 times, and thin it by the same factor.
  2. Swap the limb for a curved mesh that covers the arc it travelled, thin and ragged at the tail end, in the limb's own colours.
  3. For spins, replace the whole lower body with torn curved bands around the axis, two or three layers, for 2 to 4 frames.
- Build the arc from the real motion: sample the limb's two ends at the frame before and after, sweep between them, taper towards the old position.
- Keep the head and one limb solid, so there's still a character in there.
- Animations can't swap meshes by themselves. Show and hide the smear parts from an animation marker (`GetMarkerReachedSignal`), and always hide them again when the track stops, whatever stopped it.
- A mesh needs an asset to work in a live game, so ask before uploading.

## 6. Build it

With rbx-native's `edit_animation` the table from step 1 goes in as poses, feet as `reach`, and it answers the pictures to compare (`animate-with-poses`). Without it, by script:

Tables at the top, one build function, so a refit is a rerun:

```lua
-- Angles in degrees: pitch, yaw, roll for each part. Times in seconds.
local LENGTH = 0.6
local POSES = {
	{ t = 0.00, LowerTorso = { -14, 6, 0 }, LeftUpperLeg = { 52, 0, 0 }, LeftLowerLeg = { -18, 0, 0 },
		RightUpperLeg = { -38, 0, 0 }, RightLowerLeg = { -55, 0, 0 } },
	{ t = 0.15, LowerTorso = { -17, 0, 0 }, LeftUpperLeg = { 8, 0, 0 }, LeftLowerLeg = { -28, 0, 0 },
		RightUpperLeg = { 18, 0, 0 }, RightLowerLeg = { -95, 0, 0 } },
}
-- parent of each part in the pose tree, R15
local PARENT = {
	LowerTorso = "HumanoidRootPart", UpperTorso = "LowerTorso", Head = "UpperTorso",
	LeftUpperLeg = "LowerTorso", LeftLowerLeg = "LeftUpperLeg", LeftFoot = "LeftLowerLeg",
	RightUpperLeg = "LowerTorso", RightLowerLeg = "RightUpperLeg", RightFoot = "RightLowerLeg",
	LeftUpperArm = "UpperTorso", LeftLowerArm = "LeftUpperArm", LeftHand = "LeftLowerArm",
	RightUpperArm = "UpperTorso", RightLowerArm = "RightUpperArm", RightHand = "RightLowerArm",
}

local function mirrored(pose, t)
	local other = { t = t }
	for part, a in pose do
		if part ~= "t" then
			local name = part:gsub("^Left", "@"):gsub("^Right", "Left"):gsub("^@", "Right")
			other[name] = { a[1], -a[2], -a[3] }
		end
	end
	return other
end

local function build(poses, length)
	local sequence = Instance.new("KeyframeSequence")
	sequence.Loop, sequence.Priority = true, Enum.AnimationPriority.Movement
	local function keyframe(pose, t)
		local frame, made = Instance.new("Keyframe"), {}
		frame.Time = t
		local function get(part)
			if made[part] then return made[part] end
			local p = Instance.new("Pose")
			p.Name, p.Weight = part, pose[part] and 1 or 0
			local a = pose[part]
			if a then p.CFrame = CFrame.Angles(math.rad(a[1]), math.rad(a[2]), math.rad(a[3])) end
			made[part] = p
			p.Parent = PARENT[part] and get(PARENT[part]) or frame
			return p
		end
		for part in pose do
			if part ~= "t" then get(part) end
		end
		frame.Parent = sequence
	end
	for _, pose in poses do keyframe(pose, pose.t) end
	for _, pose in poses do keyframe(mirrored(pose, 0), pose.t + length / 2) end
	keyframe(poses[1], length) -- the last frame is the first one, or the loop hitches
	return sequence
end

local run = build(POSES, LENGTH)
run.Name = "Run"
run.Parent = game:GetService("ServerStorage")
```

- The sign of an angle depends on the rig's joints. Set one limb to 45 degrees, look, and only then fill in the tables.
- Half a cycle mirrored gives the other half for free, and keeps left and right equal.
- Playing it in a live game needs a published animation id. Publishing puts it on the user's account: ask first. In rbx-native the Animation Editor can load and play the sequence without that.

## 7. Compare side by side

1. Put the camera where the reference's was: same side, same height, same distance.
2. Capture your rig at the same times as the frames you laid out (`render_effect` with those `times` does it in one call). Two rows: reference above, yours below.
3. Go pose by pose and write differences as angles ("torso 8 degrees too upright at 0.15"). Fix the worst three, capture again.
4. Order: torso lean, hips' height, legs, arms, head, smears.
5. Then play at full speed, from the front and from behind too. A pose that matches from the side can be broken from the front.
6. Check the loop: capture the last frame and the first. They must be the same picture.

Report what matches, what you guessed and what still differs. "Identical" is only true when you compared every frame.

## Checklist

- [ ] Saw the reference as frames, with times and real speed.
- [ ] Key poses in a table, approved before any in-between.
- [ ] Lean, twist, weight; planted feet don't slide at the real `WalkSpeed`.
- [ ] Extremes held; strikes cross in one or two frames.
- [ ] Followers are later than leaders.
- [ ] Smears last 1 or 2 frames and always go away.
- [ ] Loop closes; checked from the side, front and back.
- [ ] Two-row comparison looked at, differences reported.
