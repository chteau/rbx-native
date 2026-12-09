-- The client half of PredictedAttributes: what arrived, and what a
-- client-only simulation write turns into.
local RunService = game:GetService("RunService")

local steps = {}

local function summary(part)
	if not part then
		return "missing"
	end
	local numbered, top = 0, 0
	for key in part:GetAttributes() do
		local n = tonumber(key:match("^A(%d%d)$"))
		if n then
			numbered += 1
			top = math.max(top, n)
		end
	end
	return string.format(
		"n%d top%d a01=%s a60=%s a64=%s a65=%s a66=%s a71=%s",
		numbered,
		top,
		tostring(part:GetAttribute("A01")),
		tostring(part:GetAttribute("A60")),
		tostring(part:GetAttribute("A64")),
		tostring(part:GetAttribute("A65")),
		tostring(part:GetAttribute("A66")),
		tostring(part:GetAttribute("A71"))
	)
end

function steps.read(_, tag, loose, fixed)
	return {
		[tag .. ".loose"] = summary(loose),
		[tag .. ".fixed"] = summary(fixed),
		[tag .. ".loose_status"] = loose and tostring(RunService:GetPredictionStatus(loose)) or "missing",
	}
end

function steps.write(ch, loose, root)
	local r = {}
	local done = false
	local connection = RunService:BindToSimulation(function()
		if not done then
			done = true
			root:SetAttribute("PAClient", 1)
			loose:SetAttribute("PAClient", 1)
		end
	end, Enum.StepFrequency.Hz60)
	ch.beats(2)
	r.client_root_now = tostring(root:GetAttribute("PAClient"))
	r.client_loose_now = tostring(loose:GetAttribute("PAClient"))
	ch.beats(60)
	connection:Disconnect()
	r.client_root_later = tostring(root:GetAttribute("PAClient"))
	r.client_loose_later = tostring(loose:GetAttribute("PAClient"))
	return r
end

function steps.authored(_, names)
	local r = {}
	local storage = game:GetService("ReplicatedStorage")
	for _, name in names do
		local authored = storage:FindFirstChild(name)
		local have, top, count = {}, 0, 0
		for key in authored and authored:GetAttributes() or {} do
			count += 1
			local n = tonumber(key:match("^A(%d+)"))
			if n then
				have[n] = true
				top = math.max(top, n)
			end
		end
		local missing = {}
		for n = 1, top do
			if not have[n] then
				table.insert(missing, n)
			end
		end
		r["authored." .. name .. ".client"] = authored
				and (count .. " top" .. top .. " missing " .. table.concat(missing, ","))
			or "missing"
	end
	return r
end

return function(ch, step, ...)
	return steps[step](ch, ...)
end
