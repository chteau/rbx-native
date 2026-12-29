-- RbxNative's own look for what stays on screen: small dark tool groups, as
-- in the editor's ribbon, with the logo's slanted cut wherever something is
-- counted.

local Theme = import("Theme")
local Make = import("Make")
local T, new = Theme.T, Make.new

local setup = host.setup
local CENTER = Vector2.new(0.5, 0.5)
local MIDDLE = UDim2.fromScale(0.5, 0.5)
local BACK = Enum.EasingStyle.Back

local MARGIN = 16

local function group(properties, children)
	children = children or {}
	table.insert(children, Make.corner(1.2))
	table.insert(children, Make.line(0.9))
	properties.BackgroundColor3 = T.Background
	properties.BackgroundTransparency = T.SurfaceTransparency
	return new("Frame", properties, children)
end

local function menuButton(hud, canvas, updates, open)
	local side = if setup.touch then 48 else 44
	local box = group({ Name = "MenuButton", Position = UDim2.fromOffset(MARGIN, MARGIN), Size = UDim2.fromOffset(side, side), Parent = canvas })
	local button = new("TextButton", { Name = "Press", BackgroundTransparency = 1, Size = UDim2.fromScale(1, 1), Parent = box })
	local wash = new("Frame", { AnchorPoint = CENTER, Position = MIDDLE, Size = UDim2.new(1, -8, 1, -8), BackgroundColor3 = T.Line, BackgroundTransparency = 1, Parent = box }, { Make.corner(0.8) })
	-- The logo stays what it is; only what is behind it answers.
	Make.icon("logo", 28, Color3.new(1, 1, 1), { Name = "Logo", AnchorPoint = CENTER, Position = MIDDLE, Parent = box })
	Make.states(button, function(state)
		Theme.tween(wash, 0.15, { BackgroundTransparency = if state == "Idle" then 1 elseif state == "Hover" then 0.88 else 0.8 })
	end, open)
	hud.parts.TopBar = box
	table.insert(updates, function(state)
		box.Visible = state.topbar and not hud.off.TopBar
	end)
end

-- Health in slanted pieces with the number beside them. A piece just lost
-- flashes before it goes.
local PIECES = 12

local function health(hud, canvas, updates)
	local row = new("CanvasGroup", {
		Name = "Health",
		BackgroundTransparency = 1,
		GroupTransparency = 1,
		AnchorPoint = Vector2.new(0.5, 1),
		Position = UDim2.new(0.5, 0, 1, -MARGIN),
		Size = UDim2.fromOffset(PIECES * 15 + 60, 30),
		Visible = false,
		Parent = canvas,
	})
	group({ Name = "Back", Size = UDim2.new(1, -2, 1, -2), Position = UDim2.fromOffset(1, 1), Parent = row })
	local pieces = {}
	for at = 1, PIECES do
		pieces[at] = Make.icon("shard", 0, T.Good, { Position = UDim2.fromOffset(10 + (at - 1) * 15, 9), Size = UDim2.fromOffset(15, 12), Parent = row })
	end
	local number = Make.mono("", 14, T.Text, { AnchorPoint = Vector2.new(1, 0), Position = UDim2.new(1, -12, 0, 0), Size = UDim2.new(0, 40, 1, 0), TextXAlignment = Enum.TextXAlignment.Right, Parent = row })
	local lit, visible = PIECES, false
	hud.parts.Health = row
	table.insert(updates, function(state)
		local now = state.health
		local share = if now and now.max > 0 then math.clamp(now.now / now.max, 0, 1) else 1
		local on = now ~= nil and share < 0.999 and not hud.off.Health
		if on ~= visible then
			visible = on
			row.Visible = true
			local tween = Theme.tween(row, 0.3, { GroupTransparency = if on then 0 else 1 })
			if tween then
				tween.Completed:Once(function()
					row.Visible = visible
				end)
			else
				row.Visible = on
			end
		end
		if not now then
			return
		end
		number.Text = tostring(math.ceil(now.now))
		local left = math.ceil(share * PIECES - 0.001)
		local color = if share > 0.5 then T.Good elseif share > 0.25 then Color3.fromRGB(255, 201, 143) else T.Danger
		for at, piece in pieces do
			if at <= left then
				Theme.tween(piece, 0.2, { ImageColor3 = color, ImageTransparency = 0 })
			elseif at <= lit then
				piece.ImageColor3 = Theme.get("Text")
				piece.ImageTransparency = 0
				Theme.tween(piece, 0.5, { ImageColor3 = T.Line, ImageTransparency = 0.88 }, nil, nil, 0.1 + (at - left) * 0.03)
			end
		end
		lit = left
	end)
	return row
end

-- The tools in one group. One marker slides to the tool in hand, and its
-- name stands over it on a tag, like the editor's readout while dragging.
local SLOT = 54

