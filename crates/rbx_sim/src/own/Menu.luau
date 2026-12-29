-- The menu, in both styles: the pages, what is under them and what the game
-- added, by mouse, finger, keys or gamepad.

local UserInputService = game:GetService("UserInputService")
local GuiService = game:GetService("GuiService")

local Theme = import("Theme")
local Make = import("Make")
local Pages = import("Pages")
local Play = import("Play")
local Account = import("Account")
local AccountPage = import("AccountPage")
local Together = import("Multiplayer")
local T, new = Theme.T, Make.new
local Signal = import("Signal")

local setup = host.setup
local BACK = Enum.EasingStyle.Back
local CENTER = Vector2.new(0.5, 0.5)
local MIDDLE = UDim2.fromScale(0.5, 0.5)

local Menu = { started = os.clock(), open = false, state = {}, pages = {}, items = {}, settings = {}, title = setup.title, logo = nil }
Menu.Opened, Menu.sayOpened = Signal.new()
Menu.Closed, Menu.sayClosed = Signal.new()

local screen, canvas, size
local group -- what fades and moves as one
local current -- the page showing: { name, update, controls, frame }
local focus = { list = {}, at = 0 }
local asking = nil -- the question up, if any
local leaveLook -- how the style's own motion runs backwards

local function setFocus(list, at)
	local old = focus.list[focus.at]
	if old then
		old.focus(false)
	end
	focus.list, focus.at = list, at
	local item = list[at]
	if item then
		item.focus(true)
		local frame = item.Frame
		local around = frame and frame:FindFirstAncestorOfClass("ScrollingFrame")
		if around then
			local top = frame.AbsolutePosition.Y - around.AbsolutePosition.Y
			local over = top + frame.AbsoluteSize.Y - around.AbsoluteWindowSize.Y
			if top < 0 or over > 0 then
				local by = if top < 0 then top - 12 else over + 12
				Theme.tween(around, 0.2, { CanvasPosition = around.CanvasPosition + Vector2.new(0, by) })
			end
		end
	end
end

-- What there is to show, in order: ours and the game's.
local function pageList()
	local list = {}
	local function add(name, icon, order, build)
		if not Menu.off[name] then
			table.insert(list, { name = name, icon = icon, order = order, build = build, own = Pages[name] == build or build == Play or build == AccountPage })
		end
	end
	if Together.on then
		-- Its players are on it.
		add("Play together", "people", 5, Play)
	elseif #(Menu.state.players or {}) > 1 then
		add("Players", "people", 10, Pages.Players)
	end
	add("Settings", "gear", 20, Pages.Settings)
	if #(Menu.state.emotes or {}) > 0 then
		add("Emotes", "emote", 30, Pages.Emotes)
	end
	if Account.on() then
		add("Account", "person", 15, AccountPage)
	end
	add("Controls", "keys", 40, Pages.Controls)
	for _, page in Menu.pages do
		add(page.Name, page.Icon or "star", page.Order or 50, function(parent)
			local clean = page.Build(parent)
			return {}, function() end, clean
		end)
	end
	table.sort(list, function(a, b)
		return a.order < b.order
	end)
	return list
end
Menu.off = {}

local function closePage()
	if current then
		if type(current.clean) == "function" then
			task.spawn(current.clean)
		end
		current.frame:Destroy()
		current = nil
	end
end

-- Puts `page` in `parent`, sliding in.
local function openPage(page, parent)
	closePage()
	local frame = new("CanvasGroup", {
		Name = page.name,
		BackgroundTransparency = 1,
		GroupTransparency = 1,
		Position = UDim2.fromOffset(0, 18),
		Size = UDim2.fromScale(1, 1),
		Parent = parent,
	})
	local scroll = new("ScrollingFrame", {
		BackgroundTransparency = 1,
		Size = UDim2.fromScale(1, 1),
		CanvasSize = UDim2.new(),
		AutomaticCanvasSize = Enum.AutomaticSize.Y,
		ScrollBarThickness = 4,
		ScrollBarImageColor3 = T.Muted,
		ScrollBarImageTransparency = 0.5,
		ScrollingDirection = Enum.ScrollingDirection.Y,
		Parent = frame,
	}, { if Theme.style == "Classic" then Make.pad(2, 2, 14, 8) else Make.pad(0, 0, 0, 8) })
	local controls, update, clean = page.build(scroll, Menu.state, Menu.settings, Menu.close)
	current = { name = page.name, frame = frame, controls = controls, update = update, clean = clean }
	Theme.tween(frame, 0.3, { GroupTransparency = 0, Position = UDim2.new() })
