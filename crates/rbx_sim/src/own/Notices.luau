-- Cards in the corner: `SendNotification`'s and `rbxnative.CoreGui:Notify`'s.

local Theme = import("Theme")
local Make = import("Make")
local T, new = Theme.T, Make.new

local MOST = 4
local WIDTH = 320

local Notices = {}
local column, screen
local shown = {}

function Notices.build()
	local canvas
	screen, canvas = Make.screen("Notices", 30)
	column = new("Frame", {
		Name = "Column",
		BackgroundTransparency = 1,
		AnchorPoint = Vector2.new(1, 1),
		Position = UDim2.new(1, -20, 1, -20),
		Size = UDim2.new(0, WIDTH, 1, -120),
		Parent = canvas,
	}, { Make.list(10, false, { VerticalAlignment = Enum.VerticalAlignment.Bottom }) })
	return screen
end

function Notices.destroy()
	table.clear(shown)
	if screen then
		screen:Destroy()
	end
	screen = nil
end

local function dismiss(card)
	local at = table.find(shown, card)
	if not at then
		return
	end
	table.remove(shown, at)
	Theme.tween(card.Card, 0.25, { Position = UDim2.fromOffset(WIDTH + 40, 0) }, Enum.EasingStyle.Quint, Enum.EasingDirection.In)
	task.delay(if Theme.still then 0 else 0.25, function()
		Theme.tween(card, 0.18, { Size = UDim2.new(1, 0, 0, 0) })
		task.wait(if Theme.still then 0 else 0.18)
		card:Destroy()
	end)
end

local order = 0

function Notices.show(notice)
	if not screen then
		return
	end
	local buttons = notice.Buttons or {}
	local height = (if notice.Text and notice.Text ~= "" then 74 else 54) + (if #buttons > 0 then 44 else 0)
	order += 1
	local slot = new("Frame", { Name = "Notice", BackgroundTransparency = 1, Size = UDim2.new(1, 0, 0, 0), LayoutOrder = order })
	local card = new("Frame", {
		Name = "Card",
		Position = UDim2.fromOffset(WIDTH + 40, 0),
		Size = UDim2.new(1, 0, 0, height),
		BackgroundColor3 = if Theme.style == "Classic" then T.Surface else T.Background,
		BackgroundTransparency = T.SurfaceTransparency,
		ClipsDescendants = true,
		Parent = slot,
	}, { Make.corner(), Make.line(0.88) })
	local plain = Theme.style ~= "Classic" and not notice.Icon
	local tall = height > 60
	if plain then
		Make.icon("shard", 0, T.Accent, { Position = UDim2.fromOffset(16, if tall then 20 else 21), Size = UDim2.fromOffset(10, 12), Parent = card })
	end
	new("Frame", {
		Name = "Badge",
		Visible = not plain,
		Position = UDim2.fromOffset(14, 14),
		Size = UDim2.fromOffset(if height > 60 then 44 else 26, if height > 60 then 44 else 26),
		BackgroundColor3 = T.Accent,
		BackgroundTransparency = if notice.Icon then 1 else 0.82,
		Parent = card,
	}, {
		Make.corner(0.7),
		Make.icon(notice.Icon or "bell", 24, if notice.Icon then Color3.new(1, 1, 1) else T.Accent, {
			AnchorPoint = Vector2.new(0.5, 0.5),
			Position = UDim2.fromScale(0.5, 0.5),
			Size = if notice.Icon then UDim2.fromScale(1, 1) else UDim2.fromScale(0.55, 0.55),
			ScaleType = Enum.ScaleType.Fit,
		}),
	})
	local left = if plain then 36 elseif tall then 70 else 50
	Make.text(notice.Title or "", 16, T.Text, Enum.FontWeight.Bold, {
		Position = UDim2.fromOffset(left, if height > 60 then 15 else 16),
		Size = UDim2.new(1, -left - 14, 0, 22),
		Parent = card,
	})
	if height > 60 then
		Make.text(notice.Text or "", 14, T.Muted, nil, {
			Position = UDim2.fromOffset(left, 36),
			Size = UDim2.new(1, -left - 14, 0, 34),
			TextWrapped = true,
			TextYAlignment = Enum.TextYAlignment.Top,
			Parent = card,
		})
	end
	local time = math.clamp(notice.Duration or 5, 1, 60)
	local timer = new("Frame", {
		AnchorPoint = Vector2.new(0, 1),
		Position = UDim2.new(0, 16, 1, 0),
		Size = UDim2.new(1, -32, 0, 3),
		BackgroundColor3 = T.Accent,
		Parent = card,
	}, { Make.round() })
	for at, button in buttons do
		local press = new("TextButton", {
			AnchorPoint = Vector2.new(0, 1),
			Position = UDim2.new((at - 1) / #buttons, if at == 1 then 14 else 5, 1, -14),
			Size = UDim2.new(1 / #buttons, if #buttons == 1 then -28 else -19, 0, 34),
			BackgroundColor3 = if at == 1 then T.Accent else T.Raised,
			BackgroundTransparency = 0,
			Text = button.Text,
			TextSize = 15,
			TextColor3 = if at == 1 then T.AccentText else T.Text,
			FontFace = T.Weight(Enum.FontWeight.SemiBold),
			Parent = card,
		}, { Make.corner(0.6) })
		press.Activated:Connect(function()
			dismiss(slot)
			if button.Callback then
				task.spawn(button.Callback)
			end
		end)
	end
	slot.Parent = column
	table.insert(shown, slot)
	Theme.tween(slot, 0.25, { Size = UDim2.new(1, 0, 0, height) })
	Theme.tween(card, 0.45, { Position = UDim2.fromOffset(0, 0) })
	-- The line is a clock, not decoration: it runs with motion reduced too.
	game:GetService("TweenService"):Create(timer, TweenInfo.new(time, Enum.EasingStyle.Linear), { Size = UDim2.new(0, 0, 0, 3) }):Play()
	if #shown > MOST then
		dismiss(shown[1])
	end
	task.delay(time, dismiss, slot)
end

return Notices
