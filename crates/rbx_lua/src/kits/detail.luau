--!strict
-- The detail kit, added to `rbxnative.build`: the pieces that make a build
-- read as made by an experienced builder rather than as plain boxes.
-- Masonry, timber framing, dressed windows and doors, shingles, chimneys,
-- lanterns, railings, faceted trees, bushes, rocks, flowers, grass, props,
-- and sci-fi greebles and pipes. Everything varies a little (size, angle,
-- colour) from a seeded Random so a build is repeatable.

return function(build: { [string]: any })
	local rng = Random.new(1)

	--[[ build.seed(n): reseeds the kit's variation, so the same script
	builds the same scene. ]]
	function build.seed(n: number)
		rng = Random.new(n)
	end

	local function color(value: any): Color3
		if typeof(value) == "Color3" then
			return value
		elseif typeof(value) == "BrickColor" then
			return value.Color
		elseif typeof(value) == "string" and string.sub(value, 1, 1) == "#" then
			return Color3.fromHex(value)
		elseif typeof(value) == "string" then
			return BrickColor.new(value).Color
		end
		return Color3.fromRGB(163, 162, 165)
	end

	--[[ build.jitter(color, amount = 0.06): the colour with its value and
	saturation nudged at random, for things that repeat (bricks, shingles,
	leaves). ]]
	function build.jitter(c: any, amount: number?): Color3
		local h, s, v = color(c):ToHSV()
		local a = amount or 0.06
		return Color3.fromHSV(h, math.clamp(s + rng:NextNumber(-a, a) * 0.6, 0, 1), math.clamp(v + rng:NextNumber(-a, a), 0, 1))
	end
	local jitter = build.jitter

	local function pick<T>(list: { T }): T
		return list[rng:NextInteger(1, #list)]
	end

	-- Detail pieces are sized to what they dress, not to the grid.
	local function part(spec: { [string]: any }): BasePart
		if spec.grid == nil then
			spec.grid = false
		end
		local p = build.part(spec)
		p:SetAttribute("Detail", true)
		return p
	end

	local function model(name: string, parent: Instance?): Model
		local m = Instance.new("Model")
		m.Name = name
		m.Parent = parent or workspace
		return m
	end

	-- A wall made by build.wall, read back from its attributes: the frame
	-- at its start (-Z along the wall, X out of its +X face), its size and
	-- its openings as {x0, x1, y0, y1, door}.
	type Opening = { x0: number, x1: number, y0: number, y1: number, door: boolean }
	local function wallInfo(wall: Instance)
		local from = wall:GetAttribute("From") :: Vector3
		local to = wall:GetAttribute("To") :: Vector3
		assert(from and to, "pass a wall made by build.wall or build.room")
		local run = Vector3.new(to.X - from.X, 0, to.Z - from.Z)
		local openings: { Opening } = {}
		for item in string.gmatch((wall:GetAttribute("Openings") :: string?) or "", "[^;]+") do
			local at, w, h, sill = string.match(item, "([^,]+),([^,]+),([^,]+),([^,]+)")
			local a, wn, hn, sn = tonumber(at) :: number, tonumber(w) :: number, tonumber(h) :: number, tonumber(sill) :: number
			table.insert(openings, { x0 = a - wn / 2, x1 = a + wn / 2, y0 = sn, y1 = sn + hn, door = sn < 0.5 })
		end
		return {
			frame = CFrame.lookAt(from, from + run.Unit),
			length = run.Magnitude,
			height = wall:GetAttribute("Height") :: number,
			thickness = wall:GetAttribute("Thickness") :: number,
			openings = openings,
		}
	end

	-- The stretches of [0, length] a horizontal band from y0 to y1 can run
	-- along without crossing an opening (with `pad` kept clear around it).
	local function runs(info, y0: number, y1: number, pad: number?): { { number } }
		local p = pad or 0
		local cuts = {}
		for _, o in info.openings do
			if y1 > o.y0 - p and y0 < o.y1 + p then
				table.insert(cuts, { o.x0 - p, o.x1 + p })
			end
		end
		table.sort(cuts, function(a, b)
			return a[1] < b[1]
		end)
		local out, cursor = {}, 0
		for _, c in cuts do
			if c[1] > cursor then
				table.insert(out, { cursor, c[1] })
			end
			cursor = math.max(cursor, c[2])
		end
		if cursor < info.length then
			table.insert(out, { cursor, info.length })
		end
		return out
	end

	-- Which faces of a wall to work on: "both", "outside", "inside", or 1 /
	-- -1 for its +X / -X face. Walls from build.room know which face is
	-- outside (the attribute Outside); a bare build.wall's outside is +X.
	local function sides(value: any, wall: Instance): { number }
		if value == "both" or value == nil then
			return { -1, 1 }
		elseif value == 1 or value == -1 then
			return { value }
		end
		local out = (wall:GetAttribute("Outside") :: number?) or 1
		return { if value == "inside" then -out else out }
	end

	-- A box on a wall's face: `x` along the wall, `y` up, `out` how far its
	-- centre stands from the face.
	local function onFace(info, side: number, x0: number, x1: number, y0: number, y1: number, depth: number, out: number?)
		local o = out or depth / 2
		return {
			size = Vector3.new(depth, y1 - y0, x1 - x0),
			cframe = info.frame * CFrame.new(side * (info.thickness / 2 + o), (y0 + y1) / 2, -(x0 + x1) / 2),
		}
	end

	--[[
		build.masonry(wall, opts?) lays a course of stones or bricks along the
		bottom of a wall's faces, around its doors: opts.height = 3,
		opts.side = "both" | "outside" | "inside", opts.brick = 1.6 (length),
		opts.course = 0.8 (row height), opts.depth = 0.2, opts.color,
		opts.material = "Slate", opts.cap = true (a proud capping row).
		Every stone varies in length, depth and shade; rows are staggered.
	]]
	function build.masonry(wall: Instance, opts: { [string]: any }?): Model
		local o = opts or {}
		local info = wallInfo(wall)
		local height = o.height or 3
		local course = o.course or 0.8
		local brick = o.brick or 1.6
		local depth = o.depth or 0.3
		local base = o.color or "#8d8a84"
		local m = model("Masonry", wall)
		for _, side in sides(o.side, wall) do
			local rows = math.max(1, math.floor(height / course + 0.5))
			local h = height / rows
			for r = 0, rows - 1 do
				local y0 = r * h
				for _, span in runs(info, y0, y0 + h) do
					local x = span[1]
					local first = true
					while x < span[2] - 0.05 do
						local len = brick * rng:NextNumber(0.7, 1.25) * (if first and r % 2 == 1 then 0.5 else 1)
						first = false
						local x1 = math.min(span[2], x + len)
						if span[2] - x1 < brick * 0.35 then
							x1 = span[2]
						end
						local d = depth * rng:NextNumber(0.75, 1.35)
						local box = onFace(info, side, x, x1, y0, y0 + h, d)
						box.color = jitter(base, 0.08)
						box.material = o.material or "Slate"
						box.name = "Stone"
						box.parent = m
						part(box)
						x = x1
					end
				end
			end
			if o.cap ~= false then
				for _, span in runs(info, height, height + 0.3) do
					local box = onFace(info, side, span[1], span[2], height, height + 0.3, depth * 1.6)
					box.color = color(base):Lerp(Color3.new(0, 0, 0), 0.15)
					box.material = o.material or "Slate"
					box.name = "StoneCap"
					box.parent = m
					part(box)
				end
			end
		end
		return m
	end

	--[[
		build.timber(wall, opts?) frames a wall's faces in exposed beams, the
		half-timbered look: a sill beam at opts.base (default 0, or the top of
		masonry), a top plate, a beam at each height in opts.floors, posts at
		the ends, beside every opening and every opts.spacing (3.5) studs, and
		diagonal braces in open bays (opts.braces = true). opts.width = 0.5,
		opts.depth = 0.25, opts.color = dark oak, opts.side.
	]]
	function build.timber(wall: Instance, opts: { [string]: any }?): Model
		local o = opts or {}
		local info = wallInfo(wall)
		local w = o.width or 0.5
		local d = o.depth or 0.25
		local base = o.base or 0
		local top = info.height
		local c = o.color or "#3b2a22"
		local m = model("Timber", wall)
		local function beam(side: number, x0: number, x1: number, y0: number, y1: number, name: string)
			if x1 - x0 < 0.2 or y1 - y0 < 0.2 then
				return
			end
			local box = onFace(info, side, x0, x1, y0, y1, d)
			box.color = jitter(c, 0.04)
			box.material = "Wood"
			box.name = name
			box.parent = m
			part(box)
		end
		local levels = { base, top - w }
		for _, f in o.floors or {} do
			table.insert(levels, f)
		end
		table.sort(levels)
		for _, side in sides(o.side, wall) do
			for _, y in levels do
				for _, span in runs(info, y, y + w) do
					beam(side, span[1], span[2], y, y + w, "Beam")
				end
			end
			-- Posts: ends, both sides of each opening, then filling.
			local xs = { w / 2, info.length - w / 2 }
			for _, op in info.openings do
				table.insert(xs, op.x0 - w / 2)
				table.insert(xs, op.x1 + w / 2)
			end
			table.sort(xs)
			local spacing = o.spacing or 3.5
			local filled = {}
			for i, x in xs do
				table.insert(filled, x)
				local nx = xs[i + 1]
				if nx and nx - x > spacing * 1.4 then
					local n = math.floor((nx - x) / spacing)
					for k = 1, n - 1 do
						table.insert(filled, x + (nx - x) * k / n)
					end
				end
			end
			table.sort(filled)
			local unique = {}
			for _, x in filled do
				if #unique == 0 or x - unique[#unique] > w * 1.5 then
					table.insert(unique, x)
				end
			end
			filled = unique
			for li = 1, #levels - 1 do
				local y0, y1 = levels[li] + w, levels[li + 1]
				local posts = {}
				for _, x in filled do
					local blocked = false
					for _, op in info.openings do
						if x + w / 2 > op.x0 and x - w / 2 < op.x1 and y1 > op.y0 and y0 < op.y1 then
							blocked = true
						end
					end
					if not blocked and x > w / 2 - 0.01 and x < info.length - w / 2 + 0.01 then
						beam(side, x - w / 2, x + w / 2, y0, y1, "Post")
						table.insert(posts, x)
					end
				end
				-- Braces across open bays, mirrored from bay to bay.
				if o.braces ~= false then
					for i = 1, #posts - 1 do
						local a, b = posts[i] + w / 2, posts[i + 1] - w / 2
						local clear = b - a > 1.5 and y1 - y0 > 1.5
						for _, op in info.openings do
							if b > op.x0 - 0.2 and a < op.x1 + 0.2 and y1 > op.y0 and y0 < op.y1 then
								clear = false
							end
						end
						if clear then
							local dx, dy = b - a, y1 - y0
							local len = math.sqrt(dx * dx + dy * dy)
							local angle = math.atan2(dy, dx) * (if i % 2 == 0 then 1 else -1)
							local cf = info.frame * CFrame.new(side * (info.thickness / 2 + d / 2), (y0 + y1) / 2, -(a + b) / 2) * CFrame.Angles(angle, 0, 0)
							part({ size = Vector3.new(d * 0.8, w * 0.9, len - w * 0.6), cframe = cf, color = jitter(c, 0.04), material = "Wood", name = "Brace", parent = m, embedded = true })
						end
					end
				end
			end
		end
		return m
	end

	--[[
		build.dress(wall, opts?) fits every opening of a wall: windows get a
		frame, a glass pane, mullions (opts.panes = {2, 2}), a sill ledge and a
		lintel; doors get a frame, a panelled door (opts.open = 0..90 degrees),
		a handle and a step. opts.frame = "#f2efe9", opts.glass = "#a9cde6",
		opts.door = "#6b4330", opts.lit = false (warm glass, for dusk).
	]]
	function build.dress(wall: Instance, opts: { [string]: any }?): Model
		local o = opts or {}
		local info = wallInfo(wall)
		local m = model("Dressing", wall)
		local t = info.thickness
		local fw = 0.3
		local frameC = o.frame or "#f2efe9"
		local function at(x: number, y: number, out: number): CFrame
			return info.frame * CFrame.new(out, y, -x)
		end
		for _, op in info.openings do
			local cx, w, h = (op.x0 + op.x1) / 2, op.x1 - op.x0, op.y1 - op.y0
			local cy = (op.y0 + op.y1) / 2
			-- The frame inside the opening's reveal.
			part({ size = Vector3.new(t * 0.7, h, fw), cframe = at(op.x0 + fw / 2, cy, 0), color = frameC, material = "Wood", name = "Jamb", parent = m })
			part({ size = Vector3.new(t * 0.7, h, fw), cframe = at(op.x1 - fw / 2, cy, 0), color = frameC, material = "Wood", name = "Jamb", parent = m })
			part({ size = Vector3.new(t * 0.7, fw, w - fw * 2), cframe = at(cx, op.y1 - fw / 2, 0), color = frameC, material = "Wood", name = "Head", parent = m })
			local innerW, innerH = w - fw * 2, h - fw * (if op.door then 1 else 2)
			if op.door then
				local open = math.rad(o.open or 0)
				local hinge = at(op.x0 + fw, op.y0 + innerH / 2, 0)
				local dt = math.min(0.3, t * 0.45)
				local door = part({ size = Vector3.new(dt, innerH, innerW), cframe = hinge * CFrame.Angles(0, open, 0) * CFrame.new(0, 0, -innerW / 2), color = jitter(o.door or "#6b4330", 0.03), material = "WoodPlanks", name = "Door", parent = m })
				for _, s in { -1, 1 } do
					for _, py in { 0.27, -0.2 } do
						part({ size = Vector3.new(0.2, innerH * 0.28, innerW * 0.62), embedded = true, cframe = door.CFrame * CFrame.new(s * (dt / 2 + 0.05), innerH * py, 0), color = jitter(o.door or "#6b4330", 0.05), material = "Wood", name = "DoorPanel", parent = m })
					end
					part({ size = Vector3.new(0.3, 0.3, 0.3), cframe = door.CFrame * CFrame.new(s * (dt / 2 + 0.12), -0.2, innerW / 2 - 0.5), shape = "Ball", color = "#c9a24a", material = "Metal", name = "Handle", parent = m })
				end
				-- A worn stone step outside.
				part({ size = Vector3.new(1.4, 0.4, w + 0.8), cframe = at(cx, 0.15, t / 2 + 0.7), color = jitter("#9a958c", 0.05), material = "Slate", name = "Step", parent = m, embedded = true })
			else
				local glass = part({ size = Vector3.new(0.2, innerH, innerW), cframe = at(cx, cy, 0), color = if o.lit then "#ffd9a0" else (o.glass or "#a9cde6"), material = if o.lit then "Neon" else "Glass", transparency = if o.lit then 0.15 else 0.35, reflectance = if o.lit then 0 else 0.15, name = "Pane", parent = m })
				local panes = o.panes or { 2, 2 }
				for i = 1, panes[1] - 1 do
					part({ size = Vector3.new(0.3, innerH + 0.1, 0.2), cframe = glass.CFrame * CFrame.new(0, 0, -innerW / 2 + innerW * i / panes[1]), color = jitter(frameC, 0.03), material = "Wood", name = "Mullion", parent = m, embedded = true })
				end
				for j = 1, panes[2] - 1 do
					part({ size = Vector3.new(0.26, 0.2, innerW + 0.1), cframe = glass.CFrame * CFrame.new(0, -innerH / 2 + innerH * j / panes[2], 0), color = jitter(frameC, 0.03), material = "Wood", name = "Transom", parent = m, embedded = true })
				end
				part({ size = Vector3.new(t * 0.7, fw, w - fw * 2), cframe = at(cx, op.y0 + fw / 2, 0), color = frameC, material = "Wood", name = "Bottom", parent = m })
				for _, side in sides(o.side, wall) do
					part({ size = Vector3.new(0.55, 0.3, w + 0.7), cframe = at(cx, op.y0 - 0.1, side * (t / 2 + 0.255)), color = frameC, material = "Wood", name = "Ledge", parent = m })
				end
			end
			for _, side in sides(o.side, wall) do
				part({ size = Vector3.new(0.35, 0.4, w + 0.5), cframe = at(cx, op.y1 + 0.15, side * (t / 2 + 0.145)), color = frameC, material = "Wood", name = "Lintel", parent = m })
			end
		end
		return m
	end

	--[[
		build.shingles(roof, opts?) covers each RoofSlab of a build.roof
		model in staggered rows of tiles, every tile tilted a little so its
		lower edge lifts over the row below: opts.tile = 1.4 (width),
		opts.row = 1 (depth down the slope), opts.color, opts.material.
	]]
	function build.shingles(roof: Instance, opts: { [string]: any }?): Model
		local o = opts or {}
		local tile, row = o.tile or 1.4, o.row or 1
		local base = o.color
		local m = model("Shingles", roof)
		for _, slab in roof:GetChildren() do
			if not (slab:IsA("BasePart") and slab.Name == "RoofSlab") then
				continue
			end
			local s, cf = slab.Size, slab.CFrame
			-- The ridge is the higher end of the slab's X.
			local down = if (cf * CFrame.new(s.X / 2, 0, 0)).Position.Y > cf.Position.Y then -1 else 1
			local c = base or slab.Color
			local rows = math.floor(s.X / row)
			for r = 0, rows - 1 do
				local x = down * (-s.X / 2 + row * (rows - r - 0.5) * (s.X / (rows * row)))
				local z = -s.Z / 2 + (if r % 2 == 0 then 0 else tile / 2)
				local first = true
				while z < s.Z / 2 - 0.05 do
					local z0 = if first then -s.Z / 2 - 0.04 else z
					local z1 = math.min(s.Z / 2, z0 + tile * rng:NextNumber(0.85, 1.15) - (if first and r % 2 == 1 then tile / 2 else 0))
					if s.Z / 2 - z1 < tile * 0.4 then
						z1 = s.Z / 2 + 0.04
					end
					first = false
					local tiltCf = cf * CFrame.new(x, s.Y / 2 + 0.16, (z0 + z1) / 2) * CFrame.Angles(0, 0, math.rad(-down * rng:NextNumber(4, 8)))
					part({ size = Vector3.new(row * 1.12, 0.22, z1 - z0), cframe = tiltCf, color = jitter(c, 0.07), material = o.material or slab.Material, name = "Tile", parent = m, embedded = true })
					z = z1
				end
			end
		end
		return m
	end

	--[[
		build.chimney{ at = Vector3 (where it meets the top of the walls),
		top = Y it rises to (a stud or two above the ridge), size = 2.2,
		color, parent } A brick stack through the roof with a capping band
		and two pots.
	]]
	function build.chimney(spec: { [string]: any }): Model
		local m = model("Chimney", spec.parent)
		local at: Vector3 = spec.at
		local size = spec.size or 2.2
		local h = spec.top - at.Y
		local c = spec.color or "#8a4a3a"
		local courses = math.floor(h / 0.8)
		for k = 0, courses - 1 do
			part({ size = Vector3.new(size + (if k % 3 == 0 then 0.1 else 0), h / courses, size + (if k % 3 == 0 then 0.1 else 0)), at = at + Vector3.new(0, (k + 0.5) * h / courses, 0), color = jitter(c, 0.06), material = "Brick", name = "Stack", parent = m, embedded = true })
		end
		part({ size = Vector3.new(size + 0.5, 0.4, size + 0.5), at = at + Vector3.new(0, h + 0.2, 0), color = "#5d5a55", material = "Slate", name = "Cap", parent = m })
		for _, dx in { -size / 4, size / 4 } do
			part({ size = Vector3.new(0.9, 0.6, 0.6), cframe = CFrame.new(at + Vector3.new(dx, h + 0.7, 0)) * CFrame.Angles(0, 0, math.rad(90)), shape = "Cylinder", color = "#a0522d", material = "Slate", name = "Pot", parent = m })
		end
		if spec.smoke ~= false then
			local s = Instance.new("Smoke")
			s.Color = Color3.fromRGB(200, 200, 205)
			s.Opacity = 0.12
			s.RiseVelocity = 3
			s.Size = 1.2
			s.Parent = m:FindFirstChild("Cap")
		end
		return m
	end

	--[[
		build.lantern{ at = Vector3 (on a wall face), facing = Vector3 (the
		face's outward direction), color = warm, range = 14, parent }
		A wall lantern on an iron bracket: a glowing glass body inside a dark
		frame with a cap and a finial, and its light.
	]]
	function build.lantern(spec: { [string]: any }): Model
		local m = model("Lantern", spec.parent)
		local facing: Vector3 = (spec.facing or Vector3.new(0, 0, -1)).Unit
		local base = CFrame.lookAt(spec.at, spec.at + facing)
		local iron = "#2b2a2a"
		part({ size = Vector3.new(0.6, 0.8, 0.3), cframe = base * CFrame.new(0, 0, -0.15), color = iron, material = "Metal", name = "Plate", parent = m })
		part({ size = Vector3.new(0.2, 0.2, 1.3), cframe = base * CFrame.new(0, 0.2, -0.8), color = iron, material = "Metal", name = "Arm", parent = m })
		local hang = base * CFrame.new(0, -0.55, -1.3)
		part({ size = Vector3.new(0.2, 0.25, 0.2), cframe = hang * CFrame.new(0, 0.62, 0), color = iron, material = "Metal", name = "Hook", parent = m })
		part({ size = Vector3.new(0.95, 0.25, 0.95), cframe = hang * CFrame.new(0, 0.37, 0), color = iron, material = "Metal", name = "Cap", parent = m })
		local glass = part({ size = Vector3.new(0.6, 0.8, 0.6), cframe = hang * CFrame.new(0, -0.15, 0), color = spec.color or "#ffc977", material = "Neon", transparency = 0.1, name = "Glow", parent = m })
		for _, cx in { -1, 1 } do
			for _, cz in { -1, 1 } do
				part({ size = Vector3.new(0.2, 0.8, 0.2), cframe = hang * CFrame.new(cx * 0.35, -0.15, cz * 0.35), color = iron, material = "Metal", name = "Bar", parent = m })
			end
		end
		part({ size = Vector3.new(0.8, 0.2, 0.8), cframe = hang * CFrame.new(0, -0.65, 0), color = iron, material = "Metal", name = "Base", parent = m })
		local light = Instance.new("PointLight")
		light.Color = color(spec.color or "#ffc977")
		light.Range = spec.range or 14
		light.Brightness = spec.brightness or 1.4
		light.Shadows = true
		light.Parent = glass
		return m
	end

	--[[
		build.railing(from, to, opts?) posts, a top and bottom rail and
		balusters between two floor points: opts.height = 3, opts.post = 0.5,
		opts.spacing = 5 (posts), opts.baluster = 0.75 (gap), opts.color.
	]]
	function build.railing(from: Vector3, to: Vector3, opts: { [string]: any }?): Model
		local o = opts or {}
		local h = o.height or 3
		local post = o.post or 0.5
		local c = o.color or "#6b4a35"
		local m = model("Railing", o.parent)
		local run = to - from
		local len = run.Magnitude
		local frame = CFrame.lookAt(from, to)
		local n = math.max(1, math.ceil(len / (o.spacing or 5)))
		for k = 0, n do
			part({ size = Vector3.new(post, h + 0.3, post), cframe = frame * CFrame.new(0, (h + 0.3) / 2, -len * k / n), color = jitter(c, 0.04), material = "Wood", name = "Post", parent = m })
			part({ size = Vector3.new(post + 0.2, 0.3, post + 0.2), cframe = frame * CFrame.new(0, h + 0.45, -len * k / n), color = c, material = "Wood", name = "PostCap", parent = m })
		end
		part({ size = Vector3.new(0.45, 0.3, len), cframe = frame * CFrame.new(0, h - 0.15, -len / 2), color = c, material = "Wood", name = "TopRail", parent = m, embedded = true })
		part({ size = Vector3.new(0.35, 0.25, len), cframe = frame * CFrame.new(0, 0.45, -len / 2), color = c, material = "Wood", name = "BottomRail", parent = m, embedded = true })
		local gap = o.baluster or 0.75
		local count = math.floor(len / gap)
		for k = 1, count - 1 do
			local z = len * k / count
			if math.abs((z / (len / n)) - math.floor(z / (len / n) + 0.5)) * (len / n) > post then
				part({ size = Vector3.new(0.2, h - 0.9, 0.2), cframe = frame * CFrame.new(0, 0.575 + (h - 0.9) / 2, -z), color = jitter(c, 0.05), material = "Wood", name = "Baluster", parent = m })
			end
		end
		return m
	end

	--[[
		build.tree{ at = Vector3 (ground), kind = "oak" | "pine" | "birch" |
		"round", height (default by kind), leaves = { colours }, parent }
		Faceted low-poly trees: canopies are clusters of turned blocks, pines
		stacked pyramids, trunks tapered and slightly bent.
	]]
	function build.tree(spec: { [string]: any }): Model
		local kind = spec.kind or "oak"
		local m = model(spec.name or (kind:gsub("^%l", string.upper) .. "Tree"), spec.parent)
		local at: Vector3 = spec.at
		local bark = spec.bark or (if kind == "birch" then "#e8e2d6" else "#6b4a35")
		local leaves = spec.leaves
			or (if kind == "pine" then { "#2f6b45", "#3a7a50", "#2a5e3e" } elseif kind == "birch" then { "#9cc964", "#b2d977", "#86b552" } else { "#5c9e4a", "#6fb357", "#4f8c41" })
		local height = spec.height or (if kind == "pine" then rng:NextNumber(12, 16) else rng:NextNumber(9, 13))
		local lean = CFrame.Angles(math.rad(rng:NextNumber(-3, 3)), rng:NextNumber(0, math.pi * 2), math.rad(rng:NextNumber(-3, 3)))
		local root = CFrame.new(at) * lean
		if kind == "pine" then
			part({ size = Vector3.new(1, height * 0.35, 1), cframe = root * CFrame.new(0, height * 0.175 - 0.2, 0), color = jitter(bark, 0.05), material = "Wood", name = "Trunk", parent = m, embedded = true })
			local tiers = 4
			for k = 0, tiers - 1 do
				local w = (height * 0.55) * (1 - k * 0.2)
				local th = height * 0.3
				local y = height * 0.25 + k * height * 0.18
				local tier = root * CFrame.new(0, y + th / 2, 0) * CFrame.Angles(0, math.rad(k * 45 + rng:NextNumber(-8, 8)), 0)
				local c = pick(leaves)
				for q = 0, 3 do
					part({ shape = "CornerWedge", size = Vector3.new(w / 2, th, w / 2), cframe = tier * CFrame.Angles(0, math.rad(q * 90), 0) * CFrame.new(w / 4, 0, -w / 4), color = jitter(c, 0.04), material = "Grass", name = "Needles", parent = m, embedded = true })
				end
			end
			return m
		end
		-- Trunk: two tapered pieces, the top one bent a little.
		local tH = height * (if kind == "round" then 0.55 else 0.5)
		local girth = if kind == "birch" then 0.8 else 1.4
		part({ size = Vector3.new(girth, tH * 0.55, girth), cframe = root * CFrame.new(0, tH * 0.275 - 0.3, 0), color = jitter(bark, 0.05), material = "Wood", name = "Trunk", parent = m, embedded = true })
		local upper = root * CFrame.new(0, tH * 0.55 - 0.3, 0) * CFrame.Angles(math.rad(rng:NextNumber(-8, 8)), 0, math.rad(rng:NextNumber(-8, 8)))
		part({ size = Vector3.new(girth * 0.75, tH * 0.55, girth * 0.75), cframe = upper * CFrame.new(0, tH * 0.275, 0), color = jitter(bark, 0.05), material = "Wood", name = "Trunk", parent = m, embedded = true })
		local crown = upper * CFrame.new(0, tH * 0.5, 0)
		-- Roots flaring at the base.
		for r = 0, 2 do
			part({ shape = "Wedge", size = Vector3.new(girth * 0.5, girth * 0.7, girth * 0.9), cframe = root * CFrame.Angles(0, math.rad(r * 120 + 20), 0) * CFrame.new(0, girth * 0.25, -girth * 0.7), color = jitter(bark, 0.06), material = "Wood", name = "Root", parent = m, embedded = true })
		end
		local blobs = if kind == "round" then 1 elseif kind == "birch" then 3 else 4
		local spread = height * (if kind == "birch" then 0.16 else 0.24)
		for b = 1, blobs do
			local off = if b == 1 then Vector3.new(0, height * 0.1, 0) else Vector3.new(rng:NextNumber(-spread, spread), rng:NextNumber(-0.5, 1.5), rng:NextNumber(-spread, spread))
			local r = height * (if kind == "round" then 0.32 elseif kind == "birch" then 0.2 else 0.26) * rng:NextNumber(0.8, 1.1)
			local c = pick(leaves)
			if b > 1 and kind ~= "round" then
				-- A branch out to the blob.
				local tip = (crown * CFrame.new(off * 0.8)).Position
				local from = crown.Position - Vector3.new(0, 1, 0)
				local len = (tip - from).Magnitude
				part({ size = Vector3.new(0.5, 0.5, len), cframe = CFrame.lookAt(from:Lerp(tip, 0.5), tip), color = jitter(bark, 0.05), material = "Wood", name = "Branch", parent = m, embedded = true })
			end
			for k = 1, 3 do
				local s = r * rng:NextNumber(0.75, 1.05) * (if k == 1 then 1.1 else 0.85)
				local jitterPos = Vector3.new(rng:NextNumber(-r, r), rng:NextNumber(-r, r) * 0.4, rng:NextNumber(-r, r)) * 0.35
				part({ size = Vector3.new(s, s * rng:NextNumber(0.75, 0.95), s), cframe = crown * CFrame.new(off + jitterPos) * CFrame.Angles(rng:NextNumber(0, 1.2), rng:NextNumber(0, 6.3), rng:NextNumber(0, 1.2)), color = jitter(c, 0.05), material = "Grass", name = "Leaves", parent = m, embedded = true })
			end
			-- A lighter cap catching the sun.
			part({ size = Vector3.new(r * 0.6, r * 0.45, r * 0.6), cframe = crown * CFrame.new(off + Vector3.new(0, r * 0.45, 0)) * CFrame.Angles(0, rng:NextNumber(0, 6.3), math.rad(20)), color = color(c):Lerp(Color3.fromRGB(230, 240, 150), 0.25), material = "Grass", name = "Leaves", parent = m, embedded = true })
		end
		return m
	end

	--[[ build.bush{ at, size = 3, leaves, flowers = false, parent }: a low
	cluster of turned blocks sunk a little into the ground. ]]
	function build.bush(spec: { [string]: any }): Model
		local m = model("Bush", spec.parent)
		local size = spec.size or 3
		local leaves = spec.leaves or { "#5c9e4a", "#6fb357", "#4f8c41" }
		for k = 1, rng:NextInteger(3, 5) do
			local s = size * rng:NextNumber(0.45, 0.75)
			local off = Vector3.new(rng:NextNumber(-0.4, 0.4) * size, s * 0.3, rng:NextNumber(-0.4, 0.4) * size)
			part({ size = Vector3.new(s, s * 0.8, s), cframe = CFrame.new(spec.at + off) * CFrame.Angles(rng:NextNumber(0, 0.6), rng:NextNumber(0, 6.3), rng:NextNumber(0, 0.6)), color = jitter(pick(leaves), 0.05), material = "Grass", name = "Leaves", parent = m, embedded = true })
		end
		if spec.flowers then
			for k = 1, 5 do
				local off = Vector3.new(rng:NextNumber(-0.3, 0.3) * size, size * rng:NextNumber(0.3, 0.42), rng:NextNumber(-0.3, 0.3) * size)
				part({ size = Vector3.new(0.35, 0.35, 0.35), at = spec.at + off, color = spec.flowers == true and pick({ "#ff8fa3", "#ffffff", "#ffd166" }) or spec.flowers, name = "Blossom", parent = m, embedded = true })
			end
		end
		return m
	end

	--[[ build.rock{ at, size = 3, color = "#8f8c86", mossy = false, parent }:
	two to four turned blocks and a wedge, a third sunk into the ground. ]]
	function build.rock(spec: { [string]: any }): Model
		local m = model("Rock", spec.parent)
		local size = spec.size or 3
		local c = spec.color or "#8f8c86"
		for k = 1, rng:NextInteger(2, 4) do
			local s = size * (if k == 1 then 1 else rng:NextNumber(0.4, 0.7))
			local off = if k == 1 then Vector3.new(0, s * 0.18, 0) else Vector3.new(rng:NextNumber(-0.5, 0.5) * size, s * 0.15, rng:NextNumber(-0.5, 0.5) * size)
			part({ shape = if k == 3 then "Wedge" else "Block", size = Vector3.new(math.max(0.3, s * rng:NextNumber(0.9, 1.3)), math.max(0.3, s * rng:NextNumber(0.55, 0.8)), math.max(0.3, s)), cframe = CFrame.new(spec.at + off) * CFrame.Angles(rng:NextNumber(-0.3, 0.3), rng:NextNumber(0, 6.3), rng:NextNumber(-0.3, 0.3)), color = jitter(c, 0.06), material = "Slate", name = "Stone", parent = m, embedded = true })
		end
		if spec.mossy then
			part({ size = Vector3.new(size * 0.7, 0.3, size * 0.6), cframe = CFrame.new(spec.at + Vector3.new(0, size * 0.42, 0)) * CFrame.Angles(0, rng:NextNumber(0, 6.3), 0.1), color = "#6f9a4a", material = "Grass", name = "Moss", parent = m, embedded = true })
		end
		return m
	end

	--[[ build.flowers{ at, radius = 2, count = 7, colors, parent }: a patch
	of little flowers (stem, four petals, a heart), in a loose cluster. ]]
	function build.flowers(spec: { [string]: any }): Model
		local m = model("Flowers", spec.parent)
		local colors = spec.colors or { "#ff8fa3", "#ffd166", "#ffffff", "#b39ddb", "#ff7b54" }
		local radius = spec.radius or 2
		for k = 1, spec.count or 7 do
			local a, d = rng:NextNumber(0, math.pi * 2), math.sqrt(rng:NextNumber()) * radius
			local p = spec.at + Vector3.new(math.cos(a) * d, 0, math.sin(a) * d)
			local h = rng:NextNumber(0.7, 1.4)
			local tilt = CFrame.new(p) * CFrame.Angles(rng:NextNumber(-0.15, 0.15), rng:NextNumber(0, 6.3), rng:NextNumber(-0.15, 0.15))
			part({ size = Vector3.new(0.2, h, 0.2), cframe = tilt * CFrame.new(0, h / 2, 0), color = "#4f8c41", material = "Grass", name = "Stem", parent = m, embedded = true })
			local head = tilt * CFrame.new(0, h + 0.05, 0)
			local c = pick(colors)
			for q = 0, 3 do
				part({ size = Vector3.new(0.35, 0.2, 0.35), cframe = head * CFrame.Angles(0, math.rad(q * 90 + 45), 0) * CFrame.new(0, q * 0.03, -0.25), color = jitter(c, 0.04), name = "Petal", parent = m, embedded = true })
			end
			part({ size = Vector3.new(0.25, 0.25, 0.25), cframe = head * CFrame.new(0, 0.05, 0), color = "#ffcf33", name = "Heart", parent = m, embedded = true })
		end
		return m
	end

	--[[ build.grass{ at, radius = 1.5, count = 6, color, parent }: tufts of
	thin leaning blades, for wall bases, path edges and around rocks. ]]
	function build.grass(spec: { [string]: any }): Model
		local m = model("Grass", spec.parent)
		local radius = spec.radius or 1.5
		local c = spec.color or "#6aa84f"
		for k = 1, spec.count or 6 do
			local a, d = rng:NextNumber(0, math.pi * 2), math.sqrt(rng:NextNumber()) * radius
			local p = spec.at + Vector3.new(math.cos(a) * d, 0, math.sin(a) * d)
			for b = 1, 3 do
				local h = rng:NextNumber(0.6, 1.3)
				part({ shape = "Wedge", size = Vector3.new(0.2, h, 0.35), cframe = CFrame.new(p) * CFrame.Angles(0, rng:NextNumber(0, 6.3), 0) * CFrame.Angles(rng:NextNumber(-0.35, 0.35), 0, 0) * CFrame.new(0, h / 2, 0), color = jitter(c, 0.08), material = "Grass", name = "Blade", parent = m, embedded = true })
			end
		end
		return m
	end

	--[[ build.barrel{ at (ground), height = 3, color, parent }, build.crate{
	at, size = 2.5, color, parent }, build.sack{ at, color, parent }: props
	with their own detail (hoops and a lid, a frame and a brace, a tie). ]]
	function build.barrel(spec: { [string]: any }): Model
		local m = model("Barrel", spec.parent)
		local h = spec.height or 3
		local r = h * 0.38
		local up = CFrame.new(spec.at) * CFrame.Angles(0, rng:NextNumber(0, 6.3), 0) * CFrame.Angles(0, 0, math.rad(90))
		part({ shape = "Cylinder", size = Vector3.new(h, r * 2, r * 2), cframe = up * CFrame.new(h / 2, 0, 0), color = jitter(spec.color or "#8a5a3a", 0.05), material = "WoodPlanks", name = "Body", parent = m })
		for _, x in { 0.18, 0.82 } do
			part({ shape = "Cylinder", size = Vector3.new(0.25, r * 2 + 0.12, r * 2 + 0.12), cframe = up * CFrame.new(h * x, 0, 0), color = "#3d3a38", material = "Metal", name = "Hoop", parent = m, embedded = true })
		end
		part({ shape = "Cylinder", size = Vector3.new(0.2, r * 1.8, r * 1.8), cframe = up * CFrame.new(h + 0.1, 0, 0), color = jitter("#6b4330", 0.05), material = "Wood", name = "Lid", parent = m })
		return m
	end
	function build.crate(spec: { [string]: any }): Model
		local m = model("Crate", spec.parent)
		local s = spec.size or 2.5
		local c = spec.color or "#b08550"
		local cf = CFrame.new(spec.at + Vector3.new(0, s / 2, 0)) * CFrame.Angles(0, math.rad(rng:NextNumber(-6, 6)), 0)
		part({ size = Vector3.new(s - 0.2, s - 0.2, s - 0.2), cframe = cf, color = jitter(c, 0.04), material = "WoodPlanks", name = "Box", parent = m })
		local e = 0.3
		for _, axis in { "X", "Y", "Z" } do
			for _, a in { -1, 1 } do
				for _, b in { -1, 1 } do
					-- A different thickness per direction, so where three
					-- battens meet at a corner no two faces are coplanar.
					local size = if axis == "X" then Vector3.new(s, e, e) elseif axis == "Y" then Vector3.new(e + 0.04, s + 0.04, e + 0.04) else Vector3.new(e - 0.04, e - 0.04, s - 0.04)
					local off = if axis == "X" then Vector3.new(0, a, b) elseif axis == "Y" then Vector3.new(a, 0, b) else Vector3.new(a, b, 0)
					part({ size = size, cframe = cf * CFrame.new(off * (s / 2 - e / 2)), color = jitter(color(c):Lerp(Color3.new(0, 0, 0), 0.25), 0.04), material = "Wood", name = "Edge", parent = m, embedded = true })
				end
			end
		end
		for _, side in { -1, 1 } do
			part({ size = Vector3.new(0.2, e, (s - e) * 1.38), cframe = cf * CFrame.new(side * (s / 2 - 0.05), 0, 0) * CFrame.Angles(math.rad(45), 0, 0), color = jitter(color(c):Lerp(Color3.new(0, 0, 0), 0.2), 0.04), material = "Wood", name = "Brace", parent = m, embedded = true })
		end
		return m
	end
	function build.sack(spec: { [string]: any }): Model
		local m = model("Sack", spec.parent)
		local c = spec.color or "#d8c39a"
		local cf = CFrame.new(spec.at) * CFrame.Angles(math.rad(rng:NextNumber(-8, 8)), rng:NextNumber(0, 6.3), 0)
		part({ shape = "Ball", size = Vector3.new(1.8, 1.8, 1.8), cframe = cf * CFrame.new(0, 0.75, 0), color = jitter(c, 0.04), material = "Fabric", name = "Body", parent = m, embedded = true })
		part({ size = Vector3.new(1.6, 1.2, 1.4), cframe = cf * CFrame.new(0, 0.6, 0), color = jitter(c, 0.04), material = "Fabric", name = "Base", parent = m, embedded = true })
		part({ size = Vector3.new(0.6, 0.5, 0.6), cframe = cf * CFrame.new(0, 1.75, 0), color = jitter(c, 0.04), material = "Fabric", name = "Neck", parent = m, embedded = true })
		part({ size = Vector3.new(0.7, 0.2, 0.7), cframe = cf * CFrame.new(0, 1.55, 0), color = "#7a5a3a", material = "Fabric", name = "Tie", parent = m, embedded = true })
		return m
	end

	--[[
		build.greeble(part, opts?) breaks a flat sci-fi surface into panels:
		opts.face = "Front" (any of FACES), opts.cell = 1.6 (smallest panel),
		opts.depth = { 0.1, 0.35 }, opts.color (default the part's, shaded),
		opts.lights = "#38e1ff" (a few glowing strips), opts.vents = true.
		Panels sit proud of the face with seams between them.
	]]
	function build.greeble(target: BasePart, opts: { [string]: any }?): Model
		local o = opts or {}
		local m = model("Greebles", o.parent or target.Parent)
		local face = o.face or "Front"
		local n = build.FACES[face]
		local s = target.Size
		-- In the face's frame: right, up and out.
		local out = n
		local up = if math.abs(n.Y) > 0.9 then Vector3.new(0, 0, -1) else Vector3.new(0, 1, 0)
		local right = up:Cross(out)
		local function extent(v: Vector3)
			return math.abs(v.X) * s.X + math.abs(v.Y) * s.Y + math.abs(v.Z) * s.Z
		end
		local W, H, D = extent(right), extent(up), extent(out)
		local faceCf = target.CFrame * CFrame.fromMatrix(out * D / 2, right, up, -out)
		local base = o.color or target.Color
		local minCell = o.cell or 1.6
		local depth = o.depth or { 0.2, 0.45 }
		local seam = 0.12
		local function cell(x0: number, y0: number, x1: number, y1: number, level: number)
			local w, h = x1 - x0, y1 - y0
			-- A big face is always cut at least twice: one panel the size of
			-- the wall is the plain box this is here to break up.
			if level < 4 and (w > minCell * 2 or h > minCell * 2) and (level < 2 or rng:NextNumber() < 0.85) then
				if w >= h then
					local cut = x0 + w * rng:NextNumber(0.3, 0.7)
					cell(x0, y0, cut, y1, level + 1)
					cell(cut, y0, x1, y1, level + 1)
				else
					local cut = y0 + h * rng:NextNumber(0.3, 0.7)
					cell(x0, y0, x1, cut, level + 1)
					cell(x0, cut, x1, y1, level + 1)
				end
				return
			end
			local pw, ph = w - seam, h - seam
			if pw < 0.3 or ph < 0.3 then
				return
			end
			local d = rng:NextNumber(depth[1], depth[2])
			local cx, cy = (x0 + x1) / 2 - W / 2, (y0 + y1) / 2 - H / 2
			local roll = rng:NextNumber()
			local panelCf = faceCf * CFrame.new(cx, cy, -d / 2)
			part({ size = Vector3.new(pw, ph, d), cframe = panelCf, color = jitter(color(base):Lerp(Color3.new(1, 1, 1), rng:NextNumber(-0.05, 0.12)), 0.03), material = pick({ "Metal", "DiamondPlate", "SmoothPlastic" }), name = "Panel", parent = m, embedded = true })
			if o.vents ~= false and roll < 0.18 and pw > 1 and ph > 1 then
				local slats = math.floor(ph / 0.45)
				for k = 1, slats - 1 do
					part({ size = Vector3.new(pw * 0.8, 0.2, 0.2), cframe = panelCf * CFrame.new(0, -ph / 2 + ph * k / slats, -d / 2 - 0.1), color = "#2a2e36", material = "Metal", name = "Slat", parent = m })
				end
			elseif o.lights ~= false and roll > 0.86 and pw > 1 then
				part({ size = Vector3.new(pw * 0.7, 0.2, 0.2), cframe = panelCf * CFrame.new(0, ph / 2 - 0.3, -d / 2 - 0.1), color = o.lights or "#38e1ff", material = "Neon", name = "Strip", parent = m })
			elseif roll > 0.7 then
				for _, bx in { -1, 1 } do
					part({ size = Vector3.new(0.2, 0.2, 0.2), cframe = panelCf * CFrame.new(bx * (pw / 2 - 0.25), ph / 2 - 0.25, -d / 2 - 0.1), color = "#9aa3b0", material = "Metal", name = "Bolt", parent = m })
				end
			end
		end
		cell(0, 0, W, H, 0)
		return m
	end

	--[[
		build.pipe(points, opts?) a run of pipe through the points with a
		joint at each bend, collars every opts.collar (4) studs and a flange
		at both ends: opts.radius = 0.5, opts.color, opts.parent.
	]]
	function build.pipe(points: { Vector3 }, opts: { [string]: any }?): Model
		local o = opts or {}
		local m = model("Pipe", o.parent)
		local r = o.radius or 0.5
		local c = o.color or "#7a8494"
		for i = 1, #points - 1 do
			local a, b = points[i], points[i + 1]
			local len = (b - a).Magnitude
			local cf = CFrame.lookAt(a, b) * CFrame.Angles(0, math.rad(90), 0)
			part({ shape = "Cylinder", size = Vector3.new(len, r * 2, r * 2), cframe = cf * CFrame.new(len / 2, 0, 0), color = c, material = "Metal", name = "Run", parent = m })
			local every = o.collar or 4
			for k = 1, math.floor(len / every) do
				part({ shape = "Cylinder", size = Vector3.new(0.3, r * 2 + 0.2, r * 2 + 0.2), cframe = cf * CFrame.new(k * every, 0, 0), color = "#4b525e", material = "Metal", name = "Collar", parent = m, embedded = true })
			end
		end
		for i, p in points do
			local isEnd = i == 1 or i == #points
			part({ shape = if isEnd then "Cylinder" else "Ball", size = if isEnd then Vector3.new(0.3, r * 2 + 0.5, r * 2 + 0.5) else Vector3.new(r * 2.3, r * 2.3, r * 2.3), cframe = if isEnd then CFrame.lookAt(p, points[if i == 1 then 2 else #points - 1]) * CFrame.Angles(0, math.rad(90), 0) else CFrame.new(p), color = "#4b525e", material = "Metal", name = if isEnd then "Flange" else "Elbow", parent = m, embedded = true })
		end
		return m
	end

	--[[ build.cable(a, b, opts?) a hanging cable from a to b: opts.sag = 1.5,
	opts.thickness = 0.2, opts.segments = 10, opts.color. ]]
	function build.cable(a: Vector3, b: Vector3, opts: { [string]: any }?): Model
		local o = opts or {}
		local m = model("Cable", o.parent)
		local n = o.segments or 10
		local sag = o.sag or 1.5
		local function at(t: number): Vector3
			return a:Lerp(b, t) - Vector3.new(0, sag * 4 * t * (1 - t), 0)
		end
		for k = 0, n - 1 do
			local p0, p1 = at(k / n), at((k + 1) / n)
			part({ size = Vector3.new(o.thickness or 0.2, o.thickness or 0.2, (p1 - p0).Magnitude + 0.05), cframe = CFrame.lookAt(p0:Lerp(p1, 0.5), p1), color = o.color or "#1d1f24", material = "SmoothPlastic", name = "Cable", parent = m, embedded = true })
		end
		return m
	end
end
