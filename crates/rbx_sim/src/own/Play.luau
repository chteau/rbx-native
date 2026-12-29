-- The page to play together: let friends in or go to a game, and who is
-- here. It is made of sections, each built again only when what it shows
-- changed, so a press or a word half written isn't lost to a new ping.

local Theme = import("Theme")
local Make = import("Make")
local Controls = import("Controls")
local Pages = import("Pages")
local Phrases = import("Phrases")
local Notices = import("Notices")
local Talk = import("Talk")
local Together = import("Multiplayer")
local T, new = Theme.T, Make.new

local setup = host.setup
local BUSY = { Opening = true, Joining = true }
-- Less than what the engine keeps looking for on one request.
local LOOK_AGAIN = 4

local function classic()
	return Theme.style == "Classic"
end

-- A row to press. Nothing is in its right half, so its text may be.
local function button(options)
	local control = Controls.button(options)
	for _, child in control.Frame:GetChildren() do
		if child:IsA("TextLabel") then
			child.Size = UDim2.new(1, -72, 0, child.Size.Y.Offset)
		end
	end
	return control
end

-- A small button for a row's own actions.
local function chip(text, danger, press)
	local made = new("TextButton", {
		Name = text,
		AutomaticSize = Enum.AutomaticSize.X,
		Size = UDim2.fromOffset(0, if setup.touch then 40 else 32),
		BackgroundColor3 = T.Raised,
		BackgroundTransparency = 0.1,
		Text = text,
		TextSize = 14,
		TextColor3 = if danger then T.Danger else T.Text,
		FontFace = T.Weight(Enum.FontWeight.SemiBold),
	}, { Make.corner(0.7), Make.pad(14, 0) })
	Make.states(made, function(state)
		Theme.tween(made, 0.15, { BackgroundTransparency = if state == "Idle" then 0.1 else 0.5 })
	end, press)
	return made
end

local function strip(chips)
	local frame = new("Frame", {
		Name = "Actions",
		BackgroundTransparency = 1,
		AutomaticSize = Enum.AutomaticSize.Y,
		Size = UDim2.new(1, 0, 0, 0),
	}, { Make.pad(if classic() then 62 else 58, 4, 12, 10), Make.list(8, true, { Wraps = true }) })
	for order, one in chips do
		one.LayoutOrder = order
		one.Parent = frame
	end
	return { Frame = frame }
end

local function note(text)
	return {
		Frame = Make.text(text, 14, T.Muted, nil, {
			AutomaticSize = Enum.AutomaticSize.Y,
			Size = UDim2.new(1, 0, 0, 0),
			TextWrapped = true,
			TextTruncate = Enum.TextTruncate.None,
		}),
		note = true,
	}
end

local function labelled(control, text)
	for _, child in control.Frame:GetChildren() do
		if child:IsA("TextLabel") and child.Text == text then
			return child
		end
	end
	return nil
end

local function countOf(players, seats)
	return `{players} of {seats} {if seats == 1 then "player" else "players"}`
end

