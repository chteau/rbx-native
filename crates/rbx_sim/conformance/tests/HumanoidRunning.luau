-- Humanoid.Running around a jump: an R15 and an R6 jump from standing and
-- while walking, with Move called every beat the way the default controls
-- call it. The Running speeds fired between the jump request and the take
-- off, how many fire in the air, the first one after landing (speed, and
-- how many beats after the Landed state), and how many fire in all from the
-- landing on, with Move still called every beat.
return function(h, origin)
	local floor = h.floor(origin, Vector3.new(160, 2, 160))
	local clock = h.clock()
	local cases = {
		{ "r15_stand", "R15", Vector3.new(-20, 0, 0), Vector3.zero },
		{ "r15_walk", "R15", Vector3.new(-10, 0, -40), Vector3.new(0, 0, 1) },
		{ "r6_stand", "R6", Vector3.new(10, 0, 0), Vector3.zero },
		{ "r6_walk", "R6", Vector3.new(20, 0, -40), Vector3.new(0, 0, 1) },
	}
	local rigs = {}
	for _, case in cases do
		local model, humanoid = h.character(origin + case[3], case[2])
		table.insert(rigs, { name = case[1], model = model, humanoid = humanoid, dir = case[4], log = {} })
	end
	local function beats(n)
		for _ = 1, n do
			clock.tick()
			for _, rig in rigs do
				rig.humanoid:Move(rig.dir)
			end
		end
	end
	beats(50)
	for _, rig in rigs do
		rig.humanoid.StateChanged:Connect(function(_, new)
			table.insert(rig.log, { "state", new.Name, clock.now() })
		end)
		rig.humanoid.Running:Connect(function(speed)
			table.insert(rig.log, { "run", speed, clock.now() })
		end)
		rig.humanoid.Jump = true
	end
	beats(70)
	local result = {}
	for _, rig in rigs do
		local name = rig.name
		local phase, landed = "ground", nil
		local takeoff, air, ground, trace = {}, 0, 0, {}
		for _, entry in rig.log do
			local kind, value, beat = entry[1], entry[2], entry[3]
			if kind == "state" then
				table.insert(trace, value .. "@" .. beat)
				if value == "Jumping" then
					phase = "air"
				elseif phase == "air" and (value == "Landed" or value == "Running") then
					phase, landed = "landed", beat
				end
			else
				table.insert(trace, h.round(value, 2) .. "@" .. beat)
				if phase == "ground" then
					table.insert(takeoff, h.round(value, 0))
				elseif phase == "air" then
					air += 1
				else
					ground += 1
					if result[name .. "_land_speed"] == nil then
						result[name .. "_land_speed"] = h.round(value, 0)
						result[name .. "_land_after"] = beat - landed
					end
				end
			end
		end
		result[name .. "_takeoff"] = table.concat(takeoff, ",")
		result[name .. "_air"] = air
		result[name .. "_landed_count"] = ground
		result["_" .. name] = table.concat(trace, " ")
		rig.model:Destroy()
	end
	floor:Destroy()
	return result
end
