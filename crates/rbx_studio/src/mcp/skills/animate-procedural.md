---
name: animate-procedural
description: Characters that react instead of replaying a clip - look-at and foot IK with IKControl, leaning and springs on joints, layered tracks with weights, active ragdolls that try to stay up, hits that move only the limb they land on, stumbles, falls and getting back up, NPC body language and level of detail for crowds. Pull it for ragdolls, GTA-like physics, hit reactions, recoil, aiming, head tracking, or when animations look stiff or slide on the floor. For keyframed moves use animate-from-reference; for tracks and priorities use animation.
---

# Procedural character motion

A clip knows what the body does; it doesn't know the stairs, the bullet or the person walking past. Layer the two: clips for intent, code for contact. Build one layer at a time and look at each alone.

## The layers, from the bottom

1. **Base clip:** idle, walk, run, with the speed matched to the ground. `track:AdjustSpeed(speed / clipSpeed)`; feet that slide are the first thing people notice.
2. **Upper body clip** at a higher priority with only the arms and torso keyed: hold, aim, carry, phone.
3. **Offsets on joints** (lean, recoil, breath, flinch), written each frame after the Animator.
4. **IK** last, so the hand is on the wheel and the foot on the step whatever the layers below did.
5. **Physics** takes over only when balance is lost.

## Offsets that sit on top of a clip

The Animator writes `Motor6D.Transform` (or `AnimationConstraint.Transform`) every frame. Multiply onto it in `RunService.PreSimulation`, which runs after the Animator and before physics. Never write `C0` for this: it replicates, and it doesn't reset itself.

A spring makes any offset feel like a body. This one is stable at any frame rate:

```lua
local Spring = {}
Spring.__index = Spring

-- `speed`: how fast it comes back (8 a heavy torso, 20 a head, 30 recoil).
-- `damping`: 1 never overshoots, 0.4 wobbles.
function Spring.new(speed, damping)
	return setmetatable({ speed = speed, damping = damping, at = Vector3.zero, moving = Vector3.zero }, Spring)
end

function Spring:push(kick)
	self.moving += kick
end

function Spring:step(goal, dt)
	local w, z = self.speed, self.damping
	-- Implicit Euler: a long frame can't make it explode.
	local f = 1 + 2 * dt * z * w
	local a = w * w * dt
	local inverse = 1 / (f + dt * a)
	local at = (f * self.at + dt * self.moving + dt * a * goal) * inverse
	self.moving = (self.moving + a * (goal - self.at)) * inverse
	self.at = at
	return at
end

local lean = Spring.new(10, 0.7)
for _ = 1, 60 do lean:step(Vector3.new(0, 0, 0.2), 1 / 60) end
assert(math.abs(lean.at.Z - 0.2) < 0.02)
```

- **Lean** into acceleration, not speed: the goal is the change in velocity, in the character's own space, times about 0.01, at most 15 degrees.
- **Turning:** the head goes first, the chest 0.1 s later, the hips last.
- **Recoil and flinch** are a `push` on a spring whose goal is zero. Never tween them: a second hit during the first has to add up.

## IK

```lua
local rig = Instance.new("Model")
local humanoid = Instance.new("Humanoid", rig)
local head, chest, target = Instance.new("Part", rig), Instance.new("Part", rig), Instance.new("Attachment")
target.Parent = workspace:FindFirstChildOfClass("Terrain") or chest

local look = Instance.new("IKControl")
look.Type = Enum.IKControlType.LookAt
look.ChainRoot, look.EndEffector, look.Target = chest, head, target
look.SmoothTime = 0.15
look.Weight = 0.8
look.Parent = humanoid
```

- **Look at:** `LookAt` from the chest to the head. Turn `Weight` down to 0 as the target goes past 70 degrees to the side, or the neck breaks. People look at what moves, what is loud and who talks to them, and look away again after 1 to 3 seconds.
- **Hands:** `Position` or `Transform` from the upper arm to the hand, the target an attachment on the thing held. Give elbows and knees a `Pole` in front of or behind them, or they flip.
- **Feet:** ray down from above each foot; the target is the hit point, the weight 1 while the clip has the foot down and 0 while it swings. Lower the hips by the lower foot's drop. Only for characters near the camera.

