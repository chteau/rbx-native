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
-- A gamepad's sticks, measured on the real client (the macOS one, with a
-- virtual Xbox pad, 2026-12-05): neither does anything up to 0.2 of full
-- tilt. Fully tilted, the right stick turns the camera round in 7.49 s
-- (48.1 degrees a second) and up or down at 34.9 degrees a second; at 0.8
-- and 0.6 tilt it turns 0.585 and 0.33 times as fast, which past the dead
-- zone (rescaled from 0 to 1) fits that to the power 1.7.
local STICK_DEADZONE = 0.2
local PAD_YAW_SPEED = math.rad(48.1)
local PAD_PITCH_SPEED = math.rad(34.9)
local PAD_TURN_CURVE = 1.7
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

-- The player's own choices (the Escape menu's Settings) unless the game
-- set one for them (StarterPlayer's DevComputer* modes, copied onto the
-- player).
local gameSettings = UserSettings():GetService("UserGameSettings")

-- Enum.ComputerCameraMovementMode / DevComputerCameraMovementMode: 1
-- Classic, 2 Follow, 3 Orbital, 4 CameraToggle.
local function cameraMode()
	local dev = player.DevComputerCameraMode.Value
	if dev ~= 0 then
		return dev
	end
	local mine = gameSettings.ComputerCameraMovementMode.Value
	return if mine == 0 then 1 else mine
end

-- 1 Keyboard + Mouse, 2 Click to Move, 3 Scriptable (no controls).
local function movementMode()
	local dev = player.DevComputerMovementMode.Value
	if dev ~= 0 then
		return dev
	end
	local mine = gameSettings.ComputerMovementMode.Value
	return if mine == 0 then 1 else mine
end

---------------------------------------------------------------- controls --

local Controls = { enabled = false, moveVector = Vector3.zero }
local held = { forward = 0, back = 0, left = 0, right = 0, jump = false }
-- The gamepad's sticks as last heard (x right, y up).
local sticks = { move = Vector2.zero, look = Vector2.zero }
-- Where the finger on the touch thumbstick pushes it (x right, y down), and
-- what the fingers on the rest of the screen dragged and pinched since the
-- camera last looked: the drag in pixels, and the pinch as the share of the
-- distance left.
local touch = { move = Vector2.zero, look = Vector2.zero, pinch = 1 }
-- Shows or hides the touch controls; set once there are any.
local syncTouchGui = function() end

-- A stick past the dead zone, its length rescaled from 0 to 1.
local function pastDeadzone(stick)
	local tilt = stick.Magnitude
	if tilt <= STICK_DEADZONE then
		return Vector2.zero, 0
	end
	local amount = math.min((tilt - STICK_DEADZONE) / (1 - STICK_DEADZONE), 1)
	return stick.Unit, amount
end

local function stickAction(slot)
	return function(_, state, input)
		sticks[slot] = if state == Enum.UserInputState.End or state == Enum.UserInputState.Cancel
			then Vector2.zero
			else Vector2.new(input.Position.X, input.Position.Y)
		return Enum.ContextActionResult.Pass
	end
end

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
	syncTouchGui()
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
		-- A tap is one jump: the request the held frames left set in the air
		-- goes with the key, or the landing would take off again.
		local h = humanoid()
		if not held.jump and h then
			h.Jump = false
		end
		return Enum.ContextActionResult.Pass
	end, false, priority, Enum.KeyCode.Space, Enum.KeyCode.ButtonA)
	ContextActionService:BindActionAtPriority(
		"moveThumbstickAction",
		stickAction("move"),
		false,
		priority,
		Enum.KeyCode.Thumbstick1
	)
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
	ContextActionService:UnbindAction("moveThumbstickAction")
	held.forward, held.back, held.left, held.right, held.jump = 0, 0, 0, 0, false
	sticks.move = Vector2.zero
	touch.move = Vector2.zero
	syncTouchGui()
	self.moveVector = Vector3.zero
	local h = humanoid()
	if h then
		h:Move(Vector3.zero, true)
	end
end

function Controls:GetMoveVector()
	return self.moveVector
end

-- Click to Move's walk: the waypoints left to the clicked spot.
local clickPath = nil

-- A VehicleSeat takes the walk keys as its throttle and steering, unscaled:
-- live Roblox sets each float, then the whole number beside it.
local function drive(seat, throttle, turn)
	for name, value in { Throttle = throttle, Steer = turn } do
		if seat[name .. "Float"] ~= value then
			seat[name .. "Float"] = value
			seat[name] = math.sign(value)
		end
	end
end

