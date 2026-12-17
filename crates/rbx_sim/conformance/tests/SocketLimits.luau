-- A 3x1x1 bar released level on a BallSocketConstraint (UpperAngle 30)
-- or a HingeConstraint (axis world Z, angles -20 to 20), limits on, its
-- socket 0.5 stud inside an anchored 2x2x2 block so the two overlap: how
-- far the bar's centre has dropped after 30 and 72 frames, and its
-- fastest speed. Then the same with the limits off.
return function(h, origin)
	local r = {}
	for _, kind in { "socket", "hinge", "socket_free", "hinge_free" } do
		local block = h.part({ Name = "Block", Anchored = true, Size = Vector3.new(2, 2, 2), Position = origin })
		local bar = h.part({ Name = "Bar", Size = Vector3.new(3, 1, 1), Position = origin + Vector3.new(2, 0, 0) })
		local hinge = kind:sub(1, 5) == "hinge"
		local axis = hinge and CFrame.fromMatrix(Vector3.zero, Vector3.zAxis, Vector3.yAxis) or CFrame.new()
		h.new(hinge and "HingeConstraint" or "BallSocketConstraint", {
			Attachment0 = h.attach(block, CFrame.new(0.5, 0, 0) * axis),
			Attachment1 = h.attach(bar, CFrame.new(-1.5, 0, 0) * axis),
			LimitsEnabled = not kind:find("free"),
			UpperAngle = hinge and 20 or 30,
			LowerAngle = hinge and -20 or nil,
		}, block)
		local fastest = 0
		for i = 1, 72 do
			h.beat()
			fastest = math.max(fastest, bar.AssemblyLinearVelocity.Magnitude)
			if i == 30 or i == 72 then
				r[kind .. "_dy_" .. i] = h.round(bar.Position.Y - origin.Y, 2)
			end
		end
		r[kind .. "_fastest"] = h.round(fastest, 1)
		h.clear({ block, bar })
	end
	return r
end
