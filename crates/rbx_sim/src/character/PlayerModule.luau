--!nonstrict
-- Our own PlayerModule for Play (local): the default controls and camera
-- of a Roblox client, written from the creator docs and from watching the
-- real client (docs/research/local-run/PLAN.md, Milestone 4). Not Roblox's
-- PlayerModule: a place that ships its own in StarterPlayerScripts keeps
-- it, and this one stays out.
--
-- The same surface games call on Roblox's: require(PlayerModule) gives
-- :GetControls() (Enable, Disable, GetMoveVector) and :GetCameras().

local Players = game:GetService("Players")
local RunService = game:GetService("RunService")
local UserInputService = game:GetService("UserInputService")
local GuiService = game:GetService("GuiService")
local ContextActionService = game:GetService("ContextActionService")

local player = Players.LocalPlayer

-- Measured on the real client (the CameraInput golden): the follow
-- distance and pitch a character starts at, the turn a pixel of right-drag
-- gives, the height of the focus over the root, shift lock's sideways
-- offset, and a wheel notch out taking the distance d to 1.5 d + 1 (in, the
-- reverse).
local START_ZOOM = 12.5
local START_PITCH = math.rad(-15)
local TURN_PER_PIXEL = math.rad(0.5562)
local PITCH_LIMIT = math.rad(80)
local FOCUS_ABOVE_ROOT = 1.5
local SHIFT_LOCK_OFFSET = Vector3.new(1.75, 0, 0)
local ZOOM_SCALE, ZOOM_ADD = 1.5, 1
-- Closer than this the camera is in first person, at the minimum zoom.
local FIRST_PERSON = 1
-- The character fades out between these distances (fully gone in first
-- person).
local FADE_FROM, FADE_TO = 2, 0.5
-- How far in front of a wall the camera stops: it goes a tenth of a stud
-- past the face, where its near plane is (CameraInput `wall_margin`).
local WALL_MARGIN = -0.1

local PlayerModule = {}

---------------------------------------------------------------- controls --

local Controls = { enabled = false, moveVector = Vector3.zero }
local held = { forward = 0, back = 0, left = 0, right = 0, jump = false }

local MOVE_KEYS = {
	moveForwardAction = { "forward", Enum.KeyCode.W, Enum.KeyCode.Up },
	moveBackwardAction = { "back", Enum.KeyCode.S, Enum.KeyCode.Down },
	moveLeftAction = { "left", Enum.KeyCode.A, Enum.KeyCode.Left },
	moveRightAction = { "right", Enum.KeyCode.D, Enum.KeyCode.Right },
}

local function humanoid()
	local character = player.Character
	return character and character:FindFirstChildOfClass("Humanoid")
end

function Controls:Enable(on)
	if on == false then
		return self:Disable()
	end
	if self.enabled then
		return
	end
	self.enabled = true
	local priority = Enum.ContextActionPriority.Medium.Value
	for action, spec in MOVE_KEYS do
		local slot = spec[1]
		ContextActionService:BindActionAtPriority(action, function(_, state)
			held[slot] = if state == Enum.UserInputState.Begin then 1 else 0
			return Enum.ContextActionResult.Pass
		end, false, priority, spec[2], spec[3])
	end
	ContextActionService:BindActionAtPriority("jumpAction", function(_, state)
		held.jump = state == Enum.UserInputState.Begin
		return Enum.ContextActionResult.Pass
	end, false, priority, Enum.KeyCode.Space)
end

function Controls:Disable()
	if not self.enabled then
		return
	end
	self.enabled = false
	for action in MOVE_KEYS do
		ContextActionService:UnbindAction(action)
	end
	ContextActionService:UnbindAction("jumpAction")
	held.forward, held.back, held.left, held.right, held.jump = 0, 0, 0, 0, false
	self.moveVector = Vector3.zero
	local h = humanoid()
	if h then
		h:Move(Vector3.zero, true)
	end
end

function Controls:GetMoveVector()
	return self.moveVector
end

local function steer()
	if not Controls.enabled then
		return
	end
	local h = humanoid()
	if not h then
		return
	end
	local move = Vector3.new(held.right - held.left, 0, held.back - held.forward)
	if move.Magnitude > 1 then
		move = move.Unit
	end
	Controls.moveVector = move
	h:Move(move, true)
	if held.jump then
		h.Jump = true
	end
end

------------------------------------------------------------------ camera --

