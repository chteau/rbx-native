-- ApplyAngularImpulse((0, 20, 0)) and ApplyImpulse((0, 30, 0)) from the
-- server on 2x2x2 frictionless blocks on an icy plate next to the player's
-- character: one the player's client owns automatically, one given to the
-- player with SetNetworkOwner, one kept by the server. The owner after a second, then
-- the spin and upward speed the server reads a few frames after each
-- impulse (the client's, replicated). Needs a player.
return function(h, origin)
	local player = h.player()
	local character = player.Character or player.CharacterAdded:Wait()
	local root = character:WaitForChild("HumanoidRootPart")
	local ice = PhysicalProperties.new(0.7, 0, 0.5, 100, 1)
	local plate = h.part({
		Name = "Plate",
		Anchored = true,
		Size = Vector3.new(16, 1, 4),
		CFrame = root.CFrame * CFrame.new(2, -1.5, -4),
		CustomPhysicalProperties = ice,
	})
	local blocks = {}
	for i, name in { "auto", "given", "server" } do
		local block = Instance.new("Part")
		block.Name = name
		block.Size = Vector3.new(2, 2, 2)
		block.CustomPhysicalProperties = ice
		block.CFrame = root.CFrame * CFrame.new(-6 + 4 * i, 0, -4)
		block.Parent = workspace
		blocks[name] = block
	end
	blocks.given:SetNetworkOwner(player)
	blocks.server:SetNetworkOwner(nil)
	h.beats(60)
	local r = {}
	for name, block in blocks do
		local owner = block:GetNetworkOwner()
		r[name .. "_owner"] = if owner == player then "player" elseif owner then owner.Name else "server"
		block:ApplyAngularImpulse(Vector3.new(0, 20, 0))
	end
	h.beats(20)
	for name, block in blocks do
		r[name .. "_wy"] = h.round(block.AssemblyAngularVelocity.Y, 1)
		block:ApplyImpulse(Vector3.new(0, 30, 0))
	end
	local top = {}
	for _ = 1, 20 do
		h.beat()
		for name, block in blocks do
			top[name] = math.max(top[name] or 0, block.AssemblyLinearVelocity.Y)
		end
	end
	for name, block in blocks do
		r[name .. "_vy_top"] = h.round(top[name], 1)
		block:Destroy()
	end
	plate:Destroy()
	return r
end
