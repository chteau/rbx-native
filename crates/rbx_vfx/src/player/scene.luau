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