## Ragdolls that try

A corpse is not a ragdoll. What reads as alive is a body that loses its balance and does something about it.

**Build the joints once, at spawn, off.** For every `Motor6D`: a `BallSocketConstraint` between two attachments at the joint, `LimitsEnabled`, disabled. Real limits matter more than anything else:

| Joint | Cone | Twist |
|---|---|---|
| Neck | 35 | -40 to 40 |
| Waist | 25 | -30 to 30 |
| Shoulder | 100 | -60 to 60 |
| Elbow, knee | hinge, 0 to 135 | |
| Hip | 60 | -30 to 30 |
| Wrist, ankle | 30 | -10 to 10 |

**Switch without a pop:** note each part's velocity, disable the motors, enable the sockets, then give the velocities back. Collide limbs with the world, not with the parts they are joined to (`NoCollisionConstraint`). `Humanoid:ChangeState(Physics)` with the body, not the server, owning the state; the network owner of the root does the switch.

**Muscle:** an `AlignOrientation` per joint in one-attachment-to-another mode, `RigidityEnabled` off, aimed at a pose, whose `MaxTorque` is the strength. All of the behaviour is that one number over time and the pose it aims for:

| Moment | Pose | Strength |
|---|---|---|
| Hit, still up | the running clip, the limb hit left out | 1, that limb 0.1 for 0.4 s |
| Losing balance | arms out, a step toward the fall | 0.6 |
| Falling | arms toward the ground, chin in, knees bent | 0.4 |
| Landed | curl round the hit | 0.25, down to 0.1 in 2 s |
| Out cold or dead | none | 0.02, never 0: a body with no tone looks like a bag |

**Balance** is one test: is the middle of mass, plus velocity times 0.3 s, still over the feet? Inside: keep standing. Just outside: step a foot there (a stumble). Far outside, or three steps in a row: fall.

**Hits land somewhere.** Push the part that was hit, at the point it was hit, along the shot; the rest follows through the joints. Then react by part: a leg gives way and the walk becomes a limp, an arm drops what it holds, a stomach folds the body over it, a shoulder spins it, a head ends it. Use the part's mass for the push (`part:ApplyImpulseAtPosition(direction * speed * part.AssemblyMass, point)`) with a speed of 5 to 20, or bodies fly like toys.

**Getting up:** wait until the root moves under 1 stud/s for 0.7 s. Which clip depends on whether the chest faces up or down. Set the root over the hips on the ground, record every joint, switch back to motors, and blend from the recorded pose to the clip over 0.3 s.

## Crowds that look like people

- **Give way early:** look at where both will be in 1.5 s, not at where they are; whoever is on the other's right goes behind. Slow down before turning.
- **Nobody walks through a gap that is too narrow** or stops dead in a doorway. Queue, or go round.
- **Vary three things** per person and no more: speed (within 15%), size (within 5%), idle clip offset (random `TimePosition`). Crowds in step look fake at once.
- **Reactions spread:** one shot makes the nearest flinch at once, the next look round 0.2 to 0.5 s later, and the far ones run because the others do. Give each a random reaction time.

## What it costs

- Joint offsets and IK: within 60 studs of a camera, else clips only.
- Active ragdolls: about ten at a time. The oldest goes limp, then anchors once still.
- One loop over all characters, never one `Heartbeat` connection each.
- The client that sees it does the cosmetic part; the server decides who fell and why.

## Look at it

`render_effect` with `execute_luau`-style code shows a fall as a strip of pictures; take one every 0.1 s for the first second. Check in order: does the push come from the right side, do the limbs stay inside their limits, does the head avoid the ground, does it come to rest without trembling. Trembling means strength is fighting a limit or a collision: lower it as the body slows down.

## Checklist

- [ ] Feet match the ground speed.
- [ ] Offsets are springs, written after the Animator, never in `C0`.
- [ ] Joint limits set; no pop when physics takes over.
- [ ] The part that is hit is the part that reacts.
- [ ] Bodies come to rest, get up, and are cleaned up.
- [ ] Seen from the side, as a strip, at normal speed.
