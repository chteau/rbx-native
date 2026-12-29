-- RbxNative's own menu: the game docks. Panels come in from the edges the
-- way the editor's sit around its viewport, and the game goes on in the
-- middle, bright and live. A press on it goes back to playing.

local RunService = game:GetService("RunService")

local Theme = import("Theme")
local Make = import("Make")
local T, new = Theme.T, Make.new

local setup = host.setup

-- How far a panel goes on past its edge of the screen: under a notch, and
-- through the last of its motion.
local BEYOND = 140

-- An icon's colour says what kind of thing it is, as the editor's tools do.
local TONES = {
	play = Color3.fromRGB(143, 224, 176),
	gear = Color3.fromRGB(143, 184, 255),
	keys = Color3.fromRGB(255, 201, 143),
	people = Color3.fromRGB(255, 155, 224),
	person = Color3.fromRGB(255, 201, 143),
	emote = Color3.fromRGB(255, 201, 143),
	star = Color3.fromRGB(255, 201, 143),
	reset = Color3.fromRGB(150, 150, 158),
	leave = Color3.fromRGB(255, 139, 139),
}

-- What the canvas is scaled by: text bounds are told in pixels.
local function scaleOf(instance)
	local canvas = instance:FindFirstAncestorOfClass("ScreenGui"):FindFirstChildOfClass("Frame")
	return canvas:FindFirstChildOfClass("UIScale").Scale
end

