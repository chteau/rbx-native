-- What the place had before any effect touched it, kept once however many
-- run at the same time (`shared` is every script's), and given back by the
-- last to finish. Two overlapping blasts would otherwise save each other's dark.
shared.effectOriginals = shared.effectOriginals or {}
local originals = shared.effectOriginals

local function keep(instance, property)
	local held = originals[instance] or {}
	originals[instance] = held
	local entry = held[property]
	if not entry then
		entry = { value = instance[property], users = 0 }
		held[property] = entry
	end
	entry.users += 1
	return entry.value
end

local function giveBack(instance, property)
	local entry = originals[instance] and originals[instance][property]
	if entry then
		entry.users -= 1
		if entry.users <= 0 then
			instance[property] = entry.value
			originals[instance][property] = nil
		end
	end
end

local templates = script.Parent:WaitForChild("Templates")
local function template(layer)
	return templates:FindFirstChild(layer.template)
end
local kinds = {}

function kinds.particles(layer, scene)
	local pieces, count = {}, layer.count or 1
	for i = 1, count do
		local part = template(layer):Clone()
		part.CFrame = scene.origin * pose(layer, i, count, 0)
		part.Parent = scene.folder
		pieces[i] = part
	end
	return {
		start = function()
			for _, part in pieces do
				if layer.burst then
					part.Emitter:Emit(layer.burst)
				end
				part.Emitter.Enabled = layer.rate ~= nil
			end
		end,
		set = function(k)
			for i, part in pieces do
				part.CFrame = scene.origin * pose(layer, i, count, k)
				if layer.rate then
					part.Emitter.Rate = read(layer.rate, k)
				end
			end
		end,
		stop = function()
			for _, part in pieces do
				part.Emitter.Enabled = false
			end
		end,
		clear = function()
			for _, part in pieces do
				part.Emitter:Clear()
			end
		end,
	}
end

function kinds.part(layer, scene)
	local pieces, frames, sizes, thin, count = {}, {}, {}, {}, layer.count or 1
	local wait = (layer.stagger or 0) / count / (layer.to - layer.from)
	for i = 1, count do
		pieces[i] = template(layer):Clone()
		sizes[i] = 1 - (layer.vary or 0) * ((i * 0.618034) % 1)
		local off = count > 1 and (i - 1) / (count - 1) * 2 - 1 or 0
		local slim = 1 - (layer.taper or 0) * off * off
		thin[i] = Vector3.new(slim, slim, 1)
	end
	local palette, moved = layer.palette, table.clone(pieces)
	for i, part in pieces do
		if palette then
			part.Color = palette[math.floor((i * 0.618034) % 1 * #palette) + 1]
		end
		if layer.mirror then
			moved[count + i] = part:Clone()
		end
	end
	-- One `[when, value]` key never changes: written once is enough, and a
	-- write costs far more than the look at `there`.
	local there, still = {}, {
		size = layer.size and #layer.size == 1,
		transparency = layer.transparency and #layer.transparency == 1,
		color = layer.color and #layer.color == 1,
	}
	return {
		start = function() table.clear(there) end,
		set = function(k)
			for i, part in pieces do
				-- A late copy still ends with the layer.
				local late = wait * (i - 1)
				local own = math.clamp((k - late) / math.max(1 - late, 0.01), 0, 1)
				local frame = pose(layer, i, count, own)
				local twin = moved[count + i]
				frames[i] = scene.origin * frame
				if twin then
					frames[count + i] = scene.origin * mirrored(frame, layer.mirror)
				end
				if k < late then
					continue
				end
				local new = not there[i]
				if layer.size and (new or not still.size) then
					local size = read(layer.size, own) * sizes[i] * thin[i]
					part.Size = size
					if twin then
						twin.Size = size
					end
				end
				if layer.transparency and (new or not still.transparency) then
					local clear = read(layer.transparency, own)
					part.Transparency = clear
					if twin then
						twin.Transparency = clear
					end
				end
				if layer.color and (new or not still.color) then
					part.Color = read(layer.color, own)
				end
				if twin and (new or layer.color and not still.color) then
					twin.Color = part.Color:Lerp(Color3.new(), 0.5)
				end
				if new then
					there[i] = true
					part.Parent = scene.folder
					if twin then
						twin.Parent = scene.folder
					end
				end
			end
			workspace:BulkMoveTo(moved, frames, Enum.BulkMoveMode.FireCFrameChanged)
		end,
		stop = function()
			for _, part in moved do
				part.Parent = nil
			end
		end,
		destroy = function()
			for _, part in moved do
				part:Destroy()
			end
		end,
	}
end

local function attachment(scene)
	local at = Instance.new("Attachment")
	at.Parent = scene.anchor
	return at
end

-- One beam, or bolts of short ones that jump to a new way twenty times a
-- second.
function kinds.beam(layer, scene)
	local jag, bolts = layer.jag or 0, {}
	local links = jag > 0 and (layer.segments or 10) or 1
	for bolt = 1, layer.count or 1 do
		local ends, beams = { attachment(scene) }, {}
		for link = 1, links do
			ends[link + 1] = attachment(scene)
			local beam = template(layer):Clone()
			beam.Attachment0, beam.Attachment1 = ends[link], ends[link + 1]
			beam.Parent = scene.anchor
			beams[link] = beam
		end
		bolts[bolt] = { ends = ends, beams = beams }
	end
	local function each(act)
		for _, bolt in bolts do
			for link, beam in bolt.beams do
				act(beam, link)
			end
		end
	end
	return {
		start = function()
			each(function(beam) beam.Enabled = true end)
		end,
		set = function(k, t)
			local from, to = read(layer.from_ or ZERO, k), read(layer.to_ or ZERO, k)
			for n, bolt in bolts do
				local way = Random.new(n * 97 + math.floor(t * 20) * 13)
				local function off(by)
					return Vector3.new(way:NextNumber(-by, by), way:NextNumber(-by, by), way:NextNumber(-by, by))
				end
				-- The first goes where it is told, the others near it.
				local last = n == 1 and to or to + off(layer.spread or 0)
				for link, at in bolt.ends do
					local part = (link - 1) / links
					local loose = math.min(part, 1 - part) * 4
					at.Position = from:Lerp(last, part) + off(jag * math.min(loose, 1))
				end
			end
			local lit = flicker(layer.flicker, t)
			each(function(beam, link)
				if layer.width then
					local width = read(layer.width, k) * lit
					-- A bolt thins out towards where it goes.
					beam.Width0 = width * (1 - (link - 1) / links * (jag > 0 and 0.6 or 0))
					beam.Width1 = width * (1 - link / links * (jag > 0 and 0.6 or 0))
				end
				if layer.transparency then
					beam.Transparency = NumberSequence.new(read(layer.transparency, k))
				end
			end)
		end,
		stop = function()
			each(function(beam) beam.Enabled = false end)
		end,
	}
end

function kinds.trail(layer, scene)
	local pieces, count = {}, layer.count or 1
	local half = Vector3.new(0, (layer.width or 1) / 2, 0)
	for i = 1, count do
		local trail = template(layer):Clone()
		trail.Attachment0, trail.Attachment1 = attachment(scene), attachment(scene)
		trail.Parent = scene.anchor
		pieces[i] = trail
	end
	local function set(k)
		for i, trail in pieces do
			local at = placed(layer, i, count, k)
			trail.Attachment0.Position, trail.Attachment1.Position = at + half, at - half
		end
	end
	return {
		start = function()
			set(0)
			for _, trail in pieces do
				trail.Enabled = true
			end
		end,
		set = set,
		stop = function()
			for _, trail in pieces do
				trail.Enabled = false
			end
		end,
	}
end

function kinds.light(layer, scene)
	local at = attachment(scene)
	local light = template(layer):Clone()
	light.Parent = at
	return {
		start = function() light.Enabled = true end,
		set = function(k, t)
			at.CFrame = pose(layer, 1, 1, k)
			if layer.brightness then
				light.Brightness = read(layer.brightness, k) * flicker(layer.flicker, t)
			end
			if layer.range then
				light.Range = read(layer.range, k)
			end
			if layer.color then
				light.Color = read(layer.color, k)
			end
		end,
		stop = function() light.Enabled = false end,
	}
end

function kinds.sound(layer, scene)
	local at = attachment(scene)
	local sound = template(layer):Clone()
	sound.Parent = at
	return {
		start = function() sound:Play() end,
		set = function(k)
			at.Position = read(layer.position or ZERO, k)
			if layer.volume then
				sound.Volume = read(layer.volume, k)
			end
			if layer.speed then
				sound.PlaybackSpeed = read(layer.speed, k)
			end
		end,
		-- A shot rings out past its layer; only a loop has to be told.
		stop = function()
			if sound.Looped then
				sound:Stop()
			end
		end,
	}
end

