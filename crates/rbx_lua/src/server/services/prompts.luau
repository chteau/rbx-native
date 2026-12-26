--!nonstrict
-- ProximityPrompt and ProximityPromptService. Our own, from the creator
-- docs: on a client, each frame the enabled prompts in the workspace within
-- MaxActivationDistance of the character (and in sight of the camera when
-- RequiresLineOfSight) are candidates; OnePerButton keeps the closest per
-- key, OneGlobally the closest of all, AlwaysShow every one, up to
-- MaxPromptsVisible. A shown prompt fires PromptShown (and PromptHidden when
-- it goes), and with the Default style gets a BillboardGui in the
-- ProximityPrompts ScreenGui, kept in CoreGui as Roblox does, out of the
-- game's PlayerGui. Its key (or InputHoldBegin) holds it:
-- PromptButtonHoldBegan, Triggered once HoldDuration has passed (at once
-- when it is 0), TriggerEnded and PromptButtonHoldEnded on release; each
-- reaches the server, where the prompt's and the service's signals fire
-- with the player. InputHoldBegin from a server script holds the prompt
-- there, shown to anyone or not, and the signals fire with no player.
local host = ...

local Players = game:GetService("Players")
local UserInputService = game:GetService("UserInputService")
local TextService = game:GetService("TextService")

local M = {}

local PROMPT_SIGNALS = {
	Triggered = true,
	TriggerEnded = true,
	PromptButtonHoldBegan = true,
	PromptButtonHoldEnded = true,
	PromptShown = true,
	PromptHidden = true,
	IndicatorShown = true,
	IndicatorHidden = true,
}

-- Client state: the prompts in the workspace, the ones shown (with their
-- billboard), the ones showing only their indicator, and the hold in
-- progress.
local known = {}
-- The known prompts' ids, for `host.prompts_near`, and back.
local ids = {}
local byId = {}
local shown = {}
local indicated = {}
local nearby = {}
-- The prompts within their MaxActivationDistance this frame, seen or not.
local inReach = {}
local holding
local watching = false
local screen

local function service()
	return game:GetService("ProximityPromptService")
end

local function fire(prompt, name, ...)
	host.fire(host.id(prompt), name, ...)
	host.fire(host.id(service()), name == "Triggered" and "PromptTriggered"
		or name == "TriggerEnded" and "PromptTriggerEnded"
		or name, prompt, ...)
end

local function position(prompt)
	local parent = prompt.Parent
	if not parent then
		return nil
	elseif parent:IsA("Attachment") then
		return parent.WorldPosition, parent.Parent
	elseif parent:IsA("BasePart") then
		return parent.Position, parent
	elseif parent:IsA("Model") then
		return parent:GetPivot().Position, parent
	end
	return nil
end

local function know(d)
	if d:IsA("ProximityPrompt") and not known[d] then
		local id = host.id(d)
		known[d] = id
		byId[id] = d
		ids = nil
	end
end

local function watch()
	watching = true
	for _, d in workspace:GetDescendants() do
		know(d)
	end
	workspace.DescendantAdded:Connect(know)
	workspace.DescendantRemoving:Connect(function(d)
		local id = known[d]
		if id then
			known[d] = nil
			byId[id] = nil
			ids = nil
		end
	end)
end

