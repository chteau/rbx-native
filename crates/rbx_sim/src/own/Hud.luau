-- What stays on screen while playing. Here the Classic style's menu button,
-- health and hotbar, and the player list both styles have; `Tools` has the
-- other style's.

local RunService = game:GetService("RunService")

local Theme = import("Theme")
local Make = import("Make")
local Pages = import("Pages")
local T, new = Theme.T, Make.new

local setup = host.setup
local CENTER = Vector2.new(0.5, 0.5)
local MIDDLE = UDim2.fromScale(0.5, 0.5)

local Hud = { parts = {} }

local screen, canvas, size
local updates = {}

local function panel(properties, children)
	children = children or {}
	table.insert(children, Make.corner())
	table.insert(children, Make.line(0.88))
	properties.BackgroundColor3 = T.Surface
	properties.BackgroundTransparency = T.SurfaceTransparency
	return new("Frame", properties, children)
end

-- The menu button ----------------------------------------------------------

local function menuButton(open)
	local side = if setup.touch then 48 else 44
	local button = new("TextButton", {
		Name = "MenuButton",
		Position = UDim2.fromOffset(14, 8),
		Size = UDim2.fromOffset(side, side),
		BackgroundColor3 = T.Surface,
		BackgroundTransparency = T.SurfaceTransparency,
		Parent = canvas,
	}, { Make.corner(), Make.line(0.86) })
	local icon = Make.icon("menu", 22, T.Text, { AnchorPoint = CENTER, Position = MIDDLE, Parent = button })
	local scale = new("UIScale", { Parent = button })
	Make.states(button, function(state)
		Theme.tween(scale, 0.25, { Scale = if state == "Down" then 0.9 elseif state == "Hover" then 1.08 else 1 }, Enum.EasingStyle.Back)
		Theme.tween(button, 0.18, { BackgroundColor3 = if state == "Idle" then T.Surface else T.Accent })
		Theme.tween(icon, 0.18, { ImageColor3 = if state == "Idle" then T.Text else T.AccentText })
	end, open)
	Hud.parts.TopBar = button
	table.insert(updates, function(state)
		button.Visible = state.topbar and not Hud.off.TopBar
	end)
end

-- Health -------------------------------------------------------------------

local function health()
	local bar = new("Frame", {
		Name = "Health",
		AnchorPoint = Vector2.new(1, 0),
		Position = UDim2.new(1, -16, 0, 12),
		Size = UDim2.fromOffset(190, 14),
		BackgroundColor3 = T.Surface,
		BackgroundTransparency = 1,
		Visible = false,
		Parent = canvas,
	}, { Make.round() })
	local line = Make.line(1)
	line.Parent = bar
	local clip = new("CanvasGroup", { BackgroundTransparency = 1, GroupTransparency = 1, Position = UDim2.fromOffset(3, 3), Size = UDim2.new(1, -6, 1, -6), Parent = bar }, { Make.round() })
	-- What was just lost stays a moment, then drains away.
	local lost = new("Frame", { Size = UDim2.fromScale(1, 1), BackgroundColor3 = T.Text, BackgroundTransparency = 0.25, Parent = clip }, { Make.round() })
	local fill = new("Frame", { Size = UDim2.fromScale(1, 1), BackgroundColor3 = T.Good, Parent = clip }, {
		Make.round(),
		new("UIGradient", { Rotation = 90, Color = ColorSequence.new(Color3.new(1, 1, 1), Color3.fromRGB(196, 196, 196)) }),
	})
	local scale = new("UIScale", { Parent = bar })
	local visible = false
	local before = 1
	local function appear(on)
		if on == visible then
			return
		end
		visible = on
		bar.Visible = true
		Theme.tween(bar, 0.3, { BackgroundTransparency = if on then T.SurfaceTransparency else 1 })
		Theme.tween(line, 0.3, { Transparency = if on then 0.86 else 1 })
		local tween = Theme.tween(clip, 0.3, { GroupTransparency = if on then 0 else 1 })
		if tween then
			tween.Completed:Once(function()
				bar.Visible = visible
			end)
		else
			bar.Visible = on
		end
	end
	Hud.parts.Health = bar
	table.insert(updates, function(state)
		local now = state.health
		local share = if now and now.max > 0 then math.clamp(now.now / now.max, 0, 1) else 1
		appear(now ~= nil and share < 0.999 and not Hud.off.Health)
		if share == before then
			return
		end
		Theme.tween(fill, 0.2, {
			Size = UDim2.fromScale(share, 1),
			BackgroundColor3 = if share > 0.5 then T.Good elseif share > 0.25 then Color3.fromRGB(255, 184, 77) else T.Danger,
		})
		Theme.tween(lost, 0.6, { Size = UDim2.fromScale(share, 1) }, nil, nil, if share < before then 0.25 else 0)
		if share < before and not Theme.still then
			scale.Scale = 1.08
			Theme.tween(scale, 0.35, { Scale = 1 }, Enum.EasingStyle.Back)
		end
		before = share
	end)
