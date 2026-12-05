-- The sounds a player's own character makes on its client, as the stock
-- player scripts give it: which Sound instances exist where, with what
-- content, volume and roll-off, and which of them play (with what volume
-- and speed) while the character stands, walks, runs faster, jumps,
-- lands from a range of heights, climbs a truss, splashes into water
-- from a range of heights, swims, gets up and dies. The client
-- watches its own character; the server only builds the truss and the
-- water and kills the character at the end. Needs a player. The
-- character is a plain R6 rig given as the StarterCharacter, so the
-- experience's avatar settings don't change what's measured.
return function(h, origin)
	local player = h.player()
	local rig = h.character(origin, "R6", nil, true)
	rig.Name = "StarterCharacter"
	rig.Parent = game:GetService("StarterPlayer")
	player:LoadCharacter()
	rig:Destroy()
	local character = player.Character or player.CharacterAdded:Wait()
	local humanoid = character:WaitForChild("Humanoid")
	h.beats(90)
	local result = {}
	result.rig = humanoid.RigType.Name

	local floor = Instance.new("Part")
	floor.Name = "ConfSoundsFloor"
	floor.Anchored = true
	floor.Size = Vector3.new(60, 2, 60)
	floor.CFrame = CFrame.new(origin + Vector3.new(0, -1, 0))
	floor.Parent = workspace
	local truss = Instance.new("TrussPart")
	truss.Name = "ConfSoundsTruss"
	truss.Anchored = true
	truss.Size = Vector3.new(2, 40, 2)
	truss.CFrame = CFrame.new(origin + Vector3.new(20, 20, 0))
	truss.Parent = workspace
	local water = origin + Vector3.new(-20, 6, 0)
	workspace.Terrain:FillBlock(CFrame.new(water), Vector3.new(16, 12, 16), Enum.Material.Water)
	h.beats(10)

	for k, v in h.client("CharacterSounds", "move", origin, truss.Position, water) do
		result[k] = v
	end

	h.client("CharacterSounds", "watch")
	humanoid.Health = 0
	h.beats(90)
	for k, v in h.client("CharacterSounds", "read") do
		result[k] = v
	end

	workspace.Terrain:FillBlock(CFrame.new(water), Vector3.new(16, 12, 16), Enum.Material.Air)
	truss:Destroy()
	floor:Destroy()
	player:LoadCharacter()
	h.beats(30)
	return result
end
