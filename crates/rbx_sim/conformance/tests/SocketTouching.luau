-- A 3x1x1 bar on a BallSocketConstraint (or a free HingeConstraint, axis
-- world Z) at the face of an anchored 2x2x2 block, flush against it and
-- released level: how far the bar's centre has dropped after 15, 30 and
-- 72 frames. The two parts touch at the joint.
return function(h, origin)
	local r = {}
	for _, kind in { "socket", "hinge" } do
		local block = h.part({ Name = "Block", Anchored = true, Size = Vector3.new(2, 2, 2), Position = origin })
		local bar = h.part({ Name = "Bar", Size = Vector3.new(3, 1, 1), Position = origin + Vector3.new(2.5, 0, 0) })
		local axis = kind == "hinge" and CFrame.fromMatrix(Vector3.zero, Vector3.zAxis, Vector3.yAxis) or CFrame.new()
		h.new(kind == "hinge" and "HingeConstraint" or "BallSocketConstraint", {
			Attachment0 = h.attach(block, CFrame.new(1, 0, 0) * axis),
			Attachment1 = h.attach(bar, CFrame.new(-1.5, 0, 0) * axis),
		}, block)
		for i = 1, 72 do
			h.beat()
			if i == 15 or i == 30 or i == 72 then
				r[kind .. "_dy_" .. i] = h.round(bar.Position.Y - origin.Y, 2)
			end
		end
		h.clear({ block, bar })
	end
	return r
end
