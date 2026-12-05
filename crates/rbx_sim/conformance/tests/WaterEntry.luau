-- A character dropped into terrain water from a range of heights, frame
-- by frame: when its root is half a stud under (not right at the surface,
-- where a hundredth of a stud picks the frame), how fast it is falling then
-- and the frames after, how deep it gets, and its states. Into a pool 12
-- deep on a part floor (can it reach the bottom?) and a lake 40 deep
-- (where does the water stop it?). R6 and R15.
return function(h, origin)
	local terrain = workspace.Terrain
	local function at(x, y, z)
		return origin + Vector3.new(x, y, z)
	end
	-- Both surfaces at origin.Y.
	local floor = h.part({
		Name = "ConfWaterFloor",
		Anchored = true,
		Size = Vector3.new(20, 2, 20),
		CFrame = CFrame.new(at(-20, -13, 0)),
	})
	terrain:FillBlock(CFrame.new(at(-20, -6, 0)), Vector3.new(16, 12, 16), Enum.Material.Water)
	terrain:FillBlock(CFrame.new(at(20, -20, 0)), Vector3.new(24, 40, 24), Enum.Material.Water)
	-- New terrain takes a few frames to collide.
	h.beats(30)
	local result = {}
	for _, rig in { "R6", "R15" } do
		for _, pool in { { "pool", -20 }, { "lake", 20 } } do
			for _, height in { 4, 12, 24, 48 } do
				local name = string.format("%s_%s%d", string.lower(rig), pool[1], height)
				local clock = h.clock()
				local model, humanoid, root = h.character(at(pool[2], height, 0), rig)
				local log = h.states(humanoid, clock)
				local trace, ys, vys = {}, {}, {}
				local entered, deepest, deepestAt = nil, math.huge, 0
				for frame = 1, math.floor(height / 2) + 90 do
					clock.tick()
					local y = root.Position.Y - origin.Y
					local vy = root.AssemblyLinearVelocity.Y
					table.insert(
						trace,
						string.format("%s %s %s", h.round(y, 2), h.round(vy, 1), humanoid:GetState().Name)
					)
					if not entered and y < -0.5 then
						entered = frame
						result[name .. "_in"] = frame
						result[name .. "_vy_in"] = h.round(vy, 1)
					end
					-- The 20 frames from going under, every other one.
					if entered and frame - entered < 20 and (frame - entered) % 2 == 0 then
						table.insert(ys, h.round(y, 2))
						table.insert(vys, h.round(vy, 1))
					end
					if y < deepest then
						deepest, deepestAt = y, frame
					end
				end
				result[name .. "_y"] = ys
				result[name .. "_vy"] = vys
				result[name .. "_deepest"] = h.round(deepest, 2)
				result[name .. "_deepest_at"] = deepestAt
				result[name .. "_end_state"] = humanoid:GetState().Name
				result[name .. "_end_y"] = h.round(root.Position.Y - origin.Y, 1)
				local seen = {}
				for _, entry in log do
					table.insert(seen, (string.gsub(entry, "@%d+", "")))
				end
				result[name .. "_states"] = table.concat(seen, " ")
				result["_" .. name .. "_states"] = table.concat(log, " ")
				result["_" .. name .. "_trace"] = table.concat(trace, ", ")
				model:Destroy()
				h.beats(5)
			end
		end
	end
	floor:Destroy()
	terrain:Clear()
	return result
end
