-- RbxCharacterSounds: the sounds characters make as they move, made on
-- each client for every character it sees.
--
-- Our own implementation, written from what the real client was measured
-- doing (conformance test CharacterSounds): nine Sounds on the root part,
-- one-shots on entering a state, loops while a state lasts, and the
-- falling, landing and splash volumes following the speed. A game that
-- ships its own RbxCharacterSounds in StarterPlayerScripts replaces this.

local Players = game:GetService("Players")
local RunService = game:GetService("RunService")

-- name = { file, looped, playback speed }
local SOUNDS = {
	Climbing = { "rbxasset://sounds/action_footsteps_plastic.mp3", true, 1 },
	Died = { "rbxasset://sounds/uuhhh.mp3", false, 1 },
	FreeFalling = { "rbxasset://sounds/action_falling.ogg", true, 1 },
	GettingUp = { "rbxasset://sounds/action_get_up.mp3", false, 1 },
	Jumping = { "rbxasset://sounds/action_jump.mp3", false, 1 },
	Landing = { "rbxasset://sounds/action_jump_land.mp3", false, 1 },
	Running = { "rbxasset://sounds/action_footsteps_plastic.mp3", true, 1.85 },
	Splash = { "rbxasset://sounds/impact_water.mp3", false, 1 },
	Swimming = { "rbxasset://sounds/action_swim.mp3", true, 1.6 },
}
local VOLUME = 0.65

-- Speeds (studs a second) from the measurements: the falling loop is
-- silent until FALL_QUIET and rises FALL_RISE a stud a second past it; a
-- landing faster than FALL_QUIET plays at (speed - LAND_FROM) / LAND_SPAN;
-- a splash plays at SPLASH_BASE + SPLASH_RISE a stud a second.
local FALL_QUIET, FALL_RISE = 75, 0.0046
local LAND_FROM, LAND_SPAN = 50, 50
local SPLASH_BASE, SPLASH_RISE = -0.0088, 0.002864

local State = Enum.HumanoidStateType
local WALKING = { [State.Running] = true, [State.RunningNoPhysics] = true }

local function clamp01(x)
	return math.clamp(x, 0, 1)
end

local function setPlaying(sound, on)
	if on and not sound.IsPlaying then
		sound:Play()
	elseif not on and sound.IsPlaying then
		sound:Stop()
	end
end

local function attach(character)
	local humanoid = character:WaitForChild("Humanoid", 10)
	local root = character:WaitForChild("HumanoidRootPart", 10)
	if not humanoid or not root then
		return
	end
	local sounds = {}
	for name, def in SOUNDS do
		local sound = Instance.new("Sound")
		sound.Name = name
		sound.SoundId = def[1]
		sound.Looped = def[2]
		sound.PlaybackSpeed = def[3]
		sound.Volume = VOLUME
		sound.RollOffMinDistance = 5
		sound.RollOffMaxDistance = 150
		sound.RollOffMode = Enum.RollOffMode.Inverse
		sound.Parent = root
		sounds[name] = sound
	end

	local last = humanoid:GetState()
	local fallSpeed = 0
	local conn
	conn = RunService.Heartbeat:Connect(function()
		if not character.Parent or not root.Parent or not humanoid.Parent then
			conn:Disconnect()
			return
		end
		local state = humanoid:GetState()
		local velocity = root.AssemblyLinearVelocity
		if state ~= last then
			if state == State.Jumping then
				sounds.Jumping:Play()
			elseif state == State.GettingUp then
				sounds.GettingUp:Play()
			elseif state == State.Dead then
				sounds.Died:Play()
			elseif state == State.Swimming and last == State.Freefall then
				sounds.Splash.Volume = clamp01(SPLASH_BASE + SPLASH_RISE * fallSpeed)
				sounds.Splash:Play()
			elseif last == State.Freefall and fallSpeed > FALL_QUIET then
				sounds.Landing.Volume = clamp01((fallSpeed - LAND_FROM) / LAND_SPAN)
				sounds.Landing:Play()
			end
			last = state
		end
		if state == State.Freefall then
			fallSpeed = velocity.Magnitude
			sounds.FreeFalling.Volume = clamp01((fallSpeed - FALL_QUIET) * FALL_RISE)
		end
		setPlaying(sounds.FreeFalling, state == State.Freefall)
		setPlaying(sounds.Running, WALKING[state] == true and humanoid.MoveDirection.Magnitude > 0)
		setPlaying(sounds.Climbing, state == State.Climbing and math.abs(velocity.Y) > 0.1)
		setPlaying(sounds.Swimming, state == State.Swimming)
	end)
end

local function watch(player)
	player.CharacterAdded:Connect(attach)
	if player.Character then
		task.spawn(attach, player.Character)
	end
end

Players.PlayerAdded:Connect(watch)
for _, player in Players:GetPlayers() do
	watch(player)
end
