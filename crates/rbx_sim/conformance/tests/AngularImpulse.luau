-- A free 2x2x2 block given ApplyAngularImpulse((0, 20, 0)), another given
-- AssemblyAngularVelocity = (5, 0, 0): their spin read at once and a frame
-- later. Then a 1x1x1 part on a Motor6D under an anchored one, its
-- Transform set by the script to 30 degrees about Z: where the part is.
return function(h, origin)
	local r = {}
	local kicked = h.part({ Name = "Kicked", Size = Vector3.new(2, 2, 2), Position = origin })
	local spun = h.part({ Name = "Spun", Size = Vector3.new(2, 2, 2), Position = origin + Vector3.new(6, 0, 0) })
	h.beat()
	kicked:ApplyAngularImpulse(Vector3.new(0, 20, 0))
	spun.AssemblyAngularVelocity = Vector3.new(5, 0, 0)
	r.impulse_wy_now = h.round(kicked.AssemblyAngularVelocity.Y, 2)
	r.set_wx_now = h.round(spun.AssemblyAngularVelocity.X, 2)
	h.beat()
	r.impulse_wy_1 = h.round(kicked.AssemblyAngularVelocity.Y, 2)
	r.set_wx_1 = h.round(spun.AssemblyAngularVelocity.X, 2)
	h.clear({ kicked, spun })

	local base = h.part({ Name = "Base", Anchored = true, Size = Vector3.new(1, 1, 1), Position = origin })
	local limb = h.part({ Name = "Limb", Size = Vector3.new(1, 1, 1), Position = origin + Vector3.new(0, -2, 0) })
	local motor = h.new("Motor6D", { Part0 = base, Part1 = limb, C0 = CFrame.new(0, -2, 0) }, base)
	motor.Transform = CFrame.Angles(0, 0, math.rad(30))
	for i = 1, 5 do
		h.beat()
		if i == 1 or i == 5 then
			local right = limb.CFrame.RightVector
			r["motor_rz_" .. i] = h.round(math.deg(math.atan2(right.Y, right.X)), 1)
			r["motor_y_" .. i] = h.round(limb.Position.Y - origin.Y, 2)
		end
	end
	h.clear({ base, limb })
	return r
end
