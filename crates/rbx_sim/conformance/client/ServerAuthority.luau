-- The client half of ServerAuthority: prediction status, the clock, the
-- misprediction log, inputs and movement, each step called by the server.
local Players = game:GetService("Players")
local RunService = game:GetService("RunService")

local FRAME = 1 / 60

local function frames(seconds)
	return math.floor(seconds / FRAME + 0.5)
end

local function try(f)
	local ok, value = pcall(f)
	if ok then
		return value == nil and "nil" or tostring(value)
	end
	return "err: " .. (tostring(value):gsub("^.-:%d+: ", ""))
end

local function sorted(t)
	local keys = {}
	for key in t do
		table.insert(keys, tostring(key))
	end
	table.sort(keys)
	return table.concat(keys, ",")
end

local log = {}
local phase = "setup"
local phases = {}
local watching = false
local input = {}
local walk = {}

local function character()
	local player = Players.LocalPlayer
	local model = player.Character or player.CharacterAdded:Wait()
	return model, model:WaitForChild("HumanoidRootPart"), model:WaitForChild("Humanoid")
end

local function status(instance)
	return try(function()
		return RunService:GetPredictionStatus(instance)
	end)
end

local steps = {}

function steps.status(ch, near, floor, folder, loose40, loose100, loose200)
	local r = {}
	local model, root, humanoid = character()
	local named = {
		root = root,
		humanoid = humanoid,
		character = model,
		head = model:FindFirstChild("Head"),
		near = near,
		floor = floor,
		folder = folder,
		loose40 = loose40,
		loose100 = loose100,
		loose200 = loose200,
		workspace = workspace,
		player = Players.LocalPlayer,
		camera = workspace.CurrentCamera,
	}
	for name, instance in named do
		r["status." .. name] = status(instance)
	end
	r.resimulating = try(function()
		return RunService:IsResimulating()
	end)
	r.set_off = try(function()
		RunService:SetPredictionMode(near, Enum.PredictionMode.Off)
	end)
	r.set_on = try(function()
		RunService:SetPredictionMode(loose200, Enum.PredictionMode.On)
	end)
	r.set_folder = try(function()
		RunService:SetPredictionMode(folder, Enum.PredictionMode.On)
	end)
	r.set_bad = try(function()
		RunService:SetPredictionMode(near, 7)
	end)
	ch.beats(10)
	r["off.near"] = status(near)
	r["on.loose200"] = status(loose200)
	r["on.folder"] = status(folder)
	r.read_mode = try(function()
		return near.PredictionMode
	end)
	RunService:SetPredictionMode(near, Enum.PredictionMode.Automatic)
	RunService:SetPredictionMode(loose200, Enum.PredictionMode.Automatic)
	ch.beats(10)
	r["auto.near"] = status(near)
	r["auto.loose200"] = status(loose200)
	return r
end

function steps.clock(_, server_time)
	return {
		time_ahead = frames(time() - server_time),
		ping = frames(Players.LocalPlayer:GetNetworkPing()),
	}
end

function steps.watch(_)
	-- Each pass logs afresh.
	table.clear(log)
	table.clear(phases)
	if watching then
		return {}
	end
	watching = true
	local _, root = character()
	RunService.Misprediction:Connect(function(at, instances, stats)
		local first = instances[1] or {}
		local properties = first.Properties or {}
		local attributes = first.Attributes or {}
		local detail = {}
		for name, pair in properties do
			table.insert(detail, name .. "=" .. typeof(pair.Predicted) .. "/" .. typeof(pair.Authoritative))
		end
		for name, pair in attributes do
			table.insert(detail, "@" .. name .. "=" .. tostring(pair.Predicted) .. "/" .. tostring(pair.Authoritative))
		end
		table.sort(detail)
		local names = {}
		for _, entry in instances do
			table.insert(names, entry.Instance and entry.Instance.Name or "?")
		end
		table.sort(names)
		table.insert(log, {
			phase = phase,
			kind = "mis",
			at = at,
			now = time(),
			resimulating = RunService:IsResimulating(),
			entry = sorted(first),
			instances = table.concat(names, ","),
			detail = table.concat(detail, ";"),
			stats = sorted(stats),
			resim_time = stats.ResimulationTime,
		})
	end)
	RunService.Rollback:Connect(function(at)
		table.insert(log, {
			phase = phase,
			kind = "rb",
			at = at,
			now = time(),
			resimulating = RunService:IsResimulating(),
			hit = root:GetAttribute("SAHit"),
		})
	end)
	RunService:BindToSimulation(function()
		if RunService:IsResimulating() then
			table.insert(log, { phase = phase, kind = "re", now = time(), hit = root:GetAttribute("SAHit") })
		end
	end, Enum.StepFrequency.Hz60)
	return {}
end

function steps.phase(_, name)
	phase = name
	table.insert(phases, name)
	return {}
