-- How PathfindingService weighs `Costs` and when PassThrough takes: a Neon
-- strip (6 and 12 studs wide, 40 long) across a straight 30 stud walk, with
-- a sweep of Neon costs, whether the path crosses it (its labels) and how
-- long it is; then a wall across the whole floor with PassThrough on the
-- wall itself, and on a non-colliding block around it (labelled, then
-- PassThrough, then the label at math.huge, then only part of the wall).
return function(h)
	local PathfindingService = game:GetService("PathfindingService")
	local result = {}
	local made = {}
	local function part(props)
		local p = Instance.new("Part")
		p.Anchored = true
		p.TopSurface = Enum.SurfaceType.Smooth
		p.BottomSurface = Enum.SurfaceType.Smooth
		for k, v in props do
			p[k] = v
		end
		p.Parent = workspace
		table.insert(made, p)
		return p
	end
	local function run(name, at, params)
		local path = PathfindingService:CreatePath(params)
		local z = if string.find(name, "^w%d") then -10 else 0
		local ok = pcall(function()
			path:ComputeAsync(at + Vector3.new(-15, 3, z), at + Vector3.new(15, 3, z))
		end)
		result[name .. "_status"] = ok and path.Status.Name or "error"
		local waypoints = path:GetWaypoints()
		local length, labels = 0, {}
		for i, w in waypoints do
			if i > 1 then
				length += (w.Position - waypoints[i - 1].Position).Magnitude
			end
			if w.Label ~= "" and labels[#labels] ~= w.Label then
				table.insert(labels, w.Label)
			end
		end
		result[name .. "_length"] = h.round(length, 2)
		result[name .. "_labels"] = table.concat(labels, " ")
	end
	-- Fixed courses, not at the test's origin: Roblox's navmesh tiles make
	-- a cost's detour depend on where in the world the strip lies (see the
	-- Pathfinding test's neon_cost10), so this stays put when tests move.
	local function course(i)
		return Vector3.new(-2000, 20, -2000 + (i - 2) * 80)
	end
	local function floor(at)
		part({ Size = Vector3.new(60, 1, 60), Position = at - Vector3.new(0, 0.5, 0) })
	end

	for i, width in { 6, 12 } do
		local at = course(i)
		floor(at)
		part({
			Size = Vector3.new(width, 1, 40),
			Position = at + Vector3.new(0, -0.45, -10),
			Material = Enum.Material.Neon,
		})
		for _, cost in { 1, 2, 3, 5, 10, 20, 50, 100, 1000 } do
			run(string.format("w%d_c%d", width, cost), at, { Costs = { Neon = cost } })
		end
	end

	-- A wall across the whole floor: PassThrough on the wall itself, then
	-- on a non-colliding block around it (the pathfinding guide's door).
	local at = course(3)
	floor(at)
	local wall = part({ Size = Vector3.new(2, 10, 60), Position = at + Vector3.new(0, 5, 0) })
	run("wall", at)
	local own = Instance.new("PathfindingModifier")
	own.PassThrough = true
	own.Parent = wall
	run("wall_own_0", at)
	h.beats(60)
	run("wall_own_60", at)
	own:Destroy()
	local block = part({
		Size = Vector3.new(4, 12, 62),
		Position = at + Vector3.new(0, 6, 0),
		CanCollide = false,
		Transparency = 1,
	})
	local label = Instance.new("PathfindingModifier")
	label.Label = "Door"
	label.Parent = block
	run("block_label", at)
	label.PassThrough = true
	run("block_pass_0", at)
	h.beats(60)
	run("block_pass_60", at)
	run("block_pass_cost", at, { Costs = { Door = math.huge } })
	block.Size = Vector3.new(4, 12, 20)
	h.beats(60)
	run("block_short", at)
	h.clear(made)
	return result
end
