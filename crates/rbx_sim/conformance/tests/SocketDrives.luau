-- A 1x3x1 bar hanging on a BallSocketConstraint under an anchored 2x2x2
-- block, flush against it, turned about X by an AlignOrientation towards
-- 60 degrees (TwoAttachment, MaxTorque 1e6, Responsiveness 50), then on a
-- second bar by an AngularVelocity of 2 rad/s about X (MaxTorque huge):
-- the first bar's tilt about X in degrees, the second's spin about X,
-- after 15, 30 and 90 frames.
return function(h, origin)
	local r = {}
	for _, kind in { "align", "spin" } do
		local block = h.part({ Name = "Block", Anchored = true, Size = Vector3.new(2, 2, 2), Position = origin })
		local bar = h.part({ Name = "Bar", Size = Vector3.new(1, 3, 1), Position = origin + Vector3.new(0, -2.5, 0) })
		h.new("BallSocketConstraint", {
			Attachment0 = h.attach(block, CFrame.new(0, -1, 0)),
			Attachment1 = h.attach(bar, CFrame.new(0, 1.5, 0)),
		}, block)
		if kind == "align" then
			h.new("AlignOrientation", {
				Attachment0 = h.attach(bar),
				Attachment1 = h.attach(block, CFrame.Angles(math.rad(60), 0, 0)),
				MaxTorque = 1e6,
				Responsiveness = 50,
			}, bar)
		else
			h.new("AngularVelocity", {
				Attachment0 = h.attach(bar),
				AngularVelocity = Vector3.new(2, 0, 0),
				MaxTorque = math.huge,
			}, bar)
		end
		for i = 1, 90 do
			h.beat()
			if i == 15 or i == 30 or i == 90 then
				if kind == "align" then
					local up = bar.CFrame.UpVector
					r["align_tilt_" .. i] = h.round(math.deg(math.atan2(up.Z, up.Y)), 1)
				else
					r["spin_wx_" .. i] = h.round(bar.AssemblyAngularVelocity.X, 2)
				end
			end
		end
		h.clear({ block, bar })
	end
	return r
end
