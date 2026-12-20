-- ApplyAngularImpulse((0, 20, 0)) beyond a lone block in the air, spin read
-- a frame later: on a block made this frame, on one resting on a floor, on
-- the smaller of two welded blocks (the assembly spins), and on a block
-- ball-socketed under an anchored pivot, blocks on a Motor6D and on an
-- AnimationConstraint under a free block, one held by an AnimationConstraint
-- under an anchored block, and an R15's root. Then ApplyImpulse((0, 0, 10)) and
-- ApplyImpulseAtPosition((0, 0, 10), 1 stud right of the centre) on lone
-- blocks: linear and angular velocity a frame later.
return function(h, origin)
	local r = {}
	local size = Vector3.new(2, 2, 2)
	local function at(x, y)
		return origin + Vector3.new(x, y or 0, 0)
	end
	local fresh = h.part({ Name = "Fresh", Size = size, Position = at(-12) })
	fresh:ApplyAngularImpulse(Vector3.new(0, 20, 0))
	h.beat()
	r.fresh_wy = h.round(fresh.AssemblyAngularVelocity.Y, 2)
	h.clear({ fresh })

	local floor = h.floor(at(-6, -10), Vector3.new(8, 2, 8))
	local resting = h.part({ Name = "Resting", Size = size, Position = at(-6, -9) })
	h.beats(30)
	resting:ApplyAngularImpulse(Vector3.new(0, 20, 0))
	h.beat()
	r.resting_wy = h.round(resting.AssemblyAngularVelocity.Y, 2)
	h.clear({ resting, floor })

	local big = h.part({ Name = "Big", Size = size, Position = at(0) })
	local small = h.part({ Name = "Small", Size = Vector3.new(1, 1, 1), Position = at(0, 1.5) })
	h.new("WeldConstraint", { Part0 = big, Part1 = small }, big)
	h.beat()
	small:ApplyAngularImpulse(Vector3.new(0, 20, 0))
	h.beat()
	r.welded_wy = h.round(big.AssemblyAngularVelocity.Y, 2)
	h.clear({ big, small })

	local pivot, hung = h.rig(at(6), { Name = "Hung", Size = size, Position = at(6, -2.5) })
	h.new("BallSocketConstraint", {
		Attachment0 = h.attach(pivot, CFrame.new(0, -0.5, 0)),
		Attachment1 = h.attach(hung, CFrame.new(0, 1, 0)),
	}, pivot)
	h.beat()
	hung:ApplyAngularImpulse(Vector3.new(0, 20, 0))
	h.beat()
	r.socket_wy = h.round(hung.AssemblyAngularVelocity.Y, 2)
	h.clear({ pivot, hung })

	local hub = h.part({ Name = "Hub", Size = size, Position = at(24) })
	local arm = h.part({ Name = "Arm", Size = size, Position = at(24, -2) })
	h.new("AnimationConstraint", {
		Attachment0 = h.attach(hub, CFrame.new(0, -1, 0)),
		Attachment1 = h.attach(arm, CFrame.new(0, 1, 0)),
	}, hub)
	local block = h.part({ Name = "Block", Anchored = true, Size = size, Position = at(36) })
	local held = h.part({ Name = "Held", Size = size, Position = at(36, -2) })
	h.new("AnimationConstraint", {
		Attachment0 = h.attach(block, CFrame.new(0, -1, 0)),
		Attachment1 = h.attach(held, CFrame.new(0, 1, 0)),
	}, block)
	local hip = h.part({ Name = "Hip", Size = size, Position = at(30) })
	local leg = h.part({ Name = "Leg", Size = size, Position = at(30, -2) })
	h.new("Motor6D", { Part0 = hip, Part1 = leg, C0 = CFrame.new(0, -1, 0), C1 = CFrame.new(0, 1, 0) }, hip)
	h.beat()
	arm:ApplyAngularImpulse(Vector3.new(0, 20, 0))
	leg:ApplyAngularImpulse(Vector3.new(0, 20, 0))
	held:ApplyAngularImpulse(Vector3.new(0, 20, 0))
	h.beat()
	r.held_wy = h.round(held.AssemblyAngularVelocity.Y, 2)
	r.anim_wy = h.round(arm.AssemblyAngularVelocity.Y, 2)
	r.motor_wy = h.round(leg.AssemblyAngularVelocity.Y, 2)
	h.clear({ hub, arm, hip, leg, block, held })

	-- An R15 standing still (AutoRotate off) spun by 50 about Y: its spin
	-- a frame later and how far it has turned after half a second.
	local floor2 = h.floor(at(42, -4), Vector3.new(8, 2, 8))
	local model, _, root = h.character(at(42, -4), "R15", { AutoRotate = false })
	h.beats(30)
	root:ApplyAngularImpulse(Vector3.new(0, 50, 0))
	h.beat()
	r.root_wy = h.round(root.AssemblyAngularVelocity.Y, 2)
	h.beats(29)
	local _, yaw = root.CFrame:ToOrientation()
	r.root_yaw_30 = h.round(math.deg(yaw), 1)
	model:Destroy()
	floor2:Destroy()

	local pushed = h.part({ Name = "Pushed", Size = size, Position = at(12) })
	local twisted = h.part({ Name = "Twisted", Size = size, Position = at(18) })
	h.beat()
	pushed:ApplyImpulse(Vector3.new(0, 0, 10))
	twisted:ApplyImpulseAtPosition(Vector3.new(0, 0, 10), twisted.Position + Vector3.new(1, 0, 0))
	h.beat()
	r.push_vz = h.round(pushed.AssemblyLinearVelocity.Z, 2)
	r.at_vz = h.round(twisted.AssemblyLinearVelocity.Z, 2)
	r.at_wy = h.round(twisted.AssemblyAngularVelocity.Y, 2)
	h.clear({ pushed, twisted })
	return r
end
