-- rbxnative.check: a linter for builds. It reads parts and reports what a
-- player would notice and a screenshot hides: floating pieces, z-fighting
-- faces, hairline gaps, off-grid values, paper-thin parts, doorways a
-- character can't use, and the part budget.
--
--   local report = rbxnative.check.build(workspace.House)
--   print(report.summary)
--   for _, issue in report.issues do print(issue.kind, issue.path, issue.detail) end
--
-- Fix and run it again until `report.ok` is true.

local check = {}

local EPS = 0.002 -- below this, two faces are the same plane
local GAP = 0.05 -- a visible hairline gap
local THIN = 0.2
-- A face this big (sq studs) must carry some detail, within REACH studs.
local PLAIN_AREA = 36
local REACH = 3

local function pathOf(inst: Instance): string
	return inst:GetFullName()
end

local function fmt(n: number): string
	return string.format("%.3g", n)
end

-- Every BasePart under `root` (and `root` itself).
local function partsOf(root: Instance): { BasePart }
	local out = {}
	if root:IsA("BasePart") then
		table.insert(out, root)
	end
	for _, d in root:GetDescendants() do
		if d:IsA("BasePart") then
			table.insert(out, d)
		end
	end
	return out
end

local function isBox(p: BasePart): boolean
	return p.ClassName == "Part" and (p :: Part).Shape == Enum.PartType.Block
end

local function visible(p: BasePart): boolean
	return p.Transparency < 0.95
end

-- World AABB of an oriented box.
local function aabb(p: BasePart): (Vector3, Vector3)
	local cf, half = p.CFrame, p.Size / 2
	local ext = Vector3.new(
		math.abs(cf.XVector.X) * half.X + math.abs(cf.YVector.X) * half.Y + math.abs(cf.ZVector.X) * half.Z,
		math.abs(cf.XVector.Y) * half.X + math.abs(cf.YVector.Y) * half.Y + math.abs(cf.ZVector.Y) * half.Z,
		math.abs(cf.XVector.Z) * half.X + math.abs(cf.YVector.Z) * half.Y + math.abs(cf.ZVector.Z) * half.Z
	)
	return cf.Position - ext, cf.Position + ext
end

-- Faces of a box: centre, outward normal, the two in-plane axes and the
-- half extents along them.
type Face = { c: Vector3, n: Vector3, u: Vector3, v: Vector3, hu: number, hv: number }

local function facesOf(p: BasePart): { Face }
	local cf, h = p.CFrame, p.Size / 2
	local X, Y, Z = cf.XVector, cf.YVector, cf.ZVector
	local P = cf.Position
	return {
		{ c = P + X * h.X, n = X, u = Y, v = Z, hu = h.Y, hv = h.Z },
		{ c = P - X * h.X, n = -X, u = Y, v = Z, hu = h.Y, hv = h.Z },
		{ c = P + Y * h.Y, n = Y, u = X, v = Z, hu = h.X, hv = h.Z },
		{ c = P - Y * h.Y, n = -Y, u = X, v = Z, hu = h.X, hv = h.Z },
		{ c = P + Z * h.Z, n = Z, u = X, v = Y, hu = h.X, hv = h.Y },
		{ c = P - Z * h.Z, n = -Z, u = X, v = Y, hu = h.X, hv = h.Y },
	}
end

-- Area two coplanar face rectangles share, by separating axes in 2D: 0 when
-- they don't overlap. Exact for axis-aligned pairs, a close lower bound for
-- rotated ones (enough to flag z-fighting).
local function sharedArea(a: Face, b: Face): number
	local d = b.c - a.c
	-- b's corners in a's 2D frame
	local bu = Vector2.new(b.u:Dot(a.u), b.u:Dot(a.v)) * b.hu
	local bv = Vector2.new(b.v:Dot(a.u), b.v:Dot(a.v)) * b.hv
	local bc = Vector2.new(d:Dot(a.u), d:Dot(a.v))
	local ex = math.abs(bu.X) + math.abs(bv.X)
	local ey = math.abs(bu.Y) + math.abs(bv.Y)
	local ox = math.min(a.hu, bc.X + ex) - math.max(-a.hu, bc.X - ex)
	local oy = math.min(a.hv, bc.Y + ey) - math.max(-a.hv, bc.Y - ey)
	if ox <= 0 or oy <= 0 then
		return 0
	end
	-- Rotated within the plane: shrink to what the rotated rect really covers.
	local aligned = math.abs(bu.X * bu.Y) < 1e-4 and math.abs(bv.X * bv.Y) < 1e-4
	if not aligned then
		local area = ox * oy
		return area * 0.5
	end
	return ox * oy