local function hotbar(hud, canvas, updates, healthRow)
	local bar = group({ Name = "Hotbar", AnchorPoint = Vector2.new(0.5, 1), Position = UDim2.new(0.5, 0, 1, -MARGIN), Size = UDim2.fromOffset(SLOT, SLOT + 4), Visible = false, Parent = canvas })
	local marker = new("Frame", { Name = "Marker", AnchorPoint = CENTER, Position = UDim2.new(0, SLOT / 2 + 2, 0.5, 0), Size = UDim2.fromOffset(SLOT - 6, SLOT - 6), BackgroundColor3 = T.Accent, BackgroundTransparency = 1, Parent = bar }, { Make.corner(0.8) })
	local outline = Make.line(1, 1.5)
	outline.Parent = marker
	Theme.set(outline, "Color", T.Accent)
	local tag = new("CanvasGroup", { Name = "Tag", AnchorPoint = Vector2.new(0.5, 1), Position = UDim2.new(0, 0, 0, -8), AutomaticSize = Enum.AutomaticSize.X, Size = UDim2.fromOffset(0, 26), BackgroundColor3 = T.Background, BackgroundTransparency = 0.06, GroupTransparency = 1, Parent = bar }, {
		new("UICorner", { CornerRadius = UDim.new(0, 6) }),
		Make.pad(10, 0),
	})
	local caption = Make.mono("", 13, T.Text, { AutomaticSize = Enum.AutomaticSize.X, Size = UDim2.fromScale(0, 1), TextTruncate = Enum.TextTruncate.None, Parent = tag })
	local slots, said, heldAt = {}, 0, nil

	local function middle(at)
		return 2 + (at - 0.5) * SLOT
	end

	local function hold(at, name)
		if at == heldAt then
			return
		end
		local fresh = heldAt == nil
		heldAt = at
		if not at then
			Theme.tween(marker, 0.15, { BackgroundTransparency = 1 })
			Theme.tween(outline, 0.15, { Transparency = 1 })
			Theme.tween(tag, 0.15, { GroupTransparency = 1 })
			return
		end
		if fresh then
			marker.Position = UDim2.new(0, middle(at), 0.5, 0)
			tag.Position = UDim2.new(0, middle(at), 0, -4)
		end
		Theme.tween(marker, 0.28, { Position = UDim2.new(0, middle(at), 0.5, 0), BackgroundTransparency = 0.82 })
		Theme.tween(outline, 0.15, { Transparency = 0 })
		caption.Text = name
		Theme.tween(tag, 0.28, { Position = UDim2.new(0, middle(at), 0, -8), GroupTransparency = 0 })
		said += 1
		local mine = said
		task.delay(1.8, function()
			if mine == said and tag.Parent then
				Theme.tween(tag, 0.4, { GroupTransparency = 1 })
			end
		end)
	end

	local function make(at)
		local slot = { held = false }
		local button = new("TextButton", { Name = `Slot{at}`, Position = UDim2.fromOffset(2 + (at - 1) * SLOT, 2), Size = UDim2.fromOffset(SLOT, SLOT), BackgroundTransparency = 1, Parent = bar })
		local wash = new("Frame", { AnchorPoint = CENTER, Position = MIDDLE, Size = UDim2.new(1, -6, 1, -6), BackgroundColor3 = T.Line, BackgroundTransparency = 1, Parent = button }, { Make.corner(0.8) })
		local icon = new("ImageLabel", { BackgroundTransparency = 1, AnchorPoint = CENTER, Position = MIDDLE, Size = UDim2.fromOffset(34, 34), ScaleType = Enum.ScaleType.Fit, Parent = button })
		local name = Make.text("", 12, T.Muted, Enum.FontWeight.SemiBold, { AnchorPoint = CENTER, Position = UDim2.new(0.5, 0, 0.5, if setup.touch then 0 else 5), Size = UDim2.new(1, -8, 1, -20), TextXAlignment = Enum.TextXAlignment.Center, Parent = button })
		local key = nil
		if not setup.touch then
			key = Make.mono(tostring(at % 10), 10, T.Muted, { Position = UDim2.fromOffset(9, 6), Size = UDim2.fromOffset(12, 12), Parent = button })
		end
		local scale = new("UIScale", { Parent = button })
		Make.states(button, function(state)
			slot.state = state
			Theme.tween(wash, 0.14, { BackgroundTransparency = if state == "Idle" or slot.held then 1 else 0.93 })
			Theme.tween(scale, 0.18, { Scale = if state == "Down" then 0.94 else 1 }, BACK)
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
				Theme.tween(name, 0.15, { TextColor3 = if tool.held then T.Text else T.Muted })
				if key then
					Theme.tween(key, 0.15, { TextColor3 = if tool.held then T.Accent else T.Muted })
				end
			end
		end
		slot.button = button
		return slot
	end

	hud.parts.Hotbar = bar
	local before = 0
	table.insert(updates, function(state)
		local tools = state.hotbar or {}
		local count = math.min(#tools, 10)
		local on = count > 0 and not hud.off.Hotbar
		bar.Visible = on
		healthRow.Position = UDim2.new(0.5, 0, 1, if on then -MARGIN - SLOT - 14 else -MARGIN)
		for at = #slots, count + 1, -1 do
			slots[at].button:Destroy()
			slots[at] = nil
		end
		local at, name = nil, nil
		for index = 1, count do
			slots[index] = slots[index] or make(index)
			slots[index].show(tools[index])
			if tools[index].held then
				at, name = index, tools[index].name
			end
		end
		if count ~= before then
			before = count
			Theme.tween(bar, 0.25, { Size = UDim2.fromOffset(math.max(count, 1) * SLOT + 4, SLOT + 4) })
		end
		hold(at, name)
	end)
end

local function number(text)
	return tonumber((string.gsub(text, ",", "")))
end

-- Alone in a game, the stats are readouts; a change shows as the editor
-- shows one, +25 in green or -25 in red.
local function stats(hud, canvas, updates)
	local box = group({ Name = "Stats", AnchorPoint = Vector2.new(1, 0), Position = UDim2.new(1, -MARGIN, 0, MARGIN), AutomaticSize = Enum.AutomaticSize.X, Size = UDim2.fromOffset(0, 50), Visible = false, Parent = canvas }, {
		Make.list(0, true),
		Make.pad(4, 0),
	})
	local cells = {}
	local function make(name)
		local cell = new("Frame", { Name = name, BackgroundTransparency = 1, AutomaticSize = Enum.AutomaticSize.X, Size = UDim2.new(0, 0, 1, 0), Parent = box }, { Make.pad(16, 0) })
		local value = Make.text("", 18, T.Text, Enum.FontWeight.Bold, { AutomaticSize = Enum.AutomaticSize.X, Position = UDim2.fromOffset(0, 6), Size = UDim2.fromOffset(0, 22), TextTruncate = Enum.TextTruncate.None, Parent = cell })
		Make.mono(string.upper(name), 10, T.Muted, { AutomaticSize = Enum.AutomaticSize.X, Position = UDim2.fromOffset(0, 28), Size = UDim2.fromOffset(0, 14), TextTruncate = Enum.TextTruncate.None, Parent = cell })
		local cut = new("Frame", { Name = "Cut", BackgroundTransparency = 1, Size = UDim2.new(0, 8, 1, 0), Parent = box }, {
			Make.icon("shard", 0, T.Line, { AnchorPoint = CENTER, Position = MIDDLE, Size = UDim2.fromOffset(8, 20), ImageTransparency = 0.86 }),
		})
		return { frame = cell, value = value, cut = cut }
	end
	local function changed(cell, by)
		local text = string.format(if by % 1 == 0 then "%+d" else "%+.2f", by)
		local label = new("CanvasGroup", { Name = "Change", AutomaticSize = Enum.AutomaticSize.X, Position = UDim2.fromOffset(-8, 42), Size = UDim2.fromOffset(0, 22), BackgroundColor3 = T.Background, BackgroundTransparency = T.SurfaceTransparency, GroupTransparency = 1, Parent = cell.frame }, {
			new("UICorner", { CornerRadius = UDim.new(0, 6) }),
			Make.pad(8, 0),
			Make.mono(text, 13, if by > 0 then T.Good else T.Danger, { AutomaticSize = Enum.AutomaticSize.X, Size = UDim2.fromScale(0, 1), TextTruncate = Enum.TextTruncate.None }),
		})
		if cell.said then
			cell.said:Destroy()
		end
		cell.said = label
		Theme.tween(label, 0.25, { Position = UDim2.fromOffset(-8, 57), GroupTransparency = 0 })
		task.delay(1.2, function()
			if label.Parent then
				Theme.tween(label, 0.35, { GroupTransparency = 1 })
				task.wait(0.35)
				label:Destroy()
				if cell.said == label then
					cell.said = nil
				end
			end
		end)
	end
	hud.parts.Stats = box
	table.insert(updates, function(state)
		local players, names = state.players or {}, state.stats or {}
		local on = #players == 1 and #names > 0 and not hud.off.PlayerList and not hud.folded
		box.Visible = on
		if not on then
			return
		end
		for name, cell in cells do
			if not table.find(names, name) then
				cell.frame:Destroy()
				cell.cut:Destroy()
				cells[name] = nil
			end
		end
		for at, name in names do
			local cell = cells[name] or make(name)
			cells[name] = cell
			cell.frame.LayoutOrder = at * 2
			cell.cut.LayoutOrder = at * 2 - 1
			cell.cut.Visible = at > 1
			local text = players[1].stats[at] or ""
			local old, now = number(cell.value.Text), number(text)
			if old and now and old ~= now then
				changed(cell, now - old)
				cell.value.TextColor3 = Theme.get(if now > old then "Good" else "Danger")
				Theme.tween(cell.value, 0.8, { TextColor3 = T.Text })
			end
			cell.value.Text = text
		end
	end)
end

return function(hud, canvas, updates, open)
	menuButton(hud, canvas, updates, open)
	hotbar(hud, canvas, updates, health(hud, canvas, updates))
	stats(hud, canvas, updates)
end
