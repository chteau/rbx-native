-- The "Account" page: logging in and out, which logins are linked, deleting
-- the account, and what the player lets an AI read. Built again only when
-- what it shows changed, so a half written code isn't lost.

local Theme = import("Theme")
local Make = import("Make")
local Controls = import("Controls")
local Mine = import("Account")
local T, new = Theme.T, Make.new

local setup = host.setup

local WHY = {
	TooOften = "That was a lot of tries. Wait a few minutes.",
	WrongCode = "Those aren't the digits your browser shows. Try again.",
	Over = "That took too long, or too many tries. Start again.",
	HasAnother = "Your account has another login of that kind already.",
	Failed = "The server couldn't write it down. Try again later.",
	Done = "Linked. Log in with it on your other devices to go on there.",
}

local function classic()
	return Theme.style == "Classic"
end

local function note(text, tone)
	local label = Make.text(text, 14, tone or T.Muted, nil, {
		AutomaticSize = Enum.AutomaticSize.Y,
		Size = UDim2.new(1, 0, 0, 0),
		TextWrapped = true,
		TextTruncate = Enum.TextTruncate.None,
	})
	Make.pad(if classic() then 4 else 16, 4, 16, 8).Parent = label
	return { Frame = label }
end

-- Nothing is in a row's right half, so its text may be.
local function button(text, icon, hint, press)
	local control = Controls.button({ Text = text, Icon = icon, Hint = hint, Callback = press })
	for _, child in control.Frame:GetChildren() do
		if child:IsA("TextLabel") then
			child.Size = UDim2.new(1, -72, 0, child.Size.Y.Offset)
		end
	end
	return control
end

local function sends(kind, value)
	return function()
		Mine.tell(kind, value)
	end
end

