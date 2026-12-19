-- rbxnative.build: helpers that do the CFrame arithmetic of building out of
-- parts, so a build is described by what sits on what instead of by
-- hand-computed coordinates. Every helper returns the instances it made, all
-- anchored, snapped to the grid and parented where asked (Workspace when not).

local build = {}

local GRID = 0.05

local function snap(value: number, grid: number?): number
	local step = grid or GRID
	return math.round(value / step) * step
end

local function snap3(v: Vector3, grid: number?): Vector3
	return Vector3.new(snap(v.X, grid), snap(v.Y, grid), snap(v.Z, grid))
end

-- `CFrame` with its position snapped and its rotation kept.
local function snapCFrame(cf: CFrame, grid: number?): CFrame
	return cf - cf.Position + snap3(cf.Position, grid)
end

build.snap = snap
build.snap3 = snap3

local function colorOf(value: any): Color3?
	if typeof(value) == "Color3" then
		return value
	elseif typeof(value) == "string" then
		if string.sub(value, 1, 1) == "#" then
			return Color3.fromHex(value)
		end
		return BrickColor.new(value).Color
	elseif typeof(value) == "BrickColor" then
		return value.Color
	end
	return nil
end

local function materialOf(value: any): Enum.Material?
	if typeof(value) == "EnumItem" then
		return value
	elseif typeof(value) == "string" then
		return (Enum.Material :: any)[value]
	end
	return nil
end

--[[
	build.part{
		size = Vector3, cframe = CFrame or at = Vector3, rotation = Vector3 (degrees),
		color = Color3 | "#hex" | BrickColor name, material = Enum.Material | name,
		shape = "Block" | "Cylinder" | "Ball" | "Wedge" | "CornerWedge",
		name, parent, transparency, reflectance, canCollide, anchored (default true),
		grid (default 0.05, false to keep exact values)
	}
]]
function build.part(spec: { [string]: any }): BasePart
	local shape = spec.shape or "Block"
	local part: BasePart
	if shape == "Wedge" then
		part = Instance.new("WedgePart")
	elseif shape == "CornerWedge" then
		part = Instance.new("CornerWedgePart")
	else
		local p = Instance.new("Part")
		p.Shape = (Enum.PartType :: any)[shape]
		part = p
	end
	local grid = if spec.grid == false then nil else spec.grid
	local exact = spec.grid == false
	part.Size = if exact then spec.size else snap3(spec.size or Vector3.new(4, 1, 2), grid)
	local cf = spec.cframe or CFrame.new(spec.at or Vector3.zero)
	if spec.rotation then
		local r = spec.rotation :: Vector3
		cf = cf * CFrame.Angles(math.rad(r.X), math.rad(r.Y), math.rad(r.Z))
	end
	part.CFrame = if exact then cf else snapCFrame(cf, grid)
	part.Anchored = if spec.anchored == nil then true else spec.anchored
	part.TopSurface = Enum.SurfaceType.Smooth
	part.BottomSurface = Enum.SurfaceType.Smooth
	local color = colorOf(spec.color)
	if color then
		part.Color = color
	end
	local material = materialOf(spec.material)
	if material then
		part.Material = material
	end
	if spec.transparency then
		part.Transparency = spec.transparency
	end
	if spec.reflectance then
		part.Reflectance = spec.reflectance
	end
	if spec.canCollide ~= nil then
		part.CanCollide = spec.canCollide
	end
	if spec.embedded then
		-- Sunk into another part on purpose (a rock in the ground, a chimney
		-- through a roof): the checker leaves its overlaps alone.
		part:SetAttribute("Embedded", true)
	end
	part.Name = spec.name or shape
	part.Parent = spec.parent or workspace
	return part
end

-- The six faces of a part as unit normals in its own space.
local FACES = {
	Top = Vector3.new(0, 1, 0),
	Bottom = Vector3.new(0, -1, 0),
	Right = Vector3.new(1, 0, 0),
	Left = Vector3.new(-1, 0, 0),
	Back = Vector3.new(0, 0, 1),
	Front = Vector3.new(0, 0, -1),
}
build.FACES = FACES

