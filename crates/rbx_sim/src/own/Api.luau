-- `rbxnative.CoreGui`: how a game makes the interface over it its own. What
-- a game hands in is checked here, so a mistake is told at its own line.

local Theme = import("Theme")
local Hud = import("Hud")
local Menu = import("Menu")
local Notices = import("Notices")
local Controls = import("Controls")
local Signal = import("Signal")
local Talk = import("Talk")
local Together = import("Multiplayer")
local Shop = import("Shop")

local setup = host.setup

local Api = { state = {}, kept = {} }

if type(setup.kept) == "table" then
	Api.kept = setup.kept
end

local PARTS = { Menu = true, TopBar = true, Hotbar = true, Health = true, PlayerList = true, Notices = true, Chat = true }

local CoreGui = {}
Api.CoreGui = CoreGui

CoreGui.MenuOpened = Menu.Opened
CoreGui.MenuClosed = Menu.Closed

local function want(value, kind, what)
	if type(value) ~= kind then
		error(`{what} must be a {kind}, not a {typeof(value)}`, 3)
	end
	return value
end

local function maybe(value, kind, what)
	if value ~= nil and type(value) ~= kind then
		error(`{what} must be a {kind}, not a {typeof(value)}`, 3)
	end
	return value
end

local function image(value, what)
	if value ~= nil and type(value) ~= "string" and type(value) ~= "number" then
		error(`{what} must be an image or the name of an icon`, 3)
	end
	return value
end

local function part(name)
	if not PARTS[name] then
		local names = {}
		for known in PARTS do
			table.insert(names, known)
		end
		table.sort(names)
		error(`{tostring(name)} is not a part of the CoreGui: it has {table.concat(names, ", ")}`, 3)
	end
	return name
end

-- Look ---------------------------------------------------------------------

function CoreGui:GetStyle()
	return Theme.style
end

-- "RbxNative" or "Classic", the layout Roblox players know.
function CoreGui:SetStyle(style)
	if not Theme.isStyle(style) then
		error(`there is no style called {tostring(style)}: use "RbxNative" or "Classic"`, 2)
	end
	if style ~= Theme.style then
		Theme.use(style)
		Api.rebuild()
	end
end

function CoreGui:SetTheme(values)
	want(values, "table", "The theme")
	Theme.change(values)
end

function CoreGui:GetTheme()
	return Theme.all()
end

function CoreGui:SetTitle(title)
	Menu.title = want(title, "string", "The title")
	Menu.refresh()
end

-- An image in the title's place; nil brings the title back.
function CoreGui:SetLogo(logo)
	Menu.logo = image(logo, "The logo")
	Menu.refresh()
end

-- Parts --------------------------------------------------------------------

function CoreGui:SetEnabled(name, on)
	part(name)
	want(on, "boolean", "SetEnabled's second argument")
	local off = if on then nil else true
	if name == "Menu" then
		Menu.off.Menu = off
		Hud.off.TopBar = off
		if not on then
			Menu.close()
		end
	elseif name == "Notices" then
		Api.quiet = off
	elseif name == "Chat" then
		Talk.off = not on
		Talk.update(Api.state)
	else
		Hud.off[name] = off
	end
	Hud.update(Api.state)
end

function CoreGui:IsEnabled(name)
	part(name)
	if name == "Menu" then
		return not Menu.off.Menu
	elseif name == "Notices" then
		return not Api.quiet
	elseif name == "Chat" then
		return not Talk.off
	end
	return not Hud.off[name]
end

-- The part's own instance, to restyle or build on. SetStyle makes new ones.
function CoreGui:GetInstance(name)
	return Hud.parts[part(name)]
end

-- Menu ---------------------------------------------------------------------

function CoreGui:OpenMenu(page)
	Menu.show(maybe(page, "string", "The page"))
end

function CoreGui:CloseMenu()
	Menu.close()
end

function CoreGui:IsMenuOpen()
	return Menu.open
end

local function listed(list, item, more)
	table.insert(list, item)
	Menu.refresh()
	local handle = more or {}
	function handle:Remove()
		local at = table.find(list, item)
		if at then
			table.remove(list, at)
			Menu.refresh()
		end
	end
	return handle
end

-- A page of the game's own: { Name, Icon, Order, Build = function(frame) }.
-- What Build returns, if it is a function, runs when the page goes.
function CoreGui:AddPage(page)
	want(page, "table", "The page")
	want(page.Name, "string", "Name")
	want(page.Build, "function", "Build")
	maybe(page.Order, "number", "Order")
	image(page.Icon, "Icon")
	return listed(Menu.pages, table.clone(page))
end

-- Takes one of the built-in pages out, or puts it back.
function CoreGui:SetPageEnabled(name, on)
	want(name, "string", "The page's name")
	Menu.off[name] = if on then nil else true
	Menu.refresh()
end

-- An entry that does something: { Text, Icon, Order, KeepOpen, Callback }.
function CoreGui:AddMenuItem(item)
	want(item, "table", "The item")
	want(item.Text, "string", "Text")
	want(item.Callback, "function", "Callback")
	maybe(item.Order, "number", "Order")
	image(item.Icon, "Icon")
	return listed(Menu.items, table.clone(item))