-- The default look: a dark rounded card with the key in a ring on the
-- left, the object over the action on the right.
local function billboard(prompt, adornee)
	if not screen or not screen.Parent then
		screen = Instance.new("ScreenGui")
		screen.Name = "ProximityPrompts"
		screen.ResetOnSpawn = false
		screen.Parent = game:GetService("CoreGui")
	end
	local action = prompt.ActionText
	local object = prompt.ObjectText
	local actionWidth = TextService:GetTextSize(action, 19, Enum.Font.GothamMedium, Vector2.new(1000, 72)).X
	local objectWidth = TextService:GetTextSize(object, 14, Enum.Font.GothamMedium, Vector2.new(1000, 72)).X
	local width = 72 + math.max(actionWidth, objectWidth) + 24

	local gui = Instance.new("BillboardGui")
	gui.Name = "Prompt"
	gui.AlwaysOnTop = true
	gui.Active = true
	gui.Size = UDim2.fromOffset(width, 72)
	gui.SizeOffset = Vector2.new(prompt.UIOffset.X / width, prompt.UIOffset.Y / 72)
	gui.Adornee = adornee

	local card = Instance.new("Frame")
	card.Name = "Frame"
	card.Size = UDim2.fromScale(1, 1)
	card.BackgroundColor3 = Color3.new(0.07, 0.07, 0.07)
	card.BackgroundTransparency = 0.2
	card.BorderSizePixel = 0
	card.Parent = gui
	Instance.new("UICorner", card).CornerRadius = UDim.new(0, 9)

	local ring = Instance.new("Frame")
	ring.Name = "Key"
	ring.AnchorPoint = Vector2.new(0.5, 0.5)
	ring.Position = UDim2.fromOffset(36, 36)
	ring.Size = UDim2.fromOffset(40, 40)
	ring.BackgroundTransparency = 1
	ring.Parent = card
	Instance.new("UICorner", ring).CornerRadius = UDim.new(0.5, 0)
	local stroke = Instance.new("UIStroke", ring)
	stroke.Color = Color3.new(1, 1, 1)
	stroke.Thickness = 2

	local key = Instance.new("TextLabel")
	key.Name = "KeyLabel"
	key.Size = UDim2.fromScale(1, 1)
	key.BackgroundTransparency = 1
	key.Font = Enum.Font.GothamMedium
	key.TextSize = 20
	key.TextColor3 = Color3.new(1, 1, 1)
	key.Text = UserInputService:GetStringForKeyCode(prompt.KeyboardKeyCode):upper()
	key.Parent = ring

	local progress = Instance.new("Frame")
	progress.Name = "Progress"
	progress.AnchorPoint = Vector2.new(0, 1)
	progress.Position = UDim2.new(0, 0, 1, 6)
	progress.Size = UDim2.fromOffset(0, 3)
	progress.BackgroundColor3 = Color3.new(1, 1, 1)
	progress.BorderSizePixel = 0
	progress.Parent = ring

	local label = function(name, text, size, color, y)
		local l = Instance.new("TextLabel")
		l.Name = name
		l.Position = UDim2.fromOffset(72, y)
		l.Size = UDim2.new(1, -84, 0, size + 4)
		l.BackgroundTransparency = 1
		l.Font = Enum.Font.GothamMedium
		l.TextSize = size
		l.TextColor3 = color
		l.TextXAlignment = Enum.TextXAlignment.Left
		l.Text = text
		l.Parent = card
	end
	if object ~= "" then
		label("ObjectText", object, 14, Color3.new(0.7, 0.7, 0.7), 14)
		label("ActionText", action, 19, Color3.new(1, 1, 1), 34)
	else
		label("ActionText", action, 19, Color3.new(1, 1, 1), 24)
	end
	gui.Parent = screen
	return gui
end

local function remote(phase, prompt)
	host.send_drag(phase, prompt, nil, {})
end

local function endHold()
	local hold = holding
	holding = nil
	if not hold then
		return
	end
	local player = Players.LocalPlayer
	if hold.triggered then
		fire(hold.prompt, "TriggerEnded", player)
		remote("prompt_trigger_end", hold.prompt)
	end
	if hold.prompt.HoldDuration > 0 then
		fire(hold.prompt, "PromptButtonHoldEnded", player)
		remote("prompt_hold_end", hold.prompt)
	end
	-- `true` for a prompt of Style Custom, whose card is the place's own.
	local ui = shown[hold.prompt]
	local bar = typeof(ui) == "Instance" and ui:FindFirstChild("Progress", true)
	if bar then
		bar.Size = UDim2.fromOffset(0, 3)
	end
end

local function trigger(hold)
	hold.triggered = true
	fire(hold.prompt, "Triggered", Players.LocalPlayer)
	remote("prompt_trigger", hold.prompt)
end

local function beginHold(prompt)
	if holding or not shown[prompt] or not prompt.Enabled then
		return
	end
	holding = { prompt = prompt, start = host.clock(), triggered = false }
	if prompt.HoldDuration > 0 then
		fire(prompt, "PromptButtonHoldBegan", Players.LocalPlayer)
		remote("prompt_hold_begin", prompt)
	else
		trigger(holding)
	end
end