local function clock(seconds)
	local minutes = seconds // 60
	return if minutes >= 60
		then string.format("%d:%02d:%02d", minutes // 60, minutes % 60, seconds % 60)
		else string.format("%d:%02d", minutes, seconds % 60)
end

return function(frame)
	local group, focus, menu = frame.group, frame.focus, frame.menu
	local setFocus, body = frame.setFocus, frame.group.Body
	local room = frame.size()
	local low = room.Y < 560
	local slim = room.X < 640 -- one panel at a time
	local tight = room.X < 1000 -- no room for the game beside a page
	local TOP, BOTTOM = if low then 44 else 54, if low then 26 else 34
	local LEFT = if slim then room.X else math.clamp(room.X * 0.24, 230, 290)
	local EDGE = 10
	local PAGE = if slim then room.X elseif tight then room.X - LEFT else math.clamp(room.X * 0.36, 400, 470)

	-- The game shows through, so the shade is only there to be pressed.
	group.Shade.BackgroundTransparency = 1
	group.Shade.Activated:Connect(menu.close)

	local function dock(name, properties)
		local panel = new("TextButton", { Name = name, ZIndex = 2, BackgroundColor3 = T.Background, BackgroundTransparency = 0, Parent = body })
		for key, value in properties do
			panel[key] = value
		end
		return panel
	end
	local top = dock("Top", { Position = UDim2.fromOffset(-BEYOND, -BEYOND - TOP), Size = UDim2.new(1, BEYOND * 2, 0, BEYOND + TOP) })
	local bottom = dock("Bottom", { Position = UDim2.new(0, -BEYOND, 1, BOTTOM), Size = UDim2.new(1, BEYOND * 2, 0, BEYOND + BOTTOM) })
	local left = dock("Left", { Position = UDim2.fromOffset(-BEYOND - LEFT, TOP), Size = UDim2.new(0, BEYOND + LEFT, 1, -TOP - BOTTOM) })
	local right = dock("Right", { Position = UDim2.new(1, EDGE, 0, TOP), Size = UDim2.new(0, PAGE + BEYOND, 1, -TOP - BOTTOM) })
	local paged = false

	-- The opening the game shows in, its corners rounded by a thick outline
	-- in the panels' own colour, wide enough to be under them while they move.
	local opening = new("Frame", { Name = "Opening", BackgroundTransparency = 1, Position = UDim2.fromOffset(-8, -8), Size = UDim2.new(1, 16, 1, 16), Visible = not slim, Parent = body }, {
		new("UICorner", { CornerRadius = UDim.new(0, 12) }),
		new("UIStroke", { Color = T.Background, Thickness = 400, ApplyStrokeMode = Enum.ApplyStrokeMode.Border }),
		new("Frame", { Name = "Seam", BackgroundTransparency = 1, Size = UDim2.fromScale(1, 1) }, {
			new("UICorner", { CornerRadius = UDim.new(0, 12) }),
			Make.line(0.86),
		}),
	})

	local function settle(time)
		Theme.tween(top, time, { Position = UDim2.fromOffset(-BEYOND, -BEYOND) })
		Theme.tween(bottom, time, { Position = UDim2.new(0, -BEYOND, 1, -BOTTOM) })
		Theme.tween(left, time, { Position = UDim2.fromOffset(if slim and paged then -BEYOND - LEFT else -BEYOND, TOP) })
		Theme.tween(right, time, { Position = UDim2.new(1, if paged then -PAGE else -EDGE, 0, TOP) })
		local taken = LEFT + (if paged then PAGE else EDGE)
		Theme.tween(opening, time, { Position = UDim2.fromOffset(LEFT, TOP), Size = UDim2.new(1, -taken, 1, -TOP - BOTTOM) })
	end

	-- Along the top: whose game this is.
	local head = new("Frame", { Name = "Head", BackgroundTransparency = 1, Position = UDim2.fromOffset(BEYOND, BEYOND), Size = UDim2.new(1, -BEYOND * 2, 0, TOP), Parent = top })
	local titleAt = 16
	if menu.logo then
		new("ImageLabel", { Name = "Logo", BackgroundTransparency = 1, Image = import("Icons").image(menu.logo), Position = UDim2.new(0, 16, 0.5, -(TOP - 14) / 2), Size = UDim2.fromOffset(LEFT - 32, TOP - 14), ScaleType = Enum.ScaleType.Fit, Parent = head })
	else
		Make.icon("logo", if low then 24 else 28, Color3.new(1, 1, 1), { Name = "Logo", AnchorPoint = Vector2.new(0, 0.5), Position = UDim2.new(0, 14, 0.5, 0), Parent = head })
		titleAt = if low then 50 else 56
		Make.text(menu.title, if low then 16 else 18, T.Text, Enum.FontWeight.Bold, { Name = "Title", Position = UDim2.fromOffset(titleAt, 0), Size = UDim2.new(1, -titleAt - 80, 1, 0), Parent = head })
	end
	local close = new("TextButton", { Name = "Close", AnchorPoint = Vector2.new(1, 0.5), Position = UDim2.new(1, -8, 0.5, 0), Size = UDim2.fromOffset(TOP - 12, TOP - 12), BackgroundColor3 = T.Line, Parent = head }, { Make.corner(0.8) })
	local cross = Make.icon("close", 18, T.Muted, { AnchorPoint = Vector2.new(0.5, 0.5), Position = UDim2.fromScale(0.5, 0.5), Parent = close })
	close.Visible = not menu.stay
	Make.states(close, function(state)
		Theme.tween(close, 0.14, { BackgroundTransparency = if state == "Idle" then 1 else 0.92 })
		Theme.tween(cross, 0.14, { ImageColor3 = if state == "Idle" then T.Muted else T.Text })
	end, menu.close)

	-- Along the bottom: how the game is doing, and the keys that work here.
	local status = new("Frame", { Name = "Status", BackgroundTransparency = 1, Position = UDim2.fromOffset(BEYOND + 16, 0), Size = UDim2.new(1, -BEYOND * 2 - 32, 0, BOTTOM), Parent = bottom })
	local readout = Make.mono("", 12, T.Muted, { Size = UDim2.fromScale(0.6, 1), Parent = status })
	if not setup.touch and not slim then
		Make.mono("↑↓ move   ↵ choose   esc play", 12, T.Muted, { AnchorPoint = Vector2.new(1, 0), Position = UDim2.fromScale(1, 0), Size = UDim2.fromScale(0.4, 1), TextXAlignment = Enum.TextXAlignment.Right, TextTransparency = 0.3, Parent = status })
	end
	local frames, since = 0, os.clock()
	local function read(fps)
		local parts = { `{clock(os.clock() - menu.started)} played`, setup.platform }
		if fps then
			table.insert(parts, 1, `{fps} fps`)
		end
		table.insert(parts, if setup.exported then "made with RbxNative" else `RbxNative {setup.version}`)
		readout.Text = table.concat(parts, "  /  ")
	end
	read()
	local counting = RunService.RenderStepped:Connect(function()
		frames += 1
		if os.clock() - since >= 1 then
			read(math.round(frames / (os.clock() - since)))
			frames, since = 0, os.clock()
		end
	end)
	bottom.Destroying:Connect(function()
		counting:Disconnect()
	end)

	-- On the right: the page, under a tab of its own.
	local tab = new("Frame", { Name = "Tab", BackgroundColor3 = T.Surface, BackgroundTransparency = 0, Position = UDim2.fromOffset(if tight then 0 else 10, 0), Size = UDim2.new(0, PAGE - (if slim then 0 else 20), 1, 0), Parent = right }, { Make.corner(1.2), Make.line(0.93) })
	local heading = Make.text("", 15, T.Text, Enum.FontWeight.Bold, { Position = UDim2.fromOffset(if slim then 48 else 16, 0), Size = UDim2.new(1, -90, 0, 42), Parent = tab })
	local under = new("Frame", { Name = "Underline", Position = UDim2.fromOffset(if slim then 48 else 16, 40), Size = UDim2.fromOffset(0, 2), BackgroundColor3 = T.Accent, Parent = tab })
	new("Frame", { Name = "Seam", Position = UDim2.fromOffset(0, 42), Size = UDim2.new(1, 0, 0, 1), BackgroundColor3 = T.Line, BackgroundTransparency = 0.93, Parent = tab })
	local inside = new("Frame", { Name = "Page", BackgroundTransparency = 1, Position = UDim2.fromOffset(0, 43), Size = UDim2.new(1, 0, 1, -48), Parent = tab })

	local entries = {}
	local function mark(chosen)
		for _, item in entries do
			item.chosen = item == chosen
			item.look()
		end
	end
	local function unpage()
		paged = false
		mark(nil)
		settle(0.32)
		task.delay(if Theme.still then 0 else 0.2, function()
			if not paged and menu.open then
				frame.closePage()
			end
		end)
	end
	local function show(page, item)
		local again = frame.page() and frame.page().name == page.name
		if paged and again then
			return unpage()
		end
		paged = true
		mark(item)
		heading.Text = page.name
		under.Size = UDim2.fromOffset(0, 2)
		-- Its width is known once it has been laid out.
		task.delay(0.05, function()
			if under.Parent then
				Theme.tween(under, 0.45, { Size = UDim2.fromOffset(heading.TextBounds.X / scaleOf(heading), 2) })
			end
		end)
		frame.openPage(page, inside)
		settle(0.38)
		return nil
	end
	if slim then
		local back = new("TextButton", { Name = "Back", Position = UDim2.fromOffset(4, 1), Size = UDim2.fromOffset(40, 40), Parent = tab }, {
			Make.icon("back", 18, T.Text, { AnchorPoint = Vector2.new(0.5, 0.5), Position = UDim2.fromScale(0.5, 0.5) }),
		})
		back.Activated:Connect(unpage)
	end

	-- On the left: a list as the Explorer's, in groups.
	local list = new("ScrollingFrame", {
		Name = "Entries",
		BackgroundTransparency = 1,
		Position = UDim2.fromOffset(BEYOND, 0),
		Size = UDim2.new(0, LEFT, 1, 0),
		CanvasSize = UDim2.new(),
		AutomaticCanvasSize = Enum.AutomaticSize.Y,
		ScrollBarThickness = 0,
		Parent = left,
	}, { Make.pad(10, 2, 12, 10) })
	Make.list(2).Parent = list
	local HEIGHT = if low then 38 elseif setup.touch then 48 else 42

	local function add(text, icon, act)
		local item = { chosen = false, focused = false, state = "Idle" }
		local button = new("TextButton", { Name = text, Size = UDim2.new(1, 0, 0, HEIGHT), BackgroundColor3 = T.Accent, LayoutOrder = #list:GetChildren(), Parent = list }, { Make.corner(0.8) })
		local slash = Make.icon("shard", 8, T.Accent, { AnchorPoint = Vector2.new(0.5, 0.5), Position = UDim2.new(0, 12, 0.5, 0), Size = UDim2.fromOffset(0, 0), Parent = button })
		local tone = TONES[icon] or TONES.star
		local picture = Make.icon(icon, 19, tone, { AnchorPoint = Vector2.new(0, 0.5), Position = UDim2.new(0, 14, 0.5, 0), Parent = button })
		local label = Make.text(text, 16, T.Muted, Enum.FontWeight.SemiBold, { Position = UDim2.fromOffset(44, 0), Size = UDim2.new(1, -54, 1, 0), Parent = button })
		item.Frame = button
		function item.look()
			local lit = item.chosen or item.focused
			local over = item.state ~= "Idle"
			local shift = if lit then 12 else 0
			Theme.tween(button, 0.16, { BackgroundColor3 = if lit then T.Accent else T.Line, BackgroundTransparency = if item.chosen then 0.8 elseif lit then 0.88 elseif over then 0.95 else 1 })
			Theme.tween(label, 0.2, { TextColor3 = if lit or over then T.Text else T.Muted, Position = UDim2.fromOffset(44 + shift, 0) })
			Theme.tween(picture, 0.2, { Position = UDim2.new(0, 14 + shift, 0.5, 0) })
			Theme.tween(slash, 0.24, { Size = if lit then UDim2.fromOffset(9, HEIGHT * 0.42) else UDim2.fromOffset(0, 0) }, Enum.EasingStyle.Back)
		end
		function item.focus(on)
			item.focused = on
			item.look()
		end
		function item.adjust(by)
			local page = frame.page()
			if by > 0 and page and #page.controls > 0 then
				setFocus(page.controls, 1)
			end
		end
		function item.activate()
			-- Pressed with the pointer: the keys go on from here.
			if menu.open and focus.list[focus.at] ~= item then
				setFocus(entries, table.find(entries, item))
			end
			act(item)
		end
		Make.states(button, function(state)
			item.state = state
			item.look()
		end, item.activate)
		table.insert(entries, item)
		return item
	end
	local function caption(text)
		new("Frame", { Name = text, BackgroundTransparency = 1, Size = UDim2.new(1, 0, 0, if low then 24 else 34), LayoutOrder = #list:GetChildren(), Parent = list }, {
			Make.mono(string.upper(text), 11, T.Muted, { Position = UDim2.new(0, 14, 1, -20), Size = UDim2.new(1, -20, 0, 16), TextTransparency = 0.35 }),
		})
	end

	if not menu.stay then
		add("Resume", "play", function()
			menu.close()
		end)
	end
	local wanted, theirs, last = nil, {}, {}
	local ours = {}
	for _, page in frame.pages() do
		table.insert(if page.own then ours else theirs, { text = page.name, icon = page.icon, order = page.order, page = page })
	end
	for _, action in frame.actions() do
		table.insert(if action.theirs then theirs else last, action)
	end
	for _, section in { { menu.title, theirs }, { "You", ours }, { "Session", last } } do
		if #section[2] > 0 then
			caption(section[1])
			table.sort(section[2], function(a, b)
				return a.order < b.order
			end)
		end
		for _, one in section[2] do
			local item = add(one.text, one.icon, if one.page then function(item)
				show(one.page, item)
			end else one.act)
			if one.page and one.text == frame.wanted then
				wanted = { one.page, item }
			end
		end
	end

	setFocus(entries, 1)
	settle(0.42)
	if wanted then
		setFocus(entries, table.find(entries, wanted[2]))
		show(wanted[1], wanted[2])
	end
	menu.goBack = function()
		if table.find(entries, focus.list[focus.at]) == nil then
			setFocus(entries, 1)
			if slim then
				unpage()
			end
			return true
		elseif paged then
			unpage()
			return true
		end
		return false
	end

	return function()
		local out, goes = Enum.EasingStyle.Quint, Enum.EasingDirection.In
		Theme.tween(top, 0.2, { Position = UDim2.fromOffset(-BEYOND, -BEYOND - TOP) }, out, goes)
		Theme.tween(bottom, 0.2, { Position = UDim2.new(0, -BEYOND, 1, BOTTOM) }, out, goes)
		Theme.tween(left, 0.2, { Position = UDim2.fromOffset(-BEYOND - LEFT, TOP) }, out, goes)
		Theme.tween(right, 0.2, { Position = UDim2.new(1, EDGE, 0, TOP) }, out, goes)
		Theme.tween(opening, 0.2, { Position = UDim2.fromOffset(-8, -8), Size = UDim2.new(1, 16, 1, 16) }, out, goes)
	end
end
