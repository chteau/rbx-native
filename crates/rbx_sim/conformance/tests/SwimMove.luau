-- Swimming as a player moves through terrain water, frame by frame:
-- floating up from deep down, Move with a downward or upward part, Jump
-- held under water, a WalkSpeed 32 swim, stopping, turning, how the root
-- leans while it swims, and swimming into a ledge 1 and 3 studs over the
-- surface (with Jump held for the high one). R15 and R6 NPCs, then the
-- player's own character steered relative to a camera looking down, up
-- and level.
return function(h, origin)
	local terrain = workspace.Terrain
	local function at(x, y, z)
		return origin + Vector3.new(x, y, z)
	end
	-- Surface at origin.Y, 40 deep, a rock bed under it.
	terrain:FillBlock(CFrame.new(at(0, -20, 0)), Vector3.new(80, 40, 80), Enum.Material.Water)
	terrain:FillBlock(CFrame.new(at(0, -44, 0)), Vector3.new(80, 8, 80), Enum.Material.Rock)
	-- Two docks along +X: one 1 over the surface (z < 0), one 3 over (z > 0).
	local low = h.part({
		Name = "ConfSwimDockLow",
		Anchored = true,
		Size = Vector3.new(12, 42, 30),
		CFrame = CFrame.new(at(34, 1 - 21, -20)),
	})
	local high = h.part({
		Name = "ConfSwimDockHigh",
		Anchored = true,
		Size = Vector3.new(12, 44, 30),
		CFrame = CFrame.new(at(34, 3 - 22, 20)),
	})
	h.beats(30)
	local result = {}

	local function sample(root, humanoid)
		local p, v = root.Position - origin, root.AssemblyLinearVelocity
		return string.format(
			"%s %s %s %s %s %s",
			h.round(p.X, 2),
			h.round(p.Y, 2),
			h.round(v.X, 1),
			h.round(v.Y, 1),
			h.round(root.CFrame.UpVector.Y, 3),
			humanoid:GetState().Name
		)
	end
	-- A fresh character with its feet at `feet`, run for `frames` beats
	-- with `step(frame)` before each; every `every` beats the root's x, y,
	-- vx, vy, up.y and state go into the trace.
	local function run(name, rig, feet, frames, every, step, settle)
		local clock = h.clock()
		local model, humanoid, root = h.character(feet, rig)
		local log = h.states(humanoid, clock)
		for _ = 1, settle or 0 do
			clock.tick()
		end
		local trace = {}
		for frame = 1, frames do
			if step then
				step(frame, humanoid, root)
			end
			clock.tick()
			if frame % every == 0 then
				table.insert(trace, sample(root, humanoid))
			end
		end
		result["_" .. name] = table.concat(trace, ", ")
		local p = root.Position - origin
		result[name .. "_x"] = h.round(p.X, 2)
		result[name .. "_y"] = h.round(p.Y, 2)
		result[name .. "_state"] = humanoid:GetState().Name
		result[name .. "_floor"] = humanoid.FloorMaterial.Name
		local seen = {}
		for _, entry in log do
			table.insert(seen, (string.gsub(entry, "@%d+", "")))
		end
		result[name .. "_states"] = table.concat(seen, " ")
		result["_" .. name .. "_states"] = table.concat(log, " ")
		model:Destroy()
		h.beats(5)
		return trace
	end
	-- Feet 3 under the surface: settled there after 90 beats (Swim).
	local SURFACE = -3
	for _, rig in { { "r15", "R15" }, { "r6", "R6" } } do
		local name, kind = rig[1], rig[2]
		local z = if kind == "R15" then -6 else 6
		-- Let go 15 deep: does it float up, and how fast?
		run(name .. "_rise", kind, at(-20, -18, z), 180, 5)
		-- Move with a part down, then down and along -X.
		run(name .. "_down", kind, at(-10, SURFACE, z), 90, 3, function(frame, humanoid)
			if frame == 1 then
				humanoid:Move(Vector3.new(0, -1, 0))
			elseif frame == 46 then
				humanoid:Move(Vector3.new(-1, -1, 0).Unit)
			end
		end, 90)
		-- Up and along -X from 15 deep.
		run(name .. "_up", kind, at(-10, -18, z), 90, 3, function(frame, humanoid)
			if frame == 1 then
				humanoid:Move(Vector3.new(-1, 1, 0).Unit)
			end
		end, 10)
		-- Jump held from 15 deep.
		run(name .. "_jumphold", kind, at(-20, -18, z), 120, 3, function(_, humanoid)
			humanoid.Jump = true
		end, 10)
		-- At the surface: a second along -X at WalkSpeed 32.
		run(name .. "_fast", kind, at(10, SURFACE, z), 60, 3, function(frame, humanoid)
			if frame == 1 then
				humanoid.WalkSpeed = 32
				humanoid:Move(Vector3.new(-1, 0, 0))
			end
		end, 90)
		-- Along -X for a second, then let go: how it stops.
		run(name .. "_stop", kind, at(10, SURFACE, z), 100, 2, function(frame, humanoid)
			if frame == 1 then
				humanoid:Move(Vector3.new(-1, 0, 0))
			elseif frame == 61 then
				humanoid:Move(Vector3.zero)
			end
		end, 90)
		-- Along -X, then turned to +Z: where the leaning root's up vector
		-- heads (0 along +Z, -90 along -X), every other frame.
		local headings = {}
		run(name .. "_turn", kind, at(0, SURFACE, z), 80, 1, function(frame, humanoid, root)
			if frame == 1 then
				humanoid:Move(Vector3.new(-1, 0, 0))
			elseif frame == 41 then
				humanoid:Move(Vector3.new(0, 0, 1))
			end
			if frame > 40 and frame % 2 == 1 then
				local up = root.CFrame.UpVector
				table.insert(headings, h.round(math.deg(math.atan2(up.X, up.Z)), 1))
			end
		end, 90)
		result[name .. "_turn_heading"] = headings
		-- Into the docks along +X from the surface.
		run(name .. "_ledge1", kind, at(16, SURFACE, -20 + z), 150, 5, function(frame, humanoid)
			if frame == 1 then
				humanoid:Move(Vector3.new(1, 0, 0))
			elseif frame == 90 then
				humanoid:Move(Vector3.zero)
			end
		end, 90)
		run(name .. "_ledge3", kind, at(16, SURFACE, 20 + z), 150, 5, function(frame, humanoid)
			if frame == 1 then
				humanoid:Move(Vector3.new(1, 0, 0))
			elseif frame == 90 then
				humanoid:Move(Vector3.zero)
			end
			humanoid.Jump = frame < 90
		end, 90)
	end
	low:Destroy()
	high:Destroy()

	-- The player's own character, steered relative to its camera.
	local player = h.player()
	local rig = h.character(origin, "R15", nil, true)
	rig.Name = "StarterCharacter"
	rig.Parent = game:GetService("StarterPlayer")
	player:LoadCharacter()
	rig:Destroy()
	local character = player.Character or player.CharacterAdded:Wait()
	character:WaitForChild("Humanoid")
	h.beats(30)
	for k, v in h.client("SwimMove", at(0, SURFACE, 0)) do
		result[k] = v
	end
	player:LoadCharacter()
	h.beats(30)
	terrain:Clear()
	return result
end
