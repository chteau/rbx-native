-- Dynamic heads: what an Animator's face channels do to a head's
-- FaceControls, next to what scripts write there. An R15 rig of plain parts
-- with a FaceControls under its Head plays the Animate script's default
-- mood (rbxassetid 14366558676, one key: a smile) and the free Lin head's
-- mood (113082440699408, one key on some of the same channels): what the
-- properties read while they play, under a script's writes, at half
-- weight, stopped, layered by priority and at equal priority, and whether
-- `Changed` fires. Then the
-- player's own character from a description wearing the Silly Fun head
-- and mood: what plays its mood, what its face does, what a client sees
-- of the server's writes and plays, and what the server sees of the
-- client's. Needs a player.
local SMILE = "rbxassetid://14366558676"
local MOOD = "rbxassetid://113082440699408"
local HEAD_ASSET = 15938951781
local MOOD_ASSET = 15938951885

return function(h, origin)
	local result = {}
	local model, humanoid, root = h.character(origin, "R15", { WalkSpeed = 0 })
	root.Anchored = true
	local animator = Instance.new("Animator")
	animator.Parent = humanoid
	local face = Instance.new("FaceControls")
	face.Parent = model.Head
	h.beats(5)

	local shared = require(game:GetService("ReplicatedStorage").ConformanceClient.Shared)
	local channels = shared.faceChannels
	local function load(id, priority)
		local animation = Instance.new("Animation")
		animation.AnimationId = id
		local track = animator:LoadAnimation(animation)
		if priority then
			track.Priority = priority
		end
		return track
	end
	local function describe(track)
		local deadline = os.clock() + 10
		while track.Length == 0 and os.clock() < deadline do
			h.beat()
		end
		return string.format("%s %s %.3f", track.Priority.Name, tostring(track.Looped), track.Length)
	end

	result.rest = channels(face)
	face.JawDrop = 0.6
	result.write = channels(face)

	local smile = load(SMILE)
	result.smile = describe(smile)
	local changed = 0
	local connection = face.Changed:Connect(function()
		changed += 1
	end)
	smile:Play(0)
	h.beats(10)
	result.smile_on = channels(face)
	result.smile_changed = changed
	result.smile_playing = tostring(smile.IsPlaying)
	connection:Disconnect()
	-- A mood is one key and doesn't loop: looped, it holds.
	smile.Looped = true
	smile:Play(0)
	h.beats(3)
	result.smile_looped_on = channels(face)
	face.LeftLipCornerPuller = 0.3
	result.smile_write_now = channels(face)
	h.beats(3)
	result.smile_write_later = channels(face)
	smile:AdjustWeight(0.5, 0)
	h.beats(3)
	result.smile_half = channels(face)

	-- The client looks at this rig while the smile plays at half weight.
	local player = h.player()
	local description = Instance.new("HumanoidDescription")
	description.Head = HEAD_ASSET
	description.MoodAnimation = MOOD_ASSET
	local loaded = h.try(function()
		player:LoadCharacterWithHumanoidDescription(description)
	end)
	result.char_load = loaded
	local character = player.Character
	h.beats(90)
	for key, value in h.client("DynamicHeads", model) do
		result["client_" .. key] = value
	end
	local charFace = character and character:FindFirstChild("Head")
		and character.Head:FindFirstChildOfClass("FaceControls")
	local seen = {}
	if charFace then
		for _ = 1, 30 do
			seen[channels(charFace)] = true
			h.beat()
		end
	end
	local count = 0
	for _ in seen do
		count += 1
	end
	result.server_sees_char_faces = count

	smile:Stop(0)
	h.beats(3)
	result.smile_stopped = channels(face)

	-- Lin's mood (one key, as every mood is) alone, then over the smile.
	face.JawDrop = 0
	face.LeftLipCornerPuller = 0
	local mood = load(MOOD)
	result.mood = describe(mood)
	mood.Looped = true
	mood:Play(0)
	h.beats(3)
	result.mood_on = channels(face)
	-- Layered: the smile under the mood, the mood at half weight above it.
	mood.Priority = Enum.AnimationPriority.Action
	mood:AdjustWeight(0.5, 0)
	smile = load(SMILE, Enum.AnimationPriority.Core)
	smile.Looped = true
	smile:Play(0)
	h.beats(3)
	result.layered_half = channels(face)
	mood:AdjustWeight(1, 0)
	h.beats(3)
	result.layered_full = channels(face)
	-- Equal priority: the two blend by weight.
	smile.Priority = Enum.AnimationPriority.Action
	h.beats(3)
	result.equal = channels(face)
	mood:Stop(0)
	smile:Stop(0)
	h.beats(3)
	result.all_stopped = channels(face)

	model:Destroy()
	pcall(function()
		player:LoadCharacter()
	end)
	h.beats(30)
	return result
end