-- The VehicleSeat driven last, let go of when its driver leaves it.
local driven = nil

local function steer()
	if not Controls.enabled or movementMode() == 3 then
		return
	end
	local h = humanoid()
	if not h then
		return
	end
	local move = Vector3.new(held.right - held.left, 0, held.back - held.forward)
	local dir, amount = pastDeadzone(sticks.move)
	move += Vector3.new(dir.X, 0, -dir.Y) * amount
	move += Vector3.new(touch.move.X, 0, touch.move.Y)
	local seat = h.SeatPart
	if seat and not seat:IsA("VehicleSeat") then
		seat = nil
	end
	if driven and driven ~= seat then
		drive(driven, 0, 0)
	end
	driven = seat
	if seat then
		drive(seat, math.clamp(-move.Z, -1, 1), math.clamp(move.X, -1, 1))
	end
	if move.Magnitude > 1 then
		move = move.Unit
	end
	Controls.moveVector = move
	if clickPath and move.Magnitude > 0 then
		clickPath = nil
	end
	if clickPath then
		local root = h.RootPart
		local goal = clickPath[1]
		if not root or not goal then
			clickPath = nil
		elseif (Vector3.new(goal.X, 0, goal.Z) - Vector3.new(root.Position.X, 0, root.Position.Z)).Magnitude < 1.5 then
			table.remove(clickPath, 1)
			if #clickPath == 0 then
				clickPath = nil
				h:Move(Vector3.zero)
			end
		else
			h:MoveTo(goal)
		end
	else
		h:Move(move, true)
	end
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
-- CameraToggle's right click: the mouse turns the camera until clicked
-- again.
local toggled = false
-- How fast Follow swings round behind a character walking sideways, in
-- radians a second at full speed.
local FOLLOW_TURN = math.rad(90)
local subject = nil
-- The camera this module last placed, and the way it left it looking.
local placed, lookLeft = nil, Vector3.zero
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

-- A pinch scales the distance as much as the fingers closed or spread.
local function pinched()
	if touch.pinch ~= 1 then
		if workspace.CurrentCamera.ProjectionType ~= Enum.ProjectionType.Orthographic then
			setZoom(math.max(zoomed(), FIRST_PERSON) * touch.pinch)
		end
		touch.pinch = 1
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
-- popper, a ray from the focus past anything nearly invisible and every
-- player's character: somebody walking behind you isn't a wall.
local function clearance(focus, back, distance, character)
	local ignore = { character }
	for _, other in Players:GetPlayers() do
		table.insert(ignore, other.Character)
	end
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

local function setRotation(cameraRelative)
	local want = if cameraRelative then Enum.RotationType.CameraRelative else Enum.RotationType.MovementRelative
	if gameSettings.RotationType ~= want then
		gameSettings.RotationType = want
	end
end