end

-- A setting of the game's own on the Settings page:
-- { Kind = "Toggle" | "Slider" | "Choice" | "Button", Text, Hint, Default,
--   Min, Max, Step, Options, Id, Callback }. With an Id the player's choice
-- is kept between runs, and Callback hears it at once.
function CoreGui:AddSetting(setting)
	want(setting, "table", "The setting")
	want(setting.Text, "string", "Text")
	want(setting.Callback, "function", "Callback")
	maybe(setting.Hint, "string", "Hint")
	maybe(setting.Id, "string", "Id")
	local kind = setting.Kind or "Toggle"
	local makers = { Toggle = Controls.toggle, Slider = Controls.slider, Choice = Controls.choice, Button = Controls.button }
	local maker = makers[kind]
	if not maker then
		error(`Kind must be "Toggle", "Slider", "Choice" or "Button", not {tostring(kind)}`, 2)
	end
	setting = table.clone(setting)
	if kind == "Slider" then
		setting.Min = maybe(setting.Min, "number", "Min") or 0
		setting.Max = maybe(setting.Max, "number", "Max") or 1
		if setting.Max <= setting.Min then
			error("Max must be above Min", 2)
		end
		if setting.Step ~= nil and want(setting.Step, "number", "Step") <= 0 then
			error("Step must be above 0", 2)
		end
	elseif kind == "Choice" then
		if #want(setting.Options, "table", "Options") == 0 then
			error("Options needs at least one choice", 2)
		end
	end
	local value = setting.Default
	local kept = setting.Id and Api.kept[setting.Id]
	local fits = kept ~= nil
	if fits then
		if kind == "Toggle" then
			fits = type(kept) == "boolean"
		elseif kind == "Slider" then
			fits = type(kept) == "number" and kept >= setting.Min and kept <= setting.Max
		elseif kind == "Choice" then
			fits = table.find(setting.Options, kept) ~= nil
		end
	end
	if fits then
		value = kept
	elseif kind == "Slider" then
		value = maybe(value, "number", "Default") or setting.Min
	elseif kind == "Choice" and value == nil then
		value = setting.Options[1]
	elseif kind == "Toggle" then
		value = value == true
	end
	local shown = nil
	local function changed(to)
		value = to
		if setting.Id then
			Api.kept[setting.Id] = to
			host.request("Save", Api.kept)
		end
		task.spawn(setting.Callback, to)
	end
	local entry = {}
	function entry.build()
		shown = maker({
			Text = setting.Text,
			Hint = setting.Hint,
			Icon = setting.Icon,
			Min = setting.Min,
			Max = setting.Max,
			Step = setting.Step,
			Options = setting.Options,
			Format = setting.Format,
			Value = value,
			Changed = changed,
			Callback = function()
				task.spawn(setting.Callback)
			end,
		})
		return shown
	end
	local handle = {}
	function handle:Get()
		return value
	end
	function handle:Set(to)
		value = to
		if shown and shown.Frame.Parent then
			shown.set(to)
		end
		changed(to)
	end
	if fits then
		task.spawn(setting.Callback, value)
	end
	return listed(Menu.settings, entry, handle)
end

-- Notices ------------------------------------------------------------------

-- { Title, Text, Icon, Duration, Buttons = { { Text, Callback } } }
function CoreGui:Notify(notice)
	want(notice, "table", "The notice")
	want(notice.Title, "string", "Title")
	maybe(notice.Text, "string", "Text")
	maybe(notice.Duration, "number", "Duration")
	image(notice.Icon, "Icon")
	for _, button in maybe(notice.Buttons, "table", "Buttons") or {} do
		want(button.Text, "string", "A button's Text")
		maybe(button.Callback, "function", "A button's Callback")
	end
	Notices.show(notice)
end

table.freeze(CoreGui)

-- The engine's side --------------------------------------------------------

function Api.rebuild()
	local name = Menu.open
	Menu.close()
	Hud.destroy()
	Talk.destroy()
	Notices.destroy()
	Hud.build(function()
		Menu.show()
	end)
	Notices.build()
	Talk.build()
	Hud.update(Api.state)
	Talk.update(Api.state)
	if name then
		Menu.show()
	end
end

function Api.update(state)
	Api.state = state
	Theme.still = state.settings ~= nil and state.settings.ReducedMotion == true
	local word = Together.update(state.together)
	Shop.update(state.selling)
	Hud.update(state)
	Talk.update(state)
	Menu.update(state)
	-- Nothing to play until a server has the player: only the way to one.
	Menu.stay = state.together ~= nil and setup.mode == "Server" and state.together.state ~= "Playing"
	if Menu.stay and not Menu.open then
		Menu.show("Play together")
	end
	-- Said whatever the game turned off: it is why they are back here.
	if word then
		Notices.show({ Title = "Play together", Text = word, Duration = 8 })
	end
	for _, notice in state.notices or {} do
		if not Api.quiet then
			Notices.show({ Title = notice.title, Text = notice.text })
		end
	end
end

return Api
