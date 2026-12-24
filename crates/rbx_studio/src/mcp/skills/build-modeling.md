---
name: build-modeling
description: Modeling detailed Roblox builds out of Parts, WedgeParts, CornerWedgeParts, cylinders and MeshParts at an expert level (masonry, timber framing, framed windows, shingled roofs, faceted nature, props), with the rbxnative.build helpers and detail kit, the rbxnative.check.build linter a build must pass (including plain-face detection), when to cut with unions, part budgets, naming, and grouping into Models with a PrimaryPart and a sensible pivot. Pull it before building any prop, building or vehicle out of parts; pull build-world-feel too for any place a player stands in.
---

# Build modeling

Goal: builds an experienced Roblox builder would be proud of, even when they're made only of parts. Players expect detail, variety and life: a wall has a stone base, trim, beams and windows with frames and panes, not a flat slab with a hole; a tree is a faceted cluster of angled blocks, not a ball on a stick. The "2010 Roblox" look (big plain boxes, spheres, flat colours, everything on a grid) is spotted the moment a player joins. Before building a place a player stands in, pull `build-world-feel` and write its brief: the detail has to serve a story, or it's just noise.

Choose a style and keep it everywhere (see `build-world-feel` section 8): stylized timber and stone, a studded toy look, faceted low-poly, a realistic city, greebled sci-fi. Kenney's CC0 kits (https://kenney.nl/assets/category:3D) are a good reference for clean shape language and kit structure, but they're one style among many, and their plainness is not the target detail level.

Pull `build-color-and-materials` for colours and `build-modular-kits` when the piece belongs to a kit.

## How to build here

- Build with `execute_luau`, `datamodel_type: "Edit"`. One call per object keeps each one a single undo step and a short script you can rerun.
- Look at it with `screen_capture` (`camera_position` and `look_at_position` in studs, both or neither), from at least two angles: a 3/4 view from above and a player's eye view about 5 studs up.
- Find what exists with `search_game_tree` (`path: "Workspace"`, `instance_type: "Model"`) and check one with `inspect_instance` before editing it.
- Before a big or risky step, take a `snapshot` (`name` it after the step). `restore` puts the place back as one undo step if the result is wrong, and you can compare two takes by restoring between them.
- Save with `save_place` when the user is happy.

## The helpers and the checker

`execute_luau` has `rbxnative.build` and `rbxnative.check` (rbx-native only, also in the Command Bar). Use them instead of computing CFrames by hand: hand-written offsets are where floating trims, gaps and sunk parts come from.

```lua
local B, C = rbxnative.build, rbxnative.check
local base = B.part{ size = Vector3.new(6, 1, 4), at = Vector3.new(0, 0.5, 0), color = "#6b4f3a", material = "Wood", name = "TableTop" }
base.CFrame += Vector3.new(0, 2.5, 0) -- lift the top to table height
B.legs(base, { size = 0.5 }) -- four legs, down to the floor
local lamp = B.part{ size = Vector3.new(1, 2, 1), shape = "Cylinder" }
B.placeOn(lamp, base) -- centred on the top face, flush
```

- `B.part{size, at|cframe, rotation (degrees), color ("#hex", Color3 or BrickColor name), material, shape ("Block", "Cylinder", "Ball", "Wedge", "CornerWedge"), name, parent}`: anchored, smooth surfaces, snapped to a 0.05 grid (`grid = false` keeps exact values).
- `B.placeOn(thing, target, {face, align, offset, gap})`: flush on a face of a part or model, centred or against an edge (`align` -1..1 per axis), following the target's rotation.
- `B.stack(things)`, `B.array(thing, count, step)`, `B.mirror(thing, "X"|"Y"|"Z", at)`.
- `B.wall{from, to, height, thickness, openings = {{at, width, height, sill}}}`: a wall as solid segments around doors and windows (doors default to 4 x 7.5, roomy for R15).
- `B.stairs{from, to, width, rise}`, `B.roof{over, pitch, overhang, kind = "gable"|"flat"}`, `B.bevel(part, {size, edges})`.
- Whole pieces that can't come out wrong, prefer them to assembling by hand:
  - `B.room{at, size (inside X, wall height Y, Z), thickness, floor = {color, material}, walls = {...}, doors = {{side = "Front", at, width, height}}, windows = {{side, at, width, height, sill}}, roof = {kind, pitch, color} or false, trim = true}`: a closed room in one call, corners sealed, openings trimmed, roofed.
  - `B.legs(top, {size, inset, count = 4 or 6})`: a leg under every corner, down to the surface below. Every table, bench and stool stands on these.
  - `B.trim(wall)`: frames every door and window of a `B.wall`, with a ledge under windows.
  - `B.fence({points}, {height, spacing, rails})`: posts and rails along a path, for fences and railings.
  - `B.surfaceBelow(part)`: the Y of the top face under a part.