-- Digits to press, where there is no keyboard to write them with.
local function pad()
	local frame = new("Frame", {
		Name = "Digits",
		BackgroundTransparency = 1,
		AutomaticSize = Enum.AutomaticSize.Y,
		Size = UDim2.new(1, 0, 0, 0),
	}, { Make.pad(if classic() then 4 else 16, 4, 16, 8), Make.list(8, true, { Wraps = true }) })
	local typed = ""
	local shown = Make.mono("", 22, T.Text, { Name = "Typed", Size = UDim2.new(1, 0, 0, 36), LayoutOrder = 0, Parent = frame })
	local function show()
		shown.Text = typed .. string.rep("_", 6 - #typed)
	end
	show()
	local keys = { "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "Clear" }
	for order, key in keys do
		local made = new("TextButton", {
			Name = key,
			Size = UDim2.fromOffset(if key == "Clear" then 84 else 48, 48),
			BackgroundColor3 = T.Raised,
			BackgroundTransparency = 0.1,
			Text = key,
			TextSize = 18,
			TextColor3 = T.Text,
			FontFace = T.Weight(Enum.FontWeight.SemiBold),
			LayoutOrder = order,
			Parent = frame,
		}, { Make.corner(0.7) })
		Make.states(made, function(state)
			Theme.tween(made, 0.15, { BackgroundTransparency = if state == "Idle" then 0.1 else 0.5 })
		end, function()
			typed = if key == "Clear" then "" elseif #typed < 6 then typed .. key else typed
			show()
			if #typed == 6 and key ~= "Clear" then
				Mine.tell("Code", typed)
				typed = ""
				task.delay(0.6, show)
			end
		end)
	end
	return { Frame = frame }
end

-- A login under way.
local function underWay(list, now)
	table.insert(list, Controls.heading(`Log in with {now.login}`))
	table.insert(list, note("Log in with your browser, then come back and write the six digits it shows you."))
	if now.why then
		table.insert(list, note(WHY[now.why] or "", T.Danger))
	end
	if setup.touch then
		table.insert(list, pad())
	else
		table.insert(list, Controls.field({
			Text = "The six digits",
			Placeholder = "123456",
			Most = 12,
			Entered = function(text)
				Mine.tell("Code", (string.gsub(text, "%D", "")))
			end,
		}))
	end
	table.insert(list, button("Open the browser again", "reset", nil, Mine.open))
	table.insert(list, button("Cancel", "close", nil, sends("Cancel")))
end

local function choose(list, now)
	table.insert(list, Controls.heading("Which progress do you keep?"))
	table.insert(list, note(`This {now.login} login has an account in this game already, and you have played here as a guest too. You can keep one of them.`))
	table.insert(list, button("Keep the account's", "people", "What this device has waits until you log out", sends("Keep", "Account")))
	table.insert(list, button("Keep this device's", "check", "You won't get back what the account had", sends("Keep", "Device")))
	table.insert(list, button("Cancel", "close", "Nothing changes", sends("Cancel")))
end

return function(parent)
	Make.list(if classic() then 8 else 0).Parent = parent
	local controls = {}
	local key = nil
	-- "Delete my account" was pressed: the question is out.
	local sure = false
	local agree = nil
	local update

	local function account(list)
		local now = Mine.now
		if now.step == "Browser" or now.step == "Code" then
			return underWay(list, now)
		elseif now.step == "Choose" then
			return choose(list, now)
		end
		local mine = Mine.logins
		if #mine > 0 then
			table.insert(list, Controls.heading("Your account"))
			table.insert(list, note(`You are logged in with {table.concat(mine, " and ")}. Your progress is the same on every device you log in on.`))
		elseif #Mine.offered > 0 then
			table.insert(list, Controls.heading("You play as a guest"))
			table.insert(list, note("Your progress belongs to this device. Log in to have it on all your devices, or just play on."))
		end
		if now.why then
			table.insert(list, note(WHY[now.why] or "", if now.why == "Done" then T.Good else T.Danger))
		end
		for _, login in Mine.offered do
			if not table.find(mine, login) then
				table.insert(list, button(`Continue with {login}`, "play", "Opens your browser", function()
					Mine.start(login)
				end))
			end
		end
		if #mine > 0 and sure then
			table.insert(list, note("This deletes your account and what the game saved for you, on every device. Nobody can bring it back.", T.Danger))
			table.insert(list, button("Delete it for good", "close", nil, function()
				sure = false
				Mine.tell("Delete")
			end))
			table.insert(list, button("Keep my account", "back", nil, function()
				sure = false
				update()
			end))
		elseif #mine > 0 then
			table.insert(list, button("Log out", "leave", "This device is a guest again, your account stays", sends("LogOut")))
			table.insert(list, button("Delete my account", "close", "And what the game saved for you", function()
				sure = true
				update()
			end))
		end
	end

	local function ai(list)
		if Mine.company == "" then
			return
		end
		table.insert(list, Controls.heading("AI"))
		agree = Controls.toggle({
			Text = "Let an AI answer me",
			Hint = `What I write to it goes to {Mine.company}`,
			Value = Mine.agreed == true,
			Changed = Mine.agree,
		})
		table.insert(list, agree)
		if #Mine.answers > 0 then
			table.insert(list, note("Something wrong with an answer? Press it to report it."))
			for at = #Mine.answers, 1, -1 do
				local answer = Mine.answers[at]
				table.insert(list, button((string.gsub(answer.text, "%s+", " ")), "bell", nil, function()
					Mine.report(answer)
				end))
			end
		end
	end

	function update()
		local now = Mine.now
		local shows = { tostring(sure), Mine.company, Mine.privacy, tostring(now.why), tostring(now.login) }
		-- The browser being done changes nothing here.
		table.insert(shows, if now.step == "Code" then "Browser" else now.step)
		table.insert(shows, table.concat(Mine.logins, " ") .. "/" .. table.concat(Mine.offered, " "))
		for _, answer in Mine.answers do
			table.insert(shows, tostring(answer.id))
		end
		local wanted = table.concat(shows, "\n")
		if wanted == key then
			if agree then
				agree.set(Mine.agreed == true)
			end
			return
		end
		key, agree = wanted, nil
		for _, child in parent:GetChildren() do
			if child:IsA("GuiObject") then
				child:Destroy()
			end
		end
		table.clear(controls)
		local list = {}
		account(list)
		ai(list)
		if Mine.privacy ~= "" then
			table.insert(list, button("Privacy policy", "copy", "Opens your browser", function()
				host.request("Open", Mine.privacy)
			end))
		end
		for order, control in list do
			control.Frame.LayoutOrder = order
			control.Frame.Parent = parent
			if control.activate then
				table.insert(controls, control)
			end
		end
	end
	update()
	local hearing = Mine.Updated:Connect(function()
		update()
	end)
	return controls, update, function()
		hearing:Disconnect()
	end
end