-- How the game stands, at the top: a dot, a line and what it means.
local function card(now, count)
	local title, detail
	local state = now.state
	local seats = now.seats or 1
	if state == "Opening" then
		title, detail = "Opening your game", "Finding out how friends can reach you."
	elseif state == "Hosting" then
		title, detail = "Friends can join", `{countOf(count, seats)}. The game ends for them when you close it.`
	elseif state == "Joining" then
		title, detail = "Connecting", now.where or "This can take a few seconds."
	elseif state == "Playing" then
		title, detail = now.where or "Playing together", `{countOf(count, seats)}.`
	elseif state == "Lobby" then
		title, detail = "Pick a server", "Everybody plays there, together."
	else
		title, detail = "Only you are here", "Let friends into your game, or go to theirs."
	end
	local tone = if BUSY[state] then T.Accent elseif state == "Hosting" or state == "Playing" then T.Good else T.Muted
	local frame = new("Frame", {
		Name = "Status",
		Size = UDim2.new(1, 0, 0, 76),
		BackgroundColor3 = if classic() then T.Raised else T.Line,
		BackgroundTransparency = if classic() then 0.55 else 0.97,
	}, if classic() then { Make.corner(0.8) } else {})
	local dot = new("Frame", {
		Name = "Dot",
		AnchorPoint = Vector2.new(0.5, 0.5),
		Position = UDim2.fromOffset(28, 27),
		Size = UDim2.fromOffset(10, 10),
		BackgroundColor3 = tone,
		Parent = frame,
	}, { Make.round() })
	if BUSY[state] and not Theme.still then
		local ring = new("Frame", {
			AnchorPoint = Vector2.new(0.5, 0.5),
			Position = UDim2.fromScale(0.5, 0.5),
			Size = UDim2.fromOffset(10, 10),
			BackgroundColor3 = tone,
			BackgroundTransparency = 0.4,
			Parent = dot,
		}, { Make.round() })
		local info = TweenInfo.new(1.1, Enum.EasingStyle.Quad, Enum.EasingDirection.Out, -1)
		game:GetService("TweenService"):Create(ring, info, { Size = UDim2.fromOffset(30, 30), BackgroundTransparency = 1 }):Play()
	end
	Make.text(title, 18, T.Text, Enum.FontWeight.Bold, { Position = UDim2.fromOffset(48, 14), Size = UDim2.new(1, -140, 0, 26), Parent = frame })
	Make.text(detail, 14, T.Muted, nil, { Position = UDim2.fromOffset(48, 41), Size = UDim2.new(1, -64, 0, 20), Parent = frame })
	local ping = Make.mono("", 13, T.Muted, {
		AnchorPoint = Vector2.new(1, 0),
		Position = UDim2.new(1, -16, 0, 14),
		Size = UDim2.fromOffset(80, 26),
		TextXAlignment = Enum.TextXAlignment.Right,
		Parent = frame,
	})
	return { Frame = frame }, function(now)
		local ms = if now.state == "Playing" then now.ping else nil
		ping.Text = if ms then `{ms} ms` else ""
		Theme.set(ping, "TextColor3", if ms and ms > 180 then T.Danger else T.Muted)
	end
end

local function copyInvite(list, invite)
	if not invite or not setup.clipboard then
		return
	end
	local text = "Copy the invite"
	local control
	control = button({
		Text = text,
		Hint = "Send it to a friend, who pastes it on this page",
		Icon = "copy",
		Callback = function()
			host.request("Copy", invite)
			local label = labelled(control, text)
			if label then
				label.Text = "Copied"
				task.delay(2, function()
					label.Text = text
				end)
			end
		end,
	})
	table.insert(list, control)
end

local function simply(name, icon, hint, request)
	return button({ Text = name, Hint = hint, Icon = icon, Callback = function()
		host.request(request)
	end })
end

-- What can be done about it.
local function ways(now)
	local list = {}
	local state = now.state
	if state == "Alone" then
		table.insert(list, simply("Let friends in", "people", "They play here with you, in your game", "Host"))
	elseif state == "Hosting" then
		copyInvite(list, now.invite)
		table.insert(list, simply("Close the game to friends", "close", "Whoever is here has to leave", "Together"))
	elseif BUSY[state] then
		table.insert(list, simply("Cancel", "close", nil, "Together"))
	elseif state == "Playing" then
		copyInvite(list, now.invite)
		table.insert(list, simply("Leave this game", "leave", if setup.mode == "Friends" then "Back to your own" else "Back to the servers", "Together"))
	end
	if state == "Alone" or state == "Lobby" then
		if setup.clipboard then
			table.insert(list, simply("Join with an invite", "chat", "Copy what a friend sent you, then press here", "Paste"))
		end
		if not setup.touch then
			table.insert(list, Controls.field({
				Text = "Join by address",
				Placeholder = "Invite or address",
				Entered = function(text)
					host.request("Join", text)
				end,
			}))
		end
	end
	return list