local function boxOf(target: Instance): (CFrame, Vector3)
	if target:IsA("BasePart") then
		return target.CFrame, target.Size
	elseif target:IsA("Model") then
		return target:GetBoundingBox()
	end
	error("expected a BasePart or a Model, got " .. target.ClassName, 3)
end

local function pivotOf(thing: Instance): CFrame
	return (thing :: any):GetPivot()
end

local function moveTo(thing: Instance, cf: CFrame)
	(thing :: any):PivotTo(cf)
end

--[[
	build.placeOn(thing, target, opts?) puts `thing` (a part or model) flush
	on a face of `target`, centred unless told otherwise. Rotation follows the
	target, so a lamp placed on a tilted table tilts with it.
	opts.face   = "Top" (default) | "Bottom" | "Left" | "Right" | "Front" | "Back"
	opts.offset = Vector2 along the face, in studs (its two in-plane axes,
	              in the target's X/Z order for Top/Bottom, X/Y for Front/Back,
	              Z/Y for Left/Right)
	opts.align  = Vector2 in -1..1: -1 puts `thing` against that edge, 0 centres
	opts.gap    = studs left between the two (default 0)
]]
function build.placeOn(thing: Instance, target: Instance, opts: { [string]: any }?)
	local o = opts or {}
	local face = o.face or "Top"
	local normal = FACES[face]
	assert(normal, "unknown face " .. tostring(face))
	local tcf, tsize = boxOf(target)
	local _, size = boxOf(thing)
	-- The two in-plane axes of that face, in the target's space.
	local u, v
	if normal.Y ~= 0 then
		u, v = Vector3.xAxis, Vector3.zAxis
	elseif normal.Z ~= 0 then
		u, v = Vector3.xAxis, Vector3.yAxis
	else
		u, v = Vector3.zAxis, Vector3.yAxis
	end
	local half = tsize / 2
	local thingHalf = size / 2
	local along = Vector3.zero
	local align = o.align or Vector2.zero
	local offset = o.offset or Vector2.zero
	local function axisStep(axis: Vector3, a: number, off: number): Vector3
		local room = math.abs((half * axis).Magnitude) - math.abs((thingHalf * axis).Magnitude)
		return axis * (room * a + off)
	end
	along += axisStep(u, align.X, offset.X)
	along += axisStep(v, align.Y, offset.Y)
	local depth = math.abs((half * normal).Magnitude) + math.abs((thingHalf * normal).Magnitude) + (o.gap or 0)
	local localPos = normal * depth + along
	local cf = tcf * CFrame.new(localPos)
	-- Keep the target's rotation; the thing's own pivot offset is respected.
	local pivot = pivotOf(thing)
	local center = boxOf(thing)
	local pivotOffset = center:ToObjectSpace(pivot)
	moveTo(thing, snapCFrame(cf * pivotOffset))
	return thing
end

--[[
	build.stack(things, opts?) puts each thing on top of the previous one,
	centred on the first: a pedestal, a tiered cake, a stepped roof.
	opts.axis = "Top" (default) or any face name; opts.gap = studs between.
]]
function build.stack(things: { Instance }, opts: { [string]: any }?)
	for i = 2, #things do
		build.placeOn(things[i], things[i - 1], { face = (opts and opts.axis) or "Top", gap = opts and opts.gap })
	end
	return things
end

--[[
	build.array(thing, count, step) clones `thing` count-1 times, each one
	`step` (Vector3 in world studs, or CFrame applied cumulatively) further on.
	Returns every copy, the original first. Fence posts, windows, steps.
]]
function build.array(thing: Instance, count: number, step: Vector3 | CFrame): { Instance }
	local out = { thing }
	local base = pivotOf(thing)
	for i = 1, count - 1 do
		local copy = thing:Clone()
		local cf
		if typeof(step) == "CFrame" then
			cf = base
			for _ = 1, i do
				cf = cf * step
			end
		else
			cf = base + step * i
		end
		moveTo(copy, snapCFrame(cf))
		copy.Parent = thing.Parent
		table.insert(out, copy)
	end
	return out
end

