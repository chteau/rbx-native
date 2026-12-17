-- Whether the two parts of a BallSocketConstraint collide away from the
-- joint: a 1x2x1 arm under a 2x2x1 anchored torso's shoulder, overlapping
-- it by 0.5 like an R15 arm (over) or flush against its side (flush),
-- pushed at its bottom towards the torso. Roblox lets it swing through the
-- torso either way. Two bars on hinges flush on a block's face, one with a
-- NoCollisionConstraint: how far apart their angles ever get (0 in Roblox).
return function(h, origin)
	local r = {}
	for _, kind in { "over", "flush" } do
		local torso = h.part({ Name = "Torso", Anchored = true, Size = Vector3.new(2, 2, 1), Position = origin })
		local x = kind == "over" and 1 or 1.5
		local arm = h.part({ Name = "Arm", Size = Vector3.new(1, 2, 1), Position = origin + Vector3.new(x, -0.5, 0) })
		h.new("BallSocketConstraint", {
			Attachment0 = h.attach(torso, CFrame.new(1, 0.5, 0)),
			Attachment1 = h.attach(arm, CFrame.new(1 - x, 1, 0)),
		}, torso)
		h.beat()
		arm:ApplyImpulseAtPosition(Vector3.new(-8, 0, 0), arm.Position - Vector3.new(0, 1, 0))
		local least, most = 0, 0
		for i = 1, 45 do
			h.beat()
			local up = torso.CFrame:ToObjectSpace(arm.CFrame).UpVector
			local a = h.round(math.deg(math.atan2(-up.X, up.Y)), 1)
			least, most = math.min(least, a), math.max(most, a)
			if i % 9 == 0 then
				r[kind .. "_rz_" .. i] = a
			end
		end
		r[kind .. "_least"], r[kind .. "_most"] = least, most
		h.clear({ torso, arm })
	end
	-- The two bars swing side by side, so they see the same frames.
	local zaxis = CFrame.fromMatrix(Vector3.zero, Vector3.zAxis, Vector3.yAxis)
	local bars, parts = {}, {}
	for i, kind in { "touch", "nocoll" } do
		local at = origin + Vector3.new(0, 0, 10 * i)
		local block = h.part({ Name = "Block", Anchored = true, Size = Vector3.new(2, 2, 2), Position = at })
		local bar = h.part({ Name = "Bar", Size = Vector3.new(3, 1, 1), Position = at + Vector3.new(2.5, 0, 0) })
		h.new("HingeConstraint", {
			Attachment0 = h.attach(block, CFrame.new(1, 0, 0) * zaxis),
			Attachment1 = h.attach(bar, CFrame.new(-1.5, 0, 0) * zaxis),
		}, block)
		if kind == "nocoll" then
			h.new("NoCollisionConstraint", { Part0 = block, Part1 = bar }, block)
		end
		bars[kind] = bar
		table.insert(parts, block)
		table.insert(parts, bar)
	end
	local function angle(bar)
		local right = bar.CFrame.RightVector
		local a = math.deg(math.atan2(right.Y, right.X))
		return a > 90 and a - 360 or a
	end
	local apart = 0
	for _ = 1, 60 do
		h.beat()
		apart = math.max(apart, math.abs(angle(bars.touch) - angle(bars.nocoll)))
	end
	r.bar_apart = h.round(apart, 1)
	h.clear(parts)
	return r
end