end

local function gameHint(one)
	if not one.players then
		return if one.gone then "Not answering" else "Looking..."
	end
	local hint = if one.players >= one.seats then "Full" else countOf(one.players, one.seats)
	return if one.ping then `{hint}, {one.ping} ms` else hint
end

-- `heading`, then a row for each of `games`.
local function gameList(heading, games, empty)
	local list = { Controls.heading(heading) }
	local hints = {}
	for _, one in games do
		local hint = gameHint(one)
		local control = button({ Text = one.name, Hint = hint, Icon = "play", Callback = function()
			host.request("Join", one.code)
		end })
		hints[one.code] = labelled(control, hint)
		table.insert(list, control)
	end
	if #games == 0 then
		table.insert(list, note(empty))
	end
	return list, function(games)
		for _, one in games do
			if hints[one.code] then
				hints[one.code].Text = gameHint(one)
			end
		end
	end
end

local function codes(games)
	local all = {}
	for _, one in games do
		table.insert(all, one.code .. one.name)
	end
	return table.concat(all, "\n")
end

return function(parent, state)
	Make.list(if classic() then 8 else 0).Parent = parent
	local controls, sections = {}, {}
	local latest = state
	local alive = true
	-- The player whose actions are out, and whether it is the reasons.
	local chosen, reporting = nil, false
	local update

	local function section(order)
		local frame = new("Frame", {
			Name = `Section{order}`,
			BackgroundTransparency = 1,
			AutomaticSize = Enum.AutomaticSize.Y,
			Size = UDim2.new(1, 0, 0, 0),
			LayoutOrder = order,
			Parent = parent,
		})
		sections[order] = { frame = frame, key = nil, controls = {}, refresh = nil }
		return sections[order]
	end
	for order = 1, 6 do
		section(order)
	end

	-- Fills section `at` with what `build` gives, unless `key` is what it
	-- shows already.
	local function fill(at, key, build)
		local part = sections[at]
		if part.key == key then
			return
		end
		part.key = key
		part.frame:ClearAllChildren()
		table.clear(part.controls)
		Make.list(if classic() then 8 else 0).Parent = part.frame
		local list, refresh = build()
		part.refresh = refresh
		for order, control in list do
			control.Frame.LayoutOrder = order
			if control.note then
				Make.pad(if classic() then 4 else 16, 4, 16, 8).Parent = control.Frame
			end
			control.Frame.Parent = part.frame
			if control.activate then
				table.insert(part.controls, control)
			end
		end
		table.clear(controls)
		for _, one in sections do
			for _, control in one.controls do
				table.insert(controls, control)
			end
		end
	end

	local function again()
		update(latest)
	end

	local function actionsOn(player, now)
		if reporting then
			local chips = {}
			for at, reason in Phrases.reasons do
				table.insert(chips, chip(reason, false, function()
					Talk.report(player.userId, at)
					Together.mute(player.userId, true)
					chosen, reporting = nil, false
					Notices.show({
						Title = "Reported",
						Text = `The {if setup.mode == "Server" then "server's owner" else "host"} is told, and you won't hear {player.display} any more.`,
					})
					again()
				end))
			end
			return strip(chips)
		end
		local muted = Together.muted[player.userId] == true
		local chips = {
			chip(if muted then "Unmute" else "Mute", false, function()
				Together.mute(player.userId, not muted)
				again()
			end),
			chip("Block", true, function()
				Together.mute(player.userId, true)
				host.request("Block", { user = player.userId, name = player.display, on = true })
				chosen = nil
				again()
			end),
			chip("Report", true, function()
				reporting = true
				again()
			end),
		}
		if now.state == "Hosting" then
			table.insert(chips, chip("Send away", true, function()
				host.request("Remove", player.userId)
				chosen = nil
				again()
			end))
		end
		return strip(chips)
	end

	local function people(players, now)
		local list = { Controls.heading("Players") }
		for _, player in players do
			local me = player.userId == now.userId
			local hint = if me then "You" elseif Together.muted[player.userId] then "Muted" else nil
			local control = button({ Text = player.display, Hint = hint, Icon = if me then "check" else "menu", Callback = function()
				if not me then
					chosen = if chosen == player.userId then nil else player.userId
					reporting = false
					again()
				end
			end })
			for _, child in control.Frame:GetChildren() do
				if child:IsA("TextLabel") then
					child.Position += UDim2.fromOffset(42, 0)
					child.Size -= UDim2.fromOffset(42, 0)
				end
			end
			local disc = Pages.disc(player, 32)
			disc.AnchorPoint = Vector2.new(0, 0.5)
			disc.Position = UDim2.new(0, if classic() then 14 else 16, 0.5, 0)
			disc.Parent = control.Frame
			table.insert(list, control)
			if chosen == player.userId and not me then
				table.insert(list, actionsOn(player, now))
			end
		end
		return list
	end

	function update(state)
		latest = state
		local now = Together.now
		local players = state.players or {}
		local with = now.state == "Hosting" or now.state == "Playing"
		fill(1, `{now.state} {#players} {now.seats} {now.where}`, function()
			local made, refresh = card(now, #players)
			return { made }, refresh
		end)
		sections[1].refresh(now)
		fill(2, `{now.state} {now.invite}`, function()
			return ways(now)
		end)

		local who = {}
		if with then
			for _, player in players do
				local muted = Together.muted[player.userId] == true
				table.insert(who, `{player.userId} {player.display} {muted}`)
			end
			table.insert(who, `{chosen} {reporting}`)
		end
		fill(3, table.concat(who, "\n"), function()
			return if with then people(players, now) else {}
		end)

		local free = now.state == "Alone" or now.state == "Lobby"
		local servers, nearby = now.servers or {}, now.nearby or {}
		local asServer = setup.mode == "Server"
		fill(4, if free and asServer then `on {codes(servers)}` else "", function()
			if not free or not asServer then
				return {}
			end
			return gameList("Servers", servers, "This copy of the game knows no servers. Ask for an invite.")
		end)
		if sections[4].refresh then
			sections[4].refresh(servers)
		end
		-- A server on the same network is there too, for whoever runs one.
		local near = free and (not asServer or #nearby > 0)
		fill(5, if near then `on {codes(nearby)}` else "", function()
			if not near then
				return {}
			end
			return gameList("On this network", nearby, "Nobody yet. A friend on the same Wi-Fi shows up here once they let friends in.")
		end)
		if sections[5].refresh then
			sections[5].refresh(nearby)
		end

		local blocked = now.blocked or {}
		local names = {}
		for _, one in blocked do
			table.insert(names, tostring(one.userId))
		end
		fill(6, `on {now.name} {table.concat(names, " ")}`, function()
			local list = {}
			if not setup.touch then
				table.insert(list, Controls.heading("You"))
				table.insert(list, Controls.field({
					Text = "Your name",
					Hint = "What others see",
					Value = now.name,
					Most = 20,
					Keep = true,
					Entered = function(text)
						if text ~= now.name then
							host.request("Name", text)
						end
					end,
				}))
			end
			if #blocked > 0 then
				table.insert(list, Controls.heading("Blocked"))
				for _, one in blocked do
					table.insert(list, button({ Text = one.name, Hint = "Press to hear from them again", Icon = "reset", Callback = function()
						host.request("Block", { user = one.userId, name = one.name, on = false })
					end }))
				end
			end
			return list
		end)
	end
	update(state)

	task.spawn(function()
		while alive do
			host.request("Look")
			task.wait(LOOK_AGAIN)
		end
	end)
	return controls, update, function()
		alive = false
	end
end