--[[
	build.mirror(thing, plane) clones `thing` mirrored across a plane through
	`plane.Position` with normal `plane.LookVector`... or across a world axis
	plane given as "X" | "Y" | "Z" (through the origin, or opts.at).
	Parts are reflected by position and rotation; their shapes are symmetric
	boxes so no handedness flip is needed, but wedges get turned to match.
]]
function build.mirror(thing: Instance, axis: string, at: Vector3?): Instance
	local origin = at or Vector3.zero
	local flip = Vector3.new(axis == "X" and -1 or 1, axis == "Y" and -1 or 1, axis == "Z" and -1 or 1)
	local copy = thing:Clone()
	local parts: { BasePart } = {}
	if copy:IsA("BasePart") then
		table.insert(parts, copy)
	end
	for _, d in copy:GetDescendants() do
		if d:IsA("BasePart") then
			table.insert(parts, d)
		end
	end
	for _, p in parts do
		local cf = p.CFrame
		local pos = (cf.Position - origin) * flip + origin
		-- Reflect the rotation: mirror each axis, then fix handedness by
		-- negating the mirrored axis' column.
		local rx = cf.XVector * flip
		local ry = cf.YVector * flip
		local rz = cf.ZVector * flip
		if axis == "X" then
			rx = -rx
		elseif axis == "Y" then
			ry = -ry
		else
			rz = -rz
		end
		p.CFrame = snapCFrame(CFrame.fromMatrix(pos, rx, ry, rz))
	end
	copy.Parent = thing.Parent
	return copy
end

local function model(name: string, parent: Instance?): Model
	local m = Instance.new("Model")
	m.Name = name
	m.Parent = parent or workspace
	return m
end