- `B.group(name, things, primary)`: a Model with its pivot at the bottom centre.
- `B.views(target)`: five `screen_capture` cameras (3/4, front, side, top, player eye). Capture every one. In rbx-native, `render_sheet` with the model's path gives six sides in one call; still take the player eye one.

`C.build(root)` lints what you built: `floating`, `unbalanced` (resting on supports that aren't under its centre), `zfight` (coplanar faces of different colours), `gap` (hairlines under 0.05), `deep_overlap`, `thin`, `tiny`, `off_grid` (block sizes), `unanchored`, `invisible_collider`, `door` (an opening an R15 can't walk through), `budget`. It returns `{ok, summary, counts, issues = {{kind, path, detail}}}`; print `summary` and the issues. Options: `{ignore = {floating = true}}` skips a kind on purpose (an obby's platforms float by design, say so in one line), `budget = 800` warns past that many parts, `ground = Y` when the floor isn't the lowest part. Ignore a kind only when the whole build means it; otherwise fix the part.

**A build is done only when `C.build` reports `ok` (or every remaining issue is deliberate and you say why) and you have looked at all five views.** Run it after every object, not once at the end: fixing one table is cheap, untangling a house is not.

## Shape language

- Start from the silhouette. Block the whole object in 3 to 6 boxes, capture it, and only add detail once the outline reads. If it is unclear in silhouette, no colour will save it.
- Exaggerate: thicker legs, bigger heads on lamps, deeper roofs, chunky trims. Toy-like proportions read better on a phone than realistic ones.
- Vary sizes in steps. Pair big, medium and small pieces (roughly 1 : 0.5 : 0.2); avoid many parts of almost the same size.
- Keep thickness: nothing thinner than 0.2 studs unless it is a decal-like trim. Paper-thin walls flicker and vanish at a distance.
- Snap sizes and positions to a grid (0.25, 0.5 or 1 stud). Odd values like 3.137 make later pieces impossible to line up.

## Fake bevels and chamfers

Roblox parts have hard edges. Kenney's look comes from chamfered edges and soft corners, so fake them where the eye goes:

- Chamfer a top edge with a thin `WedgePart` along it, or by placing the box 0.2 lower and capping it with a slightly smaller box (a stepped edge reads as a bevel from afar).
- A darker trim strip (0.2 thick) along the base of a wall or the rim of a table does more than a real bevel.
- Round things are cylinders: a `Part` with `Shape = Enum.PartType.Cylinder` has its axis along its own X, so turn it with `CFrame.Angles(0, 0, math.rad(90))` to stand it up.
- Spend wedges only on hero pieces and roof lines; a bevel on every box multiplies the part count.

## Cutting and joining: unions

`execute_luau` has Roblox's boolean methods, and they behave as in Studio: the result is a new `UnionOperation` (an `IntersectOperation` for `IntersectAsync`), unparented, and the parts you passed stay where they were. Parent the result and destroy the parts yourself.

- `base:SubtractAsync({cutter, ...})` carves the cutters out of `base`: doorways, windows, arches, a bowl.
- `base:UnionAsync({part, ...})` merges parts into one solid that moves, colours and collides as one.
- `base:IntersectAsync({part, ...})` keeps only the overlap: a rounded tile from a block and a cylinder.

```lua
local wall = Instance.new("Part")
wall.Name = "Wall"
wall.Anchored = true
wall.Size = Vector3.new(12, 10, 1)
wall.CFrame = CFrame.new(0, 5, 0)
wall.Color = Color3.fromHex("#8f8577")
wall.Parent = workspace

local hole = Instance.new("Part")
hole.Size = Vector3.new(4, 7, 3) -- deeper than the wall so the cut goes all the way through
hole.CFrame = CFrame.new(0, 3.5, 0)
hole.Parent = workspace

local cut = wall:SubtractAsync({ hole })
cut.Name = "Wall_Door"
cut.Anchored = true
cut.Parent = workspace
wall:Destroy()
hole:Destroy()
print(cut.ClassName, cut.Size)
```

When to use them:

- A union is one draw call, but it has many triangles and its own collision mesh. Use one for a hero piece or a shape parts can't fake (an arch, a round window, a cut-away corner), not for every box.
- A wall that repeats down a whole street is cheaper framed: left, right and lintel parts, like `build-modular-kits` does.
- Make a cutter thicker than the part it cuts. A cutter that only touches a face leaves a paper-thin skin.
- Collision follows `CollisionFidelity`. Set `cut.CollisionFidelity = Enum.CollisionFidelity.PreciseConvexDecomposition` when players must walk through the opening; the default hulls can block a doorway.
- `UnionAsync` takes the base part's properties (colour, material) for the whole result. Faces keep their own part's colour only when `UsePartColor` is off.
- People do the same by hand from the Model tab: Union (Ctrl+Shift+G), Negate (Ctrl+Shift+N), Intersect (Ctrl+Shift+I) and Separate (Ctrl+Shift+U).

For anything organic or smoothly curved, model it in Blender and bring it in as a MeshPart (see `build-importing-assets`).

## Recipe: a low-poly lamp post

```lua
local function part(class, name, size, cframe, color, parent)
	local p = Instance.new(class)
	p.Name = name
	p.Anchored = true
	p.Size = size
	p.CFrame = cframe
	p.Color = Color3.fromHex(color)
	p.Material = Enum.Material.SmoothPlastic
	p.TopSurface = Enum.SurfaceType.Smooth
	p.BottomSurface = Enum.SurfaceType.Smooth
	p.Parent = parent
	return p
end

local origin = CFrame.new(0, 0, 0)
local model = Instance.new("Model")
model.Name = "LampPost"

local base = part("Part", "Base", Vector3.new(2, 0.6, 2), origin * CFrame.new(0, 0.3, 0), "#3d4451", model)
part("Part", "BaseTrim", Vector3.new(1.6, 0.3, 1.6), origin * CFrame.new(0, 0.75, 0), "#525c6b", model)
local pole = part("Part", "Pole", Vector3.new(9, 0.6, 0.6), origin * CFrame.new(0, 5.4, 0) * CFrame.Angles(0, 0, math.rad(90)), "#3d4451", model)
pole.Shape = Enum.PartType.Cylinder
part("Part", "Head", Vector3.new(1.8, 1.2, 1.8), origin * CFrame.new(0, 10.5, 0), "#3d4451", model)
local glow = part("Part", "Lamp", Vector3.new(1.4, 0.8, 1.4), origin * CFrame.new(0, 9.7, 0), "#ffe6a8", model)
glow.Material = Enum.Material.Neon
part("WedgePart", "CapFront", Vector3.new(1.8, 0.5, 0.9), origin * CFrame.new(0, 11.35, -0.45), "#525c6b", model)
part("WedgePart", "CapBack", Vector3.new(1.8, 0.5, 0.9), origin * CFrame.new(0, 11.35, 0.45) * CFrame.Angles(0, math.rad(180), 0), "#525c6b", model)

local light = Instance.new("PointLight")
light.Range = 16
light.Brightness = 1.5
light.Color = Color3.fromHex("#ffd9a0")
light.Parent = glow

model.PrimaryPart = base
model.WorldPivot = origin
model.Parent = workspace
print(model.Name, #model:GetChildren(), "parts")
```

A `WedgePart` slopes down towards its -Z face; turn it 180 degrees about Y to face the other way.

## Grouping, pivots and names

- Every object is a `Model`. Set `PrimaryPart` to its base (the part that touches the ground) and `WorldPivot` to the point you want to place it by: bottom centre for props, the kit corner for modular pieces.
- Place and move it with `model:PivotTo(cframe)`, never by moving parts one by one.
- Names in PascalCase, describing role, not shape: `LampPost`, `Pole`, `Head`, not `Part`, `Part2`. Variants get a suffix: `Crate_A`, `Crate_B`, `Tree_Pine_Tall`.
- Nest sub-assemblies (`Door`, `Window_A`) as Models inside the building Model so they can be swapped as a unit.
- Anchor everything static. Loose parts fall the moment Play starts.

Check a model's real size and its pivot before you place copies:

```lua
local model = workspace:FindFirstChildWhichIsA("Model")
if not model then
	print("no model in Workspace")
	return
end
local cframe, size = model:GetBoundingBox()
print(model.Name, "size", size, "centre", cframe.Position, "pivot", model:GetPivot().Position)
```

## Part budgets

Roblox publishes no hard part limit; these are working targets that keep a scene light on phones:

| Object | Parts |
| --- | --- |
| Small prop (crate, sign, bench) | 3 to 15 |
| Medium prop (lamp, tree, cart) | 8 to 30 |
| Hero prop (fountain, statue, vehicle) | 30 to 120 |
| Small building, outside only | 40 to 200 |
| Whole small level | a few thousand |

- A shape you repeat dozens of times with many parts is a MeshPart candidate: one mesh draws cheaper than 40 parts.
- Decoration that nobody stands on: `CanCollide = false`, `CanQuery = false`, `CanTouch = false`. Tiny details (< 1 stud): `CastShadow = false`.
- MeshParts used as decoration: `CollisionFidelity = Enum.CollisionFidelity.Box` keeps physics cheap. One mesh may have at most 20,000 triangles (https://create.roblox.com/docs/art/modeling/specifications).
- Pull `performance` before a large scene.

## Don'ts

- Default grey 4x1x2 bricks with studs: set the material and both surfaces to Smooth.
- Dozens of tiny parts for texture (bricks, planks one by one). Use a material or a MaterialVariant.
- Floating or intersecting-by-accident parts. Overlap deliberately, by at least 0.1 stud, or touch exactly.
- Realistic proportions in a stylized world, or the reverse; match the scale rules in `build-level-design`.
- Copying a Kenney model piece for piece. Learn the language, then make your own.

## Lessons

Mistakes seen in real builds, each with the fix. Read them before building; add one whenever the user corrects a build.

- Trims and lamp heads placed with hand-computed offsets ended up floating 0.5 above or sunk into their base. Place every piece with `B.placeOn` against what it sits on.
- Two boxes sharing a face in different colours flicker in play. `C.build` catches it as `zfight`; inset the smaller piece by 0.01 or more, or make it stick out.
- Doors built at 5 or 6 studs tall looked fine in a screenshot and blocked the character. Doors are at least 7.5 tall and 4 wide; `C.build` flags `door`.
- One 3/4 screenshot hid a gap behind a wall and a floating trim on the far side. Look at all of `B.views`.
- A table built with two legs along one edge passed as 'touching the floor'. `C.build` now flags `unbalanced`; a table has a leg under every corner.
- Stairs were added next to a house only to try the stairs helper and led nowhere. Every piece needs a reason: stairs lead to a door or a level, a lamp lights something, a prop belongs to a room's use. Before building, write one line per piece saying why it is there.

## Sources used

- https://kenney.nl/assets/category:3D
- https://create.roblox.com/docs/parts
- https://create.roblox.com/docs/studio/pivot-tools
- https://create.roblox.com/docs/art/modeling/specifications
- https://create.roblox.com/docs/reference/engine/classes/Model
