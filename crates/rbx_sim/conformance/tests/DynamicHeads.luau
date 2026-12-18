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
-- client's. Last, what the client's Animator blends the rig's face to
-- when the server layers the two (the server itself poses none): each
-- alone, one above the other at half and full weight both ways round, and
-- at equal priority with equal weights, unequal ones, and weights that
-- don't reach 1; then what the face holds once they all stopped, what a
-- client's write there becomes, and what the next track finds. Needs a
-- player.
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

	-- Layered on a client: each case plays its tracks afresh, priority and
	-- weight set before the client hears of them.
	local CORE, ACTION = Enum.AnimationPriority.Core, Enum.AnimationPriority.Action
	local function layered(key, ...)
		local tracks = {}
		for _, layer in { ... } do
			local track = load(layer[1], layer[2])
			track.Looped = true
			track:Play(0, layer[3])
			table.insert(tracks, track)
		end
		h.beats(30)
		result["client_" .. key] = h.client("DynamicHeads", model, true).rig_face
		for _, track in tracks do
			track:Stop(0)
			track:Destroy()
		end
		h.beats(15)
	end
	layered("smile", { SMILE, CORE, 1 })
	layered("mood", { MOOD, CORE, 1 })
	layered("mood_half_over_smile", { SMILE, CORE, 1 }, { MOOD, ACTION, 0.5 })
	layered("mood_over_smile", { SMILE, CORE, 1 }, { MOOD, ACTION, 1 })
	layered("smile_half_over_mood", { MOOD, CORE, 1 }, { SMILE, ACTION, 0.5 })
	layered("smile_over_mood", { MOOD, CORE, 1 }, { SMILE, ACTION, 1 })
	layered("equal", { SMILE, ACTION, 1 }, { MOOD, ACTION, 1 })
	layered("equal_smile_heavier", { SMILE, ACTION, 1 }, { MOOD, ACTION, 0.25 })
	layered("equal_under_one", { SMILE, ACTION, 0.5 }, { MOOD, ACTION, 0.25 })
	layered("after", { SMILE, CORE, 0.5 })
	-- Nothing plays any more: what the face holds, what becomes of a
	-- write the client makes there, and what the next track finds.
	result.client_stopped = h.client("DynamicHeads", model, true).rig_face
	result.client_stopped_write = h.client("DynamicHeads", model, "write").rig_face
	layered("again", { SMILE, CORE, 1 })

	model:Destroy()
	pcall(function()
		player:LoadCharacter()
	end)
	h.beats(30)
	return result
end