--[[
	build.wall{
		from = Vector3, to = Vector3 (the wall's base line, floor level),
		height = 10, thickness = 1, color, material, name, parent,
		openings = { { at = studs from `from` to the opening's centre,
		               width = 4, height = 7, sill = 0 } ... }
	}
	Builds the wall from solid segments around each opening (no unions, so
	it stays cheap and editable) and returns the Model. Doors default to
	4 x 7.5 studs, roomy for an R15 character; a window is an opening with
	a sill.
]]
function build.wall(spec: { [string]: any }): Model
	local from: Vector3 = spec.from
	local to: Vector3 = spec.to
	local height = spec.height or 10
	local thickness = spec.thickness or 1
	local run = Vector3.new(to.X - from.X, 0, to.Z - from.Z)
	local length = run.Magnitude
	assert(length > 0, "wall from and to are the same point")
	local dir = run.Unit
	local base = CFrame.lookAt(from, from + dir) -- -Z along the wall
	local m = model(spec.name or "Wall", spec.parent)
	local function segment(x0: number, x1: number, y0: number, y1: number, name: string)
		if x1 - x0 < 0.01 or y1 - y0 < 0.01 then
			return
		end
		build.part({
			size = Vector3.new(thickness, y1 - y0, x1 - x0),
			cframe = base * CFrame.new(0, (y0 + y1) / 2, -(x0 + x1) / 2),
			color = spec.color,
			material = spec.material,
			name = name,
			parent = m,
		})
	end
	local openings = table.clone(spec.openings or {})
	table.sort(openings, function(a, b)
		return a.at < b.at
	end)
	-- Openings may stack (a window over a door): cut the wall into columns
	-- at every opening edge and fill each column around what it crosses.
	local boxes = {}
	local xs = { 0, length }
	for i, o in openings do
		local w, h, sill = o.width or 4, o.height or 7.5, o.sill or 0
		local box = { x0 = o.at - w / 2, x1 = o.at + w / 2, y0 = sill, y1 = sill + h }
		assert(box.x0 >= -0.001 and box.x1 <= length + 0.001 and box.y1 <= height + 0.001, "opening " .. i .. " does not fit the wall")
		for _, other in boxes do
			assert(box.x0 >= other.x1 - 0.001 or box.x1 <= other.x0 + 0.001 or box.y0 >= other.y1 - 0.001 or box.y1 <= other.y0 + 0.001, "opening " .. i .. " overlaps another")
		end
		table.insert(boxes, box)
		table.insert(xs, box.x0)
		table.insert(xs, box.x1)
	end
	table.sort(xs)
	local run: number? = nil -- start of a stretch with no opening in it
	for k = 1, #xs - 1 do
		local xa, xb = xs[k], xs[k + 1]
		if xb - xa < 0.01 then
			continue
		end
		local crossing = {}
		for _, box in boxes do
			if box.x0 <= xa + 0.001 and box.x1 >= xb - 0.001 then
				table.insert(crossing, box)
			end
		end
		if #crossing == 0 then
			run = run or xa
			continue
		end
		if run then
			segment(run, xa, 0, height, "Wall")
			run = nil
		end
		table.sort(crossing, function(p, q)
			return p.y0 < q.y0
		end)
		local y = 0
		for j, box in crossing do
			segment(xa, xb, y, box.y0, if j == 1 then "Sill" else "Header")
			y = box.y1
		end
		segment(xa, xb, y, height, "Header")
	end
	if run then
		segment(run, length, 0, height, "Wall")
	end
	-- What the detail kit needs to dress it later.
	m:SetAttribute("From", from)
	m:SetAttribute("To", to)
	m:SetAttribute("Height", height)
	m:SetAttribute("Thickness", thickness)
	local list = {}
	for _, o in openings do
		table.insert(list, string.format("%g,%g,%g,%g", o.at, o.width or 4, o.height or 7.5, o.sill or 0))
	end
	m:SetAttribute("Openings", table.concat(list, ";"))
	return m
end

--[[
	build.stairs{ from = Vector3 (bottom of the first step, its front edge
	centre), to = Vector3 (top landing height and where the flight ends),
	width = 4, rise = 1 (max per step), color, material, parent }
	A straight flight; each step is one part. Rise 1 and run >= 1.5 are what
	a Humanoid climbs smoothly.
]]
function build.stairs(spec: { [string]: any }): Model
	local from: Vector3 = spec.from
	local to: Vector3 = spec.to
	local width = spec.width or 4
	local totalRise = to.Y - from.Y
	assert(totalRise > 0, "stairs must go up from `from` to `to`")
	local flat = Vector3.new(to.X - from.X, 0, to.Z - from.Z)
	local count = math.max(1, math.ceil(totalRise / (spec.rise or 1)))
	local rise = totalRise / count
	local run = flat.Magnitude / count
	local dir = flat.Unit
	local base = CFrame.lookAt(from, from + dir)
	local m = model(spec.name or "Stairs", spec.parent)
	for i = 1, count do
		local top = rise * i
		build.part({
			size = Vector3.new(width, top, run),
			cframe = base * CFrame.new(0, top / 2, -(run * (i - 0.5))),
			color = spec.color,
			material = spec.material,
			name = "Step" .. i,
			parent = m,
			grid = false,
		})
	end
	return m
end

--[[
	build.roof{ over = Part or Model (the walls' box), pitch = 30 (degrees),
	overhang = 1, thickness = 0.5, kind = "gable" | "flat",
	ridge = "X" | "Z" (the axis the ridge runs along, default the longer one),
	color, material, parent }
	A gable roof is two slabs meeting at the ridge plus two wedge gables.
]]
function build.roof(spec: { [string]: any }): Model
	local cf, size = boxOf(spec.over)
	local overhang = spec.overhang or 1
	local thick = spec.thickness or 0.5
	local m = model(spec.name or "Roof", spec.parent)
	local topCf = cf * CFrame.new(0, size.Y / 2, 0)
	if spec.kind == "flat" then
		build.part({
			size = Vector3.new(size.X + overhang * 2, thick, size.Z + overhang * 2),
			cframe = topCf * CFrame.new(0, thick / 2, 0),
			color = spec.color,
			material = spec.material,
			name = "Roof",
			parent = m,
		})
		return m
	end
	local ridgeAlongX = if spec.ridge then spec.ridge == "X" else size.X >= size.Z
	-- Work in a frame where the ridge runs along local Z.
	local frame = if ridgeAlongX then topCf * CFrame.Angles(0, math.rad(90), 0) else topCf
	local span = if ridgeAlongX then size.Z else size.X
	local length = (if ridgeAlongX then size.X else size.Z) + overhang * 2
	local pitch = math.rad(spec.pitch or 30)
	local halfSpan = span / 2
	local rise = math.tan(pitch) * halfSpan
	local slope = halfSpan / math.cos(pitch) + overhang
	for side = -1, 1, 2 do
		local mid = frame
			* CFrame.new(side * halfSpan / 2, rise / 2, 0)
			* CFrame.Angles(0, 0, -side * pitch)
			* CFrame.new(side * overhang / 2, thick / 2, 0)
		build.part({
			size = Vector3.new(slope, thick, length),
			cframe = mid,
			color = spec.color,
			material = spec.material,
			name = "RoofSlab",
			parent = m,
			grid = false,
		})
	end
	-- A ridge cap: a square bar turned 45 degrees closes the notch where the
	-- two slabs meet.
	local cap = thick * 1.6
	build.part({
		size = Vector3.new(cap, cap, length),
		cframe = frame * CFrame.new(0, rise + thick / math.cos(pitch) - cap * 0.2, 0) * CFrame.Angles(0, 0, math.rad(45)),
		color = spec.color,
		material = spec.material,
		name = "RidgeCap",
		parent = m,
		grid = false,
	})
	-- Gable ends: one wedge per half, flush with the walls' ends.
	for side = -1, 1, 2 do
		for _, endSign in { -1, 1 } do
			local depth = 0.5
			local z = endSign * ((if ridgeAlongX then size.X else size.Z) / 2 - depth / 2)
			build.part({
				shape = "Wedge",
				size = Vector3.new(depth, rise, halfSpan),
				cframe = frame
					* CFrame.new(side * halfSpan / 2, rise / 2, z)
					* CFrame.Angles(0, math.rad(side == 1 and -90 or 90), 0),
				color = spec.gableColor or spec.color,
				material = spec.material,
				name = "Gable",
				parent = m,
				grid = false,
			})
		end
	end
	return m
end

--[[
	build.bevel(part, opts?) fakes a chamfer along a part's top edges with
	thin wedges, the cheap way to soften a hero piece. opts.size = 0.3,
	opts.edges = { "Front", "Back", "Left", "Right" } (default all four),
	opts.color (default the part's, a touch darker).
]]
function build.bevel(part: BasePart, opts: { [string]: any }?): { BasePart }
	local o = opts or {}
	local s = o.size or 0.3
	local edges = o.edges or { "Front", "Back", "Left", "Right" }
	local color = o.color or part.Color:Lerp(Color3.new(0, 0, 0), 0.12)
	local out = {}
	local half = part.Size / 2
	for _, edge in edges do
		local n = FACES[edge]
		local length = if n.X ~= 0 then part.Size.Z else part.Size.X
		local outward = if n.X ~= 0 then half.X else half.Z
		-- A wedge's slope faces its -Z/+Y; turn it so the slope faces out.
		local yaw = if edge == "Front" then 0 elseif edge == "Back" then 180 elseif edge == "Left" then 90 else -90
		local w = build.part({
			shape = "Wedge",
			size = Vector3.new(length, s, s),
			cframe = part.CFrame
				* CFrame.new(n * (outward - s / 2) + Vector3.new(0, half.Y + s / 2, 0))
				* CFrame.Angles(0, math.rad(yaw), 0),
			color = color,
			material = part.Material,
			name = "Bevel",
			parent = part.Parent,
			grid = false,
		})
		table.insert(out, w)
	end
	return out
end

--[[
	build.surfaceBelow(part) -> Y of the highest top face under the part's
	footprint (any BasePart in Workspace but the part itself), or 0.
]]
function build.surfaceBelow(part: BasePart): number
	local cf, size = part.CFrame, part.Size
	local bottom = cf.Position.Y - size.Y / 2
	local x0, x1 = cf.Position.X - size.X / 2, cf.Position.X + size.X / 2
	local z0, z1 = cf.Position.Z - size.Z / 2, cf.Position.Z + size.Z / 2
	local best = 0
	local found = false
	for _, d in workspace:GetDescendants() do
		if d:IsA("BasePart") and d ~= part and d.ClassName ~= "Terrain" and d.Transparency < 1 then
			local p, s = d.Position, d.Size
			local topY = p.Y + s.Y / 2
			if topY <= bottom + 0.01 and p.X + s.X / 2 > x0 and p.X - s.X / 2 < x1 and p.Z + s.Z / 2 > z0 and p.Z - s.Z / 2 < z1 then
				if not found or topY > best then
					best, found = topY, true
				end
			end
		end
	end
	return best
end

--[[
	build.legs(top, opts?) puts a leg under every corner of `top` (a table
	top, a bench, a shelf), inset from the edges, reaching down to the
	surface below it (or `opts.to`, a Y). opts.size = 0.4 (square legs),
	opts.inset = 0.2, opts.count = 4 (6 adds two in the middle of the long
	sides), opts.color (default the top's, a touch darker), opts.shape.
	Returns the legs. A table always stands on legs from this.
]]
function build.legs(top: BasePart, opts: { [string]: any }?): { BasePart }
	local o = opts or {}
	local size = o.size or 0.4
	local inset = o.inset or 0.2
	local bottomY = top.Position.Y - top.Size.Y / 2
	local floorY = o.to
	if not floorY then
		floorY = build.surfaceBelow(top)
	end
	local height = bottomY - floorY
	assert(height > 0.05, "nothing below the top to stand on")
	local hx = top.Size.X / 2 - inset - size / 2
	local hz = top.Size.Z / 2 - inset - size / 2
	local spots = { Vector2.new(-hx, -hz), Vector2.new(hx, -hz), Vector2.new(-hx, hz), Vector2.new(hx, hz) }
	if (o.count or 4) >= 6 then
		if top.Size.X >= top.Size.Z then
			table.insert(spots, Vector2.new(0, -hz))
			table.insert(spots, Vector2.new(0, hz))
		else
			table.insert(spots, Vector2.new(-hx, 0))
			table.insert(spots, Vector2.new(hx, 0))
		end
	end
	local color = o.color or top.Color:Lerp(Color3.new(0, 0, 0), 0.15)
	local out = {}
	for _, at in spots do
		local leg = build.part({
			shape = o.shape,
			size = Vector3.new(size, height, size),
			cframe = (top.CFrame - top.Position + Vector3.new(top.Position.X, bottomY - height / 2, top.Position.Z))
				* CFrame.new(at.X, 0, at.Y),
			color = color,
			material = top.Material,
			name = "Leg",
			parent = top.Parent,
			grid = false,
		})
		table.insert(out, leg)
	end
	return out
end

--[[
	build.trim(wall, opts?) frames every opening of a wall made by
	build.wall (its "Sill"/"Header" pieces): two jambs and a head on both
	faces, `opts.width` = 0.3 wide, `opts.depth` = 0.2 proud of the wall,
	opts.color (default white-ish), opts.sill = true adds a ledge under
	windows. Returns the trim parts.
]]
function build.trim(wall: Model, opts: { [string]: any }?): { BasePart }
	local o = opts or {}
	local w = o.width or 0.3
	local d = o.depth or 0.2
	local color = o.color or "#f2efe9"
	local out = {}
	local wallBase = math.huge
	for _, piece in wall:GetChildren() do
		if piece:IsA("BasePart") then
			wallBase = math.min(wallBase, piece.Position.Y - piece.Size.Y / 2)
		end
	end
	for _, header in wall:GetChildren() do
		if not (header:IsA("BasePart") and header.Name == "Header") then
			continue
		end
		local cf, size = header.CFrame, header.Size
		local width = size.Z
		local top = cf.Position.Y - size.Y / 2
		-- The opening's bottom: the top of the sill under it, or the wall's
		-- base for a door.
		local bottom = wallBase
		local window = false
		for _, other in wall:GetChildren() do
			if other:IsA("BasePart") and other.Name == "Sill" and (other.Position - Vector3.new(cf.Position.X, other.Position.Y, cf.Position.Z)).Magnitude < 0.01 then
				bottom = other.Position.Y + other.Size.Y / 2
				window = true
			end
		end
		local base = cf - cf.Position + Vector3.new(cf.Position.X, 0, cf.Position.Z)
		local height = top - bottom
		for _, face in { -1, 1 } do
			local x = face * (size.X / 2 + d / 2)
			for _, side in { -1, 1 } do
				table.insert(out, build.part({
					size = Vector3.new(d, height + w, w),
					cframe = base * CFrame.new(x, bottom + (height + w) / 2, side * (width / 2 + w / 2)),
					color = color, name = "Trim", parent = wall, grid = false,
				}))
			end
			table.insert(out, build.part({
				size = Vector3.new(d, w, width + w * 2),
				cframe = base * CFrame.new(x, top + w / 2, 0),
				color = color, name = "Trim", parent = wall, grid = false,
			}))
			if o.sill ~= false and window then
				table.insert(out, build.part({
					size = Vector3.new(d * 2, 0.2, width + w * 2),
					cframe = base * CFrame.new(x + face * d / 2, bottom - 0.1, 0),
					color = color, name = "Ledge", parent = wall, grid = false,
				}))
			end
		end
	end
	return out
end

--[[
	build.fence(points, opts?) posts and rails along a path of Vector3s on
	the ground: opts.height = 3, opts.spacing = 6 (max between posts),
	opts.post = 0.5, opts.rails = 2, opts.rail = 0.25, color, material,
	parent. Posts stand on the points' Y. Returns the Model.
]]
function build.fence(points: { Vector3 }, opts: { [string]: any }?): Model
	local o = opts or {}
	local h = o.height or 3
	local spacing = o.spacing or 6
	local post = o.post or 0.5
	local rails = o.rails or 2
	local rail = o.rail or 0.25
	local m = model(o.name or "Fence", o.parent)
	local function postAt(at: Vector3)
		build.part({ size = Vector3.new(post, h, post), at = at + Vector3.new(0, h / 2, 0), color = o.color, material = o.material, name = "Post", parent = m, grid = false })
	end
	postAt(points[1])
	for i = 2, #points do
		local a, b = points[i - 1], points[i]
		local run = b - a
		local n = math.max(1, math.ceil(run.Magnitude / spacing))
		for k = 1, n do
			postAt(a + run * (k / n))
		end
		local look = CFrame.lookAt(a, b)
		for r = 1, rails do
			local y = h * (r / (rails + 1)) + (if r == rails then h / (rails + 1) * 0.6 else 0)
			build.part({
				size = Vector3.new(rail, rail, run.Magnitude),
				cframe = look * CFrame.new(0, y, -run.Magnitude / 2),
				color = o.color, material = o.material, name = "Rail", parent = m, grid = false, embedded = true,
			})
		end
	end
	return m
end

--[[
	build.room{ at = Vector3 (floor centre, ground level), size = Vector3
	(inside width X, wall height Y, depth Z), thickness = 1, floor = {color,
	material}, walls = {color, material}, roof = {kind, pitch, color} or
	false, doors = { {side = "Front"|"Back"|"Left"|"Right", at = 0 (offset
	from the side's centre), width, height} }, windows = { {side, at,
	width = 3, height = 3, sill = 3.5} }, trim = true, name, parent }
	A whole closed room in one call: floor, four walls meeting at the
	corners, openings, trim and a roof. Returns the Model.
]]
function build.room(spec: { [string]: any }): Model
	local at: Vector3 = spec.at or Vector3.zero
	local size: Vector3 = spec.size or Vector3.new(20, 10, 16)
	local t = spec.thickness or 1
	local m = model(spec.name or "Room", spec.parent)
	local fl = spec.floor or {}
	build.part({ size = Vector3.new(size.X + t * 2, 0.5, size.Z + t * 2), at = at + Vector3.new(0, 0.25, 0), color = fl.color, material = fl.material, name = "Floor", parent = m })
	local base = at.Y + 0.5
	local hx, hz = size.X / 2 + t / 2, size.Z / 2 + t / 2
	-- Front and back run the full outer width; left and right fit between.
	local sides = {
		Front = { from = Vector3.new(at.X - hx - t / 2, base, at.Z - hz), to = Vector3.new(at.X + hx + t / 2, base, at.Z - hz) },
		Back = { from = Vector3.new(at.X + hx + t / 2, base, at.Z + hz), to = Vector3.new(at.X - hx - t / 2, base, at.Z + hz) },
		Left = { from = Vector3.new(at.X - hx, base, at.Z + hz - t / 2), to = Vector3.new(at.X - hx, base, at.Z - hz + t / 2) },
		Right = { from = Vector3.new(at.X + hx, base, at.Z - hz + t / 2), to = Vector3.new(at.X + hx, base, at.Z + hz - t / 2) },
	}
	local wl = spec.walls or {}
	for name, line in sides do
		local length = (line.to - line.from).Magnitude
		local openings = {}
		for _, d in spec.doors or {} do
			if d.side == name then
				table.insert(openings, { at = length / 2 + (d.at or 0), width = d.width or 4, height = d.height or 7.5, sill = 0 })
			end
		end
		for _, w in spec.windows or {} do
			if w.side == name then
				table.insert(openings, { at = length / 2 + (w.at or 0), width = w.width or 3, height = w.height or 3, sill = w.sill or 3.5 })
			end
		end
		local wall = build.wall({ from = line.from, to = line.to, height = size.Y, thickness = t, color = wl.color, material = wl.material, openings = openings, name = name .. "Wall", parent = m })
		-- The walls run anticlockwise seen from above, so +X faces in.
		wall:SetAttribute("Outside", -1)
		if #openings > 0 then
			if spec.detail == false then
				build.trim(wall, { color = spec.trimColor })
			elseif build.dress then
				build.dress(wall, { frame = spec.trimColor, lit = spec.lit, door = spec.doorColor })
			end
		end
	end
	if spec.roof ~= false then
		local r = spec.roof or {}
		local box = Instance.new("Part")
		box.Anchored = true
		box.Size = Vector3.new(size.X + t * 2, size.Y, size.Z + t * 2)
		box.CFrame = CFrame.new(at + Vector3.new(0, base - at.Y + size.Y / 2, 0))
		build.roof({ over = box, kind = r.kind, pitch = r.pitch, overhang = r.overhang, color = r.color, gableColor = r.gableColor or wl.color, material = r.material, parent = m })
		box:Destroy()
	end
	return m
end

--[[
	build.group(name, things, primary?) puts things in a new Model (parented
	where the first one was), sets PrimaryPart and a pivot at the bottom
	centre of the bounding box, the pivot builders expect.
]]
function build.group(name: string, things: { Instance }, primary: BasePart?): Model
	local m = Instance.new("Model")
	m.Name = name
	m.Parent = things[1] and things[1].Parent or workspace
	for _, t in things do
		t.Parent = m
	end
	if primary then
		m.PrimaryPart = primary
	end
	local cf, size = m:GetBoundingBox()
	m.WorldPivot = CFrame.new(cf.Position - Vector3.new(0, size.Y / 2, 0))
	return m
end

--[[
	build.views(target, opts?) gives camera positions for screen_capture
	around a part or model: { {name, camera_position, look_at_position} }:
	a 3/4 view from above, front, side, top, and a player's eye view 5 studs
	up from 1.5 sizes away. Capture all of them before calling a build done.
]]
function build.views(target: Instance, opts: { [string]: any }?): { { [string]: any } }
	local cf, size = boxOf(target)
	local c = cf.Position
	local r = math.max(size.X, size.Y, size.Z)
	local d = r * ((opts and opts.distance) or 1.6) + 6
	local function v(name: string, eye: Vector3, at: Vector3?)
		local look = at or c
		return {
			name = name,
			camera_position = { eye.X, eye.Y, eye.Z },
			look_at_position = { look.X, look.Y, look.Z },
		}
	end
	local ground = c.Y - size.Y / 2
	return {
		v("three_quarter", c + Vector3.new(d * 0.7, d * 0.6, d * 0.7)),
		v("front", c + Vector3.new(0, 0, -d)),
		v("side", c + Vector3.new(d, 0, 0)),
		v("top", c + Vector3.new(0.01, d * 1.2, 0)),
		v("player_eye", Vector3.new(c.X - d * 0.6, ground + 5, c.Z - d * 0.6), Vector3.new(c.X, ground + 4, c.Z)),
	}
end

return build