local function update(dt)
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
	elseif placed == camera then
		-- A script turned the camera since (a chase camera that swings
		-- behind the car, a cutscene that just ended): go on from there.
		local now = camera.CFrame.LookVector
		if (now - lookLeft).Magnitude > 1e-5 then
			pitch = math.clamp(math.asin(math.clamp(now.Y, -1, 1)), -PITCH_LIMIT, PITCH_LIMIT)
			if math.abs(now.X) + math.abs(now.Z) > 1e-3 then
				yaw = math.atan2(-now.X, -now.Z)
			end
		end
	end
	if player.CameraMode == Enum.CameraMode.LockFirstPerson then
		setZoom(0)
	end

	-- With the Escape menu up the mouse is the menu's: free, and turning
	-- nothing, or reaching for a button would swing the camera (into the
	-- ground, and the popper into the head).
	local mode = cameraMode()
	if GuiService.MenuIsOpen then
		looking = false
	end
	if mode ~= 4 then
		toggled = false
	end
	if shiftLock and (gameSettings.ControlMode.Value ~= 1 or not player.DevEnableMouseLock) then
		shiftLock = false
	end
	if GuiService.MenuIsOpen then
		touch.look, touch.pinch = Vector2.zero, 1
	end
	pinched()
	local first = firstPerson()
	local locked = (first or shiftLock or toggled) and not GuiService.MenuIsOpen
	if GuiService.MenuIsOpen then
		UserInputService.MouseBehavior = Enum.MouseBehavior.Default
	elseif locked then
		UserInputService.MouseBehavior = Enum.MouseBehavior.LockCenter
	elseif looking then
		UserInputService.MouseBehavior = Enum.MouseBehavior.LockCurrentPosition
	else
		UserInputService.MouseBehavior = Enum.MouseBehavior.Default
	end
	local lookDir, lookAmount = pastDeadzone(sticks.look)
	local dragged = touch.look
	touch.look = Vector2.zero
	if dragged ~= Vector2.zero then
		local invert = gameSettings:GetCameraYInvertValue()
		yaw -= dragged.X * TURN_PER_PIXEL
		pitch = math.clamp(pitch - invert * dragged.Y * TURN_PER_PIXEL, -PITCH_LIMIT, PITCH_LIMIT)
	elseif locked or looking then
		local delta = UserInputService:GetMouseDelta()
		local invert = gameSettings:GetCameraYInvertValue()
		yaw -= delta.X * TURN_PER_PIXEL
		pitch = math.clamp(pitch - invert * delta.Y * TURN_PER_PIXEL, -PITCH_LIMIT, PITCH_LIMIT)
	elseif lookAmount > 0 and not GuiService.MenuIsOpen then
		local turn = lookDir * lookAmount ^ PAD_TURN_CURVE * (dt or 0)
		local invert = gameSettings:GetCameraYInvertValue()
		yaw -= turn.X * PAD_YAW_SPEED
		pitch = math.clamp(pitch + invert * turn.Y * PAD_PITCH_SPEED, -PITCH_LIMIT, PITCH_LIMIT)
	elseif mode == 2 and h and target == h and not first and h.MoveDirection.Magnitude > 0.1 then
		-- Follow: the camera swings round behind the way the character walks.
		local dir = h.MoveDirection
		local want = math.atan2(-dir.X, -dir.Z)
		local diff = (want - yaw + math.pi) % (2 * math.pi) - math.pi
		-- Walking at the camera turns nothing (backing up stays backing up).
		if math.abs(diff) < math.rad(150) then
			local step = FOLLOW_TURN * (dt or 0) * math.abs(math.sin(diff))
			yaw += math.clamp(diff, -step, step)
		end
	end
	if mode == 3 then
		-- Orbital: around the subject at a height the player can't change.
		pitch = START_PITCH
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
	placed, lookLeft = camera, camera.CFrame.LookVector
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
		if cameraMode() == 4 then
			toggled = not toggled
		else
			looking = true
		end
	elseif input.UserInputType == Enum.UserInputType.Keyboard and not processed then
		local key = input.KeyCode
		if key == Enum.KeyCode.LeftShift or key == Enum.KeyCode.RightShift then
			if player.DevEnableMouseLock and gameSettings.ControlMode.Value == 1 then
				shiftLock = not shiftLock
			end
		elseif key == Enum.KeyCode.I then
			zoomBy(1)
		elseif key == Enum.KeyCode.O then
			zoomBy(-1)
		end
	end
end)

-- Click to Move: a left click on the world walks there round what's in
-- the way (a click that dragged the camera walks nowhere).
local clickFrom = nil

local function walkTo(screen)
	local camera = workspace.CurrentCamera
	local h = humanoid()
	local root = h and h.RootPart
	if not camera or not root then
		return
	end
	local ray = camera:ScreenPointToRay(screen.X, screen.Y)
	local params = RaycastParams.new()
	params.FilterType = Enum.RaycastFilterType.Exclude
	params.FilterDescendantsInstances = { player.Character }
	local hit = workspace:Raycast(ray.Origin, ray.Direction * 1000, params)
	if not hit then
		return
	end
	local ok, path = pcall(function()
		local path = game:GetService("PathfindingService"):CreatePath()
		path:ComputeAsync(root.Position, hit.Position)
		return path
	end)
	clickPath = {}
	if ok and path.Status == Enum.PathStatus.Success then
		for i, point in path:GetWaypoints() do
			if i > 1 then
				table.insert(clickPath, point.Position)
			end
		end
	end
	if #clickPath == 0 then
		clickPath = { hit.Position }
	end
end

UserInputService.InputBegan:Connect(function(input, processed)
	if input.UserInputType == Enum.UserInputType.MouseButton1 and not processed and not GuiService.MenuIsOpen then
		clickFrom = if movementMode() == 2 then input.Position else nil
	end
end)

UserInputService.InputEnded:Connect(function(input, processed)
	if input.UserInputType == Enum.UserInputType.MouseButton2 then
		looking = false
	elseif input.UserInputType == Enum.UserInputType.MouseButton1 and clickFrom then
		local from = clickFrom
		clickFrom = nil
		if not processed and (input.Position - from).Magnitude < 6 then
			task.spawn(walkTo, input.Position)
		end
	end
end)

UserInputService.InputChanged:Connect(function(input, processed)
	if input.UserInputType == Enum.UserInputType.MouseWheel and not processed and not GuiService.MenuIsOpen then
		zoomBy(input.Position.Z)
	end
end)

