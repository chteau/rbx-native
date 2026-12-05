-- SwimMove on the client: the player's own character in the water, moved
-- with Move(forward, true) while the camera looks 45 degrees down, 45 up
-- and level (all toward -Z), and with Jump held. Root x, y, z, vx, vy, vz
-- and state every 3 beats, and MoveDirection after 30.
local Players = game:GetService("Players")

local function r(n, places)
	local scale = 10 ^ (places or 2)
	return math.floor(n * scale + 0.5) / scale
end

return function(ch, feet)
	local character = Players.LocalPlayer.Character
	local humanoid = character:FindFirstChildOfClass("Humanoid")
	local root = character:WaitForChild("HumanoidRootPart")
	local controls = require(Players.LocalPlayer.PlayerScripts:WaitForChild("PlayerModule")):GetControls()
	controls:Disable()
	local camera = workspace.CurrentCamera
	local before = camera.CameraType
	camera.CameraType = Enum.CameraType.Scriptable
	local out = {}
	local function place()
		root.AssemblyLinearVelocity = Vector3.zero
		root.CFrame = CFrame.new(feet + Vector3.new(0, 3, 0))
		ch.beats(90)
	end
	for _, view in { { "down", -45 }, { "up", 45 }, { "level", 0 } } do
		place()
		local name = "cam_" .. view[1]
		local trace = {}
		local start = root.Position
		for frame = 1, 60 do
			local look = CFrame.Angles(math.rad(view[2]), 0, 0)
			camera.CFrame = CFrame.new(root.Position + Vector3.new(0, 2, 10)) * look
			humanoid:Move(Vector3.new(0, 0, -1), true)
			ch.beats(1)
			if frame == 30 then
				local m = humanoid.MoveDirection
				out[name .. "_movedir"] = string.format("%s,%s,%s", r(m.X), r(m.Y), r(m.Z))
			end
			if frame % 3 == 0 then
				local p, v = root.Position - start, root.AssemblyLinearVelocity
				table.insert(
					trace,
					string.format(
						"%s %s %s %s %s %s",
						r(p.Y),
						r(p.Z),
						r(v.Y, 1),
						r(v.Z, 1),
						r(root.CFrame.LookVector.Y, 3),
						humanoid:GetState().Name
					)
				)
			end
		end
		humanoid:Move(Vector3.zero)
		local p = root.Position - start
		out[name .. "_dy"] = r(p.Y)
		out[name .. "_dz"] = r(p.Z)
		out[name .. "_state"] = humanoid:GetState().Name
		out["_" .. name] = table.concat(trace, ", ")
	end
	-- Jump held at the surface, as Space held does.
	place()
	local trace = {}
	for frame = 1, 90 do
		humanoid.Jump = true
		ch.beats(1)
		if frame % 3 == 0 then
			table.insert(trace, string.format("%s %s %s", r(root.Position.Y - feet.Y), r(root.AssemblyLinearVelocity.Y, 1), humanoid:GetState().Name))
		end
	end
	humanoid.Jump = false
	out._jump_held = table.concat(trace, ", ")
	out.jump_held_state = humanoid:GetState().Name
	camera.CameraType = before
	controls:Enable()
	return out
end
