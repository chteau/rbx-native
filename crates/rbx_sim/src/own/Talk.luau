-- Players talking to one another: a button with phrases that are always
-- there, a line to write in when the game filters text, and the last things
-- said, which fade while nobody needs them.

local Players = game:GetService("Players")
local TextChatService = game:GetService("TextChatService")
local UserInputService = game:GetService("UserInputService")
local StarterGui = game:GetService("StarterGui")

local Theme = import("Theme")
local Make = import("Make")
local Together = import("Multiplayer")
local Phrases = import("Phrases")
local T, new = Theme.T, Make.new

local setup = host.setup
local CENTER = Vector2.new(0.5, 0.5)
local MIDDLE = UDim2.fromScale(0.5, 0.5)
local WIDTH = 340
local MOST = 7
local STAY = 9

local Talk = { off = false }

local screen, canvas, button, panel, feed, box
local remote = nil
local lines = {} -- { label, at }, oldest first
local opened = false
local order = 0

local function texts()
	return remote ~= nil and remote:GetAttribute("Text") == true
end

local function fade()
	local now = os.clock()
	for _, line in lines do
		local gone = not opened and now - line.at > STAY
		if gone ~= line.gone then
			line.gone = gone
			Theme.tween(line.label, 0.4, { GroupTransparency = if gone then 1 else 0 })
		end
	end
end

local function escaped(text)
	return (string.gsub(text, "[&<>]", { ["&"] = "&amp;", ["<"] = "&lt;", [">"] = "&gt;" }))
end

-- Adds a line: who said it, and what.
local function say(who, text)
	if not feed or Talk.off then
		return
	end
	order += 1
	local accent = Theme.get("Accent")
	local name = if who ~= "" then `<font color="#{accent:ToHex()}"><b>{escaped(who)}</b></font>  ` else ""
	local label = new("CanvasGroup", {
		Name = "Line",
		AutomaticSize = Enum.AutomaticSize.Y,
		Size = UDim2.new(1, 0, 0, 0),
		BackgroundColor3 = T.Background,
		BackgroundTransparency = 0.35,
		GroupTransparency = 1,
		LayoutOrder = order,
		Parent = feed,
	}, {
		Make.corner(0.7),
		Make.pad(12, 6),
		Make.text(name .. escaped(text), 15, T.Text, nil, {
			AutomaticSize = Enum.AutomaticSize.Y,
			Size = UDim2.new(1, 0, 0, 0),
			RichText = true,
			TextWrapped = true,
			TextTruncate = Enum.TextTruncate.None,
		}),
	})
	Theme.tween(label, 0.25, { GroupTransparency = 0 })
	table.insert(lines, { label = label, at = os.clock(), gone = false })
	if #lines > MOST then
		table.remove(lines, 1).label:Destroy()
	end
	task.delay(STAY + 0.1, fade)
end

local function hears()
	return not Talk.off and StarterGui:GetCoreGuiEnabled(Enum.CoreGuiType.Chat)
end

local function setOpen(on)
	if opened == on or not panel then
		return
	end
	opened = on
	fade()
	if on then
		panel.Visible = true
		-- A phone's keyboard isn't ours to bring up.
		box.Visible = texts() and not setup.touch
	elseif box:IsFocused() then
		box:ReleaseFocus()
	end
	Theme.tween(panel, 0.2, { GroupTransparency = if on then 0 else 1 })
	Theme.tween(panel.Move, 0.25, { Scale = if on then 1 else 0.94 }, Enum.EasingStyle.Back)
	if not on then
		task.delay(if Theme.still then 0 else 0.2, function()
			if panel and not opened then
				panel.Visible = false
			end
		end)
	end
end
Talk.close = function()
	setOpen(false)
end