end

-- The hotbar ---------------------------------------------------------------

local function hotbar()
	local side, gap = 58, 4
	local bar = new("Frame", {
		Name = "Hotbar",
		BackgroundTransparency = 1,
		AnchorPoint = Vector2.new(0.5, 1),
		Position = UDim2.new(0.5, 0, 1, -8),
		Size = UDim2.fromOffset(0, side),
		Parent = canvas,
	})
	local caption = Make.text("", 17, T.Text, Enum.FontWeight.Bold, {
		Name = "Caption",
		AnchorPoint = Vector2.new(0.5, 1),
		Position = UDim2.new(0.5, 0, 0, -18),
		Size = UDim2.fromOffset(320, 24),
		TextXAlignment = Enum.TextXAlignment.Center,
		TextTransparency = 1,
		Parent = bar,
	})
	local shade = new("UIStroke", { Color = Color3.new(), Thickness = 1.5, Transparency = 1, Parent = caption })
	local slots = {}
	local captions = 0

	local function say(name)
		captions += 1
		local mine = captions
		caption.Text = name
		Theme.tween(caption, 0.15, { TextTransparency = 0 })
		Theme.tween(shade, 0.15, { Transparency = 0.55 })
		task.delay(1.6, function()
			if mine == captions and caption.Parent then
				Theme.tween(caption, 0.4, { TextTransparency = 1 })
				Theme.tween(shade, 0.4, { Transparency = 1 })
			end
		end)
	end

	local function make(at)
		local slot = { held = false, state = "Idle" }
		local frame = new("TextButton", {
			Name = `Slot{at}`,
			AnchorPoint = CENTER,
			Position = UDim2.new(0, (at - 1) * (side + gap) + side / 2, 0.5, 0),
			Size = UDim2.fromOffset(side, side),
			BackgroundColor3 = T.Surface,
			BackgroundTransparency = T.SurfaceTransparency,
			Parent = bar,
		}, { Make.corner(0.5) })
		local line = Make.line(0.88, 1)
		line.Parent = frame
		local icon = new("ImageLabel", { BackgroundTransparency = 1, AnchorPoint = CENTER, Position = MIDDLE, Size = UDim2.fromScale(0.72, 0.72), ScaleType = Enum.ScaleType.Fit, Parent = frame })
		local name = Make.text("", 13, T.Text, Enum.FontWeight.SemiBold, {
			AnchorPoint = CENTER,
			Position = MIDDLE,
			Size = UDim2.new(1, -10, 1, -20),
			TextWrapped = true,
			TextXAlignment = Enum.TextXAlignment.Center,
			Parent = frame,
		})
		if not setup.touch then
			Make.text(tostring(at % 10), 12, T.Muted, Enum.FontWeight.Bold, { Position = UDim2.fromOffset(7, 4), Size = UDim2.fromOffset(16, 14), Parent = frame })
		end
		local scale = new("UIScale", { Scale = if Theme.still then 1 else 0.6, Parent = frame })
		local function look()
			Theme.tween(frame, 0.28, {
				Position = UDim2.new(0, (at - 1) * (side + gap) + side / 2, 0.5, 0),
				BackgroundColor3 = if slot.held or slot.state ~= "Idle" then T.Raised else T.Surface,
			}, Enum.EasingStyle.Back)
			Theme.tween(line, 0.2, {
				Color = if slot.held then T.Accent else T.Line,
				Transparency = if slot.held then 0 elseif slot.state == "Hover" then 0.6 else 0.88,
				Thickness = if slot.held then 2.5 else 1,
			})
			Theme.tween(scale, 0.25, { Scale = if slot.state == "Down" then 0.92 elseif slot.state == "Hover" then 1.05 else 1 }, Enum.EasingStyle.Back)
		end
		Make.states(frame, function(state)
			slot.state = state
			look()
		end, function()
			host.request("Equip", at - 1)
		end)
		function slot.show(tool)
			if slot.icon ~= tool.icon or slot.name ~= tool.name then
				slot.icon, slot.name = tool.icon, tool.name
				icon.Image = tool.icon
				name.Text = if tool.icon == "" then tool.name else ""
			end
			if slot.held ~= tool.held then
				slot.held = tool.held
				look()
				if tool.held then
					say(tool.name)
				end
			end
		end
		function slot.remove()
			frame:Destroy()
		end
		return slot
	end

	Hud.parts.Hotbar = bar
	table.insert(updates, function(state)
		local tools = state.hotbar or {}
		local count = math.min(#tools, 10)
		bar.Visible = count > 0 and not Hud.off.Hotbar
		for at = #slots, count + 1, -1 do
			slots[at].remove()
			slots[at] = nil
		end
		for at = 1, count do
			slots[at] = slots[at] or make(at)
			slots[at].show(tools[at])
		end
		bar.Size = UDim2.fromOffset(math.max(count * (side + gap) - gap, 0), side)
	end)
end

-- Players and stats --------------------------------------------------------

local COLUMN = 74

local function playerList(classic)
	local list = panel({
		Name = "PlayerList",
		AnchorPoint = Vector2.new(1, 0),
		Position = UDim2.new(1, -16, 0, if classic then 38 else 18),
		AutomaticSize = Enum.AutomaticSize.Y,
		ClipsDescendants = true,
		Parent = canvas,
	}, { Make.pad(8), Make.list(2) })
	local rows = {}

	local function stats(state, player, height, heading)
		local cells = {}
		for at, name in state.stats or {} do
			table.insert(cells, Make.text(if heading then name else player.stats[at] or "", if heading then 12 else 15, if heading then T.Muted else T.Text, Enum.FontWeight.Bold, {
				AnchorPoint = Vector2.new(1, 0),
				Position = UDim2.new(1, -(#state.stats - at) * COLUMN - 8, 0, 0),
				Size = UDim2.fromOffset(COLUMN - 8, height),
				TextXAlignment = Enum.TextXAlignment.Right,
			}))
		end
		return cells
	end

	local function showList(state)
		for _, row in rows do
			row:Destroy()
		end
		table.clear(rows)
		local columns = #(state.stats or {})
		list.Size = UDim2.fromOffset(206 + columns * COLUMN, 0)
		if columns > 0 then
			table.insert(rows, new("Frame", { Name = "Heading", BackgroundTransparency = 1, Size = UDim2.new(1, 0, 0, 20), Parent = list }, stats(state, nil, 20, true)))
		end
		for order, player in state.players do
			local row = new("Frame", {
				Name = player.name,
				Size = UDim2.new(1, 0, 0, 36),
				BackgroundColor3 = T.Line,
				BackgroundTransparency = if order % 2 == 1 then 0.95 else 1,
				LayoutOrder = order,
				Parent = list,
			}, stats(state, player, 36))
			new("UICorner", { CornerRadius = UDim.new(0, 8), Parent = row })
			local disc = Pages.disc(player, 24)
			disc.Position = UDim2.fromOffset(6, 6)
			disc.Parent = row
			Make.text(player.display, 15, T.Text, Enum.FontWeight.SemiBold, { Position = UDim2.fromOffset(38, 0), Size = UDim2.new(1, -42 - columns * COLUMN, 1, 0), Parent = row })
			table.insert(rows, row)
		end
	end

	Hud.parts.PlayerList = list
	table.insert(updates, function(state)
		local players = state.players or {}
		local on = #players > 0 and size().X > 640 and not Hud.off.PlayerList and not Hud.folded
		-- Alone, the other style has readouts instead.
		list.Visible = on and (#players > 1 or classic and #(state.stats or {}) > 0)
		if list.Visible then
			showList(state)
		end
	end)
end

-- Frames a second, for whoever turned them on -----------------------------

local function speed()
	local label = Make.text("", 13, T.Muted, Enum.FontWeight.SemiBold, { Name = "Speed", Position = UDim2.fromOffset(78, 18), Size = UDim2.fromOffset(120, 44), Visible = false, Parent = canvas })
	local frames, since = 0, os.clock()
	local counting = RunService.RenderStepped:Connect(function()
		frames += 1
		if label.Visible and os.clock() - since >= 0.5 then
			label.Text = `{math.round(frames / (os.clock() - since))} FPS`
			frames, since = 0, os.clock()
		end
	end)
	label.Destroying:Connect(function()
		counting:Disconnect()
	end)
	table.insert(updates, function(state)
		label.Visible = state.settings ~= nil and state.settings.Stats == true
	end)
end

Hud.off = {}
Hud.folded = false

function Hud.build(open)
	screen, canvas, size = Make.screen("Hud", 10)
	table.clear(updates)
	table.clear(Hud.parts)
	local classic = Theme.style == "Classic"
	if classic then
		menuButton(open)
		health()
		hotbar()
	else
		import("Tools")(Hud, canvas, updates, open)
	end
	playerList(classic)
	speed()
	return screen
end

function Hud.destroy()
	if screen then
		screen:Destroy()
		screen = nil
	end
end

function Hud.update(state)
	if screen then
		for _, update in updates do
			update(state)
		end
	end
end

-- The menu covers what it doesn't need.
function Hud.dim(on)
	if canvas and Hud.parts.TopBar then
		canvas.Visible = not on
	end
end

return Hud