end

local function ask(question, detail, yes, act)
	local shade = new("TextButton", {
		Name = "Question",
		Size = UDim2.fromScale(1, 1),
		BackgroundColor3 = Color3.new(),
		BackgroundTransparency = 1,
		ZIndex = 50,
		Parent = canvas,
	})
	local card = new("Frame", {
		AnchorPoint = CENTER,
		Position = MIDDLE,
		Size = UDim2.fromOffset(400, 190),
		BackgroundColor3 = T.Surface,
		Parent = shade,
	}, {
		Make.corner(1.3),
		Make.line(0.86),
		Make.text(question, 22, T.Text, Enum.FontWeight.Bold, { Position = UDim2.fromOffset(26, 24), Size = UDim2.new(1, -52, 0, 28) }),
		Make.text(detail, 15, T.Muted, nil, { Position = UDim2.fromOffset(26, 56), Size = UDim2.new(1, -52, 0, 44), TextWrapped = true, TextYAlignment = Enum.TextYAlignment.Top }),
	})
	local scale = new("UIScale", { Scale = 0.9, Parent = card })
	Theme.tween(shade, 0.2, { BackgroundTransparency = 0.4 })
	Theme.tween(scale, 0.3, { Scale = 1 }, BACK)
	local list = {}
	local before, at = focus.list, focus.at
	local function done()
		asking = nil
		shade:Destroy()
		setFocus(before, at)
	end
	for index, choice in { { "Stay", T.Raised, T.Text, done }, { yes, T.Danger, if Theme.style == "Classic" then Color3.new(1, 1, 1) else T.AccentText, function()
		done()
		act()
	end } } do
		local button = new("TextButton", {
			AnchorPoint = Vector2.new(0, 1),
			Position = UDim2.new((index - 1) / 2, if index == 1 then 26 else 6, 1, -24),
			Size = UDim2.new(0.5, -32, 0, 46),
			BackgroundColor3 = choice[2],
			BackgroundTransparency = 0,
			Text = choice[1],
			TextSize = 16,
			TextColor3 = choice[3],
			FontFace = T.Weight(Enum.FontWeight.Bold),
			Parent = card,
		}, { Make.corner(0.8) })
		local line = Make.line(1, 2)
		line.Parent = button
		Make.states(button, function(state)
			Theme.tween(button, 0.15, { BackgroundTransparency = if state == "Idle" then 0 else 0.2 })
		end, choice[4])
		table.insert(list, {
			Frame = button,
			focus = function(on)
				line.Transparency = if on then 0 else 1
			end,
			activate = choice[4],
			adjust = function(by)
				setFocus(list, math.clamp(focus.at + by, 1, 2))
			end,
		})
	end
	asking = done
	setFocus(list, 1)
end

local function reset()
	Menu.close()
	host.request("Reset")
end

local function leave()
	ask(if setup.exported then "Quit the game?" else "Leave the game?", "What the game saves for you stays saved.", if setup.exported then "Quit" else "Leave", function()
		host.request("Leave")
	end)
end

-- What isn't a page: { text, icon, act }.
local function actions()
	local list = {}
	for _, item in Menu.items do
		table.insert(list, {
			text = item.Text,
			icon = item.Icon or "star",
			theirs = true,
			order = item.Order or 60,
			act = function()
				if item.KeepOpen ~= true then
					Menu.close()
				end
				task.spawn(item.Callback)
			end,
		})
	end
	if Menu.state.canReset and not Menu.off.Reset then
		table.insert(list, { text = "Reset character", icon = "reset", order = 80, act = reset, key = "R" })
	end
	table.insert(list, { text = if setup.exported then "Quit" else "Leave", icon = "leave", order = 90, act = leave, danger = true, key = "L" })
	table.sort(list, function(a, b)
		return a.order < b.order
	end)
	return list
end

