--!nonstrict
-- Members that answer in Studio's edit DataModel in a way of their own: no
-- core scripts registered anything, nothing simulates, a place on disk has
-- no DataStores. Each answer is what Studio 0.751's command bar gave.
-- `host.run(self, class, key)` is the member as a Local Run server has it.
local host = ...

local M = {}

local function fail(message)
	error(message, 0)
end

local function kindOf(value)
	return if type(value) == "number" then "double" else typeof(value)
end

local function need(value, n)
	if value == nil then
		fail(`Argument {n} missing or nil`)
	end
	return value
end

local function vector(value, n)
	if typeof(need(value, n)) ~= "Vector3" then
		fail(`Unable to cast {kindOf(value)} to Vector3`)
	end
	return value
end

local function instance(value, n)
	if typeof(need(value, n)) ~= "Instance" then
		fail("Unable to cast value to Object")
	end
	return value
end

-- `f` once its first argument is there.
local function given(f)
	return function(self, first, ...)
		need(first, 1)
		return f(self, first, ...)
	end
end

local function always(value)
	return function()
		return value
	end
end

local zero = always(Vector3.zero)

local Humanoid = {}

-- Nobody walks in Edit: the direction stays zero.
function Humanoid.Move(_, direction)
	vector(direction, 1)
end

-- Without a simulation there is no state to change.
function Humanoid.ChangeState() end

function Humanoid.MoveTo(self, point, part)
	vector(point, 1)
	-- With a part, the point is kept relative to it.
	if part ~= nil then
		point = instance(part, 2).CFrame:PointToObjectSpace(point)
	end
	self.WalkToPoint = point
	self.WalkToPart = part
end

function Humanoid.GetCanCollideOnDeath(_, part)
	instance(part, 1)
	fail("Argument 2 missing or nil")
end

local function describe(key)
	return function(self, ...)
		if not self:IsDescendantOf(game) then
			fail("Humanoid::ApplyDescription() DataModel was not available")
		end
		return host.run(self, "Humanoid", key)(self, ...)
	end
end

Humanoid.ApplyDescription = describe("ApplyDescription")
Humanoid.ApplyDescriptionAsync = describe("ApplyDescriptionAsync")

local function sound(key, playing)
	return function(self)
		self.Playing = playing
		host.fire(self, key, self.SoundId)
	end
end

local Sound = {
	Play = sound("Played", true),
	Resume = sound("Resumed", true),
	Pause = sound("Paused", false),
	Stop = sound("Stopped", false),
}

local SoundService = {
	PlayLocalSound = given(function(_, sound)
		instance(sound, 1)
	end),
	GetMixerTime = function()
		return os.clock()
	end,
}

local function trigger(key)
	return function(self, ...)
		return host.run(self, self.ClassName, key)(self, ...)
	end
end

local InputAction = {}

-- An action outside any context has nobody to tell.
function InputAction.Fire(self, ...)
	if self:FindFirstAncestorOfClass("InputContext") then
		return trigger("Fire")(self, ...)
	end
end

local InputBinding = {}

function InputBinding.Fire(self, ...)
	if self.Type ~= Enum.InputBindingType.Scriptable then
		fail("InputBinding:Fire() can only be called when Type is Scriptable")
	end
	return trigger("Fire")(self, ...)
end

-- Nobody wrote the core scripts' names in Edit.
local function core(what)
	return given(function(_, name)
		fail(`{what}: {name} has not been registered by the CoreScripts`)
	end)
end

local gui = { inspect = true, paused = true }

