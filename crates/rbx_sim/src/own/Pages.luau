-- What the menu's pages hold. The two styles share them.

local Theme = import("Theme")
local Make = import("Make")
local Controls = import("Controls")
local Shop = import("Shop")
local T, new = Theme.T, Make.new

local setup = host.setup

local Pages = {}

-- Fills `parent` (a scrolling frame) with `controls`, top to bottom.
local function stack(parent, controls)
	Make.list(if Theme.style == "Classic" then 8 else 0).Parent = parent
	local focusable = {}
	for order, control in controls do
		control.Frame.LayoutOrder = order
		control.Frame.Parent = parent
		if control.activate then
			table.insert(focusable, control)
		end
	end
	return focusable
end

local function setting(name)
	return function(value)
		host.request("Settings", { [name] = value })
	end
end

-- The settings pages the game asked for, `AddSetting`'s, come first.
function Pages.Settings(parent, state, extras)
	local now = state.settings or {}
	local controls, watched = {}, {}
	local function add(name, control)
		watched[name] = control
		table.insert(controls, control)
	end
	if #extras > 0 then
		table.insert(controls, Controls.heading(setup.title))
		for _, extra in extras do
			table.insert(controls, extra.build())
		end
	end
	table.insert(controls, Controls.heading("Sound"))
	local function percent(value)
		return `{math.round(value * 100)}%`
	end
	add("Volume", Controls.slider({ Text = "Volume", Value = now.Volume, Step = 0.05, Format = percent, Changed = setting("Volume") }))
	table.insert(controls, Controls.heading("Picture"))
	add("Quality", Controls.slider({
		Text = "Quality",
		Hint = "Automatic keeps the game smooth",
		Value = now.Quality,
		Min = 0,
		Max = 10,
		Step = 1,
		Format = function(value)
			return if value == 0 then "Auto" else tostring(value)
		end,
		Changed = setting("Quality"),
	}))
	if setup.windowed then
		add("Fullscreen", Controls.toggle({ Text = "Full screen", Hint = "F11", Value = now.Fullscreen, Changed = setting("Fullscreen") }))
	end
	add("ReducedMotion", Controls.toggle({ Text = "Reduce motion", Hint = "Menus open at once", Value = now.ReducedMotion, Changed = setting("ReducedMotion") }))
	table.insert(controls, Controls.heading("Camera"))
	add("Sensitivity", Controls.slider({ Text = "Camera speed", Value = now.Sensitivity, Min = 0.05, Max = 1, Step = 0.05, Format = function(value)
		return string.format("%.1fx", value / 0.2)
	end, Changed = setting("Sensitivity") }))
	add("CameraInverted", Controls.toggle({ Text = "Invert the camera", Value = now.CameraInverted, Changed = setting("CameraInverted") }))
	if not setup.touch and not state.mouseLockOff then
		add("ShiftLock", Controls.toggle({ Text = "Shift lock", Hint = "Shift keeps the camera behind you", Value = now.ShiftLock, Changed = setting("ShiftLock") }))
	end
	for _, row in Shop.rows() do
		table.insert(controls, row)
	end
	return stack(parent, controls), function(new)
		for name, control in watched do
			local value = new.settings and new.settings[name]
			if value ~= nil then
				control.set(value)
			end
		end
	end
end

-- A player's disc: their first letter on a colour of their own.
function Pages.disc(player, size)
	local hue = (player.name:byte(1, 1) or 0) * 37 + #player.name * 53 + math.abs(player.userId or 0) % 360
	return new("Frame", {
		Name = "Disc",
		Size = UDim2.fromOffset(size, size),
		BackgroundColor3 = if player.team then Color3.fromRGB(table.unpack(player.team)) else Color3.fromHSV(hue % 360 / 360, 0.55, 0.85),
	}, {
		Make.round(),
		Make.text(string.upper(utf8.char(utf8.codepoint(player.display, 1))), size * 0.45, Color3.new(1, 1, 1), Enum.FontWeight.Bold, {
			Size = UDim2.fromScale(1, 1),
			TextXAlignment = Enum.TextXAlignment.Center,
		}),
	})
end

