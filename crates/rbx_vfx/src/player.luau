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

-- Where copy `i` of `count` is on `path`, `k` from 0 to 1.
local function along(path, i, count, k)
	k = EASE[path.ease](k)
	local radius, turn = path.radius, k * path.turns * TAU
	local at
	if path.type == "orbit" then
		local a = (i - 1) / count * TAU + turn
		at = Vector3.new(math.cos(a), 0, math.sin(a)) * radius
	elseif path.type == "spiral" then
		-- An arm of a galaxy: the angle grows outwards, the inside turns faster.
		local out = math.sqrt(i / count)
		local a = (i % path.arms) * TAU / path.arms + out * 4.5 + turn * (1.6 - out)
		local lift = math.noise(i * 0.71, 3.3) * 0.12 * (1 - out)
		at = Vector3.new(math.cos(a) * out, lift, math.sin(a) * out) * radius
	else
		-- Even over a ball, so no two copies share a way: steps that never
		-- fall in line with each other.
		local y, a = 1 - 2 * ((i * 0.754878) % 1), i * 0.56984 * TAU
		local r = math.sqrt(1 - y * y)
		local way = Vector3.new(math.cos(a) * r, y, math.sin(a) * r)
		if path.type == "pull" then
			local swirl = CFrame.Angles(0, turn * k, 0)
			at = swirl:VectorToWorldSpace(way) * radius * (1 - k ^ 4)
		else
			local swirl = CFrame.Angles(0, turn, 0)
			at = swirl:VectorToWorldSpace(way) * radius * (1 - (1 - k) ^ 4)
		end
	end
	return CFrame.Angles(math.rad(path.tilt), 0, 0):VectorToWorldSpace(at)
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
	local pieces, frames, sizes, count = {}, {}, {}, layer.count or 1
	local wait = (layer.stagger or 0) / count / (layer.to - layer.from)
	for i = 1, count do
		pieces[i] = template(layer):Clone()
		sizes[i] = 1 - (layer.vary or 0) * ((i * 0.618034) % 1)
	end
	return {
		start = function() end,
		set = function(k)
			for i, part in pieces do
				-- A late copy still ends with the layer.
				local late = wait * (i - 1)
				local own = math.clamp((k - late) / math.max(1 - late, 0.01), 0, 1)
				if layer.size then
					part.Size = read(layer.size, own) * sizes[i]
				end
				if layer.transparency then
					part.Transparency = read(layer.transparency, own)
				end
				if layer.color then
					part.Color = read(layer.color, own)
				end
				frames[i] = scene.origin * pose(layer, i, count, own)
				part.Parent = k >= late and scene.folder or nil
			end
			workspace:BulkMoveTo(pieces, frames, Enum.BulkMoveMode.FireCFrameChanged)
		end,
		stop = function()
			for _, part in pieces do
				part.Parent = nil
			end
		end,
		destroy = function()
			for _, part in pieces do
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

function kinds.beam(layer, scene)
	local beam = template(layer):Clone()
	beam.Attachment0, beam.Attachment1 = attachment(scene), attachment(scene)
	beam.Parent = scene.anchor
	return {
		start = function() beam.Enabled = true end,
		set = function(k)
			beam.Attachment0.Position = read(layer.from_ or ZERO, k)
			beam.Attachment1.Position = read(layer.to_ or ZERO, k)
			if layer.width then
				beam.Width0 = read(layer.width, k)
				beam.Width1 = beam.Width0
			end
			if layer.transparency then
				beam.Transparency = NumberSequence.new(read(layer.transparency, k))
			end
		end,
		stop = function() beam.Enabled = false end,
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
		set = function(k)
			at.CFrame = pose(layer, 1, 1, k)
			if layer.brightness then
				light.Brightness = read(layer.brightness, k)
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

function kinds.camera(layer, scene)
	if not CLIENT then
		return nil
	end
	local camera = workspace.CurrentCamera
	local calm = GuiService.ReducedMotionEnabled
	return {
		start = function()
			keep(camera, "FieldOfView")
			if layer.from_ then
				keep(camera, "CameraType")
				camera.CameraType = Enum.CameraType.Scriptable
			end
		end,
		set = function(k, t)
			local frame = camera.CFrame
			if layer.from_ then
				local eye = scene.origin * read(layer.from_, k)
				frame = CFrame.lookAt(eye, scene.origin * read(layer.look_at, k))
			end
			if layer.fov then
				camera.FieldOfView = read(layer.fov, k)
			end
			if layer.roll then
				frame *= CFrame.Angles(0, 0, math.rad(read(layer.roll, k)))
			end
			if layer.shake and not calm then
				local most = math.rad(read(layer.shake, k)) * 2
				frame *= CFrame.Angles(math.noise(t * 14, 1.5) * most, math.noise(t * 14, 9.5) * most, math.noise(t * 14, 4.5) * most)
			end
			camera.CFrame = frame
		end,
		stop = function()
			giveBack(camera, "FieldOfView")
			if layer.from_ then
				giveBack(camera, "CameraType")
			end
		end,
	}
end

local EFFECTS = { grade = "ColorCorrectionEffect", bloom = "BloomEffect" }

function kinds.lighting(layer, scene)
	local made, own = {}, {}
	return {
		start = function()
			for property in layer.lighting or {} do
				own[property] = keep(Lighting, property)
			end
			for group, class in EFFECTS do
				if layer[group] then
					made[group] = Instance.new(class)
					made[group].Parent = Lighting
				end
			end
		end,
		set = function(k)
			for property, track in layer.lighting or {} do
				Lighting[property] = read(track, k, own[property])
			end
			for group, effect in made do
				for property, track in layer[group] do
					effect[property] = read(track, k, 0)
				end
			end
		end,
		stop = function()
			for property in layer.lighting or {} do
				giveBack(Lighting, property)
			end
			for _, effect in made do
				effect:Destroy()
			end
			table.clear(made)
		end,
	}
end

local Scene = {}
Scene.__index = Scene

-- The effect made and stopped at second 0. `seek` puts every layer where it
-- belongs at a moment; `play` does that from the clock.
function Effect.build(at, parent)
	local folder = Instance.new("Folder")
	folder.Name = script.Parent.Name
	local anchor = Instance.new("Part")
	anchor.Name, anchor.Transparency, anchor.Size = "Anchor", 1, Vector3.one
	anchor.Anchored, anchor.CanCollide, anchor.CanQuery, anchor.CanTouch = true, false, false, false
	anchor.CFrame = at or CFrame.identity
	anchor.Parent = folder
	local scene = setmetatable({ origin = anchor.CFrame, folder = folder, anchor = anchor, layers = {}, at = -1 }, Scene)
	folder.Parent = parent or workspace
	for _, layer in DATA.layers do
		local run = kinds[layer.kind](layer, scene)
		if run then
			table.insert(scene.layers, { from = layer.from, to = layer.to, run = run, live = false, over = false })
		end
	end
	return scene
end

local function finish(layer, t)
	layer.run.set(1, t)
	layer.run.stop()
	layer.live, layer.over = false, true
end

function Scene:seek(t)
	if t < self.at then
		self:rewind(true)
	end
	-- Those that end first: what one gives back, the next may be taking.
	for _, layer in self.layers do
		if layer.live and t >= layer.to then
			finish(layer, t)
		end
	end
	for _, layer in self.layers do
		if not layer.over and t >= layer.from then
			if not layer.live then
				layer.live = true
				layer.run.start()
			end
			if t >= layer.to then
				finish(layer, t)
			else
				layer.run.set((t - layer.from) / (layer.to - layer.from), t)
			end
		end
	end
	self.at = t
end

-- Back to second 0. A loop leaves what is in the air to finish by itself.
function Scene:rewind(clear)
	for _, layer in self.layers do
		if layer.live then
			layer.run.stop()
		end
		if clear and layer.run.clear then
			layer.run.clear()
		end
		layer.live, layer.over = false, false
	end
	self.at = -1
end

function Scene:Destroy()
	if self.link then
		self.link()
		self.link = nil
	end
	self:rewind(false)
	for _, layer in self.layers do
		if layer.run.destroy then
			layer.run.destroy()
		end
	end
	self.layers = {}
	self.folder:Destroy()
end

local plays = 0

-- Plays it at `at`. A looped one runs until the scene it answers is
-- destroyed: `local fire = Fire.play(at)`, later `fire:Destroy()`.
function Effect.play(at, parent)
	local scene = Effect.build(at, parent)
	local started, laps = os.clock(), 0
	local function step()
		local t = os.clock() - started
		if DATA.looped then
			local lap = math.floor(t / DATA.length)
			if lap ~= laps then
				laps = lap
				scene:seek(DATA.length)
				scene:rewind(false)
			end
			scene:seek(t % DATA.length)
		elseif t >= DATA.total then
			scene:Destroy()
		else
			scene:seek(t)
		end
	end
	if CLIENT then
		plays += 1
		local name = `{script:GetFullName()} {plays}`
		-- After the player's camera has moved, so a shake adds to it.
		RunService:BindToRenderStep(name, Enum.RenderPriority.Camera.Value + 1, step)
		scene.link = function() RunService:UnbindFromRenderStep(name) end
	else
		local link = RunService.Heartbeat:Connect(step)
		scene.link = function() link:Disconnect() end
	end
	step()
	return scene
end

return Effect