local Cameras = {}
local yaw, pitch, zoom = 0, START_PITCH, START_ZOOM
local looking = false
-- The local character's humanoid the camera last followed.
local followed = nil
local shiftLock = false
local subject = nil
local faded = {}

local function zoomLimits()
	local low = player.CameraMinZoomDistance
	local high = math.max(player.CameraMaxZoomDistance, low)
	return low, high
end

-- The zoom goal is kept as the wheel left it and clamped to the player's
-- limits only where it is used, the way the real client does it: a wheel
-- notch steps from the clamped distance, and limits that widen again show
-- the goal (CameraLimits: max 14, min 6, twelve notches in, then the limits
-- off, and the camera sits at 3.33, one notch in from 6).
local function zoomed()
	local low, high = zoomLimits()
	return math.clamp(zoom, low, high)
end

-- The distance after `notches` of the wheel, positive in.
-- A fraction of a notch (a touchpad) goes that part of the way.
local function notched(distance, notches)
	local left = math.abs(notches)
	while left > 0 do
		local step = if notches > 0
			then (distance - ZOOM_ADD) / ZOOM_SCALE
			else distance * ZOOM_SCALE + ZOOM_ADD
		distance += (step - distance) * math.min(left, 1)
		left -= 1
	end
	return distance
end

local function setZoom(distance)

	local low = zoomLimits()
	if player.CameraMode == Enum.CameraMode.LockFirstPerson then
		zoom = low
		return
	end
	local now = zoomed()
	if distance < FIRST_PERSON and distance < now then
		distance = low
	elseif now <= low and distance > now then
		distance = math.max(distance, FIRST_PERSON)
	end
	zoom = distance
end

-- The wheel's and I/O's zoom. An orthographic camera's view doesn't
-- change with distance, and Studio's Play leaves it where it is.
local function zoomBy(notches)
	if workspace.CurrentCamera.ProjectionType ~= Enum.ProjectionType.Orthographic then
		setZoom(notched(zoomed(), notches))
	end
end

local function firstPerson()
	local low = zoomLimits()
	return zoomed() <= low + 1e-3 and low < FIRST_PERSON
end

local function rootOf(target)
	if target == nil then
		return nil
	end
	if target:IsA("Humanoid") then
		return target.RootPart or (target.Parent and target.Parent:FindFirstChild("HumanoidRootPart"))
	elseif target:IsA("BasePart") then
		return target
	elseif target:IsA("Model") then
		return target.PrimaryPart or target:FindFirstChildWhichIsA("BasePart", true)
	end
	return nil
end

local function focusOf(target, root)
	if target:IsA("Humanoid") then
		return root.Position + Vector3.new(0, FOCUS_ABOVE_ROOT, 0) + target.CameraOffset
	end
	return root.Position
end

local function lookOf()
	return CFrame.fromEulerAnglesYXZ(pitch, yaw, 0)
end

-- How far the camera can sit from `focus` along `back` before a wall: our
-- popper, a ray from the focus past the character and anything nearly
-- invisible.
local function clearance(focus, back, distance, character)
	local ignore = { character }
	local params = RaycastParams.new()
	params.FilterType = Enum.RaycastFilterType.Exclude
	for _ = 1, 8 do
		params.FilterDescendantsInstances = ignore
		local hit = workspace:Raycast(focus, back * (distance + WALL_MARGIN), params)
		if not hit then
			return distance
		end
		if hit.Instance.Transparency < 0.95 and hit.Instance.CanCollide then
			return math.max(hit.Distance - WALL_MARGIN, 0)
		end
		table.insert(ignore, hit.Instance)
	end
	return distance
end

local function fade(character, amount)
	if not character then
		return
	end
	for _, part in character:GetDescendants() do
		if part:IsA("BasePart") then
			if part.LocalTransparencyModifier ~= amount then
				part.LocalTransparencyModifier = amount
			end
			faded[part] = true
		end
	end
end

local function unfade()
	for part in faded do
		if part.Parent then
			part.LocalTransparencyModifier = 0
		end
	end
	table.clear(faded)
end

-- Shift lock and first person turn the character with the camera the way
-- Roblox's do: the camera asks for CameraRelative rotation and the
-- humanoid itself turns to the camera's facing at its own turn rate.
local gameSettings = UserSettings():GetService("UserGameSettings")

local function setRotation(cameraRelative)
	local want = if cameraRelative then Enum.RotationType.CameraRelative else Enum.RotationType.MovementRelative
	if gameSettings.RotationType ~= want then
		gameSettings.RotationType = want
	end
