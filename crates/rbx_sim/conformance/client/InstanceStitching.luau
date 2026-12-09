-- InstanceStitching's module, required on both sides: a binding that
-- makes an instance three ways on a given simulation frame, and on the
-- client what became of them.
local RunService = game:GetService("RunService")

local FRAME = 1 / 60
local KINDS = { "New", "Clone", "From" }

local steps = {}
local made = {}
local watches = {}

local function names(tag)
	local list = {}
	for _, kind in KINDS do
		table.insert(list, "ST" .. kind .. "_" .. tag)
	end
	return list
end

local function count(name)
	local n = 0
	for _, child in workspace:GetChildren() do
		if child.Name == name then
			n += 1
		end
	end
	return n
end

-- Each frame for 140 frames: the count of each whenever it changes, the
-- workspace events for it, and on the client whether its own is the one
-- in workspace with the server's values. Frames count from the one whose
-- time reaches `due` (when the client's binding makes them), so the
-- client's lead and the join's timing drop out.
local function watch(tag, due)
	local w = { frames = 0, due = due, own = {}, trace = {}, counts = {}, server_values = {}, gone = {} }
	watches[tag] = w
	local list = names(tag)
	local function note(name, text)
		w.trace[name] = (w.trace[name] and (w.trace[name] .. " ") or "") .. text
	end
	local added = workspace.ChildAdded:Connect(function(child)
		if table.find(list, child.Name) then
			note(child.Name, w.frames .. "+" .. (child == w.own[child.Name] and "own" or "other"))
		end
	end)
	local removed = workspace.ChildRemoved:Connect(function(child)
		if table.find(list, child.Name) then
			note(child.Name, w.frames .. "-" .. (child == w.own[child.Name] and "own" or "other"))
		end
	end)
	local connection
	connection = RunService.Heartbeat:Connect(function()
		w.frames += 1
		if not w.zero and time() >= w.due - FRAME / 2 then
			w.zero = w.frames
		end
		for _, name in list do
			local n = count(name)
			if n ~= (w.counts[name] or 0) then
				note(name, w.frames .. "=" .. n)
				w.counts[name] = n
			end
			local own = w.own[name]
			if own then
				if own.Transparency == 0.5 and not w.server_values[name] then
					w.server_values[name] = w.frames
				end
				if own.Parent == nil and not w.gone[name] then
					w.gone[name] = w.frames
				end
			end
		end
		if w.frames >= 140 then
			connection:Disconnect()
			added:Disconnect()
			removed:Disconnect()
		end
	end)
	return w
end

function steps.arm(_, tag, due, at, template)
	local done = false
	local w = RunService:IsClient() and watch(tag, due)
	local connection
	connection = RunService:BindToSimulation(function()
		if done or time() < due - FRAME / 2 then
			return
		end
		done = true
		connection:Disconnect()
		local list = names(tag)
		local part = Instance.new("Part")
		part.Name = list[1]
		part.Anchored = true
		part.Position = at
		local copy = template:Clone()
		copy.Name = list[2]
		copy.Position = at + Vector3.new(2, 0, 0)
		local from = Instance.fromExisting(template)
		from.Name = list[3]
		from.Position = at + Vector3.new(4, 0, 0)
		for _, instance in { part, copy, from } do
			if RunService:IsServer() then
				instance.Transparency = 0.5
			end
			instance.Parent = workspace
			table.insert(made, instance)
		end
		if w then
			w.at = time()
			w.late = math.floor((time() - due) / FRAME + 0.5)
			w.own[list[1]], w.own[list[2]], w.own[list[3]] = part, copy, from
		end
	end, Enum.StepFrequency.Hz60)
	return {}
end

function steps.watch(_, tag, due)
	watch(tag, due)
	return {}
end

-- Per instance: what happened, a frame's events together and frames apart
-- by " | ", then the frames themselves (they move with the link, so the
-- golden holds them to a tolerance), then how it ended.
function steps.report(_, tag)
	local w = watches[tag]
	local r = {}
	local zero = w.zero or 0
	r[tag .. ".late"] = w.late
	for _, name in names(tag) do
		local own = w.own[name]
		local now = workspace:FindFirstChild(name)
		local key = tag .. "." .. name:match("^ST(%a+)_")
		local groups, frames, last = {}, {}, nil
		for frame, event in (w.trace[name] or ""):gmatch("(%d+)([%+%-=]%w+)") do
			frame = tonumber(frame) - zero
			if frame ~= last then
				table.insert(groups, {})
				table.insert(frames, frame)
				last = frame
			end
			table.insert(groups[#groups], event)
		end
		for i, group in groups do
			groups[i] = table.concat(group, " ")
		end
		if w.gone[name] then
			table.insert(frames, w.gone[name] - zero)
		end
		r[key] = table.concat(groups, " | ")
		r[key .. ".frames"] = table.concat(frames, " ")
		r[key .. ".end"] = string.format(
			"now%d own_in=%s same=%s server_values=%s gone=%s",
			count(name),
			tostring(own ~= nil and own.Parent == workspace),
			tostring(own ~= nil and now == own),
			tostring(w.server_values[name] ~= nil),
			tostring(w.gone[name] ~= nil)
		)
		r[key .. ".transparency"] = now and now.Transparency or "none"
	end
	return r
end

function steps.count(_, tag)
	local list = {}
	for _, name in names(tag) do
		table.insert(list, count(name))
	end
	return table.concat(list, ",")
end

function steps.clear(_)
	for _, instance in made do
		instance:Destroy()
	end
	table.clear(made)
	return {}
end

return function(ch, step, ...)
	return steps[step](ch, ...)
end
