-- A blocky body: middle, size, and the joint it turns about.
local BODY = {
	torso = { Vector3.new(0, 0, 0), Vector3.new(2, 2, 1), Vector3.new(0, -1, 0) },
	head = { Vector3.new(0, 1.6, 0), Vector3.new(1.2, 1.2, 1.2), Vector3.new(0, 1, 0) },
	left_arm = { Vector3.new(-1.5, 0, 0), Vector3.new(1, 2, 1), Vector3.new(-1.5, 0.6, 0) },
	right_arm = { Vector3.new(1.5, 0, 0), Vector3.new(1, 2, 1), Vector3.new(1.5, 0.6, 0) },
	left_leg = { Vector3.new(-0.5, -2, 0), Vector3.new(1, 2, 1), Vector3.new(-0.5, -1, 0) },
	right_leg = { Vector3.new(0.5, -2, 0), Vector3.new(1, 2, 1), Vector3.new(0.5, -1, 0) },
}
-- How far back a smear reaches, in seconds, and in how many pieces.
local SMEAR, GHOSTS = 0.07, 5

function kinds.figure(layer, scene)
	local model = template(layer):Clone()
	local parts, ghosts = {}, {}
	for name in BODY do
		parts[name] = model[name]
		if layer.smear and name ~= "torso" and name ~= "head" then
			ghosts[name] = {}
			for i = 1, GHOSTS do
				local ghost = model[name]:Clone()
				ghost.Parent = model
				ghosts[name][i] = ghost
			end
		end
	end
	-- The same body again for a mirror floor, darker, with a fainter rim.
	local twin, twins = nil, {}
	if layer.mirror then
		twin = model:Clone()
		local mine, theirs = model:GetChildren(), twin:GetChildren()
		for i, part in mine do
			if part:IsA("BasePart") then
				theirs[i].Color = part.Color:Lerp(Color3.new(), 0.5)
				twins[part] = theirs[i]
			end
		end
		if twin:FindFirstChild("Outline") then
			twin.Outline.OutlineTransparency = 0.7
		end
	end
	local function put(part, size, frame, clear)
		part.Size, part.CFrame, part.Transparency = size, scene.origin * frame, clear
		local other = twins[part]
		if other then
			other.Size, other.Transparency = size, clear
			other.CFrame = scene.origin * mirrored(frame, layer.mirror)
		end
	end
	local long = layer.to - layer.from
	-- Where a piece is `back` seconds before `k`.
	local function limb(name, k)
		local place = CFrame.new(read(layer.position or ZERO, k))
		local turn = read(layer.turn or ZERO, k)
		place *= CFrame.fromOrientation(math.rad(turn.X), math.rad(turn.Y), math.rad(turn.Z))
		local scale = layer.scale and read(layer.scale, k) or 1
		local cycle = k * (layer.cycles or 1)
		cycle = cycle >= (layer.cycles or 1) and 1 or cycle % 1
		local pose = layer.pose or {}
		local function joint(of)
			local r = pose[of] and read(pose[of], cycle) or Vector3.zero
			local at = CFrame.new(BODY[of][3] * scale)
			return at * CFrame.fromOrientation(math.rad(r.X), math.rad(r.Y), math.rad(r.Z)) * at:Inverse()
		end
		local bob = pose.bob and read(pose.bob, cycle) or Vector3.zero
		local whole = place * CFrame.new(bob * scale)
		-- Head and arms go with the torso, the legs stay under the hips.
		if name == "torso" then
			whole *= joint("torso")
		elseif name == "left_leg" or name == "right_leg" then
			whole *= joint(name)
		else
			whole *= joint("torso") * joint(name)
		end
		return whole * CFrame.new(BODY[name][1] * scale), scale
	end
	return {
		start = function()
			model.Parent = scene.folder
			if twin then
				twin.Parent = scene.folder
			end
		end,
		set = function(k)
			local clear = layer.transparency and read(layer.transparency, k) or 0
			for name, part in parts do
				local at, scale = limb(name, k)
				local size = BODY[name][2] * scale
				put(part, size, at, clear)
				for i, ghost in ghosts[name] or {} do
					local back = SMEAR * layer.smear * i / GHOSTS / long
					local was = limb(name, math.max(k - back, 0))
					local tip = Vector3.new(0, -size.Y / 2, 0)
					local swept = ((at * tip) - (was * tip)).Magnitude
					-- Only a fast limb smears, thinner the further back.
					local thin = 1 - 0.55 * i / GHOSTS
					local shrunk = Vector3.new(size.X * thin, size.Y * (1 - 0.1 * i / GHOSTS), size.Z * thin)
					put(ghost, shrunk, was, swept > 0.9 * scale * i / GHOSTS and clear or 1)
				end
			end
		end,
		stop = function()
			model.Parent = nil
			if twin then
				twin.Parent = nil
			end
		end,
		destroy = function()
			model:Destroy()
			if twin then
				twin:Destroy()
			end
		end,
	}
end

