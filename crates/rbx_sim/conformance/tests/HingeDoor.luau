-- A 4x7x0.3 door on a vertical HingeConstraint, open 90 degrees, its
-- pivot on the front face of an anchored 6x8x1 frame. The hinge's motor
-- (3 rad/s, MotorMaxTorque 2000) drives it shut: own = hinged to the frame
-- itself, which it goes through as Roblox lets a hinge's two parts pass;
-- frame = hinged to a thin post behind the pivot, the frame a separate
-- part it shuts against and must not go through. coast = hinged to the
-- post with no frame, pushed shut by an impulse at its free edge. The
-- door's angle (0 = shut, positive = into the frame) and the furthest.
return function(h, origin)
	local r = {}
	local up = CFrame.fromMatrix(Vector3.zero, Vector3.yAxis, Vector3.zAxis)
	local hinge = origin + Vector3.new(-2.5, 0, 0.5)
	for _, kind in { "own", "frame", "coast" } do
		local parts = {}
		local base
		if kind == "own" then
			base = h.part({ Name = "Frame", Anchored = true, Size = Vector3.new(6, 8, 1), Position = origin })
		else
			base = h.part({ Name = "Post", Anchored = true, Size = Vector3.new(0.2, 8, 0.2), Position = hinge - Vector3.new(0, 0, 2) })
		end
		table.insert(parts, base)
		if kind == "frame" then
			table.insert(parts, h.part({ Name = "Frame", Anchored = true, Size = Vector3.new(6, 8, 1), Position = origin + Vector3.new(0.5, 0, 0) }))
		end
		local door = h.part({ Name = "Door", Size = Vector3.new(4, 7, 0.3), Position = hinge })
		door.CFrame = CFrame.new(hinge) * CFrame.Angles(0, math.rad(-90), 0) * CFrame.new(2, 0, 0.15)
		table.insert(parts, door)
		local constraint = h.new("HingeConstraint", {
			Attachment0 = h.attach(base, base.CFrame:ToObjectSpace(CFrame.new(hinge)) * up),
			Attachment1 = h.attach(door, CFrame.new(-2, 0, -0.15) * up),
		}, base)
		if kind ~= "coast" then
			constraint.ActuatorType = Enum.ActuatorType.Motor
			constraint.AngularVelocity = 3
			constraint.MotorMaxTorque = 2000
		end
		h.beat()
		if kind == "coast" then
			door:ApplyImpulseAtPosition(Vector3.new(24, 0, 0), (door.CFrame * CFrame.new(2, 0, 0)).Position)
		end
		local furthest = -90
		for i = 1, 90 do
			h.beat()
			local right = door.CFrame.RightVector
			local a = math.deg(math.atan2(-right.Z, right.X))
			furthest = math.max(furthest, a)
			if i % 15 == 0 then
				r[kind .. "_a_" .. i] = h.round(a, 1)
			end
		end
		r[kind .. "_furthest"] = h.round(furthest, 1)
		h.clear(parts)
	end
	return r
end