end

-- Do two oriented boxes overlap by more than `slack` studs? Separating axis
-- test on the 15 axes.
local function overlapDepth(a: BasePart, b: BasePart): number
	local ca, cb = a.CFrame, b.CFrame
	local ha, hb = a.Size / 2, b.Size / 2
	local A = { ca.XVector, ca.YVector, ca.ZVector }
	local B = { cb.XVector, cb.YVector, cb.ZVector }
	local ea = { ha.X, ha.Y, ha.Z }
	local eb = { hb.X, hb.Y, hb.Z }
	local t = cb.Position - ca.Position
	local best = math.huge
	local function test(axis: Vector3)
		local m = axis.Magnitude
		if m < 1e-6 then
			return true
		end
		axis /= m
		local ra = 0
		local rb = 0
		for i = 1, 3 do
			ra += ea[i] * math.abs(A[i]:Dot(axis))
			rb += eb[i] * math.abs(B[i]:Dot(axis))
		end
		local pen = ra + rb - math.abs(t:Dot(axis))
		if pen < best then
			best = pen
		end
		return pen > 0
	end
	for i = 1, 3 do
		if not test(A[i]) or not test(B[i]) then
			return 0
		end
	end
	for i = 1, 3 do
		for j = 1, 3 do
			if not test(A[i]:Cross(B[j])) then
				return 0
			end
		end
	end
	return best
end

local function offGrid(v: number, grid: number): boolean
	local r = v / grid
	return math.abs(r - math.round(r)) > 1e-3
end