----------------------------------------------------------- touch controls --

-- A thumbstick that starts wherever a finger lands in the lower left of the
-- screen, a jump button in the lower right, and the rest of the screen to
-- turn the camera with one finger and zoom with two. In `TouchGui`, under
-- the names games look for to move or hide the controls. Drawn with plain
-- frames: no picture of Roblox's.

-- How far a finger goes from where it landed for full speed, and what it
-- may wander before the character starts walking, in pixels.
local STICK_REACH = 40
local STICK_REST = 6
-- Below this height a screen is a phone's.
local PHONE_HEIGHT = 500

local touchGui = nil
local fingers = { move = nil, from = Vector2.zero, look = {}, jump = false }

local function flat(input)
	return Vector2.new(input.Position.X, input.Position.Y)
end

local function round(name, size, transparency, parent)
	local frame = Instance.new(if name == "JumpButton" then "TextButton" else "Frame")
	frame.Name = name
	frame.AnchorPoint = Vector2.new(0.5, 0.5)
	frame.Size = UDim2.fromOffset(size, size)
	frame.BackgroundColor3 = Color3.new(1, 1, 1)
	frame.BackgroundTransparency = transparency
	frame.BorderSizePixel = 0
	local corner = Instance.new("UICorner")
	corner.CornerRadius = UDim.new(0.5, 0)
	corner.Parent = frame
	local edge = Instance.new("UIStroke")
	edge.ApplyStrokeMode = Enum.ApplyStrokeMode.Border
	edge.Color = Color3.new(1, 1, 1)
	edge.Transparency = 0.5
	edge.Thickness = 2
	edge.Parent = frame
	frame.Parent = parent
	return frame
end

local function showStick(at)
	if not touchGui then
		return
	end
	local stick = touchGui.TouchControlFrame.DynamicThumbstickFrame
	stick.ThumbstickStart.Visible = at ~= nil
	stick.ThumbstickEnd.Visible = at ~= nil
	if at then
		local corner = stick.AbsolutePosition
		local from = fingers.from - corner
		local to = from + touch.move * STICK_REACH
		stick.ThumbstickStart.Position = UDim2.fromOffset(from.X, from.Y)
		stick.ThumbstickEnd.Position = UDim2.fromOffset(to.X, to.Y)
	end
end

local function letGoOfStick()
	fingers.move = nil
	touch.move = Vector2.zero
	showStick(nil)
end

local function letGoOfJump()
	fingers.jump = false
	held.jump = false
	local h = humanoid()
	if h then
		h.Jump = false
	end
end

local function placeJump(gui, button)
	local screen = gui.AbsoluteSize
	local small = math.min(screen.X, screen.Y) <= PHONE_HEIGHT
	local size = if small then 70 else 120
	button.Size = UDim2.fromOffset(size, size)
	button.Position = UDim2.new(1, -size, 1, if small then -size * 0.8 else -size * 1.25)
end

local function buildTouchGui()
	local gui = Instance.new("ScreenGui")
	gui.Name = "TouchGui"
	gui.ResetOnSpawn = false
	gui.DisplayOrder = -1
	local frame = Instance.new("Frame")
	frame.Name = "TouchControlFrame"
	frame.Size = UDim2.fromScale(1, 1)
	frame.BackgroundTransparency = 1
	frame.Parent = gui
	local stick = Instance.new("Frame")
	stick.Name = "DynamicThumbstickFrame"
	stick.Position = UDim2.fromScale(0, 1 / 3)
	stick.Size = UDim2.fromScale(0.4, 2 / 3)
	stick.BackgroundTransparency = 1
	stick.Parent = frame
	round("ThumbstickStart", STICK_REACH * 2, 0.8, stick).Visible = false
	round("ThumbstickEnd", STICK_REACH, 0.4, stick).Visible = false
	local jump = round("JumpButton", 70, 0.7, frame)
	jump.Text = ""
	jump.AutoButtonColor = false
	-- An arrow up: two bars that meet at the top.
	for _, side in { -1, 1 } do
		local bar = Instance.new("Frame")
		bar.Name = "Arrow"
		bar.AnchorPoint = Vector2.new(0.5, 0.5)
		bar.Position = UDim2.fromScale(0.5 + side * 0.115, 0.5)
		bar.Size = UDim2.fromScale(0.38, 0.09)
		bar.Rotation = side * 45
		bar.BorderSizePixel = 0
		bar.BackgroundColor3 = Color3.new(1, 1, 1)
		bar.BackgroundTransparency = 0.1
		bar.Parent = jump
	end
	jump.InputBegan:Connect(function(input)
		if input.UserInputType == Enum.UserInputType.Touch and Controls.enabled then
			fingers.jump = true
			held.jump = true
			jump.BackgroundTransparency = 0.4
		end
	end)
	jump.InputEnded:Connect(function(input)
		if input.UserInputType == Enum.UserInputType.Touch then
			jump.BackgroundTransparency = 0.7
			-- Not when the controls went away under the finger: whatever jumps
			-- since then isn't its doing.
			if fingers.jump then
				letGoOfJump()
			end
		end
	end)
	placeJump(gui, jump)
	gui:GetPropertyChangedSignal("AbsoluteSize"):Connect(function()
		placeJump(gui, jump)
	end)
	gui.Parent = player:WaitForChild("PlayerGui")
	return gui
