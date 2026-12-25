local GuiService = game:GetService("GuiService")
local Lighting = game:GetService("Lighting")
local RunService = game:GetService("RunService")
local CLIENT = RunService:IsClient()

local Effect = { Length = DATA.length, Total = DATA.total, Looped = DATA.looped }

local TAU = math.pi * 2
local EASE = {
	linear = function(k) return k end,
	["in"] = function(k) return k ^ 3 end,
	out = function(k) return 1 - (1 - k) ^ 3 end,
	inout = function(k) return k * k * (3 - 2 * k) end,
	step = function() return 0 end,
}

-- A key's value may be false: whatever the place had, `own`.
local function read(track, k, own)
	local last = track[#track]
	if #track == 1 or k >= last[1] then
		return last[2] == false and own or last[2]
	end
	local before = track[1]
	for i = 2, #track do
		local after = track[i]
		if k < after[1] then
			local a = before[2] == false and own or before[2]
			local b = after[2] == false and own or after[2]
			if k <= before[1] then
				return a
			end
			local part = EASE[after[3]]((k - before[1]) / (after[1] - before[1]))
			return type(a) == "number" and a + (b - a) * part or a:Lerp(b, part)
		end
		before = after
	end
	return last[2]
end

local function leaning(path, k)
	local tilt = read(path.tilt, k)
	return CFrame.fromOrientation(math.rad(tilt.X), math.rad(tilt.Y), math.rad(tilt.Z))
end

-- Where copy `i` of `count` is on `path`, `k` from 0 to 1.
local function along(path, i, count, k)
	local radius, lean = read(path.radius, k), leaning(path, k)
	k = EASE[path.ease](k)
	local turn = k * path.turns * TAU
	local at
	if path.type == "orbit" then
		-- An open arc has a copy on both its ends, a whole circle doesn't.
		local gaps = path.arc >= 360 and count or math.max(count - 1, 1)
		local a = (i - 1) / gaps * math.rad(path.arc) + turn
		at = Vector3.new(math.cos(a), 0, math.sin(a)) * radius
	elseif path.type == "spiral" then
		-- An arm of a galaxy: the angle grows outwards, the inside turns faster,
		-- but in a loop, where the end has to meet the start.
		-- `loose` copies stray from it, never twice the same way.
		local out = math.sqrt(i / count) * (1 + path.loose * ((i * 0.56984) % 1 - 0.5))
		local a = (i % path.arms) * TAU / path.arms + out * 4.5 + turn * (DATA.looped and 1 or 1.6 - out)
		a += path.loose * ((i * 0.754878) % 1 - 0.5) * TAU / path.arms
		local lift = math.noise(i * 0.71, 3.3) * 0.12 * (1 - out)
		at = Vector3.new(math.cos(a) * out, lift, math.sin(a) * out) * radius
	elseif path.type == "scatter" then
		local out, a = math.sqrt((i * 0.754878) % 1), i * 0.56984 * TAU + turn
		local lift = (i * 0.381966) % 1 * path.height
		at = Vector3.new(math.cos(a) * out * radius, lift, math.sin(a) * out * radius)
	else
		-- Even over a ball, so no two copies share a way: steps that never
		-- fall in line with each other.
		local y, a = 1 - 2 * ((i * 0.754878) % 1), i * 0.56984 * TAU
		local r = math.sqrt(1 - y * y)
		local way = Vector3.new(math.cos(a) * r, y, math.sin(a) * r)
		if path.type == "pull" then
			local swirl = CFrame.Angles(0, turn * k, 0)
			at = swirl:VectorToWorldSpace(way) * radius * (1 - k ^ 4)
		elseif path.type == "sphere" then
			at = CFrame.Angles(0, turn, 0):VectorToWorldSpace(way) * radius
		else
			local swirl = CFrame.Angles(0, turn, 0)
			at = swirl:VectorToWorldSpace(way) * radius * (1 - (1 - k) ^ 4)
		end
	end
	return lean:VectorToWorldSpace(at)
end

local ZERO = { { 0, Vector3.zero, "linear" } }

local function placed(layer, i, count, k)
	local at = read(layer.position or ZERO, k)
	if layer.path then
		at += along(layer.path, i, count, k)
	end
	return at
end

local function pose(layer, i, count, k)
	local at = placed(layer, i, count, k)
	local turn = read(layer.turn or ZERO, k)
	local spin = CFrame.fromOrientation(math.rad(turn.X), math.rad(turn.Y), math.rad(turn.Z))
	if layer.tumble then
		-- Every copy lies its own way and turns on its own axis.
		local a, b = i * 2.399963, i * 1.324718
		local axis = Vector3.new(math.cos(a), math.sin(b), math.sin(a) + 0.01).Unit
		spin *= CFrame.fromOrientation(a, b, a + b) * CFrame.fromAxisAngle(axis, k * layer.tumble * TAU)
	end
	if layer.along and layer.path then
		-- The curve's own way at this copy, whichever way it is moving.
		local way = along(layer.path, i + 0.01, count, k) - along(layer.path, i, count, k)
		if way.Magnitude > 1e-5 then
			return CFrame.lookAt(at, at + way * 100, leaning(layer.path, k).UpVector) * spin
		end
	end
	if layer.aim and layer.path then
		local ahead = placed(layer, i, count, math.min(k + 0.01, 1))
		if k + 0.01 > 1 then
			at, ahead = placed(layer, i, count, k - 0.01), at
		end
		if (ahead - at).Magnitude > 1e-4 then
			return CFrame.lookAt(at, ahead) * spin
		end
	end
	return CFrame.new(at) * spin
end

-- `frame` as a flat mirror `height` studs over the effect's origin shows it.
local function mirrored(frame, height)
	local x, y, z, xx, yx, zx, xy, yy, zy, xz, yz, zz = frame:GetComponents()
	return CFrame.new(x, 2 * height - y, z, xx, -yx, zx, -xy, yy, -zy, xz, -yz, zz)
end

-- Uneven, the same at the same moment every time it plays.
local function flicker(amount, t, seed)
	return 1 - (amount or 0) * (0.5 + math.clamp(math.noise(t * 11, seed or 0.5), -0.5, 0.5))
end

