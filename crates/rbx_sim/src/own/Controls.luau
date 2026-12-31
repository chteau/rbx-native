-- What a page is made of: rows with a switch, a slider, a choice or a
-- button. Each gives { Frame, focus(on), activate(), adjust(step), set(value) }.

local UserInputService = game:GetService("UserInputService")

local Theme = import("Theme")
local Make = import("Make")
local T, new = Theme.T, Make.new

local Controls = {}

local ROW = 56

-- As the editor's Properties: names on the left, a hairline under each.
local function ownRow(options)
	local button = new("TextButton", {
		Name = options.Text or "Row",
		Size = UDim2.new(1, 0, 0, if options.Hint then 54 else 46),
		BackgroundColor3 = T.Line,
		LayoutOrder = options.Order or 0,
	}, {
		new("Frame", {
			Name = "Seam",
			AnchorPoint = Vector2.new(0, 1),
			Position = UDim2.new(0, 14, 1, 0),
			Size = UDim2.new(1, -28, 0, 1),
			BackgroundColor3 = T.Line,
			BackgroundTransparency = 0.93,
		}),
	})
	local edge = new("Frame", { Name = "Edge", Size = UDim2.new(0, 2, 1, 0), BackgroundColor3 = T.Accent, BackgroundTransparency = 1, Parent = button })
	local label = Make.text(options.Text or "", 15, T.Muted, nil, {
		Position = UDim2.new(0, 16, 0.5, if options.Hint then -19 else -11),
		Size = UDim2.new(0.52, -16, 0, 22),
		Parent = button,
	})
	if options.Hint then
		Make.text(options.Hint, 12, T.Muted, nil, {
			Position = UDim2.new(0, 16, 0.5, 2),
			Size = UDim2.new(0.52, -16, 0, 16),
			TextTransparency = 0.35,
			Parent = button,
		})
	end
	local focused, state = false, "Idle"
	local function look()
		local lit = focused or state ~= "Idle"
		Theme.tween(button, 0.14, { BackgroundColor3 = if focused then T.Accent else T.Line, BackgroundTransparency = if focused then 0.86 elseif lit then 0.96 else 1 })
		Theme.tween(edge, 0.14, { BackgroundTransparency = if focused then 0 else 1 })
		Theme.tween(label, 0.14, { TextColor3 = if lit then T.Text else T.Muted })
	end
	look()
	return button, function(now)
		state = now
		look()
	end, function(on)
		focused = on
		look()
	end
end

local function row(options, height)
	if Theme.style ~= "Classic" then
		return ownRow(options)
	end
	local button = new("TextButton", {
		Name = options.Text or "Row",
		Size = UDim2.new(1, 0, 0, height or ROW),
		BackgroundColor3 = T.Raised,
		BackgroundTransparency = 0.55,
		LayoutOrder = options.Order or 0,
	}, { Make.corner(0.8) })
	local line = Make.line(1, 1.5)
	line.Parent = button
	Theme.set(line, "Color", T.Accent)
	local label = Make.text(options.Text or "", 17, T.Text, Enum.FontWeight.SemiBold, {
		Position = UDim2.fromOffset(18, 0),
		Size = UDim2.new(0.55, -18, 1, 0),
		Parent = button,
	})
	if options.Hint then
		label.Size = UDim2.new(0.55, -18, 0, 22)
		label.Position = UDim2.new(0, 18, 0.5, -21)
		Make.text(options.Hint, 13, T.Muted, nil, {
			Position = UDim2.new(0, 18, 0.5, 1),
			Size = UDim2.new(0.55, -18, 0, 18),
			Parent = button,
		})
	end
	local focused = false
	local state = "Idle"
	local function look()
		Theme.tween(button, 0.18, { BackgroundTransparency = if state == "Idle" and not focused then 0.55 else 0.2 })
		Theme.tween(line, 0.18, { Transparency = if focused then 0 else 1 })
	end
	return button, function(now)
		state = now
		look()
	end, function(on)
		focused = on
		look()
	end
end

function Controls.heading(text, order)
	if Theme.style ~= "Classic" then
		return {
			Frame = new("Frame", { Name = text, BackgroundTransparency = 1, Size = UDim2.new(1, 0, 0, 40), LayoutOrder = order or 0 }, {
				Make.icon("shard", 9, T.Accent, { Position = UDim2.fromOffset(15, 20), Size = UDim2.fromOffset(9, 10) }),
				Make.mono(string.upper(text), 12, T.Muted, { Position = UDim2.fromOffset(32, 14), Size = UDim2.new(1, -40, 0, 22) }),
			}),
		}
	end
	return {
		Frame = Make.text(string.upper(text), 13, T.Muted, Enum.FontWeight.Bold, {
			Size = UDim2.new(1, 0, 0, 34),
			TextYAlignment = Enum.TextYAlignment.Bottom,
			LayoutOrder = order or 0,
		}, { Make.pad(4, 0, 0, 4) }),
	}