end

-- Up while the player plays by touch and the controls are on. A phone has no
-- keyboard to be playing with, but it can have a gamepad.
syncTouchGui = function()
	local last = UserInputService:GetLastInputType()
	local byTouch = UserInputService.TouchEnabled
		and not UserInputService:GetGamepadConnected(last)
		and (last == Enum.UserInputType.Touch or not UserInputService.KeyboardEnabled)
	if byTouch and not touchGui then
		touchGui = buildTouchGui()
	end
	if touchGui then
		touchGui.Enabled = byTouch and Controls.enabled and GuiService.TouchControlsEnabled
		if not touchGui.Enabled then
			letGoOfStick()
			if fingers.jump then
				letGoOfJump()
			end
		end
	end
end

local function overStick(at)
	if not (touchGui and touchGui.Enabled) then
		return false
	end
	local stick = touchGui.TouchControlFrame.DynamicThumbstickFrame
	local from = at - stick.AbsolutePosition
	local size = stick.AbsoluteSize
	return from.X >= 0 and from.Y >= 0 and from.X <= size.X and from.Y <= size.Y
end

UserInputService.TouchStarted:Connect(function(input, processed)
	syncTouchGui()
	if processed or GuiService.MenuIsOpen then
		return
	end
	local at = flat(input)
	if not fingers.move and overStick(at) then
		fingers.move, fingers.from = input, at
		showStick(at)
	elseif #fingers.look < 2 then
		table.insert(fingers.look, { input = input, at = at })
	end
end)

UserInputService.TouchMoved:Connect(function(input)
	local at = flat(input)
	if input == fingers.move then
		local push = at - fingers.from
		touch.move = if push.Magnitude < STICK_REST
			then Vector2.zero
			else push.Unit * math.min(push.Magnitude / STICK_REACH, 1)
		showStick(at)
		return
	end
	local one, two = fingers.look[1], fingers.look[2]
	local moved = if one and one.input == input then one elseif two and two.input == input then two else nil
	if not moved then
		return
	end
	if two then
		local apart = (one.at - two.at).Magnitude
		moved.at = at
		local now = (one.at - two.at).Magnitude
		if apart > 1 and now > 1 then
			touch.pinch *= apart / now
		end
	else
		touch.look += at - moved.at
		moved.at = at
	end
end)

UserInputService.TouchEnded:Connect(function(input)
	if input == fingers.move then
		letGoOfStick()
	end
	for i, finger in fingers.look do
		if finger.input == input then
			table.remove(fingers.look, i)
			break
		end
	end
end)

UserInputService.LastInputTypeChanged:Connect(function()
	syncTouchGui()
end)
UserInputService.GamepadDisconnected:Connect(function()
	syncTouchGui()
end)
GuiService:GetPropertyChangedSignal("TouchControlsEnabled"):Connect(function()
	syncTouchGui()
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
task.spawn(syncTouchGui)
ContextActionService:BindActionAtPriority(
	"LocalRunGamepadLook",
	stickAction("look"),
	false,
	Enum.ContextActionPriority.Medium.Value,
	Enum.KeyCode.Thumbstick2
)
-- Under Server Authority the controls move the character in the
-- simulation, as the inputs the server runs it with: a Humanoid:Move from
-- a render step does nothing there (the ServerAuthority golden's
-- `move_*_distance`).
if workspace.AuthorityMode == Enum.AuthorityMode.Server then
	RunService:BindToSimulation(steer, Enum.StepFrequency.Hz60)
else
	RunService:BindToRenderStep("LocalRunControls", Enum.RenderPriority.Input.Value, steer)
end
RunService:BindToRenderStep("LocalRunCamera", Enum.RenderPriority.Camera.Value, update)

return PlayerModule
