-- Emotes on the client: GuiService's emotes menu flag against the
-- EmotesMenu switch, and the local character playing an emote of its
-- description (Humanoid:PlayEmote) until a jump stops it.
local Players = game:GetService("Players")
local StarterGui = game:GetService("StarterGui")
local GuiService = game:GetService("GuiService")

local HELLO = 3576686446

return function(ch)
	local function try(f)
		local ok, got = pcall(f)
		return if ok then "ok:" .. tostring(got) else (tostring(got):gsub("^.-:%d+: ", ""))
	end
	local function open()
		return tostring(GuiService:GetEmotesMenuOpen())
	end
	local r = {}
	r.open_default = open()
	GuiService:SetEmotesMenuOpen(true)
	ch.beat()
	r.open_set = open()
	StarterGui:SetCoreGuiEnabled(Enum.CoreGuiType.EmotesMenu, false)
	ch.beat()
	r.open_after_disable = open()
	GuiService:SetEmotesMenuOpen(true)
	ch.beat()
	r.open_while_disabled = open()
	StarterGui:SetCoreGuiEnabled(Enum.CoreGuiType.EmotesMenu, true)
	ch.beat()
	r.open_after_enable = open()
	GuiService:SetEmotesMenuOpen(false)
	ch.beat()
	r.open_closed = open()

	local character = Players.LocalPlayer.Character or Players.LocalPlayer.CharacterAdded:Wait()
	local humanoid = character:WaitForChild("Humanoid")
	local animator = humanoid:WaitForChild("Animator")
	-- A real character always has one; a bare rig may not.
	local description = humanoid:FindFirstChildOfClass("HumanoidDescription")
		or Instance.new("HumanoidDescription", humanoid)
	local emotes, equipped = description:GetEmotes(), description:GetEquippedEmotes()
	description:SetEmotes({ Hello = { HELLO } })
	description:SetEquippedEmotes({ "Hello" })
	ch.beats(2)

	r.play_bad = try(function()
		return humanoid:PlayEmote("Nope")
	end)
	r.by_id = try(function()
		return humanoid:PlayEmoteAndGetAnimTrackById(HELLO)
	end)
	local played
	local connection = animator.AnimationPlayed:Connect(function(track)
		played = played or track
	end)
	r.play = try(function()
		return humanoid:PlayEmote("Hello")
	end)
	ch.beats(30)
	connection:Disconnect()
	r.played = tostring(played ~= nil)
	r.playing = tostring(played ~= nil and played.IsPlaying)
	r.looped = tostring(played ~= nil and played.Looped)
	humanoid.Jump = true
	ch.beats(30)
	r.after_jump = tostring(played ~= nil and played.IsPlaying)

	description:SetEmotes(emotes)
	description:SetEquippedEmotes(equipped)
	return r
end