local function build()
	button = new("TextButton", {
		Name = "TalkButton",
		BackgroundColor3 = if Theme.style == "Classic" then T.Surface else T.Background,
		BackgroundTransparency = T.SurfaceTransparency,
		Parent = canvas,
	}, { Make.corner(if Theme.style == "Classic" then 1 else 1.2), Make.line(0.88) })
	local side = if setup.touch then 48 else 44
	-- Beside the menu's own button, which each style has a place for.
	local edge, top = if Theme.style == "Classic" then 14 else 16, if Theme.style == "Classic" then 8 else 16
	button.Position = UDim2.fromOffset(edge + side + 8, top)
	button.Size = UDim2.fromOffset(side, side)
	local icon = Make.icon("chat", 23, T.Text, { AnchorPoint = CENTER, Position = MIDDLE, Parent = button })
	Make.states(button, function(state)
		Theme.tween(icon, 0.15, { ImageColor3 = if state == "Idle" then T.Text else T.Accent })
	end, function()
		setOpen(not opened)
	end)

	local column = new("Frame", {
		Name = "Column",
		BackgroundTransparency = 1,
		Position = UDim2.fromOffset(edge, top + side + 8),
		Size = UDim2.new(0, WIDTH, 0, 0),
		AutomaticSize = Enum.AutomaticSize.Y,
		Parent = canvas,
	}, { Make.list(8) })
	panel = new("CanvasGroup", {
		Name = "Say",
		AutomaticSize = Enum.AutomaticSize.Y,
		Size = UDim2.new(1, 0, 0, 0),
		BackgroundColor3 = if Theme.style == "Classic" then T.Surface else T.Background,
		BackgroundTransparency = T.SurfaceTransparency,
		GroupTransparency = 1,
		Visible = false,
		LayoutOrder = 1,
		Parent = column,
	}, { Make.corner(1.1), Make.pad(12), Make.list(10), new("UIScale", { Name = "Move", Scale = 0.94 }) })
	local chips = new("Frame", {
		Name = "Phrases",
		BackgroundTransparency = 1,
		AutomaticSize = Enum.AutomaticSize.Y,
		Size = UDim2.new(1, 0, 0, 0),
		LayoutOrder = 1,
		Parent = panel,
	}, { Make.list(6, true, { Wraps = true }) })
	for at, phrase in Phrases.say do
		local chip = new("TextButton", {
			Name = phrase,
			AutomaticSize = Enum.AutomaticSize.X,
			Size = UDim2.fromOffset(0, if setup.touch then 38 else 32),
			BackgroundColor3 = T.Raised,
			BackgroundTransparency = 0.1,
			Text = phrase,
			TextSize = 14,
			TextColor3 = T.Text,
			FontFace = T.Weight(Enum.FontWeight.SemiBold),
			LayoutOrder = at,
			Parent = chips,
		}, { Make.round(), Make.pad(13, 0) })
		Make.states(chip, function(state)
			Theme.tween(chip, 0.15, {
				BackgroundColor3 = if state == "Idle" then T.Raised else T.Accent,
				TextColor3 = if state == "Idle" then T.Text else T.AccentText,
			})
		end, function()
			if remote then
				remote:FireServer("Say", at)
			end
			setOpen(false)
		end)
	end
	box = new("TextBox", {
		Name = "Write",
		Size = UDim2.new(1, 0, 0, 38),
		BackgroundColor3 = T.Line,
		BackgroundTransparency = 0.92,
		Text = "",
		PlaceholderText = "Write something, then press Enter",
		PlaceholderColor3 = T.Muted,
		TextSize = 15,
		TextColor3 = T.Text,
		TextXAlignment = Enum.TextXAlignment.Left,
		FontFace = T.Weight(Enum.FontWeight.Medium),
		ClearTextOnFocus = false,
		LayoutOrder = 2,
		Parent = panel,
	}, { Make.corner(0.8), Make.pad(12, 0) })
	box.FocusLost:Connect(function(entered)
		local text = string.match(box.Text, "^%s*(.-)%s*$")
		if not entered or text == "" then
			return
		end
		box.Text = ""
		setOpen(false)
		local channels = TextChatService:FindFirstChild("TextChannels")
		local general = channels and channels:FindFirstChild("RBXGeneral")
		if general then
			general:SendAsync(text)
		end
	end)
	feed = new("Frame", {
		Name = "Feed",
		BackgroundTransparency = 1,
		AutomaticSize = Enum.AutomaticSize.Y,
		Size = UDim2.new(1, 0, 0, 0),
		LayoutOrder = 2,
		Parent = column,
	}, { Make.list(4) })
end

function Talk.build()
	if not Together.on then
		return
	end
	screen, canvas = Make.screen("Talk", 11)
	build()
end

function Talk.destroy()
	if screen then
		screen:Destroy()
	end
	screen, panel, button, feed, box = nil, nil, nil, nil, nil
	table.clear(lines)
	opened = false
end

function Talk.update(state)
	if screen then
		local now = Together.now.state
		local up = state.topbar and hears() and remote ~= nil and (now == "Hosting" or now == "Playing")
		screen.Enabled = up
		if not up then
			setOpen(false)
		end
	end
end

-- The menu covers it.
function Talk.dim(on)
	if canvas then
		canvas.Visible = not on
	end
	if on then
		setOpen(false)
	end
end

-- A key the game left: "/" is where the text goes.
function Talk.key(name)
	if name == "Slash" and screen and screen.Enabled and not opened then
		setOpen(true)
		if box.Visible then
			-- After this very key, which would be the first thing written.
			task.defer(function()
				box:CaptureFocus()
			end)
		end
		return true
	end
	return false
end

function Talk.report(userId, reason)
	if remote then
		remote:FireServer("Report", userId, reason)
	end
end

local function listen(made)
	remote = made
	made.OnClientEvent:Connect(function(kind, userId, at)
		local player = Players:GetPlayerByUserId(userId)
		local phrase = Phrases.say[at]
		if kind ~= "Say" or not player or not phrase or Together.muted[userId] or not hears() then
			return
		end
		say(player.DisplayName, phrase)
		local head = player.Character and player.Character:FindFirstChild("Head")
		if head then
			TextChatService:DisplayBubble(head, phrase)
		end
	end)
	-- A chat window of the game's own shows its messages itself.
	TextChatService.MessageReceived:Connect(function(message)
		local source = message.TextSource
		local window = TextChatService:FindFirstChildOfClass("ChatWindowConfiguration")
		if not source or not hears() or (window and not window.Enabled) then
			return
		end
		local player = Players:GetPlayerByUserId(source.UserId)
		say(if player then player.DisplayName else source.Name, message.Text)
	end)
end

-- The place, and the remote with it, comes from the host a little later.
function Talk.start(ready)
	if not Together.on then
		return
	end
	task.spawn(function()
		local storage = nil
		while not storage do
			storage = game:FindFirstChildOfClass("RobloxReplicatedStorage")
			task.wait(0.25)
		end
		listen(storage:WaitForChild("Talk"))
		ready()
	end)
	UserInputService.InputBegan:Connect(function(input, processed)
		if opened and not processed and input.UserInputType == Enum.UserInputType.MouseButton1 then
			setOpen(false)
		end
	end)
end

return Talk
