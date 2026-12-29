-- Classic: a panel in the middle with tabs, and the buttons under it.

local Theme = import("Theme")
local Make = import("Make")
local T, new = Theme.T, Make.new

local setup = host.setup

return function(frame)
	local group, focus, Menu = frame.group, frame.focus, frame.menu
	local setFocus, openPage, wanted = frame.setFocus, frame.openPage, frame.wanted
	local room = frame.size()
	local low = room.Y < 560
	local width = math.min(room.X - 32, 860)
	local tabs = if low then 46 else 58
	local under = if low then 54 else 68
	new("UIGradient", { Transparency = NumberSequence.new(0.35), Parent = group.Shade })

	local panel = new("Frame", {
		Name = "Panel",
		AnchorPoint = Vector2.new(0.5, 0),
		Position = UDim2.new(0.5, 0, 0, if low then 12 else 60),
		Size = UDim2.new(0, width, 1, -(if low then 24 else 120)),
		BackgroundTransparency = 1,
		Parent = group.Body,
	}, { new("UISizeConstraint", { MaxSize = Vector2.new(860, 680) }) })
	local bar = new("Frame", { Name = "Tabs", Size = UDim2.new(1, 0, 0, tabs), BackgroundColor3 = T.Surface, BackgroundTransparency = T.SurfaceTransparency, Parent = panel }, { Make.corner(), Make.line(0.9) })
	local body = new("Frame", { Name = "Page", Position = UDim2.fromOffset(0, tabs + 8), Size = UDim2.new(1, 0, 1, -(tabs + under + 18)), BackgroundColor3 = T.Surface, BackgroundTransparency = T.SurfaceTransparency, Parent = panel }, { Make.corner(), Make.line(0.9) })
	local inside = new("Frame", { BackgroundTransparency = 1, Position = UDim2.fromOffset(16, 14), Size = UDim2.new(1, -24, 1, -28), Parent = body })
	local foot = new("Frame", { Name = "Buttons", AnchorPoint = Vector2.new(0, 1), Position = UDim2.fromScale(0, 1), Size = UDim2.new(1, 0, 0, under), BackgroundTransparency = 1, Parent = panel })

	local entries = {}
	local pages = frame.pages()
	local marker = new("Frame", { Name = "Marker", AnchorPoint = Vector2.new(0, 1), Position = UDim2.fromScale(0, 1), Size = UDim2.new(1 / #pages, 0, 0, 3), BackgroundColor3 = T.Accent, Parent = bar })
	local function show(at)
		for index, item in entries do
			if item.tab then
				item.chosen = index == at
				item.look()
			end
		end
		Theme.tween(marker, 0.25, { Position = UDim2.fromScale((at - 1) / #pages, 1) })
		openPage(pages[at], inside)
	end
	for at, page in pages do
		local item = { tab = true, chosen = false, focused = false, state = "Idle" }
		local button = new("TextButton", { Name = page.name, Position = UDim2.fromScale((at - 1) / #pages, 0), Size = UDim2.fromScale(1 / #pages, 1), BackgroundColor3 = T.Line, Parent = bar }, {
			Make.list(10, true, { HorizontalAlignment = Enum.HorizontalAlignment.Center, VerticalAlignment = Enum.VerticalAlignment.Center }),
		})
		local picture = Make.icon(page.icon, 22, T.Muted, { LayoutOrder = 1, Parent = button })
		local label = Make.text(page.name, 18, T.Muted, Enum.FontWeight.Bold, { LayoutOrder = 2, AutomaticSize = Enum.AutomaticSize.X, Size = UDim2.new(0, 0, 1, 0), TextTruncate = Enum.TextTruncate.None, Visible = room.X / #pages > 130, Parent = button })
		item.Frame = button
		function item.look()
			local lit = item.chosen or item.focused or item.state ~= "Idle"
			Theme.tween(label, 0.15, { TextColor3 = if lit then T.Text else T.Muted })
			Theme.tween(picture, 0.15, { ImageColor3 = if lit then T.Text else T.Muted })
			Theme.tween(button, 0.15, { BackgroundTransparency = if item.focused then 0.9 else 1 })
		end
		function item.focus(on)
			item.focused = on
			item.look()
		end
		function item.activate()
			if focus.list[focus.at] ~= item then
				setFocus(entries, at)
			end
			show(at)
		end
		function item.adjust(by)
			setFocus(entries, (focus.at - 1 + by) % #entries + 1)
		end
		Make.states(button, function(state)
			item.state = state
			item.look()
		end, item.activate)
		table.insert(entries, item)
	end
	local buttons = frame.actions()
	if not Menu.stay then
		table.insert(buttons, { text = "Resume", key = "Esc", act = function()
			Menu.close()
		end })
	end
	for at, action in buttons do
		local item = { focused = false, state = "Idle" }
		local gap = 10
		local button = new("TextButton", {
			Name = action.text,
			Position = UDim2.new((at - 1) / #buttons, if at == 1 then 0 else gap / 2, 0, 0),
			Size = UDim2.new(1 / #buttons, if at == 1 or at == #buttons then -gap / 2 else -gap, 1, 0),
			BackgroundColor3 = T.Surface,
			BackgroundTransparency = T.SurfaceTransparency,
			Parent = foot,
		}, { Make.corner(), Make.list(12, true, { HorizontalAlignment = Enum.HorizontalAlignment.Center, VerticalAlignment = Enum.VerticalAlignment.Center }) })
		local line = Make.line(0.9)
		line.Parent = button
		if action.key and not setup.touch and room.X > 760 then
			new("Frame", { LayoutOrder = 1, AutomaticSize = Enum.AutomaticSize.X, Size = UDim2.fromOffset(30, 30), BackgroundColor3 = T.Line, BackgroundTransparency = 0.85, Parent = button }, {
				new("UICorner", { CornerRadius = UDim.new(0, 6) }),
				Make.pad(9, 0),
				Make.text(action.key, 14, T.Text, Enum.FontWeight.Bold, { AutomaticSize = Enum.AutomaticSize.X, Size = UDim2.new(1, 0, 1, 0), TextXAlignment = Enum.TextXAlignment.Center, TextTruncate = Enum.TextTruncate.None }),
			})
		end
		Make.text(action.text, 17, T.Text, Enum.FontWeight.Bold, { LayoutOrder = 2, AutomaticSize = Enum.AutomaticSize.X, Size = UDim2.new(0, 0, 1, 0), TextTruncate = Enum.TextTruncate.None, Parent = button })
		item.Frame = button
		function item.look()
			local lit = item.focused or item.state ~= "Idle"
			Theme.tween(button, 0.15, { BackgroundColor3 = if lit then T.Raised else T.Surface })
			Theme.tween(line, 0.15, { Transparency = if item.focused then 0.2 else 0.9 })
		end
		function item.focus(on)
			item.focused = on
			item.look()
		end
		item.activate = action.act
		function item.adjust(by)
			setFocus(entries, (focus.at - 1 + by) % #entries + 1)
		end
		Make.states(button, function(state)
			item.state = state
			item.look()
		end, action.act)
		table.insert(entries, item)
	end
	local start = 1
	for at, page in pages do
		if page.name == wanted then
			start = at
		end
	end
	show(start)
	setFocus(entries, start)
	Menu.goBack = function()
		if table.find(entries, focus.list[focus.at]) == nil then
			setFocus(entries, 1)
			return true
		end
		return false
	end
	Menu.intoPage = function()
		local current = frame.page()
		if current and #current.controls > 0 then
			setFocus(current.controls, 1)
			return true
		end
		return false
	end
	return function()
		Theme.tween(group.Body, 0.2, { Position = UDim2.fromOffset(0, 16) })
	end
end
