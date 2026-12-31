-- The shop's part of the interface: what the store has to tell, the rows in
-- the menu, and the window of the made-up store games are tried out with. A
-- phone's own store draws its own.

local Theme = import("Theme")
local Make = import("Make")
local Controls = import("Controls")
local Notices = import("Notices")
local Ads = import("Ads")
local T, new = Theme.T, Make.new

local CENTER = Vector2.new(0.5, 0.5)

local Shop = {
	-- { test, dialog = { name, price, kind }, notice = { id, text } }, nil
	-- where nothing is sold.
	now = nil,
}

-- In the menu ----------------------------------------------------------------

-- The rows for the settings page, under a heading of their own.
function Shop.rows()
	local rows = {}
	local function row(text, hint, icon, request)
		table.insert(rows, Controls.button({
			Text = text,
			Hint = hint,
			Icon = icon,
			Callback = function()
				host.request(request)
			end,
		}))
	end
	if Shop.now then
		row("Restore purchases", "Brings back what you bought before", "reset", "Restore")
	end
	local ads = Ads.now
	if ads and ads.report then
		row("Report this ad", "Tells the makers of this game about the last one", "chat", "ReportAd")
	end
	if ads and ads.choices then
		row("Ad choices", "What ads may know about you", "gear", "AdChoices")
	end
	if #rows > 0 then
		table.insert(rows, 1, Controls.heading(if Shop.now then "Purchases" else "Ads"))
	end
	return rows
end

-- The made-up store ------------------------------------------------------------

local badge, window

-- On screen the whole time, so nobody takes it for the real thing.
local function mark()
	local screen, canvas = Make.screen("TestStore", 90)
	Make.mono("TEST STORE: NOTHING IS PAID", 12, T.AccentText, {
		Name = "Badge",
		AnchorPoint = Vector2.new(0.5, 0),
		Position = UDim2.new(0.5, 0, 0, 6),
		AutomaticSize = Enum.AutomaticSize.X,
		Size = UDim2.fromOffset(0, 24),
		BackgroundColor3 = T.Danger,
		BackgroundTransparency = 0,
		TextXAlignment = Enum.TextXAlignment.Center,
		TextTruncate = Enum.TextTruncate.None,
		Parent = canvas,
	})
	Make.corner(0.6).Parent = canvas.Badge
	Make.pad(12, 0).Parent = canvas.Badge
	return screen
end

local WHAT = { consumable = "Can be bought again", permanent = "Kept for good", subscription = "Every month" }

local ANSWERS = {
	{ "Buy", "buy", T.Accent, T.AccentText },
	{ "Cancel", "cancel", T.Raised, T.Text },
	{ "Pay later", "wait", T.Raised, T.Text },
	{ "Say no", "fail", T.Raised, T.Text },
}

local function open(dialog)
	local screen, canvas = Make.screen("Purchase", 95)
	local shade = new("TextButton", {
		Name = "Shade",
		Size = UDim2.fromScale(1, 1),
		BackgroundColor3 = Color3.new(),
		BackgroundTransparency = 1,
		Parent = canvas,
	})
	Theme.tween(shade, 0.2, { BackgroundTransparency = 0.45 })
	local card = new("Frame", {
		Name = "Card",
		AnchorPoint = CENTER,
		Position = UDim2.fromScale(0.5, 0.5),
		Size = UDim2.fromOffset(400, 262),
		BackgroundColor3 = T.Surface,
		Parent = shade,
	}, {
		Make.corner(1.3),
		Make.line(0.86),
		Make.mono("TEST STORE", 12, T.Muted, { Position = UDim2.fromOffset(26, 20), Size = UDim2.new(1, -52, 0, 18) }),
		Make.text(dialog.name, 22, T.Text, Enum.FontWeight.Bold, { Position = UDim2.fromOffset(26, 44), Size = UDim2.new(1, -150, 0, 28) }),
		Make.text(dialog.price, 20, T.Text, Enum.FontWeight.Bold, {
			AnchorPoint = Vector2.new(1, 0),
			Position = UDim2.new(1, -26, 0, 44),
			Size = UDim2.fromOffset(100, 28),
			TextXAlignment = Enum.TextXAlignment.Right,
		}),
		Make.text(`{WHAT[dialog.kind] or ""}. Nothing is paid: this is only to try the game out.`, 15, T.Muted, nil, {
			Position = UDim2.fromOffset(26, 80),
			Size = UDim2.new(1, -52, 0, 44),
			TextWrapped = true,
			TextYAlignment = Enum.TextYAlignment.Top,
		}),
	})
	local scale = new("UIScale", { Scale = 0.94, Parent = card })
	Theme.tween(scale, 0.25, { Scale = 1 })
	for at, answer in ANSWERS do
		local across, down = (at - 1) % 2, (at - 1) // 2
		local button = new("TextButton", {
			Name = answer[1],
			Position = UDim2.new(across / 2, if across == 0 then 26 else 6, 0, 138 + down * 52),
			Size = UDim2.new(0.5, -32, 0, 44),
			BackgroundColor3 = answer[3],
			BackgroundTransparency = 0,
			Text = answer[1],
			TextSize = 16,
			TextColor3 = answer[4],
			FontFace = T.Weight(Enum.FontWeight.Bold),
			Parent = card,
		}, { Make.corner(0.8) })
		Make.states(button, function(state)
			Theme.tween(button, 0.15, { BackgroundTransparency = if state == "Idle" then 0 else 0.2 })
		end, function()
			host.request("Answer", answer[2])
		end)
	end
	return screen
end

-- The engine's side --------------------------------------------------------------

local heard = 0
local missing = 0

-- Takes in `state.selling`.
function Shop.update(selling)
	local now = selling and selling.shop
	Shop.now = now
	Ads.update(selling and selling.ads)
	if (now ~= nil and now.test) ~= (badge ~= nil) then
		if badge then
			badge:Destroy()
			badge = nil
		else
			badge = mark()
		end
	end
	local dialog = now and now.dialog
	if (dialog ~= nil) ~= (window ~= nil) then
		if window then
			window:Destroy()
			window = nil
		else
			window = open(dialog)
		end
	end
	local asked = selling and selling.missing or 0
	if asked > missing then
		Notices.show({ Title = "Shop", Text = "Not available here", Duration = 7 })
	end
	missing = asked
	if now and now.notice and now.notice.id > heard then
		heard = now.notice.id
		Notices.show({ Title = "Shop", Text = now.notice.text, Icon = nil, Duration = 7 })
	end
end

return Shop
