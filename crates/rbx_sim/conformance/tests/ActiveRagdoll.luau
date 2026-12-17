-- The active ragdoll recipe on one limb: a 1x2x1 arm under a 2x2x1 torso's
-- shoulder, overlapping it as an R15 arm does, held by a BallSocket
-- (limits on, UpperAngle 90, twist limits on) and driven by an
-- AnimationConstraint muscle whose Transform raises it 60 degrees about Z
-- at frame 5. Once with the torso anchored, once with both falling free:
-- the arm's angle to the torso, its offset from the torso and the fastest
-- the arm went.
return function(h, origin)
	local r = {}
	for _, kind in { "anchored", "free" } do
		local torso = h.part({ Name = "Torso", Anchored = kind == "anchored", Size = Vector3.new(2, 2, 1), Position = origin })
		local arm = h.part({ Name = "Arm", Size = Vector3.new(1, 2, 1), Position = origin + Vector3.new(1, 0, 0) })
		local shoulder, joint = h.attach(torso, CFrame.new(1, 0.5, 0)), h.attach(arm, CFrame.new(0, 0.5, 0))
		h.new("BallSocketConstraint", {
			Attachment0 = shoulder,
			Attachment1 = joint,
			LimitsEnabled = true,
			UpperAngle = 90,
			TwistLimitsEnabled = true,
		}, torso)
		local muscle = h.new("AnimationConstraint", { Attachment0 = shoulder, Attachment1 = joint }, torso)
		local fastest = 0
		for i = 1, 60 do
			h.beat()
			if i == 5 then
				muscle.Transform = CFrame.Angles(0, 0, math.rad(60))
			end
			fastest = math.max(fastest, (arm.AssemblyLinearVelocity - torso.AssemblyLinearVelocity).Magnitude)
			if i == 4 or i == 30 or i == 60 then
				local rel = torso.CFrame:ToObjectSpace(arm.CFrame)
				local right = rel.RightVector
				r[kind .. "_rz_" .. i] = h.round(math.deg(math.atan2(right.Y, right.X)), 1)
				r[kind .. "_x_" .. i], r[kind .. "_y_" .. i] = h.round(rel.X, 2), h.round(rel.Y, 2)
			end
		end
		r[kind .. "_fastest"] = h.round(fastest, 1)
		h.clear({ torso, arm })
	end
	return r
end