end

function Controls.toggle(options)
	local frame, look, focus = row(options)
	local small = Theme.style ~= "Classic"
	local track = new("Frame", {
		AnchorPoint = Vector2.new(1, 0.5),
		Position = UDim2.new(1, -18, 0.5, 0),
		Size = if small then UDim2.fromOffset(38, 22) else UDim2.fromOffset(48, 28),
		Parent = frame,
	}, { Make.round() })
	local knob = new("Frame", {
		AnchorPoint = Vector2.new(0.5, 0.5),
		Size = if small then UDim2.fromOffset(16, 16) else UDim2.fromOffset(22, 22),
		BackgroundColor3 = Color3.new(1, 1, 1),
		Parent = track,
	}, { Make.round() })
	local value = options.Value == true
	local function show(time)
		Theme.tween(track, time, {
			BackgroundColor3 = if value then T.Accent else T.Line,
			BackgroundTransparency = if value then 0 else 0.82,
		})
		Theme.tween(knob, time, { Position = UDim2.new(if value then 1 else 0, (if small then 11 else 14) * (if value then -1 else 1), 0.5, 0) }, Enum.EasingStyle.Back)
	end
	show(0)
	local control = { Frame = frame, focus = focus }
	function control.set(to)
		if value ~= to then
			value = to
			show(0.22)
		end
	end
	function control.activate()
		control.set(not value)
		options.Changed(value)
	end
	function control.adjust(step)
		if value ~= (step > 0) then
			control.activate()
		end
	end
	Make.states(frame, look, control.activate)
	return control
end

local function written(value, options)
	if options.Format then
		return options.Format(value)
	end
	local step = options.Step or 0
	return if step >= 1 then string.format("%d", value) else string.format("%.2f", value)
end

function Controls.slider(options)
	local low, high = options.Min or 0, options.Max or 1
	local step = options.Step or (high - low) / 20
	local value = math.clamp(options.Value or low, low, high)
	local frame, look, focus = row(options)
	local number = Make.text("", 15, T.Muted, Enum.FontWeight.SemiBold, {
		AnchorPoint = Vector2.new(1, 0),
		Position = UDim2.new(1, -18, 0, 0),
		Size = UDim2.new(0, 64, 1, 0),
		TextXAlignment = Enum.TextXAlignment.Right,
		Parent = frame,
	})
	if Theme.style ~= "Classic" then
		Theme.set(number, "FontFace", T.Mono(Enum.FontWeight.Medium))
		number.TextSize = 13
	end
	local track = new("Frame", {
		AnchorPoint = Vector2.new(1, 0.5),
		Position = UDim2.new(1, if Theme.style == "Classic" then -96 else -84, 0.5, 0),
		Size = if Theme.style == "Classic" then UDim2.new(0.45, -96, 0, 6) else UDim2.new(0.4, -40, 0, 4),
		BackgroundColor3 = T.Line,
		BackgroundTransparency = 0.82,
		Parent = frame,
	}, { Make.round() })
	local fill = new("Frame", { BackgroundColor3 = T.Accent, Size = UDim2.fromScale(0, 1), Parent = track }, { Make.round() })
	local knob = new("Frame", {
		AnchorPoint = Vector2.new(0.5, 0.5),
		Size = UDim2.fromOffset(16, 16),
		BackgroundColor3 = Color3.new(1, 1, 1),
		Parent = track,
	}, { Make.round() })
	local function show()
		local share = if high > low then (value - low) / (high - low) else 0
		fill.Size = UDim2.fromScale(share, 1)
		knob.Position = UDim2.fromScale(share, 0.5)
		number.Text = written(value, options)
	end
	show()
	local control = { Frame = frame, focus = focus }
	local dragging = false
	function control.set(to)
		if not dragging then
			value = math.clamp(to, low, high)
			show()
		end
	end
	local function choose(to)
		to = math.clamp(low + math.round((to - low) / step) * step, low, high)
		if math.abs(to - value) > 1e-6 then
			value = to
			show()
			options.Changed(value)
		end
	end
	function control.activate() end
	function control.adjust(by)
		choose(value + by * step)
	end
	local function drag(x)
		local width = track.AbsoluteSize.X
		if width > 0 then
			choose(low + (high - low) * math.clamp((x - track.AbsolutePosition.X) / width, 0, 1))
		end
	end
	Make.states(frame, look)
	frame.MouseButton1Down:Connect(function(x)
		-- A press on the row's name isn't meant for the slider.
		if x >= track.AbsolutePosition.X - 16 then
			dragging = true
			Theme.tween(knob, 0.15, { Size = UDim2.fromOffset(21, 21) })
			drag(x)
		end
	end)
	local moved = UserInputService.InputChanged:Connect(function(input)
		if dragging and (input.UserInputType == Enum.UserInputType.MouseMovement or input.UserInputType == Enum.UserInputType.Touch) then
			drag(input.Position.X)
		end
	end)
	local ended = UserInputService.InputEnded:Connect(function(input)
		if dragging and (input.UserInputType == Enum.UserInputType.MouseButton1 or input.UserInputType == Enum.UserInputType.Touch) then
			dragging = false
			Theme.tween(knob, 0.15, { Size = UDim2.fromOffset(16, 16) })
		end
	end)
	frame.Destroying:Connect(function()
		moved:Disconnect()
		ended:Disconnect()
	end)
	return control