end

function steps.where(_)
	local _, root = character()
	return { x = root.Position.X }
end

function steps.push(ch)
	local _, root = character()
	local start = root.Position.Z
	local done = false
	local runs = 0
	local connection
	connection = RunService:BindToSimulation(function()
		runs += 1
		if not done and not RunService:IsResimulating() then
			done = true
			root.CFrame += Vector3.new(0, 0, 3)
		end
	end, Enum.StepFrequency.Hz60)
	ch.beats(2)
	local soon = root.Position.Z - start
	ch.beats(40)
	connection:Disconnect()
	-- Whether a client binding runs at all, and where the push left the
	-- character right after and once the server had answered.
	return {
		runs = runs > 0,
		dz_soon = math.floor(soon * 10 + 0.5) / 10,
		dz_later = math.floor((root.Position.Z - start) * 10 + 0.5) / 10,
	}
end

function steps.log(_, attribute_time, teleport_time, impulse_time, push_time)
	local r = {}
	local base = { attribute = attribute_time, teleport = teleport_time, impulse = impulse_time, push = push_time }
	for _, name in phases do
		local order, mis, rb, re = {}, 0, 0, 0
		local first_mis, first_rb, last_re
		for _, entry in log do
			if entry.phase == name then
				if entry.kind ~= "re" or order[#order] ~= "re" then
					table.insert(order, entry.kind)
				end
				if entry.kind == "mis" then
					mis += 1
					first_mis = first_mis or entry
				elseif entry.kind == "rb" then
					rb += 1
					first_rb = first_rb or entry
				else
					re += 1
					last_re = entry
				end
			end
		end
		local p = name .. "."
		r[p .. "order"] = table.concat(order, ",", 1, math.min(#order, 8))
		r[p .. "mispredictions"] = mis
		r[p .. "rollbacks"] = rb
		r[p .. "resimulated"] = re
		if first_mis then
			r[p .. "mis_at"] = frames(first_mis.at - base[name])
			r[p .. "mis_now"] = frames(first_mis.now - base[name])
			r[p .. "mis_resimulating"] = first_mis.resimulating
			r[p .. "mis_entry"] = first_mis.entry
			r[p .. "mis_instances"] = first_mis.instances
			r[p .. "mis_detail"] = first_mis.detail
			r[p .. "mis_stats"] = first_mis.stats
			r[p .. "mis_resim_time"] = first_mis.resim_time and frames(first_mis.resim_time)
		end
		if first_rb then
			r[p .. "rb_at"] = frames(first_rb.at - base[name])
			r[p .. "rb_now"] = frames(first_rb.now - base[name])
			r[p .. "rb_resimulating"] = first_rb.resimulating
			r[p .. "rb_hit"] = tostring(first_rb.hit)
		end
		if last_re then
			r[p .. "re_last"] = frames(last_re.now - base[name])
			r[p .. "re_hit"] = tostring(last_re.hit)
		end
	end
	return r
end

function steps.input(ch)
	local player = Players.LocalPlayer
	local action = player:WaitForChild("SAInputs"):WaitForChild("SAContext"):WaitForChild("SAAct")
	input = { true_frames = 0 }
	action.Pressed:Connect(function()
		input.pressed = input.pressed or time()
	end)
	input.connection = RunService:BindToSimulation(function()
		if not RunService:IsResimulating() and action:GetState() == true then
			input.first = input.first or time()
			input.true_frames += 1
		end
	end, Enum.StepFrequency.Hz60)
	ch.beats(2)
	return {}
end

function steps.input_log(_)
	input.connection:Disconnect()
	return {
		first = input.first,
		true_frames = input.true_frames,
		pressed_before_sim = input.pressed and input.first and frames(input.first - input.pressed),
	}
end

function steps.walk(_)
	local _, root = character()
	walk = { start = root.Position }
	walk.connection = RunService:BindToSimulation(function()
		if not RunService:IsResimulating() and not walk.first and (root.Position - walk.start).Magnitude > 0.05 then
			walk.first = time()
		end
	end, Enum.StepFrequency.Hz60)
	return {}
end

function steps.walk_log(_)
	local _, root = character()
	walk.connection:Disconnect()
	return { first = walk.first, position = root.Position }
end

function steps.move(ch)
	local _, root, humanoid = character()
	local start = root.Position
	local left = 30
	local connection
	connection = RunService.RenderStepped:Connect(function()
		left -= 1
		humanoid:Move(Vector3.new(0, 0, -1))
		if left <= 0 then
			humanoid:Move(Vector3.zero)
			connection:Disconnect()
		end
	end)
	ch.beats(60)
	local distance = ((root.Position - start) * Vector3.new(1, 0, 1)).Magnitude
	return { distance = math.floor(distance * 10 + 0.5) / 10 }
end

return function(ch, step, ...)
	return steps[step](ch, ...)
end
