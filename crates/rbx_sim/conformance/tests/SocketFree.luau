-- Two free parts (a 2x2x2 block and a 3x1x1 bar) on a BallSocketConstraint,
-- falling together; an upward impulse of 30 on the bar swings it about
-- the socket: the angle between them after 10 and 30 frames.
return function(h, origin)
	local block = h.part({ Name = "Block", Size = Vector3.new(2, 2, 2), Position = origin })
	local bar = h.part({ Name = "Bar", Size = Vector3.new(3, 1, 1), Position = origin + Vector3.new(2.5, 0, 0) })
	h.new("BallSocketConstraint", {
		Attachment0 = h.attach(block, CFrame.new(1, 0, 0)),
		Attachment1 = h.attach(bar, CFrame.new(-1.5, 0, 0)),
	}, block)
	h.beat()
	bar:ApplyImpulse(Vector3.new(0, 30, 0))
	local r = {}
	for i = 1, 30 do
		h.beat()
		if i == 10 or i == 30 then
			local dot = math.clamp(block.CFrame.RightVector:Dot(bar.CFrame.RightVector), -1, 1)
			r["angle_" .. i] = h.round(math.deg(math.acos(dot)), 1)
		end
	end
	h.clear({ block, bar })
	return r
end
