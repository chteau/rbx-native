-- R15s standing on a floor with some Motor6Ds turned into (non-kinematic)
-- AnimationConstraints, so those limbs are assemblies of their own: the
-- hips (legs under the root), and the waist and neck (the upper torso and
-- head, colliding, around the root), and the head alone. The legs are made
-- to collide again once the Humanoid has taken over (it turns them off), as
-- a ragdoll script does; in `legs_off` they're left as it set them. The root's height above the floor
-- after 1, 2 and 3 s, the fastest it moved up or down after the first
-- second, and the state at the end.
return function(h, origin)
	local floor = h.floor(origin, Vector3.new(60, 2, 60))
	local cases = {
		{ "legs", Vector3.new(-10, 0, 0), { "LeftHip", "RightHip" } },
		{ "torso", Vector3.new(10, 0, 0), { "Waist", "Neck" } },
		{ "legs_off", Vector3.new(-20, 0, 0), { "LeftHip", "RightHip" } },
		{ "head", Vector3.new(20, 0, 0), { "Neck" } },
	}
	local rigs = {}
	for _, case in cases do
		local model, humanoid, root = h.character(origin + case[2], "R15", nil, true)
		for _, name in case[3] do
			local motor = model:FindFirstChild(name, true)
			h.new("AnimationConstraint", {
				Attachment0 = h.attach(motor.Part0, motor.C0),
				Attachment1 = h.attach(motor.Part1, motor.C1),
			}, motor.Parent)
			motor:Destroy()
		end
		model.Parent = workspace
		root:SetNetworkOwner(nil)
		table.insert(rigs, { name = case[1], model = model, humanoid = humanoid, root = root, fastest = 0 })
	end
	h.beat()
	for _, part in rigs[1].model:GetChildren() do
		if part:IsA("BasePart") and (part.Name:find("Leg") or part.Name:find("Foot")) then
			part.CanCollide = true
		end
	end
	local r = {}
	for i = 1, 180 do
		h.beat()
		for _, rig in rigs do
			if i > 60 then
				rig.fastest = math.max(rig.fastest, math.abs(rig.root.AssemblyLinearVelocity.Y))
			end
			if i % 60 == 0 then
				r[rig.name .. "_y_" .. i // 60] = h.round(rig.root.Position.Y - origin.Y, 2)
			end
		end
	end
	for _, rig in rigs do
		r[rig.name .. "_vy_fastest"] = h.round(rig.fastest, 2)
		r[rig.name .. "_state"] = rig.humanoid:GetState().Name
		rig.model:Destroy()
	end
	floor:Destroy()
	return r
end