local GuiService = {
	GetInspectMenuEnabled = function()
		return gui.inspect
	end,
	SetInspectMenuEnabled = function(_, on)
		gui.inspect = on == true
	end,
	GetGameplayPausedNotificationEnabled = function()
		return gui.paused
	end,
	SetGameplayPausedNotificationEnabled = function(_, on)
		gui.paused = on == true
	end,
	CloseInspectMenu = function() end,
	GetInsetArea = function(_, _insets)
		local size = workspace.CurrentCamera.ViewportSize
		return Rect.new(0, 0, size.X, size.Y)
	end,
	Select = given(function(_, object)
		if not instance(object, 1):FindFirstAncestorWhichIsA("BasePlayerGui") then
			fail("Calling GuiService:Select() on an instance that is not a descendant of a BasePlayerGui")
		end
	end),
}

-- A place that was never published has no stores. A published one's are
-- the experience's real data, which Edit leaves alone.
local function store(message, named)
	return function(_, name)
		if named then
			need(name, 1)
		end
		if game.PlaceId == 0 then
			fail(message)
		end
		fail("The command bar doesn't reach a published place's stores in RbxNative; use Local Run")
	end
end

local DATA = "You must publish this place to the web to access DataStore."
local MEMORY = "You must publish this place to use MemoryStoreService."

local DataStoreService = {
	GetDataStore = store(DATA, true),
	GetGlobalDataStore = store(DATA, false),
	GetOrderedDataStore = store(DATA, true),
	GetRequestBudgetForRequestType = given(always(600)),
}

local MemoryStoreService = {
	GetHashMap = store(MEMORY, true),
	GetQueue = store(MEMORY, true),
	GetSortedMap = store(MEMORY, true),
	GetDistributedCounter = store(MEMORY, true),
}

local function onlyServer()
	fail("MessagingService can only be executed by game server")
end

-- LogService's structured logging: `{name}` in the template is looked up
-- in the context.
local function filled(template, context)
	if type(context) ~= "table" then
		return template
	end
	return (string.gsub(template, "{([%w_]+)}", function(name)
		local value = context[name]
		return if value == nil then nil else tostring(value)
	end))
end

local LOG = {}

local function template(value)
	-- Counted from the service itself, as Studio counts it.
	return tostring(need(value, 2))
end

function LOG.Info(_, text, context)
	host.info(filled(template(text), context))
end

function LOG.Output(_, text, context)
	print(filled(template(text), context))
end

function LOG.Warn(_, text, context)
	warn(filled(template(text), context))
end

function LOG.Error(_, text, context)
	text = template(text)
	local stack = { "Stack Begin" }
	for script, line in string.gmatch(debug.traceback(nil, 1), "([^\n:]+):(%d+)") do
		if script ~= "Edit" then
			table.insert(stack, `Script '{script}', Line {line}`)
		end
	end
	table.insert(stack, "Stack End")
	error({
		message = filled(text, context),
		template = text,
		context = context or {},
		stack = table.concat(stack, "\n"),
	}, 0)
end

function LOG.Log(self, level, text, context)
	if typeof(level) ~= "EnumItem" or level.EnumType ~= Enum.MessageType then
		fail(`Unable to cast {kindOf(level)} to MessageType`)
	end
	if level == Enum.MessageType.MessageError then
		return LOG.Error(self, text, context)
	elseif level == Enum.MessageType.MessageWarning then
		return LOG.Warn(self, text, context)
	end
	local write = if level == Enum.MessageType.MessageInfo then LOG.Info else LOG.Output
	return write(self, text, context)
end

-- One logger per name, with the service's own methods.
local loggers = {}

function LOG.GetLogger(_, name)
	if type(name) ~= "string" then
		error("missing argument #2 (string expected)", 2)
	end
	if not loggers[name] then
		loggers[name] = host.logger(name, LOG)
	end
	return loggers[name]
end

local function sit(self, humanoid)
	instance(humanoid, 1)
	return host.run(self, self.ClassName, "Sit")(self, humanoid)
end

local function list(key)
	return function(self, first, ...)
		if type(need(first, 1)) ~= "table" then
			fail(`Unable to cast {kindOf(first)} to Array`)
		end
		return host.run(self, self.ClassName, key)(self, first, ...)
	end
end

