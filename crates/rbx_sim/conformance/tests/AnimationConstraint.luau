-- A 1x3x1 bar held under an anchored 2x2x2 block by an AnimationConstraint
-- (block attachment at (0,-1,0), bar's at (0,1.5,0)), released 2 studs to
-- the side of where it belongs: where it is after 5 and 15 frames, then
-- with Transform turned 45 degrees about Z (set at frame 15, before the
-- bar can sleep), after 30 and 60. Once with the
-- default strengths and limits, once kinematic.
return function(h, origin)
	local r = {}
	for _, kind in { "dynamic", "kinematic" } do
		local block = h.part({ Name = "Block", Anchored = true, Size = Vector3.new(2, 2, 2), Position = origin })
		local bar = h.part({ Name = "Bar", Size = Vector3.new(1, 3, 1), Position = origin + Vector3.new(2, -2.5, 0) })
		local drive = h.new("AnimationConstraint", {
			Attachment0 = h.attach(block, CFrame.new(0, -1, 0)),
			Attachment1 = h.attach(bar, CFrame.new(0, 1.5, 0)),
			IsKinematic = kind == "kinematic",
		}, block)
		for i = 1, 60 do
			h.beat()
			if i == 15 then
				drive.Transform = CFrame.Angles(0, 0, math.rad(45))
			end
			if i == 5 or i == 15 or i == 30 or i == 60 then
				local at = bar.Position - origin
				local right = bar.CFrame.RightVector
				r[kind .. "_x_" .. i], r[kind .. "_y_" .. i] = h.round(at.X, 2), h.round(at.Y, 2)
				r[kind .. "_rz_" .. i] = h.round(math.deg(math.atan2(right.Y, right.X)), 1)
			end
		end
		h.clear({ block, bar })
	end
	return r
end