end

function Controls.choice(options)
	local frame, look, focus = row(options)
	local at = table.find(options.Options, options.Value) or 1
	local label = Make.text("", 16, T.Text, Enum.FontWeight.SemiBold, {
		AnchorPoint = Vector2.new(1, 0),
		Position = UDim2.new(1, -52, 0, 0),
		Size = UDim2.new(0, 130, 1, 0),
		TextXAlignment = Enum.TextXAlignment.Center,
		Parent = frame,
	})
	local control = { Frame = frame, focus = focus }
	local function show()
		label.Text = tostring(options.Options[at])
	end
	show()
	function control.set(to)
		at = table.find(options.Options, to) or at
		show()
	end
	function control.adjust(by)
		at = (at - 1 + by) % #options.Options + 1
		show()
		options.Changed(options.Options[at])
	end
	function control.activate()
		control.adjust(1)
	end
	for by, x in { [-1] = -186, [1] = -16 } do
		local arrow = new("TextButton", {
			AnchorPoint = Vector2.new(1, 0.5),
			Position = UDim2.new(1, x, 0.5, 0),
			Size = UDim2.fromOffset(34, 34),
			BackgroundColor3 = T.Line,
			Parent = frame,
		}, { Make.round() })
		Make.icon("back", 16, T.Text, {
			AnchorPoint = Vector2.new(0.5, 0.5),
			Position = UDim2.fromScale(0.5, 0.5),
			Rotation = if by > 0 then 180 else 0,
			Parent = arrow,
		})
		Make.states(arrow, function(state)
			Theme.tween(arrow, 0.15, { BackgroundTransparency = if state == "Idle" then 1 else 0.85 })
		end, function()
			control.adjust(by)
		end)
	end
	Make.states(frame, look)
	return control
end

function Controls.button(options)
	local frame, look, focus = row(options)
	local control = { Frame = frame, focus = focus, set = function() end, adjust = function() end }
	Make.icon(options.Icon or "back", 18, T.Muted, {
		AnchorPoint = Vector2.new(1, 0.5),
		Position = UDim2.new(1, -20, 0.5, 0),
		Rotation = if options.Icon then 0 else 180,
		Parent = frame,
	})
	function control.activate()
		options.Callback()
	end
	Make.states(frame, look, control.activate)
	return control
end

-- A line to write in: `Entered(text)` on Enter, or on letting go of it with
-- `Keep`. { Text, Hint, Value, Placeholder, Most, Keep, Entered }
function Controls.field(options)
	local frame, look, focus = row(options)
	local classic = Theme.style == "Classic"
	local box = new("TextBox", {
		Name = "Write",
		AnchorPoint = Vector2.new(1, 0.5),
		Position = UDim2.new(1, if classic then -14 else -16, 0.5, 0),
		Size = UDim2.new(0.45, 0, 0, if classic then 38 else 32),
		BackgroundColor3 = T.Line,
		BackgroundTransparency = 0.92,
		Text = options.Value or "",
		PlaceholderText = options.Placeholder or "",
		PlaceholderColor3 = T.Muted,
		TextSize = 15,
		TextColor3 = T.Text,
		TextXAlignment = Enum.TextXAlignment.Left,
		TextTruncate = Enum.TextTruncate.AtEnd,
		FontFace = T.Weight(Enum.FontWeight.Medium),
		ClearTextOnFocus = false,
		ClipsDescendants = true,
		Parent = frame,
	}, { Make.corner(0.7), Make.pad(12, 0) })
	local line = Make.line(1, 1.5)
	Theme.set(line, "Color", T.Accent)
	line.Parent = box
	local control = { Frame = frame, focus = focus, adjust = function() end }
	function control.set(to)
		if not box:IsFocused() then
			box.Text = to or ""
		end
	end
	function control.activate()
		box:CaptureFocus()
	end
	box.Focused:Connect(function()
		Theme.tween(line, 0.15, { Transparency = 0 })
	end)
	box.FocusLost:Connect(function(entered)
		Theme.tween(line, 0.15, { Transparency = 1 })
		local text = string.match(box.Text, "^%s*(.-)%s*$")
		if options.Most and utf8.len(text) and utf8.len(text) > options.Most then
			text = string.sub(text, 1, utf8.offset(text, options.Most + 1) - 1)
		end
		box.Text = text
		if (entered or options.Keep) and text ~= "" then
			options.Entered(text)
		end
	end)
	Make.states(frame, look, control.activate)
	return control
end

return Controls