local register = given(function(_, sequence)
	instance(sequence, 1)
	local id = string.gsub(string.lower(game:GetService("HttpService"):GenerateGUID(false)), "-", "")
	return id
end)

-- What Studio's edit mode takes and does nothing with: there is no player,
-- no running game and no loading screen for it to act on.
local function nothing() end

local MotorOwn = {}

function MotorOwn.SetDesiredAngle(self, angle)
	need(angle, 1)
	self.DesiredAngle = angle
end

local function scriptOf(value)
	if not instance(value, 1):IsA("LuaSourceContainer") then
		fail("Unable to cast value to Object")
	end
	return value
end

-- RbxNative's editor writes a script as it is typed, so its text is the
-- script's own `Source`.
local ScriptEditorService = {
	GetEditorSource = function(_, script)
		return scriptOf(script).Source
	end,
	UpdateSourceAsync = function(_, script, change)
		scriptOf(script)
		if type(need(change, 2)) ~= "function" then
			fail(`Unable to cast {kindOf(change)} to Function`)
		end
		local source = change(script.Source)
		-- nil leaves the script alone.
		if source ~= nil then
			script.Source = source
		end
	end,
}

local MEMBERS = {
	Motor = MotorOwn,
	ScriptEditorService = ScriptEditorService,
	Animator = { ApplyJointVelocities = nothing, StepAnimations = nothing },
	AudioAnalyzer = {
		GetSpectrum = function()
			return {}
		end,
	},
	GamepadService = { EnableGamepadCursor = nothing, DisableGamepadCursor = nothing },
	JointsService = { ShowPermissibleJoints = nothing },
	ProximityPrompt = { InputHoldBegin = nothing, InputHoldEnd = nothing },
	ReplicatedFirst = { RemoveDefaultLoadingScreen = nothing },
	RunService = { SetPredictionMode = nothing },
	TeleportService = {
		GetArrivingTeleportGui = always(nil),
		GetLocalPlayerTeleportData = always(nil),
		SetTeleportGui = nothing,
	},
	TextBox = { CaptureFocus = nothing, ReleaseFocus = nothing },
	Tool = { Activate = nothing, Deactivate = nothing },
	Humanoid = Humanoid,
	Sound = Sound,
	SoundService = SoundService,
	InputAction = InputAction,
	InputBinding = InputBinding,
	GuiService = GuiService,
	StarterGui = { SetCore = core("SetCore"), GetCore = core("GetCore") },
	DataStoreService = DataStoreService,
	MemoryStoreService = MemoryStoreService,
	MessagingService = { PublishAsync = onlyServer, SubscribeAsync = onlyServer },
	LogService = LOG,
	-- Where Studio puts a mouse that isn't over the view.
	UserInputService = { GetMouseLocation = always(Vector2.new(-1, -1)), GetFocusedTextBox = always(nil) },
	HapticService = { GetMotor = always(0) },
	FaceControls = {
		GetStaticFacialPose = function()
			fail("FaceControls:GetStaticFacialPose is not yet enabled")
		end,
	},
	Seat = { Sit = sit },
	VehicleSeat = { Sit = sit },
	ContentProvider = { PreloadAsync = list("PreloadAsync") },
	LocalizationService = {
		GetTranslatorForPlayerAsync = given(function(_, player)
			instance(player, 1)
			fail("Unable to cast value to Object")
		end),
	},
	Dialog = {
		GetCurrentPlayers = function()
			return {}
		end,
	},
	BodyVelocity = { GetLastForce = zero, lastForce = zero },
	BodyPosition = { GetLastForce = zero, lastForce = zero },
	ControllerPartSensor = {
		GetExtents = function()
			return Vector3.zero, Vector3.zero
		end,
	},
	KeyframeSequenceProvider = { RegisterKeyframeSequence = register },
	AnimationClipProvider = { RegisterAnimationClip = register },
}

function M.member(class, key)
	local members = MEMBERS[class]
	return members and members[key]
end

return M