--[[
	check.build(root, opts?) -> { ok, summary, issues = { {kind, path, detail} }, counts }
	opts.grid    = 0.05: positions and sizes should be multiples of this
	opts.budget  = 0: warn past this many parts (0 = no budget)
	opts.ground  = Y of the ground (default: the lowest part bottom, or the
	               top of Workspace.Baseplate / Terrain when present)
	opts.ignore  = { [string]: true } issue kinds to skip
	opts.max     = 60: issues listed per kind (the counts keep the totals)
	Kinds: floating, unbalanced, zfight, gap, deep_overlap, thin, off_grid, unanchored,
	       invisible_collider, tiny, door, plain, primitive, budget.
	A part with the attribute Plain = true is a deliberate plain surface.
]]
function check.build(root: Instance, opts: { [string]: any }?): { [string]: any }
	local o = opts or {}
	local grid = o.grid or 0.05
	local maxPer = o.max or 60
	local ignore = o.ignore or {}
	local parts = partsOf(root)
	local own = #parts
	-- What the build stands on but doesn't own (a floor, another model):
	-- it supports, it is never reported.
	if root ~= workspace then
		for _, d in workspace:GetDescendants() do
			if d:IsA("BasePart") and d.ClassName ~= "Terrain" and not d:IsDescendantOf(root) and d ~= root then
				table.insert(parts, d)
			end
		end
	end
	local issues = {}
	local counts: { [string]: number } = {}
	local function add(kind: string, inst: Instance, detail: string)
		if ignore[kind] or (inst:IsA("BasePart") and not inst:IsDescendantOf(root) and inst ~= root) then
			return
		end
		counts[kind] = (counts[kind] or 0) + 1
		if counts[kind] <= maxPer then
			table.insert(issues, { kind = kind, path = pathOf(inst), detail = detail })
		end
	end

	-- Ground height.
	local ground = o.ground
	if not ground then
		local base = workspace:FindFirstChild("Baseplate")
		if base and base:IsA("BasePart") then
			local _, hi = aabb(base)
			ground = hi.Y
		end
	end

	-- Per-part checks and the spatial hash.
	-- Which parts a joint holds, read from the joints themselves:
	-- `GetJoints` is not there in every runtime this runs in.
	local jointed: { [Instance]: boolean } = {}
	for _, d in root:GetDescendants() do
		if d:IsA("JointInstance") or d:IsA("WeldConstraint") then
			if d.Part0 then
				jointed[d.Part0] = true
			end
			if d.Part1 then
				jointed[d.Part1] = true
			end
		end
	end
	local boxes = {}
	local lowest = math.huge
	local cell = 8
	local hash: { [string]: { number } } = {}
	for i, p in parts do
		local lo, hi = aabb(p)
		boxes[i] = { lo = lo, hi = hi }
		lowest = math.min(lowest, lo.Y)
		local s = p.Size
		local minSide = math.min(s.X, s.Y, s.Z)
		if visible(p) and minSide < THIN and minSide >= 0.05 then
			add("thin", p, "thinnest side " .. fmt(minSide) .. " studs (< " .. THIN .. "): flickers and vanishes at a distance")
		end
		if minSide < 0.05 then
			add("tiny", p, "a side of " .. fmt(minSide) .. " studs: invisible from a few studs away")
		end
		if not p.Anchored and not jointed[p] then
			add("unanchored", p, "not anchored and not welded: it will fall or be pushed around")
		end
		if not visible(p) and p.CanCollide then
			add("invisible_collider", p, "invisible but collides: players bump into nothing (fine for barriers, say so)")
		end
		-- Sizes only, of blocks turned in right angles: a sloped roof, a
		-- wedge sized by its slope, is off the grid on purpose.
		local size = p.Size
		local function square(v: Vector3)
			local a = math.max(math.abs(v.X), math.abs(v.Y), math.abs(v.Z))
			return a > 0.9999
		end
		if isBox(p) and not p:GetAttribute("Detail") and not p:GetAttribute("Embedded") and square(p.CFrame.XVector) and square(p.CFrame.YVector) and (offGrid(size.X, grid) or offGrid(size.Y, grid) or offGrid(size.Z, grid)) then
			add("off_grid", p, "size " .. tostring(size) .. " is not on the " .. grid .. " grid: later pieces won't line up")
		end
		for x = math.floor(lo.X / cell), math.floor(hi.X / cell) do
			for y = math.floor(lo.Y / cell), math.floor(hi.Y / cell) do
				for z = math.floor(lo.Z / cell), math.floor(hi.Z / cell) do
					local key = x .. "," .. y .. "," .. z
					local list = hash[key]
					if not list then
						list = {}
						hash[key] = list
					end
					table.insert(list, i)
				end
			end
		end
	end
	if not ground then
		ground = lowest
	end

	-- Pairs: z-fighting, gaps, deep overlaps, and who touches whom.
	local touching: { [number]: { number } } = {}
	local seen: { [number]: boolean } = {}
	local n = #parts
	for _, list in hash do
		for a = 1, #list do
			local i = list[a]
			for b = a + 1, #list do
				local j = list[b]
				local key = if i < j then i * n + j else j * n + i
				if seen[key] then
					continue
				end
				seen[key] = true
				local A, B = boxes[i], boxes[j]
				if A.lo.X > B.hi.X + GAP or B.lo.X > A.hi.X + GAP or A.lo.Y > B.hi.Y + GAP or B.lo.Y > A.hi.Y + GAP or A.lo.Z > B.hi.Z + GAP or B.lo.Z > A.hi.Z + GAP then
					continue
				end
				local pi, pj = parts[i], parts[j]
				local depth = overlapDepth(pi, pj)
				local touch = depth > -EPS
				-- Parts marked Embedded are pushed into others on purpose (a
				-- chimney through a roof, a rail through a post): no gaps or
				-- buried-part reports between them and their neighbours.
				local embedded = pi:GetAttribute("Embedded") or pj:GetAttribute("Embedded")
				if isBox(pi) and isBox(pj) then
					for _, fa in facesOf(pi) do
						for _, fb in facesOf(pj) do
							local dot = fa.n:Dot(fb.n)
							if math.abs(dot) < 0.9999 then
								continue
							end
							local dist = (fb.c - fa.c):Dot(fa.n)
							if dot > 0 and math.abs(dist) < EPS and visible(pi) and visible(pj) then
								local area = sharedArea(fa, fb)
								if area > 0.01 and (pi.Color ~= pj.Color or pi.Material ~= pj.Material) then
									add("zfight", pi, "a face is coplanar with " .. pathOf(pj) .. " over " .. fmt(area) .. " sq studs: it flickers. Inset one by 0.01 or more")
								end
							elseif dot < 0 and dist > EPS and dist < GAP then
								local area = sharedArea(fa, fb)
								if area > 0.05 then
									touch = true
									if not embedded then
										add("gap", pi, fmt(dist) .. " stud gap to " .. pathOf(pj) .. ": a hairline of light shows through. Close it")
									end
								end
							end
						end
					end
				end
				if not embedded and depth > 0.25 and isBox(pi) and isBox(pj) and visible(pi) and visible(pj) then
					local vi, vj = pi.Size.X * pi.Size.Y * pi.Size.Z, pj.Size.X * pj.Size.Y * pj.Size.Z
					local small = if vi < vj then pi else pj
					local big = if small == pi then pj else pi
					-- A part buried inside a bigger one of the same look is wasted.
					if small.Color == big.Color and small.Material == big.Material and depth >= math.min(small.Size.X, small.Size.Y, small.Size.Z) * 0.98 then
						add("deep_overlap", small, "sits inside " .. pathOf(big) .. " with the same colour and material: delete it or merge")
					end
				end
				if touch then
					touching[i] = touching[i] or {}
					touching[j] = touching[j] or {}
					table.insert(touching[i], j)
					table.insert(touching[j], i)
				end
			end
		end
	end

	-- Floating: not connected through touching parts to the ground or to
	-- something outside `root` (the parts it was placed on).
	local supported: { [number]: boolean } = {}
	local queue = {}
	for i, p in parts do
		local onGround = boxes[i].lo.Y <= ground + GAP or i > own
		if onGround then
			supported[i] = true
			table.insert(queue, i)
		end
	end
	while #queue > 0 do
		local i = table.remove(queue) :: number
		for _, j in touching[i] or {} do
			if not supported[j] then
				supported[j] = true
				table.insert(queue, j)
			end
		end
	end
	for i, p in parts do
		if not supported[i] and visible(p) then
			add("floating", p, "touches nothing that reaches the ground: it hangs in the air")
		end
	end

	-- Balance: a part held up only from below whose centre isn't over what
	-- holds it (a table on two legs along one edge, a shelf on one bracket).
	for i = 1, own do
		local p = parts[i]
		local box = boxes[i]
		if box.lo.Y <= ground + GAP or not visible(p) then
			continue
		end
		local below = {}
		local other = false
		for _, j in touching[i] or {} do
			local b = boxes[j]
			if math.abs(b.hi.Y - box.lo.Y) < 0.06 then
				table.insert(below, b)
			elseif b.hi.Y > box.lo.Y + 0.06 then
				other = true -- held from the side or above: a wall lamp, a hanging sign
			end
		end
		if other or #below == 0 then
			continue
		end
		local x0, x1, z0, z1 = math.huge, -math.huge, math.huge, -math.huge
		for _, b in below do
			x0 = math.min(x0, math.max(b.lo.X, box.lo.X))
			x1 = math.max(x1, math.min(b.hi.X, box.hi.X))
			z0 = math.min(z0, math.max(b.lo.Z, box.lo.Z))
			z1 = math.max(z1, math.min(b.hi.Z, box.hi.Z))
		end
		local c = p.Position
		if c.X < x0 - 0.05 or c.X > x1 + 0.05 or c.Z < z0 - 0.05 or c.Z > z1 + 0.05 then
			add("unbalanced", p, "its centre isn't over what holds it up: it would tip. Add supports on the other side or move them under it")
		end
	end

	-- Doorways: an opening in a wall line too small for an R15 character
	-- (2 wide, 5.2 tall with a jump). Look for pairs of tall parts with a
	-- header over a gap between them.
	local doorSeen: { [number]: boolean } = {}
	for i, p in parts do
		if p.Size.Y >= 6 and isBox(p) then
			for _, j in touching[i] or {} do
				local q = parts[j]
				-- a header spanning above: lower face above the ground
				local lo = boxes[j].lo.Y - ground
				if not doorSeen[j] and q ~= p and lo > 0.5 and lo < 7 and boxes[j].hi.Y <= boxes[i].hi.Y + 0.01 and q.Name:lower():find("header") then
					doorSeen[j] = true
					add("door", q, "opening under it is " .. fmt(lo) .. " studs tall: an R15 character needs 7 or more to walk through comfortably")
				end
			end
		end
	end

	-- Plain faces: a big side with nothing on it (no trim, beams, stones,
	-- windows, props) reads as an unfinished 2010-style build. A face is
	-- plain when over half of it lies more than REACH studs from any part
	-- touching it. Floors, roofs' undersides, faces under 2 studs across,
	-- glass, neon and foliage are left out.
	for i = 1, own do
		local p = parts[i]
		if not isBox(p) or not visible(p) or p:GetAttribute("Plain") then
			continue
		end
		local m = p.Material
		-- Foliage is a mass of leaves, not a wall.
		if m == Enum.Material.Glass or m == Enum.Material.Neon or m == Enum.Material.ForceField or m == Enum.Material.Grass or m == Enum.Material.LeafyGrass then
			continue
		end
		for _, f in facesOf(p) do
			-- A slab's edge or a beam's side is too thin to hold any detail.
			if math.abs(f.n.Y) > 0.8 or f.hu * f.hv * 4 < PLAIN_AREA or math.min(f.hu, f.hv) * 2 < 2 then
				continue
			end
			local rects = {}
			for _, j in touching[i] or {} do
				local q = parts[j]
				local d = q.Position - f.c
				local h = q.Size / 2
				local X, Y, Z = q.CFrame.XVector, q.CFrame.YVector, q.CFrame.ZVector
				local function ext(axis: Vector3)
					return math.abs(X:Dot(axis)) * h.X + math.abs(Y:Dot(axis)) * h.Y + math.abs(Z:Dot(axis)) * h.Z
				end
				local en, out = ext(f.n), d:Dot(f.n)
				if out + en > -0.05 and out - en < 2 then
					table.insert(rects, { d:Dot(f.u), d:Dot(f.v), ext(f.u), ext(f.v) })
				end
			end
			local total, bare = 0, 0
			local step = 2
			local nu, nv = math.max(1, math.floor(f.hu * 2 / step)), math.max(1, math.floor(f.hv * 2 / step))
			for a = 0, nu - 1 do
				for b = 0, nv - 1 do
					local u = -f.hu + (a + 0.5) * f.hu * 2 / nu
					local v = -f.hv + (b + 0.5) * f.hv * 2 / nv
					total += 1
					local near = false
					for _, r in rects do
						local du = math.max(0, math.abs(u - r[1]) - r[3])
						local dv = math.max(0, math.abs(v - r[2]) - r[4])
						if du * du + dv * dv <= REACH * REACH then
							near = true
							break
						end
					end
					if not near then
						bare += 1
					end
				end
			end
			if bare / total > 0.5 then
				add("plain", p, string.format("a %s x %s face with nothing on most of it: add trim, beams, masonry, windows, panels or props so it doesn't read as a plain box", fmt(f.hu * 2), fmt(f.hv * 2)))
				break
			end
		end
	end

	-- A big lone sphere or cylinder standing in for a tree, bush or rock is
	-- the clearest "2010 Roblox" tell; nature reads better as a cluster of
	-- turned blocks (build.tree, build.bush, build.rock).
	for i = 1, own do
		local p = parts[i]
		if p:IsA("Part") and p.Shape == Enum.PartType.Ball and visible(p) and math.min(p.Size.X, p.Size.Y, p.Size.Z) > 2.5 then
			local m = p.Material
			if m ~= Enum.Material.Glass and m ~= Enum.Material.Neon and m ~= Enum.Material.ForceField and not p:GetAttribute("Plain") then
				add("primitive", p, "a " .. fmt(p.Size.X) .. "-stud ball reads as a placeholder: build foliage and rocks as clusters of turned blocks (build.tree, build.bush, build.rock), or set the attribute Plain if it's meant to be a sphere")
			end
		end
	end

	local budget = o.budget or 0
	if budget > 0 and own > budget then
		add("budget", root, own .. " parts, over the budget of " .. budget)
	end

	local total = 0
	local kinds = {}
	for kind, c in counts do
		total += c
		table.insert(kinds, kind .. " " .. c)
	end
	table.sort(kinds)
	return {
		ok = total == 0,
		parts = own,
		counts = counts,
		issues = issues,
		summary = if total == 0
			then ("clean: " .. own .. " parts, no issues")
			else (own .. " parts, " .. total .. " issues: " .. table.concat(kinds, ", ")),
	}
end

return check
