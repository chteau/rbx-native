-- Server Authority, in a place of its own with Workspace.AuthorityMode
-- Server (and its five companions): the API on the server, what a
-- BindToSimulation callback may touch, then on the player's client what it
-- predicts, its clock, a misprediction from a server-only change and how
-- far inputs and movement lead the server. Times are in frames (60 Hz).
local Players = game:GetService("Players")
local RunService = game:GetService("RunService")

local FRAME = 1 / 60

local function frames(seconds)
	return math.floor(seconds / FRAME + 0.5)
end

return function(h)
	local r = {}
	local player = h.player()
	local character = player.Character or player.CharacterAdded:Wait()
	local root = character:WaitForChild("HumanoidRootPart")
	local humanoid = character:WaitForChild("Humanoid")
	h.beats(30)

	r.mode = h.try(function()
		return workspace.AuthorityMode
	end)
	for _, name in { "StreamingEnabled", "PlayerScriptsUseInputActionSystem", "UseFixedSimulation", "SignalBehavior" } do
		r["ws." .. name] = h.try(function()
			return workspace[name]
		end)
	end

	-- Parts around the character: a floor, loose blocks at growing
	-- distances, a folder.
	local at = root.Position
	local made = {}
	local function new(class, props, parent)
		local instance = h.new(class, props, parent)
		table.insert(made, instance)
		return instance
	end
	local floor = new("Part", {
		Name = "SAFloor",
		Anchored = true,
		Size = Vector3.new(8, 1, 8),
		Position = at + Vector3.new(10, -2.5, 0),
	})
	local near = new("Part", { Name = "SANear", Size = Vector3.new(2, 2, 2), Position = at + Vector3.new(10, -1, 0) })
	local loose = {}
	for _, distance in { 40, 100, 200 } do
		loose[distance] = new("Part", {
			Name = "SALoose" .. distance,
			Anchored = false,
			Size = Vector3.new(2, 2, 2),
			Position = at + Vector3.new(0, 20, distance),
		})
	end
	local folder = new("Folder", { Name = "SAFolder" })

	-- The server's side of the API.
	r.server_resimulating = h.try(function()
		return RunService:IsResimulating()
	end)
	for name, instance in { root = root, near = near, floor = floor, humanoid = humanoid } do
		r["server_status." .. name] = h.try(function()
			return RunService:GetPredictionStatus(instance)
		end)
	end
	r.server_set_mode = h.try(function()
		RunService:SetPredictionMode(near, Enum.PredictionMode.On)
	end)
	r.server_owner_root = h.try(function()
		return root:GetNetworkOwner()
	end)
	r.server_set_owner = h.try(function()
		near:SetNetworkOwner(player)
	end)
	r.server_owner_near = h.try(function()
		return near:GetNetworkOwner()
	end)

	-- How often a binding runs, and the dt it gets.
	local function rate(frequency)
		local calls, dts = 0, {}
		local connection = RunService:BindToSimulation(function(dt)
			calls += 1
			if #dts < 3 then
				table.insert(dts, h.round(dt, 4))
			end
		end, frequency)
		h.beats(60)
		connection:Disconnect()
		return calls, table.concat(dts, ",")
	end
	r.rate_default, r.dt_default = rate(nil)
	r.rate_60, r.dt_60 = rate(Enum.StepFrequency.Hz60)
	r.rate_10, r.dt_10 = rate(Enum.StepFrequency.Hz10)
	r.bind_no_function = h.try(function()
		RunService:BindToSimulation(nil)
	end)

	-- Where bindings run in a frame, by priority.
	local order = {}
	local recording = false
	local function note(tag)
		return function()
			if recording and #order < 12 then
				table.insert(order, tag)
			end
		end
	end
	local connections = {
		RunService:BindToSimulation(note("b3000"), Enum.StepFrequency.Hz60, 3000),
		RunService:BindToSimulation(note("b1000"), Enum.StepFrequency.Hz60, 1000),
		RunService.Stepped:Connect(note("stepped")),
		RunService.PreSimulation:Connect(note("pre")),
		RunService.PostSimulation:Connect(note("post")),
		RunService.Heartbeat:Connect(note("heartbeat")),
	}
	h.beat()
	recording = true
	h.beat()
	recording = false
	for _, connection in connections do
		connection:Disconnect()
	end
	r.frame_order = table.concat(order, ",")

	-- What a binding may touch.
	local spare = new("Part", { Name = "SASpare", Anchored = true, Position = at + Vector3.new(-10, -2, 0) })
	local moving = new("Folder", { Name = "SAMoving" })
	local probes = {
		read_cframe = function()
			return near.CFrame.Position.Y < 1e9
		end,
		write_cframe = function()
			near.CFrame = near.CFrame
		end,
		read_color = function()
			return near.Color
		end,
		write_color = function()
			near.Color = Color3.new(1, 0, 0)
		end,
		read_name = function()
			return near.Name
		end,
		write_velocity = function()
			near.AssemblyLinearVelocity = Vector3.zero
		end,
		set_attribute = function()
			near:SetAttribute("SAProbe", 1)
		end,
		get_attribute = function()
			return near:GetAttribute("SAProbe")
		end,
		find_child = function()
			return workspace:FindFirstChild("SANear") == near
		end,
		destroy = function()
			spare:Destroy()
		end,
		reparent = function()
			moving.Parent = folder
		end,
		new_part = function()
			local part = Instance.new("Part")
			part.Name = "SAMade"
			part.Anchored = true
			part.Position = at + Vector3.new(0, -30, 0)
			part.Parent = workspace
			table.insert(made, part)
			return part.Parent == workspace
		end,
		write_after_parent = function()
			local part = Instance.new("Part")
			part.Anchored = true
			part.Position = at + Vector3.new(0, -40, 0)
			part.Parent = workspace
			table.insert(made, part)
			part.Transparency = 1
		end,
		wait = function()
			task.wait()
		end,
		spawn = function()
			task.spawn(function() end)
		end,
		defer = function()
			task.defer(function() end)
		end,
		frame_number = function()
			return RunService.FrameNumber > 0
		end,
		is_server = function()
			return RunService:IsServer()
		end,
		resimulating = function()
			return RunService:IsResimulating()
		end,
		raycast = function()
			return workspace:Raycast(at, Vector3.new(0, -50, 0)) ~= nil
		end,
		gravity = function()
			return workspace.Gravity
		end,
		walk_speed = function()
			return humanoid.WalkSpeed
		end,
		health = function()
			return humanoid.Health
		end,
		move = function()
			humanoid:Move(Vector3.zero)
		end,
		get_players = function()
			return #Players:GetPlayers()
		end,
		get_service = function()
			return game:GetService("Players") == Players
		end,
		time = function()
			return time() > 0
		end,
		os_clock = function()
			return os.clock() > 0
		end,
		random = function()
			return math.random() >= 0
		end,
	}
	local probed = nil
	local probe_time, after_time
	local connection = RunService:BindToSimulation(function()
		if probed then
			return
		end
		probed = {}
		probe_time = time()
		for name, probe in probes do
			probed[name] = h.try(probe)
		end
	end, Enum.StepFrequency.Hz60)
	while not probed do
		h.beat()
	end
	after_time = time()
	connection:Disconnect()
	for name, result in probed do
		r["in_sim." .. name] = result
	end
	r.sim_time_behind_heartbeat = frames(after_time - probe_time)

	-- The client half: what it predicts.
	h.beats(30)
	for key, value in h.client("ServerAuthority", "status", near, floor, folder, loose[40], loose[100], loose[200]) do
		r["client_" .. key] = value
	end
	-- Its clock against the server's: the server's time() now, read on
	-- arrival.
	-- Both depend on the link, so they stay out of the plain comparison
	-- (leading underscore); the tests check them against their link.
	for key, value in h.client("ServerAuthority", "clock", time()) do
		r["_client_" .. key] = value
	end

	-- A server-only change to the predicted character: an attribute, then
	-- a teleport, each in a phase of the client's log.
	h.client("ServerAuthority", "watch")
	h.beats(30)
	h.client("ServerAuthority", "phase", "attribute")
	local attribute_time = time()
	root:SetAttribute("SAHit", 1)
	h.beats(60)
	h.client("ServerAuthority", "phase", "teleport")
	local before = h.client("ServerAuthority", "where").x
	local teleport_time = time()
	root.CFrame += Vector3.new(4, 0, 0)
	h.beats(60)
	r.teleport_client_dx = h.round(h.client("ServerAuthority", "where").x - before, 1)
	-- A server-only binding changing the character inside the
	-- simulation: the client can't predict it.
	h.client("ServerAuthority", "phase", "impulse")
	local impulse_time
	local kick = RunService:BindToSimulation(function()
		if not impulse_time then
			impulse_time = time()
			root.AssemblyLinearVelocity = Vector3.new(0, 60, 0)
			root:SetAttribute("SASim", 2)
		end
	end, Enum.StepFrequency.Hz60)
	h.beats(60)
	kick:Disconnect()
	-- A client-only binding moving its own character: the server never
	-- does, so the client predicted wrong.
	h.client("ServerAuthority", "phase", "push")
	local push_time = time()
	for key, value in h.client("ServerAuthority", "push") do
		r["push_client_" .. key] = value
	end
	h.beats(20)
	for key, value in h.client("ServerAuthority", "log", attribute_time, teleport_time, impulse_time, push_time) do
		r[key] = value
	end

	-- An InputAction under the player, pressed for real: the first
	-- simulated frame it reads true, here and on the client.
	local inputs = new("Folder", { Name = "SAInputs" }, player)
	local context = new("InputContext", { Name = "SAContext" }, inputs)
	local action = new("InputAction", { Name = "SAAct" }, context)
	new("InputBinding", { KeyCode = Enum.KeyCode.E }, action)
	local server_first, server_true = nil, 0
	local input_connection = RunService:BindToSimulation(function()
		if action:GetState() == true then
			server_first = server_first or time()
			server_true += 1
		end
	end, Enum.StepFrequency.Hz60)
	h.client("ServerAuthority", "input")
	print("CONFORMANCE_GESTURE hold E 80")
	h.beats(90)
	input_connection:Disconnect()
	local client = h.client("ServerAuthority", "input_log")
	r.input_client_true = client.true_frames
	r.input_server_true = server_true
	r.input_seen = server_first ~= nil and client.first ~= nil
	if server_first and client.first then
		r.input_server_after_client = frames(server_first - client.first)
	end
	r.input_pressed_before_sim = client.pressed_before_sim

	-- Walking with the default controls: the first simulated frame the
	-- character moves, here and on the client, and where both end up.
	local start = root.Position
	local server_moved = nil
	local move_connection = RunService:BindToSimulation(function()
		if not server_moved and (root.Position - start).Magnitude > 0.05 then
			server_moved = time()
		end
	end, Enum.StepFrequency.Hz60)
	h.client("ServerAuthority", "walk")
	print("CONFORMANCE_GESTURE hold W 400")
	h.beats(120)
	move_connection:Disconnect()
	client = h.client("ServerAuthority", "walk_log")
	r.walk_seen = server_moved ~= nil and client.first ~= nil
	if server_moved and client.first then
		r.walk_server_after_client = frames(server_moved - client.first)
	end
	r.walk_distance = h.round(((root.Position - start) * Vector3.new(1, 0, 1)).Magnitude, 1)
	r.walk_client_server_gap = h.round((client.position - root.Position).Magnitude, 2)

	-- Humanoid:Move from a client RenderStepped, outside the simulation:
	-- does the server's character follow?
	start = root.Position
	client = h.client("ServerAuthority", "move")
	h.beats(30)
	r.move_server_distance = h.round(((root.Position - start) * Vector3.new(1, 0, 1)).Magnitude, 1)
	r.move_client_distance = client.distance

	inputs:Destroy()
	root:SetAttribute("SAHit", nil)
	for _, instance in made do
		instance:Destroy()
	end
	return r
end
