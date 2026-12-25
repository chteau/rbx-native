--!nonstrict
-- More members that answer in Edit in a way of their own: what isn't
-- enabled, what needs a script, a server or a player, and the small stores
-- (server attributes, haptic keys, registered animations) that live as long
-- as the session. Each answer is what Studio 0.752's command bar gave.
-- `common` is what `own.luau` shares.
local common = ...
local fail, need, instance, always, given, nothing =
	common.fail, common.need, common.instance, common.always, common.given, common.nothing

-- Errors with `message` whatever it is given.
local function refuses(message)
	return function()
		fail(message)
	end
end

-- The same, once its first argument is there.
local function refusesGiven(message)
	return given(refuses(message))
end

local function internal(name)
	return refuses(`The current thread cannot call '{name}' (lacking capability InternalTest)`)
end

-- What a connection to something that never happens in Edit looks like.
local never = Instance.new("BindableEvent")
local function idle(_, callback)
	need(callback, 1)
	return never.Event:Connect(nothing)
end

-- Per-instance lists nothing else needs to see, gone with the instance.
local function store()
	return setmetatable({}, { __mode = "k" })
end

local waves = store()
local function custom(self, message)
	if self.Type ~= Enum.HapticEffectType.Custom then
		fail(message)
	end
end

local listeners = store()

-- The clips registered this session, by the id they were given.
local clips = {}
local active = 0

local function register(_, sequence)
	instance(sequence, 1)
	-- The same clip registered twice is one id, as its contents name it.
	local text = common.host.contents(sequence)
	local id = clips[text]
	if not id then
		id = string.gsub(string.lower(game:GetService("HttpService"):GenerateGUID(false)), "-", "")
		clips[text] = id
		clips[id] = sequence:Clone()
	end
	return id
end

local function registerActive(_, sequence)
	instance(sequence, 1)
	local id = `active://{active}`
	active += 1
	clips[id] = sequence:Clone()
	return id
end

local function fetch(key)
	return given(function(self, id)
		local clip = clips[id]
		if clip then
			return clip:Clone()
		end
		if type(id) == "string" and not string.find(id, "://", 1, true) and not string.match(id, "^%d+$") then
			fail("Invalid animation id '<error: unknown AssetId protocol>': ")
		end
		return common.host.run(self, self.ClassName, key)(self, id)
	end)
end

local attributes = {}
local function noAttribute(name)
	return `Server attribute '{name}' not found`
end

local callbacks = {}
local function registers(kind)
	return function(_, name, _, callback)
		need(name, 1)
		if callbacks[kind .. name] then
			fail(`Already have callback with named {name}`)
		end
		callbacks[kind .. name] = callback or true
	end
end
local function deregisters(kind)
	return function(_, name)
		need(name, 1)
		if not callbacks[kind .. name] then
			fail(`No callback with name {name}`)
		end
		callbacks[kind .. name] = nil
	end
end

local ofActor = "Calling BindToMessage on an Actor is only allowed in scripts that are a descendent of that Actor"

local function inChat(key)
	return function(self)
		if not self:FindFirstAncestorOfClass("TextChatService") then
			fail(`{key} error: TextChannel not a descendant of TextChatService`)
		end
	end
end