end

local function update()
	local camera = workspace.CurrentCamera
	if not camera then
		return
	end
	local kind = camera.CameraType
	local h = humanoid()
	if kind == Enum.CameraType.Scriptable or kind == Enum.CameraType.Fixed then
		UserInputService.MouseBehavior = Enum.MouseBehavior.Default
		setRotation(false)
		unfade()
		return
	end
	local target = camera.CameraSubject
	-- A new character takes the camera from the one it replaced, as the
	-- engine's own CharacterAdded does, but not from a subject a game script
	-- picked: a dead body left as the subject is what kept the camera
	-- stuck on the old spot after a reset.
	if h and h ~= followed then
		if target == nil or target == followed then
			camera.CameraSubject = h
			target = h
		end
		followed = h
	end
	local root = rootOf(target)
	if not root then
		return
	end
	if target ~= subject then
		subject = target
		local _, facing = root.CFrame:ToEulerAnglesYXZ()
		yaw, pitch = facing, START_PITCH
	end
	if player.CameraMode == Enum.CameraMode.LockFirstPerson then
		setZoom(0)
	end

	-- With the Escape menu up the mouse is the menu's: free, and turning
	-- nothing, or reaching for a button would swing the camera (into the
	-- ground, and the popper into the head).
	if GuiService.MenuIsOpen then
		looking = false
	end
	local first = firstPerson()
	local locked = (first or shiftLock) and not GuiService.MenuIsOpen
	if GuiService.MenuIsOpen then
		UserInputService.MouseBehavior = Enum.MouseBehavior.Default
	elseif locked then
		UserInputService.MouseBehavior = Enum.MouseBehavior.LockCenter
	elseif looking then
		UserInputService.MouseBehavior = Enum.MouseBehavior.LockCurrentPosition
	else
		UserInputService.MouseBehavior = Enum.MouseBehavior.Default
	end
	if locked or looking then
		local delta = UserInputService:GetMouseDelta()
		yaw -= delta.X * TURN_PER_PIXEL
		pitch = math.clamp(pitch - delta.Y * TURN_PER_PIXEL, -PITCH_LIMIT, PITCH_LIMIT)
	end

	local focus = focusOf(target, root)
	local look = lookOf()
	local back = -look.LookVector
	local character = target:IsA("Humanoid") and target.Parent or nil
	local distance = if first then 0 else clearance(focus, back, zoomed(), character or root)
	local eye = focus + back * distance
	if shiftLock and not first then
		eye += look:VectorToWorldSpace(SHIFT_LOCK_OFFSET)
	end
	camera.CFrame = CFrame.new(eye) * look
	camera.Focus = CFrame.new(focus)

	if character and distance < FADE_FROM then
		fade(character, math.clamp((FADE_FROM - distance) / (FADE_FROM - FADE_TO), 0, 1))
	else
		unfade()
	end
	setRotation(locked and target == h)
end

UserInputService.InputBegan:Connect(function(input, processed)
	if input.UserInputType == Enum.UserInputType.MouseButton2 and not processed and not GuiService.MenuIsOpen then
		looking = true
	elseif input.UserInputType == Enum.UserInputType.Keyboard and not processed then
		local key = input.KeyCode
		if key == Enum.KeyCode.LeftShift or key == Enum.KeyCode.RightShift then
			if player.DevEnableMouseLock then
				shiftLock = not shiftLock
			end
		elseif key == Enum.KeyCode.I then
			zoomBy(1)
		elseif key == Enum.KeyCode.O then
			zoomBy(-1)
		end
	end
end)

UserInputService.InputEnded:Connect(function(input)
	if input.UserInputType == Enum.UserInputType.MouseButton2 then
		looking = false
	end
end)

UserInputService.InputChanged:Connect(function(input, processed)
	if input.UserInputType == Enum.UserInputType.MouseWheel and not processed and not GuiService.MenuIsOpen then
		zoomBy(input.Position.Z)
	end
end)

function Cameras:GetShiftLock()
	return shiftLock
end

function Cameras:SetShiftLock(on)
	shiftLock = on == true
end

function PlayerModule:GetControls()
	return Controls
end

function PlayerModule:GetCameras()
	return Cameras
end

Controls:Enable()
RunService:BindToRenderStep("LocalRunControls", Enum.RenderPriority.Input.Value, steer)
RunService:BindToRenderStep("LocalRunCamera", Enum.RenderPriority.Camera.Value, update)

return PlayerModule