-- A server script's own holds: nobody is behind them, so the prompt's and
-- the service's signals fire with no player.
local serverHolds = {}

local function serverBegin(prompt)
	if serverHolds[prompt] or not prompt.Enabled then
		return
	end
	local hold = { triggered = false }
	serverHolds[prompt] = hold
	local function trigger()
		if serverHolds[prompt] == hold and prompt.Parent then
			hold.triggered = true
			fire(prompt, "Triggered", nil)
		end
	end
	if prompt.HoldDuration > 0 then
		fire(prompt, "PromptButtonHoldBegan", nil)
		task.delay(prompt.HoldDuration, trigger)
	else
		trigger()
	end
end

local function serverEnd(prompt)
	local hold = serverHolds[prompt]
	if not hold then
		return
	end
	serverHolds[prompt] = nil
	if hold.triggered then
		fire(prompt, "TriggerEnded", nil)
	end
	if prompt.HoldDuration > 0 then
		fire(prompt, "PromptButtonHoldEnded", nil)
	end
end

local function hide(prompt)
	if holding and holding.prompt == prompt then
		endHold()
	end
	local ui = shown[prompt]
	shown[prompt] = nil
	if typeof(ui) == "Instance" then
		ui:Destroy()
	end
	host.fire(host.id(prompt), "PromptHidden")
	host.fire(host.id(service()), "PromptHidden", prompt)
end

local function candidates()
	local player = Players.LocalPlayer
	local character = player and player.Character
	local root = character and character:FindFirstChild("HumanoidRootPart")
	local camera = workspace.CurrentCamera
	if not root or not camera then
		return {}
	end
	local list = {}
	nearby = {}
	if not ids then
		ids = {}
		for _, id in known do
			table.insert(ids, id)
		end
	end
	-- Only the prompts that may be in reach: checking every one in Luau
	-- each frame cost a city with thousands of them most of the frame.
	local here = root.Position
	for _, id in host.prompts_near(ids, here.X, here.Y, here.Z) do
		local prompt = byId[id]
		local at, parent = nil, nil
		if prompt.Enabled and prompt:IsDescendantOf(workspace) then
			at, parent = position(prompt)
		end
		local distance = at and (at - root.Position).Magnitude
		if distance and distance <= prompt.MaxIndicatorDistance then
			nearby[prompt] = true
		end
		if distance and distance <= prompt.MaxActivationDistance then
			inReach[prompt] = true
			local _, onScreen = camera:WorldToViewportPoint(at)
			local visible = onScreen
			if visible and prompt.RequiresLineOfSight then
				local params = RaycastParams.new()
				-- An NPC's own body doesn't hide its prompt: a root sits
				-- inside its torso, and its limbs move across the line.
				local body = parent and parent:FindFirstAncestorOfClass("Model")
				if body and not body:FindFirstChildOfClass("Humanoid") then
					body = nil
				end
				params.FilterDescendantsInstances = { character, parent, body }
				-- The sight line collides as the prompt's CollisionGroup does.
				params.CollisionGroup = prompt.CollisionGroup
				local from = camera.CFrame.Position
				visible = workspace:Raycast(from, at - from, params) == nil
			end
			if visible then
				table.insert(list, { prompt = prompt, distance = distance })
			end
		end
	end
	table.sort(list, function(a, b)
		return a.distance < b.distance
	end)
	local chosen, keys, global = {}, {}, false
	local most = service().MaxPromptsVisible
	for _, c in list do
		local exclusivity = c.prompt.Exclusivity
		local key = c.prompt.KeyboardKeyCode
		local take = if exclusivity == Enum.ProximityPromptExclusivity.AlwaysShow
			then true
			elseif exclusivity == Enum.ProximityPromptExclusivity.OneGlobally then not global and next(keys) == nil
			else not keys[key] and not global
		if take and #chosen < most then
			table.insert(chosen, c.prompt)
			keys[key] = true
			if exclusivity == Enum.ProximityPromptExclusivity.OneGlobally then
				global = true
			end
		end
	end
	return chosen
end