function Pages.Players(parent, state)
	Make.list(8).Parent = parent
	local rows = {}
	local function update(state)
		for _, row in rows do
			row:Destroy()
		end
		table.clear(rows)
		for order, player in state.players or {} do
			local row = new("Frame", {
				Name = player.name,
				Size = UDim2.new(1, 0, 0, 60),
				BackgroundColor3 = T.Raised,
				BackgroundTransparency = 0.55,
				LayoutOrder = order,
				Parent = parent,
			}, { Make.corner(0.8) })
			local disc = Pages.disc(player, 38)
			disc.Position = UDim2.fromOffset(12, 11)
			disc.Parent = row
			Make.text(player.display, 17, T.Text, Enum.FontWeight.SemiBold, {
				Position = UDim2.fromOffset(62, 0),
				Size = UDim2.new(0.5, -62, 1, 0),
				Parent = row,
			})
			local across = new("Frame", {
				BackgroundTransparency = 1,
				AnchorPoint = Vector2.new(1, 0),
				Position = UDim2.new(1, -18, 0, 0),
				Size = UDim2.new(0.5, -18, 1, 0),
				Parent = row,
			}, { Make.list(24, true, { HorizontalAlignment = Enum.HorizontalAlignment.Right, VerticalAlignment = Enum.VerticalAlignment.Center }) })
			for at, name in state.stats or {} do
				local value = player.stats[at] or ""
				new("Frame", {
					BackgroundTransparency = 1,
					AutomaticSize = Enum.AutomaticSize.X,
					Size = UDim2.fromOffset(0, 40),
					LayoutOrder = at,
					Parent = across,
				}, {
					Make.text(value, 17, T.Text, Enum.FontWeight.Bold, { AutomaticSize = Enum.AutomaticSize.X, Size = UDim2.fromOffset(0, 22), TextTruncate = Enum.TextTruncate.None }),
					Make.text(name, 12, T.Muted, nil, { AutomaticSize = Enum.AutomaticSize.X, Size = UDim2.fromOffset(0, 16), Position = UDim2.fromOffset(0, 23), TextTruncate = Enum.TextTruncate.None }),
				})
			end
			table.insert(rows, row)
		end
	end
	update(state)
	return {}, update
end

local KEYS = {
	{ "Move", { "W", "A", "S", "D" } },
	{ "Jump", { "Space" } },
	{ "Look around", { "Right mouse button" } },
	{ "Zoom", { "Mouse wheel" } },
	{ "Tools", { "1", "to", "0" } },
	{ "Drop a tool", { "Backspace" } },
	{ "Player list", { "Tab" } },
	{ "Full screen", { "F11" } },
	{ "This menu", { "Esc" } },
}
local FINGERS = {
	{ "Move", { "Drag on the left" } },
	{ "Jump", { "The button on the right" } },
	{ "Look around", { "Drag anywhere else" } },
	{ "Zoom", { "Pinch" } },
}

function Pages.Controls(parent)
	Make.list(2).Parent = parent
	local edge = if Theme.style == "Classic" then 6 else 16
	for order, line in if setup.touch then FINGERS else KEYS do
		local row = new("Frame", {
			Size = UDim2.new(1, 0, 0, 46),
			BackgroundTransparency = 1,
			LayoutOrder = order,
			Parent = parent,
		}, { Make.text(line[1], 16, T.Text, nil, { Position = UDim2.fromOffset(edge, 0), Size = UDim2.new(0.45, 0, 1, 0) }) })
		local across = new("Frame", {
			BackgroundTransparency = 1,
			AnchorPoint = Vector2.new(1, 0),
			Position = UDim2.new(1, -edge, 0, 0),
			Size = UDim2.new(0.55, 0, 1, 0),
			Parent = row,
		}, { Make.list(6, true, { HorizontalAlignment = Enum.HorizontalAlignment.Right, VerticalAlignment = Enum.VerticalAlignment.Center }) })
		for at, key in line[2] do
			local plain = key == "to"
			new("Frame", {
				AutomaticSize = Enum.AutomaticSize.X,
				Size = UDim2.fromOffset(34, 32),
				BackgroundColor3 = T.Raised,
				BackgroundTransparency = if plain then 1 else 0.2,
				LayoutOrder = at,
				Parent = across,
			}, {
				new("UICorner", { CornerRadius = UDim.new(0, 8) }),
				Make.line(if plain then 1 else 0.86),
				Make.text(key, 14, if plain then T.Muted else T.Text, Enum.FontWeight.SemiBold, {
					AutomaticSize = Enum.AutomaticSize.X,
					Size = UDim2.new(1, 0, 1, 0),
					TextXAlignment = Enum.TextXAlignment.Center,
					TextTruncate = Enum.TextTruncate.None,
				}),
				Make.pad(11, 0),
			})
		end
	end
	return {}, function() end
end

function Pages.Emotes(parent, state, _, close)
	local controls = {}
	for _, emote in state.emotes or {} do
		table.insert(controls, Controls.button({
			Text = emote.name,
			Icon = "emote",
			Callback = function()
				close()
				host.request("Emote", emote.slot)
			end,
		}))
	end
	return stack(parent, controls), function() end
end

return Pages
