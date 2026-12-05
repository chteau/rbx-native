-- CharacterSounds on the client: every Sound in the local character, then
-- which of them start and stop playing (with the volume and speed they
-- play at) while the character is driven through each state. The stock
-- controls are off, so the character does only what the test asks.
-- A step gives `<step>.<sound>.on` (the frame it first starts, counted
-- from the step's start), `.vol` and `.pitch` then, and `.off` and
-- `.vol_off` when it next stops. "watch" then "read" give a death the
-- server causes in between, with `.dist` and `.dist_off`: how far the
-- listener (the camera) is from the sound when it starts and stops, and
-- `.side`: how far to the listener's right it starts, -1 to 1.
local Players = game:GetService("Players")
local RunService = game:GetService("RunService")

local function r(n, places)
	local scale = 10 ^ (places or 2)
	return math.floor(n * scale + 0.5) / scale
end

local function sounds(character)
	local list = {}
	for _, d in character:GetDescendants() do
		if d:IsA("Sound") then
			table.insert(list, d)
		end
	end
	table.sort(list, function(a, b)
		return a.Name < b.Name
	end)
	return list
end

-- Watches `character`'s sounds every frame; the returned function stops
-- and gives the step's fields, named under `step`.
local function watcher(character, step, distances)
	local list = sounds(character)
	local function offset(s)
		local at = s.Parent:IsA("BasePart") and s.Parent.Position or workspace.CurrentCamera.Focus.Position
		return at - workspace.CurrentCamera.CFrame.Position
	end
	local function distance(s)
		return r(offset(s).Magnitude, 1)
	end
	local frame, seen, out = 0, {}, {}
	-- One still playing from the step before is left to finish first.
	for _, s in list do
		seen[s] = s.IsPlaying and "carried" or "idle"
	end
	local conn = RunService.Heartbeat:Connect(function()
		frame += 1
		for _, s in list do
			local key = step .. "." .. s.Name
			local state = seen[s]
			if state == "carried" and not s.IsPlaying then
				seen[s] = "idle"
			elseif state == "idle" and s.IsPlaying then
				out[key .. ".on"] = frame
				out[key .. ".vol"] = r(s.Volume, 3)
				out[key .. ".pitch"] = r(s.PlaybackSpeed)
				if distances then
					local o = offset(s)
					out[key .. ".dist"] = distance(s)
					out[key .. ".side"] = r(o.Unit:Dot(workspace.CurrentCamera.CFrame.RightVector))
				end
				seen[s] = "playing"
			elseif state == "playing" and not s.IsPlaying then
				out[key .. ".off"] = frame
				out[key .. ".vol_off"] = r(s.Volume, 3)
				if distances then
					out[key .. ".dist_off"] = distance(s)
				end
				seen[s] = "done"
			end
		end
	end)
	return function()
		conn:Disconnect()
		return out
	end
end

local pending

return function(ch, step, origin, truss, water)
	local character = Players.LocalPlayer.Character
	local humanoid = character:FindFirstChildOfClass("Humanoid")
	local root = character:WaitForChild("HumanoidRootPart")
	if step == "watch" then
		pending = watcher(character, "died", true)
		return {}
	elseif step == "read" then
		return pending and pending() or {}
	end

	local out = {}
	local inventory = {}
	for _, s in sounds(character) do
		table.insert(
			inventory,
			string.format(
				"%s@%s=%s v%s p%s loop=%s roll=%s,%s,%s playing=%s",
				s.Name,
				s.Parent.Name,
				s.SoundId,
				r(s.Volume),
				r(s.PlaybackSpeed),
				tostring(s.Looped),
				r(s.RollOffMinDistance),
				r(s.RollOffMaxDistance),
				s.RollOffMode.Name,
				tostring(s.IsPlaying)
			)
		)
	end
	out.inventory = table.concat(inventory, " | ")
	-- How far the listener (the camera) is from the sounds at rest: the
	-- roll-off turns that into the level heard.
	local camera = workspace.CurrentCamera
	out.listener_distance = r((camera.CFrame.Position - root.Position).Magnitude, 1)
	local script = Players.LocalPlayer:WaitForChild("PlayerScripts"):FindFirstChild("RbxCharacterSounds")
	out.sounds_script = script and script.ClassName or "none"

	local controls = require(Players.LocalPlayer.PlayerScripts:WaitForChild("PlayerModule")):GetControls()
	controls:Disable()
	local function place(at, settle)
		root.AssemblyLinearVelocity = Vector3.zero
		root.CFrame = CFrame.new(at)
		ch.beats(settle or 60)
	end
	local function run(name, body)
		local stop = watcher(character, name)
		body()
		for k, v in stop() do
			out[k] = v
		end
	end
	local function rest()
		place(origin + Vector3.new(0, 4, 0))
	end

	place(origin + Vector3.new(0, 4, 10))
	run("walk", function()
		humanoid:Move(Vector3.new(0, 0, -1))
		ch.beats(60)
		humanoid:Move(Vector3.zero)
		ch.beats(30)
	end)
	place(origin + Vector3.new(0, 4, 10))
	run("walk32", function()
		humanoid.WalkSpeed = 32
		humanoid:Move(Vector3.new(0, 0, -1))
		ch.beats(40)
		humanoid:Move(Vector3.zero)
		ch.beats(30)
		humanoid.WalkSpeed = 16
	end)
	rest()
	run("jump", function()
		humanoid.Jump = true
		ch.beats(90)
	end)
	-- Dropped from a height (the feet that far above the floor): the
	-- falling loop's volume and the landing's follow the speed.
	for _, height in { 12, 14, 16, 20, 24, 48, 80 } do
		rest()
		run("drop" .. height, function()
			place(origin + Vector3.new(0, 3 + height, 0), 0)
			ch.beats(math.floor(height / 2) + 60)
		end)
	end
	place(truss + Vector3.new(0, -16, 2.5))
	run("climb", function()
		humanoid:Move(Vector3.new(0, 0, -1))
		ch.beats(90)
		humanoid:Move(Vector3.zero)
		ch.beats(30)
	end)
	-- Into the water from above its surface; the splash follows the speed.
	for _, height in { 4, 12, 24, 48 } do
		rest()
		run("splash" .. height, function()
			place(water + Vector3.new(0, 6 + 3 + height, 0), 0)
			ch.beats(math.floor(height / 2) + 90)
		end)
	end
	run("swim", function()
		humanoid:Move(Vector3.new(1, 0, 0))
		ch.beats(60)
		humanoid:Move(Vector3.zero)
		ch.beats(30)
	end)
	rest()
	run("getting_up", function()
		humanoid:ChangeState(Enum.HumanoidStateType.FallingDown)
		ch.beats(10)
		humanoid:ChangeState(Enum.HumanoidStateType.GettingUp)
		ch.beats(60)
	end)
	rest()
	controls:Enable()
	return out
end