-- A prompt within its MaxIndicatorDistance but not shown shows its
-- indicator: IndicatorShown when that starts, IndicatorHidden when it
-- stops (the prompt shown, or out of range).
local function indicators(wanted)
	for prompt in nearby do
		if not wanted[prompt] and not indicated[prompt] then
			indicated[prompt] = true
			host.fire(host.id(prompt), "IndicatorShown")
			host.fire(host.id(service()), "IndicatorShown", prompt)
		end
	end
	for prompt in indicated do
		if wanted[prompt] or not nearby[prompt] then
			indicated[prompt] = nil
			host.fire(host.id(prompt), "IndicatorHidden")
			host.fire(host.id(service()), "IndicatorHidden", prompt)
		end
	end
end

-- Once a frame on a client.
function M.step()
	if host.server() or not Players.LocalPlayer then
		return
	end
	if not watching and game:IsLoaded() then
		watch()
	end
	if next(known) == nil and next(shown) == nil and next(indicated) == nil then
		return
	end
	local wanted = {}
	nearby = {}
	inReach = {}
	if service().Enabled then
		for _, prompt in candidates() do
			wanted[prompt] = true
		end
	end
	-- The prompt being held stays up while it's in reach: a sight line
	-- crossing an animated NPC's limbs, or a closer prompt on the same key,
	-- doesn't cut the hold short.
	if holding and shown[holding.prompt] and inReach[holding.prompt] and holding.prompt.Enabled then
		wanted[holding.prompt] = true
	end
	indicators(wanted)
	for prompt in shown do
		if not wanted[prompt] then
			hide(prompt)
		end
	end
	for prompt in wanted do
		if not shown[prompt] then
			local ui = prompt.Style == Enum.ProximityPromptStyle.Default and billboard(prompt, prompt.Parent)
			shown[prompt] = ui or true
			local kind = UserInputService:GetLastInputType()
			host.fire(host.id(prompt), "PromptShown", kind)
			host.fire(host.id(service()), "PromptShown", prompt, kind)
		end
	end
	local hold = holding
	if hold and not hold.triggered and hold.prompt.HoldDuration > 0 then
		local done = (host.clock() - hold.start) / hold.prompt.HoldDuration
		local ui = shown[hold.prompt]
		local bar = typeof(ui) == "Instance" and ui:FindFirstChild("Progress", true)
		if bar then
			bar.Size = UDim2.fromOffset(40 * math.min(done, 1), 3)
		end
		if done >= 1 then
			trigger(hold)
		end
	end
end

function M.input(input, processed)
	if host.server() or input.UserInputType ~= Enum.UserInputType.Keyboard then
		return
	end
	if input.UserInputState == Enum.UserInputState.Begin then
		if processed then
			return
		end
		for prompt in shown do
			if prompt.KeyboardKeyCode == input.KeyCode then
				beginHold(prompt)
				return
			end
		end
	elseif input.UserInputState == Enum.UserInputState.End then
		if holding and holding.prompt.KeyboardKeyCode == input.KeyCode then
			endHold()
		end
	end
end

-- A client's hold or trigger arriving at the server.
function M.remote(player, phase, prompt)
	local name = ({
		prompt_hold_begin = "PromptButtonHoldBegan",
		prompt_hold_end = "PromptButtonHoldEnded",
		prompt_trigger = "Triggered",
		prompt_trigger_end = "TriggerEnded",
	})[phase]
	if name then
		fire(prompt, name, player)
	end
end

local METHODS = {
	InputHoldBegin = function(self)
		if host.server() then
			serverBegin(self)
		else
			beginHold(self)
		end
	end,
	InputHoldEnd = function(self)
		if host.server() then
			serverEnd(self)
		elseif holding and holding.prompt == self then
			endHold()
		end
	end,
}

local SERVICE_SIGNALS = {
	PromptShown = true,
	PromptHidden = true,
	PromptTriggered = true,
	PromptTriggerEnded = true,
	PromptButtonHoldBegan = true,
	PromptButtonHoldEnded = true,
	IndicatorShown = true,
	IndicatorHidden = true,
}

function M.member(class, id, key)
	if class == "ProximityPromptService" then
		if SERVICE_SIGNALS[key] then
			return host.signal(id, key), true
		end
		return nil, false
	end
	if PROMPT_SIGNALS[key] then
		return host.signal(id, key), true
	end
	local f = METHODS[key]
	return f, f ~= nil
end

return M
