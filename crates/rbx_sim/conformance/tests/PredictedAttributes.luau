-- The attribute limits under Server Authority (creator-docs
-- `projects/server-authority`, Attribute limits: replicated only among
-- the first 64 on an instance, names and string values up to 50
-- characters, and SetAttribute's "Attribute total payload exceeds 1024
-- bytes"): how many fit by name and value size, set on the server; then
-- what the client gets of 70 on a predicted part and on one that isn't,
-- and what a client-only write does.
local ReplicatedStorage = game:GetService("ReplicatedStorage")

local function name(n)
	return string.format("A%02d", n)
end

-- The attributes an instance has: how many, and the numbers of those
-- named `A<n>` (with any suffix) it lacks up to the highest it has.
local function kept(instance)
	local have, top, count = {}, 0, 0
	for key in instance:GetAttributes() do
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
	return count .. " top" .. top .. " missing " .. table.concat(missing, ",")
end

return function(h)
	local r = {}
	local player = h.player()
	local character = player.Character or player.CharacterAdded:Wait()
	local root = character:WaitForChild("HumanoidRootPart")
	h.beats(30)
	local at = root.Position
	local made = {}
	local function new(class, props, parent)
		local instance = h.new(class, props, parent)
		table.insert(made, instance)
		return instance
	end
	-- How many SetAttribute takes before it errors.
	local function fill(target, prefix, value)
		local n = 0
		local message
		while n < 400 do
			local ok, err = pcall(function()
				target:SetAttribute(prefix .. string.format("%03d", n + 1), value)
			end)
			if not ok then
				message = tostring(err):gsub("^.-:%d+: ", "")
				break
			end
			n += 1
		end
		return n .. (message and (" " .. message) or "")
	end
	local probes = {
		{ "num3", "", 1 },
		{ "num13", "abcdefghij", 1 },
		{ "bool3", "", true },
		{ "str3_1", "", "x" },
		{ "str3_20", "", string.rep("x", 20) },
		{ "v3", "", Vector3.one },
	}
	for _, where in { "anchored", "loose", "unparented", "storage" } do
		for _, probe in probes do
			local part = Instance.new("Part")
			part.Anchored = where ~= "loose"
			part.Position = at + Vector3.new(0, 40, 30)
			if where == "anchored" or where == "loose" then
				part.Parent = workspace
			elseif where == "storage" then
				part.Parent = ReplicatedStorage
			end
			r["fill." .. where .. "." .. probe[1]] = fill(part, probe[2], probe[3])
			part:Destroy()
		end
	end
	local probe = new("Folder", { Name = "PAProbe" })
	r.name50 = h.try(function()
		probe:SetAttribute(string.rep("n", 50), 1)
	end)
	r.name51 = h.try(function()
		probe:SetAttribute(string.rep("n", 51), 1)
	end)
	r.string50 = h.try(function()
		probe:SetAttribute("S50", string.rep("s", 50))
	end)
	r.string51 = h.try(function()
		probe:SetAttribute("S51", string.rep("s", 51))
	end)
	r.string51_read = h.try(function()
		return probe:GetAttribute("S51") and #probe:GetAttribute("S51")
	end)

	-- 70 small ones on a predicted part and an anchored one.
	new("Part", { Name = "PAFloor", Anchored = true, Size = Vector3.new(8, 1, 8), Position = at + Vector3.new(10, -3.5, 0) })
	local loose = new("Part", { Name = "PALoose", Size = Vector3.new(2, 2, 2), Position = at + Vector3.new(10, -2, 0) })
	local fixed = new("Part", { Name = "PAFixed", Anchored = true, Size = Vector3.new(2, 2, 2), Position = at + Vector3.new(-10, 0, 0) })
	for _, part in { loose, fixed } do
		for n = 1, 70 do
			local result = h.try(function()
				part:SetAttribute(name(n), n % 2 == 0)
			end)
			if result ~= "nil" and not r["set70." .. part.Name] then
				r["set70." .. part.Name] = n .. " " .. result
			end
		end
	end
	h.beats(60)
	for key, value in h.client("PredictedAttributes", "read", "first", loose, fixed) do
		r[key] = value
	end
	-- One of the first 64 goes, one more comes; one in and one past the
	-- 64 change.
	for _, part in { loose, fixed } do
		for _, change in { { 1, nil }, { 71, true }, { 60, false }, { 66, true } } do
			r["change." .. part.Name .. "." .. change[1]] = h.try(function()
				part:SetAttribute(name(change[1]), change[2])
			end)
		end
	end
	h.beats(60)
	for key, value in h.client("PredictedAttributes", "read", "second", loose, fixed) do
		r[key] = value
	end
	-- A client-only simulation write on predicted parts: within the 64 on
	-- the root, past them on the loose part.
	for key, value in h.client("PredictedAttributes", "write", loose, root) do
		r[key] = value
	end
	r.server_sees_client_root = h.try(function()
		return root:GetAttribute("PAClient")
	end)
	r.server_sees_client_loose = h.try(function()
		return loose:GetAttribute("PAClient")
	end)
	-- Attributes the place itself came with past the limits (Studio lets
	-- them be set while editing): which it kept, here and on the client.
	local names = { "PA64", "PA65", "PACount", "PAPayload", "PALong" }
	for _, name in names do
		local authored = ReplicatedStorage:FindFirstChild(name)
		r["authored." .. name .. ".server"] = authored and kept(authored) or "missing"
	end
	for key, value in h.client("PredictedAttributes", "authored", names) do
		r[key] = value
	end
	-- What SetAttribute does on them: a value changed, one more added.
	for _, name in { "PACount", "PAPayload" } do
		local authored = ReplicatedStorage:FindFirstChild(name)
		local before = authored:GetAttribute("A70")
		r["authored." .. name .. ".set_existing"] = h.try(function()
			authored:SetAttribute("A70", 2)
		end)
		authored:SetAttribute("A70", before)
		r["authored." .. name .. ".set_new"] = h.try(function()
			authored:SetAttribute("PANew", 1)
		end)
		authored:SetAttribute("PANew", nil)
	end
	for _, instance in made do
		instance:Destroy()
	end
	return r
end
