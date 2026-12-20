-- One-attachment AlignOrientations (default MaxTorque and Responsiveness)
-- turning a 1x1x1 block to 60 degrees about Y when it's part of a
-- mechanism: welded under another free block, hung from an anchored pivot
-- by a BallSocketConstraint, on a vertical HingeConstraint under one,
-- ball-socketed to another free block, on a Motor6D or an
-- AnimationConstraint under a free block, held by an AnimationConstraint
-- under an anchored one, and the HumanoidRootPart of an R15 standing on a
-- floor (AutoRotate on and off). Also a two-attachment one (to a pivot's
-- attachment turned 60 degrees) and a rigid one on hung blocks. Yaw in
-- degrees after 0.5, 1 and 2 s.
return function(h, origin)
	local target = CFrame.Angles(0, math.rad(60), 0)
	local cases = {}
	local function case(name, body, extra)
		h.new("AlignOrientation", {
			Mode = Enum.OrientationAlignmentMode.OneAttachment,
			Attachment0 = h.attach(body),
			CFrame = target,
		}, body)
		table.insert(cases, { name = name, body = body, parts = { body, extra } })
	end
	local function at(x, y)
		return origin + Vector3.new(x, y or 0, 0)
	end
	local top = h.part({ Name = "Top", Size = Vector3.new(1, 1, 1), Position = at(-12) })
	local welded = h.part({ Name = "Welded", Size = Vector3.new(1, 1, 1), Position = at(-12) - Vector3.new(0, 1, 0) })
	h.new("WeldConstraint", { Part0 = top, Part1 = welded }, top)
	case("weld", welded, top)
	local pivot, hung = h.rig(at(-4), { Name = "Hung", Size = Vector3.new(1, 1, 1), Position = at(-4) - Vector3.new(0, 2, 0) })
	h.new("BallSocketConstraint", {
		Attachment0 = h.attach(pivot, CFrame.new(0, -0.5, 0)),
		Attachment1 = h.attach(hung, CFrame.new(0, 1.5, 0)),
	}, pivot)
	case("socket", hung, pivot)
	local upright = CFrame.Angles(0, 0, math.rad(90))
	local hub, door = h.rig(at(4), { Name = "Door", Size = Vector3.new(1, 1, 1), Position = at(4) - Vector3.new(0, 1, 0) })
	h.new("HingeConstraint", {
		Attachment0 = h.attach(hub, CFrame.new(0, -0.5, 0) * upright),
		Attachment1 = h.attach(door, CFrame.new(0, 0.5, 0) * upright),
	}, hub)
	case("hinge", door, hub)
	local left = h.part({ Name = "Left", Size = Vector3.new(1, 1, 1), Position = at(12) })
	local right = h.part({ Name = "Right", Size = Vector3.new(1, 1, 1), Position = at(13.5) })
	h.new("BallSocketConstraint", {
		Attachment0 = h.attach(left, CFrame.new(0.75, 0, 0)),
		Attachment1 = h.attach(right, CFrame.new(-0.75, 0, 0)),
	}, left)
	case("pair", right, left)
	local hip = h.part({ Name = "Hip", Size = Vector3.new(1, 1, 1), Position = at(20) })
	local leg = h.part({ Name = "Leg", Size = Vector3.new(1, 1, 1), Position = at(20) - Vector3.new(0, 1, 0) })
	local motor = h.new("Motor6D", { Part0 = hip, Part1 = leg, C0 = CFrame.new(0, -0.5, 0), C1 = CFrame.new(0, 0.5, 0) }, hip)
	case("motor", leg, hip)
	local torso = h.part({ Name = "Torso", Size = Vector3.new(1, 1, 1), Position = at(28) })
	local limb = h.part({ Name = "Limb", Size = Vector3.new(1, 1, 1), Position = at(28) - Vector3.new(0, 1, 0) })
	h.new("AnimationConstraint", {
		Attachment0 = h.attach(torso, CFrame.new(0, -0.5, 0)),
		Attachment1 = h.attach(limb, CFrame.new(0, 0.5, 0)),
	}, torso)
	case("anim", limb, torso)
	local base, swung = h.rig(at(36), { Name = "Swung", Size = Vector3.new(1, 1, 1), Position = at(36) - Vector3.new(0, 2, 0) })
	h.new("BallSocketConstraint", {
		Attachment0 = h.attach(base, CFrame.new(0, -0.5, 0)),
		Attachment1 = h.attach(swung, CFrame.new(0, 1.5, 0)),
	}, base)
	h.new("AlignOrientation", {
		Attachment0 = h.attach(swung),
		Attachment1 = h.attach(base, target),
	}, swung)
	table.insert(cases, { name = "two", body = swung, parts = { swung, base } })
	local rigid = h.part({ Name = "Rigid", Size = Vector3.new(1, 1, 1), Position = at(44) - Vector3.new(0, 2, 0) })
	local holder = h.part({ Name = "Holder", Anchored = true, Size = Vector3.new(1, 1, 1), Position = at(44) })
	h.new("BallSocketConstraint", {
		Attachment0 = h.attach(holder, CFrame.new(0, -0.5, 0)),
		Attachment1 = h.attach(rigid, CFrame.new(0, 1.5, 0)),
	}, holder)
	h.new("AlignOrientation", {
		Mode = Enum.OrientationAlignmentMode.OneAttachment,
		Attachment0 = h.attach(rigid),
		CFrame = target,
		RigidityEnabled = true,
	}, rigid)
	table.insert(cases, { name = "rigid", body = rigid, parts = { rigid, holder } })
	local block = h.part({ Name = "Block", Anchored = true, Size = Vector3.new(1, 1, 1), Position = at(52) })
	local held = h.part({ Name = "Held", Size = Vector3.new(1, 1, 1), Position = at(52) - Vector3.new(0, 1, 0) })
	h.new("AnimationConstraint", {
		Attachment0 = h.attach(block, CFrame.new(0, -0.5, 0)),
		Attachment1 = h.attach(held, CFrame.new(0, 0.5, 0)),
	}, block)
	case("held", held, block)
	for _, auto in { true, false } do
		local name = if auto then "root" else "root_still"
		local x = if auto then 60 else 70
		local floor = h.floor(at(x, -4), Vector3.new(8, 2, 8))
		local model, _, root = h.character(at(x, -4), "R15", { AutoRotate = auto })
		case(name, root, floor)
		cases[#cases].parts = { model, floor }
	end
	local r = {}
	for i = 1, 120 do
		h.beat()
		if i == 30 or i == 60 or i == 120 then
			for _, c in cases do
				local _, yaw = c.body.CFrame:ToOrientation()
				r[c.name .. "_yaw_" .. i] = h.round(math.deg(yaw), 1)
			end
		end
	end
	for _, c in cases do
		h.clear(c.parts)
	end
	return r
end
