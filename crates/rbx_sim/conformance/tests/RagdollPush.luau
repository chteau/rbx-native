-- An R15 rig ragdolled the active ragdoll way lies curled up on the floor:
-- each Motor6D but the root's off, an AnimationConstraint muscle (weak,
-- holding a curled pose) with a limited BallSocket or Hinge and a
-- NoCollisionConstraint in its place, its limbs colliding but out of
-- queries, PlatformStand on. A walking rig, only its root colliding (as an
-- animated active ragdoll's is), walks into it and stays on it for 3 s.
-- Once with the server simulating the ragdoll, once with the player's
-- client doing it (as a ragdolled player character is), and once with an
-- anchored block moved through it instead of the walker. The fastest
-- any part of either went, how far the ragdoll's parts ended from where
-- they lay, and where the walker's root ended.
local CURL = {
	LeftShoulder = CFrame.Angles(math.rad(40), 0, math.rad(20)),
	RightShoulder = CFrame.Angles(math.rad(40), 0, math.rad(-20)),
	LeftElbow = CFrame.Angles(math.rad(110), 0, 0),
	RightElbow = CFrame.Angles(math.rad(110), 0, 0),
	LeftHip = CFrame.Angles(math.rad(70), 0, 0),
	RightHip = CFrame.Angles(math.rad(55), 0, 0),
	LeftKnee = CFrame.Angles(math.rad(-95), 0, 0),
	RightKnee = CFrame.Angles(math.rad(-80), 0, 0),
}
local HINGES = { LeftElbow = { 0, 145 }, RightElbow = { 0, 145 }, LeftKnee = { -140, 0 }, RightKnee = { -140, 0 } }

-- A ragdoll lying at `at`, simulated by `owner`.
local function ragdoll(h, at, owner)
	local doll, _, root = h.character(at, "R15", { PlatformStand = true, RequiresNeck = false })
	for _, motor in doll:GetDescendants() do
		if motor:IsA("Motor6D") and motor.Name ~= "Root" then
			local a0, a1 = h.attach(motor.Part0, motor.C0), h.attach(motor.Part1, motor.C1)
			h.new("AnimationConstraint", {
				Attachment0 = a0,
				Attachment1 = a1,
				MaxForce = 1e7,
				MaxTorque = 300,
				Transform = CURL[motor.Name] or CFrame.identity,
			}, motor.Part0)
			local hinge = HINGES[motor.Name]
			h.new(if hinge then "HingeConstraint" else "BallSocketConstraint", {
				Attachment0 = a0,
				Attachment1 = a1,
				LimitsEnabled = true,
				LowerAngle = if hinge then hinge[1] else nil,
				UpperAngle = if hinge then hinge[2] else 60,
			}, motor.Part0)
			h.new("NoCollisionConstraint", { Part0 = motor.Part0, Part1 = motor.Part1 }, motor.Part0)
			motor.Enabled = false
			motor.Part1.CanQuery = false
		end
	end
	doll:PivotTo(CFrame.new(at + Vector3.new(0, 1, 0)) * CFrame.Angles(0, 0, math.rad(90)))
	if owner == "player" then
		root:SetNetworkOwner(h.player())
	end
	return doll
end

return function(h, origin)
	local r = {}
	local floor = h.floor(origin)
	for _, pass in { "server", "player", "pusher" } do
		local doll = ragdoll(h, origin, if pass == "server" then "server" else "player")
		h.beats(60)
		local parts, rest = {}, {}
		for _, part in doll:GetDescendants() do
			if part:IsA("BasePart") then
				table.insert(parts, part)
				rest[part] = part.Position
			end
		end
		local walker, walkerHumanoid, walkerRoot
		local pusher
		if pass == "pusher" then
			-- An anchored block a script moves through the ragdoll at a
			-- walk, as a remote character's root moves where replication
			-- puts it.
			walker = h.part({ Name = "Pusher", Anchored = true, Size = Vector3.new(2, 2, 1), Position = origin + Vector3.new(0, 1.5, 6) })
			walkerRoot, pusher = walker, walker
		else
			walker, walkerHumanoid, walkerRoot = h.character(origin + Vector3.new(0, 0, 8), "R15")
			for _, part in walker:GetChildren() do
				if part:IsA("BasePart") and part ~= walkerRoot then
					part.CanCollide = false
				end
			end
		end
		local all = table.clone(parts)
		for _, part in walker:GetDescendants() do
			if part:IsA("BasePart") then
				table.insert(all, part)
			end
		end
		if pusher then
			all = parts
		end
		local fastest, farthest = 0, 0
		for _ = 1, 180 do
			if walkerHumanoid then
				walkerHumanoid:MoveTo(origin)
			elseif pusher.Position.Z > origin.Z - 6 then
				pusher.CFrame -= Vector3.new(0, 0, 16 / 60)
			end
			h.beat()
			for _, part in all do
				fastest = math.max(fastest, part.AssemblyLinearVelocity.Magnitude)
			end
			for _, part in parts do
				farthest = math.max(farthest, (part.Position - rest[part]).Magnitude)
			end
		end
		r[pass .. "_fastest"] = h.round(fastest, 1)
		r[pass .. "_farthest"] = h.round(farthest, 1)
		r[pass .. "_walker_y"] = h.round(walkerRoot.Position.Y - origin.Y, 1)
		r[pass .. "_walker_xz"] = h.round(((walkerRoot.Position - origin) * Vector3.new(1, 0, 1)).Magnitude, 1)
		doll:Destroy()
		walker:Destroy()
		h.beats(2)
	end
	floor:Destroy()
	return r
end