return {
	Actor = {
		BindToMessage = refusesGiven(ofActor),
		BindToMessageParallel = refusesGiven(ofActor),
		SendMessage = given(function(self)
			if not self:IsDescendantOf(game) then
				fail("Actor:SendMessage may only be called on Actors attached to the DataModel.")
			end
		end),
	},
	HapticEffect = {
		GetWaveformKeys = function(self)
			custom(self, "HapticEffect.Type is not Custom")
			return table.clone(waves[self] or {})
		end,
		SetWaveformKeys = given(function(self, keys)
			custom(self, "Cannot modify non-custom haptic effect!")
			waves[self] = table.clone(keys)
		end),
	},
	AudioDeviceInput = {
		GetUserIdAccessList = function(self)
			return table.clone(listeners[self] or {})
		end,
		SetUserIdAccessList = given(function(self, ids)
			listeners[self] = table.clone(ids)
		end),
	},
	AssetService = {
		CreateSurfaceAppearanceAsync = given(function(self, maps)
			if next(maps) == nil then
				fail("AssetService:CreateSurfaceAppearance: No Content Maps provided")
			end
			return common.host.run(self, "AssetService", "CreateSurfaceAppearanceAsync")(self, maps)
		end),
	},
	FluidForceSensor = {
		EvaluateAsync = function(self, velocity, spin, frame)
			need(velocity, 1)
			need(spin, 2)
			need(frame, 3)
			return common.host.run(self, "FluidForceSensor", "EvaluateAsync")(self, velocity, spin, frame)
		end,
	},
	AudioStreamReader = { Read = refuses("AudioStreamReader is not enabled") },
	AnimationRigData = {
		Inspect = refuses("AnimationRigData:Inspect is not yet enabled"),
		LoadFromModel = given(always(true)),
	},
	AccessoryDescription = {
		GetAppliedInstance = function(self)
			if not (self.Parent and self.Parent:IsA("HumanoidDescription")) then
				fail("AccessoryDescription is not parented to a HumanoidDescription. Did you call ApplyDescription()?")
			end
			return nil
		end,
	},
	RunService = {
		SetPredictionMode = given(nothing),
		BindToAnimation = idle,
		BindToSimulationParallel = refuses(
			"Function RunService:BindToSimulationParallel can only be used inside scripts"
		),
	},
	StudioService = {
		GetClassIcon = given(function(_, class)
			if not game:GetService("ReflectionService"):GetClass(class) then
				fail(`GetClassIcon: {class} is not a Roblox class.`)
			end
			return {
				Image = `rbxasset://studio_svg_textures/Shared/InsertableObjects/Dark/Standard/{class}.png`,
				ImageRectOffset = Vector2.zero,
				ImageRectSize = Vector2.new(16, 16),
			}
		end),
	},
	SoundService = { GetInputDevice = internal("GetInputDevice") },
	GeometryService = { CreateBasicMeshPart = internal("CreateBasicMeshPart") },
	MaterialService = {
		SetUse2022Materials = refuses("MaterialService:SetUse2022Materials is not yet enabled"),
	},
	ConfigService = { GetConfigAsync = refuses("ConfigService is only available in the game server.") },
	HttpService = { GetSecret = refusesGiven("Can't find secret with given key") },
	LocalizationService = { GetCorescriptLocalizations = function()
		return {}
	end },
	TextChannel = {
		DisplaySystemMessage = inChat("DisplaySystemMessage"),
		SendAsync = inChat("SendAsync"),
	},
	MatchmakingService = {
		GetServerAttribute = given(function(_, name)
			if attributes[name] == nil then
				return nil, noAttribute(name)
			end
			return attributes[name], nil
		end),
		SetServerAttribute = given(function(_, name, value)
			if attributes[name] == nil then
				return false, noAttribute(name)
			end
			attributes[name] = value
			return true, nil
		end),
		InitializeServerAttributesForStudio = given(function(_, values)
			attributes = table.clone(values)
			return true, nil
		end),
	},
	KeyframeSequenceProvider = {
		RegisterKeyframeSequence = register,
		RegisterActiveKeyframeSequence = registerActive,
		GetKeyframeSequenceAsync = fetch("GetKeyframeSequenceAsync"),
	},
	AnimationClipProvider = {
		RegisterAnimationClip = register,
		RegisterActiveAnimationClip = registerActive,
		GetAnimationClipAsync = fetch("GetAnimationClipAsync"),
	},
	ScriptEditorService = {
		RegisterAutocompleteCallback = registers("complete "),
		DeregisterAutocompleteCallback = deregisters("complete "),
		RegisterScriptAnalysisCallback = registers("analyse "),
		DeregisterScriptAnalysisCallback = deregisters("analyse "),
	},
}
