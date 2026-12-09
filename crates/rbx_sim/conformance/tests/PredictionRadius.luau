-- How far from its character a Server Authority client predicts loose
-- parts (creator-docs `projects/server-authority/techniques`, Simulation
-- radius: a cylinder that "grows and shrinks based on the performance
-- characteristics of the device"): rows of resting parts going out
-- sideways and up, read on the client over time, while it burns frame
-- time and with a crowd of predicted parts nearby.
return function(h)
	local r = {}
	local player = h.player()
	local character = player.Character or player.CharacterAdded:Wait()
	local root = character:WaitForChild("HumanoidRootPart")
	h.beats(30)
	local at = root.Position
	local hit = workspace:Raycast(at, Vector3.new(0, -20, 0))
	local ground = hit and hit.Position.Y or at.Y - 3
	local folder = h.new("Folder", { Name = "PRRows" })
	h.new("Part", {
		Name = "PRStrip",
		Anchored = true,
		Size = Vector3.new(1220, 1, 4),
		Position = Vector3.new(at.X + 610, ground - 0.5, at.Z + 6),
	}, folder)
	for d = 8, 1200, 4 do
		if d > 200 and d % 8 ~= 0 then
			continue
		end
		h.new("Part", {
			Name = "X" .. d,
			Size = Vector3.new(2, 2, 2),
			Position = Vector3.new(at.X + d, ground + 1, at.Z + 6),
		}, folder)
	end
	for height = 8, 160, 8 do
		h.new("Part", {
			Name = "S" .. height,
			Anchored = true,
			Size = Vector3.new(4, 1, 4),
			Position = Vector3.new(at.X - 12, ground + height - 0.5, at.Z + 6),
		}, folder)
		h.new("Part", {
			Name = "V" .. height,
			Size = Vector3.new(2, 2, 2),
			Position = Vector3.new(at.X - 12, ground + height + 1, at.Z + 6),
		}, folder)
	end
	h.beats(30)
	for key, value in h.client("PredictionRadius", "sweep", folder) do
		r[key] = value
	end
	-- A crowd of loose parts close by.
	local crowd = h.new("Folder", { Name = "PRCrowd" })
	h.new("Part", {
		Name = "PRCrowdFloor",
		Anchored = true,
		Size = Vector3.new(40, 1, 24),
		Position = Vector3.new(at.X, ground - 0.5, at.Z - 22),
	}, crowd)
	for i = 0, 199 do
		h.new("Part", {
			Name = "C" .. i,
			Size = Vector3.new(1, 1, 1),
			Position = Vector3.new(at.X - 19 + (i % 20) * 2, ground + 0.5, at.Z - 12 - math.floor(i / 20) * 2),
		}, crowd)
	end
	h.beats(30)
	for key, value in h.client("PredictionRadius", "crowd", folder, crowd) do
		r[key] = value
	end
	crowd:Destroy()
	folder:Destroy()
	return r
end