-- What the two styles' files, `Classic` and `Docks`, work with.
local frame = {
	menu = Menu,
	focus = focus,
	setFocus = setFocus,
	pages = pageList,
	actions = actions,
	openPage = openPage,
	closePage = closePage,
	page = function()
		return current
	end,
}

function Menu.show(wanted)
	if Menu.open or Menu.off.Menu then
		return
	end
	if screen then
		-- Still on its way out.
		screen:Destroy()
	end
	Menu.open = true
	Menu.intoPage = nil
	screen, canvas, size = Make.screen("Menu", 20)
	local root = new("CanvasGroup", { Name = "Menu", BackgroundTransparency = 1, GroupTransparency = 1, Size = UDim2.fromScale(1, 1), Parent = canvas })
	group = {
		Root = root,
		-- A button, so nothing under it hears a press.
		Shade = new("TextButton", { Name = "Shade", AnchorPoint = CENTER, Position = MIDDLE, Size = UDim2.new(1, 400, 1, 400), BackgroundColor3 = T.Background, BackgroundTransparency = 0, Parent = root }),
		Body = new("Frame", { Name = "Body", BackgroundTransparency = 1, Size = UDim2.fromScale(1, 1), Parent = root }),
	}
	host.request("Menu", true)
	frame.group, frame.size, frame.wanted = group, size, wanted
	leaveLook = import(if Theme.style == "Classic" then "Classic" else "Docks")(frame)
	Theme.tween(root, if Theme.style == "Classic" then 0.22 else 0.12, { GroupTransparency = 0 })
	Menu.sayOpened()
end

function Menu.close()
	if not Menu.open or Menu.stay then
		return
	end
	Menu.open = false
	asking = nil
	host.request("Menu", false)
	setFocus({}, 0)
	leaveLook()
	Theme.tween(group.Root, 0.2, { GroupTransparency = 1 }, Enum.EasingStyle.Quint, Enum.EasingDirection.In)
	local going = screen
	task.delay(if Theme.still then 0 else 0.2, function()
		if screen == going then
			closePage()
			screen = nil
		end
		going:Destroy()
	end)
	Menu.sayClosed()
end

function Menu.toggle()
	if Menu.open then
		Menu.close()
	else
		Menu.show()
	end
end

function Menu.update(state)
	Menu.state = state
	if Menu.open and current then
		current.update(state)
	end
end

-- Rebuilds an open menu: something it shows was added or taken away.
function Menu.refresh()
	if Menu.open then
		local name = current and current.name
		closePage()
		Menu.open = false
		Menu.show(name)
	end
end

local NEXT = { Down = 1, S = 1, Tab = 1, DPadDown = 1 }
local PREVIOUS = { Up = 1, W = 1, DPadUp = 1 }
local MORE = { Right = 1, D = 1, DPadRight = 1 }
local LESS = { Left = 1, A = 1, DPadLeft = 1 }
local PRESS = { Return = 1, KeypadEnter = 1, Space = 1, ButtonA = 1 }

function Menu.key(name)
	if not Menu.open then
		return
	end
	local item = focus.list[focus.at]
	if name == "ButtonB" then
		if asking then
			asking()
		elseif not Menu.goBack() then
			Menu.close()
		end
	elseif name == "R" and not asking and Theme.style == "Classic" and Menu.state.canReset then
		reset()
	elseif name == "L" and not asking and Theme.style == "Classic" then
		leave()
	elseif NEXT[name] or PREVIOUS[name] then
		if asking then
			return
		end
		local by = if NEXT[name] then 1 else -1
		if item and item.tab and by == 1 and Menu.intoPage and Menu.intoPage() then
			return
		end
		if #focus.list > 0 then
			local at = focus.at + by
			if at < 1 and Menu.goBack() then
				return
			end
			setFocus(focus.list, (at - 1) % #focus.list + 1)
		end
	elseif item and MORE[name] then
		item.adjust(1)
	elseif item and LESS[name] then
		if current and table.find(current.controls, item) and item.set == nil then
			Menu.goBack()
		else
			item.adjust(-1)
		end
	elseif item and PRESS[name] then
		item.activate()
	end
end

-- Escape: a question first, then the page, then the menu itself.
function Menu.escape()
	if asking then
		asking()
	else
		Menu.toggle()
	end
end

return Menu
