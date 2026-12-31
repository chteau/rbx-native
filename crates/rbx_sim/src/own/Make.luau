-- Instances with their properties and children in one go.

local Theme = import("Theme")
local T = Theme.T

local Make = {}

function Make.new(class, properties, children)
	local instance = Instance.new(class)
	if instance:IsA("GuiObject") then
		instance.BorderSizePixel = 0
		instance.BackgroundColor3 = Color3.new(1, 1, 1)
	end
	if instance:IsA("GuiButton") then
		instance.AutoButtonColor = false
	end
	if instance:IsA("TextLabel") or instance:IsA("TextButton") then
		instance.BackgroundTransparency = 1
		instance.Text = ""
	end
	local parent = nil
	for name, value in properties or {} do
		if name == "Parent" then
			parent = value
		else
			Theme.set(instance, name, value)
		end
	end
	for _, child in children or {} do
		child.Parent = instance
	end
	instance.Parent = parent
	return instance
end
local new = Make.new

function Make.corner(share)
	return new("UICorner", { CornerRadius = T.Corner(share) })
end

function Make.round()
	return new("UICorner", { CornerRadius = UDim.new(0.5, 0) })
end

function Make.line(transparency, thickness)
	return new("UIStroke", {
		Color = T.Line,
		Transparency = transparency or 0.9,
		Thickness = thickness or 1,
		ApplyStrokeMode = Enum.ApplyStrokeMode.Border,
	})
end

function Make.pad(left, top, right, bottom)
	return new("UIPadding", {
		PaddingLeft = UDim.new(0, left),
		PaddingTop = UDim.new(0, top or left),
		PaddingRight = UDim.new(0, right or left),
		PaddingBottom = UDim.new(0, bottom or top or left),
	})
end

function Make.list(gap, across, properties)
	local list = new("UIListLayout", {
		Padding = UDim.new(0, gap),
		FillDirection = if across then Enum.FillDirection.Horizontal else Enum.FillDirection.Vertical,
		SortOrder = Enum.SortOrder.LayoutOrder,
	})
	for name, value in properties or {} do
		list[name] = value
	end
	return list
end

function Make.text(text, size, color, weight, properties)
	local label = new("TextLabel", {
		Text = text,
		TextSize = size,
		TextColor3 = color or T.Text,
		FontFace = T.Weight(weight or Enum.FontWeight.Medium),
		TextXAlignment = Enum.TextXAlignment.Left,
		TextTruncate = Enum.TextTruncate.AtEnd,
	})
	for name, value in properties or {} do
		Theme.set(label, name, value)
	end
	return label
end

-- Small and even-spaced, as the editor writes readouts and keys.
function Make.mono(text, size, color, properties)
	local label = Make.text(text, size, color or T.Muted, nil, properties)
	Theme.set(label, "FontFace", T.Mono(Enum.FontWeight.Medium))
	return label
end

function Make.icon(name, size, color, properties)
	local picture = new("ImageLabel", {
		Name = "Icon",
		BackgroundTransparency = 1,
		Image = import("Icons").image(name),
		ImageColor3 = color or T.Text,
		Size = UDim2.fromOffset(size, size),
	})
	for key, value in properties or {} do
		Theme.set(picture, key, value)
	end
	return picture
end

-- A screen over the game: a canvas that keeps the interface's size right on
-- a phone and on a large window alike. Gives the screen, the canvas and a
-- function telling the canvas's size.
function Make.screen(name, order, whole)
	local screen = new("ScreenGui", {
		Name = name,
		DisplayOrder = order,
		IgnoreGuiInset = true,
		ScreenInsets = if whole then Enum.ScreenInsets.None else Enum.ScreenInsets.DeviceSafeInsets,
		ResetOnSpawn = false,
		ZIndexBehavior = Enum.ZIndexBehavior.Sibling,
	})
	local scale = new("UIScale", {})
	local canvas = new("Frame", {
		Name = "Canvas",
		BackgroundTransparency = 1,
		Size = UDim2.fromScale(1, 1),
		Parent = screen,
	}, { scale })
	local function fit()
		local size = screen.AbsoluteSize
		if size.Y <= 0 then
			return
		end
		local by = math.clamp(math.min(size.X / 1000, size.Y / 620), 0.68, 1.35)
		-- Whole twentieths, so text doesn't shimmer while a window grows.
		by = math.round(by * 20) / 20
		scale.Scale = by
		canvas.Size = UDim2.fromScale(1 / by, 1 / by)
	end
	screen:GetPropertyChangedSignal("AbsoluteSize"):Connect(fit)
	fit()
	screen.Parent = game:GetService("CoreGui")
	return screen, canvas, function()
		local size = screen.AbsoluteSize
		return Vector2.new(size.X / scale.Scale, size.Y / scale.Scale)
	end
end

-- Presses and hovers, told as one: `look(state)` with "Idle", "Hover" or
-- "Down".
function Make.states(button, look, press)
	local over, down = false, false
	local function show()
		look(if down then "Down" elseif over then "Hover" else "Idle")
	end
	button.MouseEnter:Connect(function()
		over = true
		show()
	end)
	button.MouseLeave:Connect(function()
		over, down = false, false
		show()
	end)
	button.MouseButton1Down:Connect(function()
		down = true
		show()
	end)
	button.MouseButton1Up:Connect(function()
		down = false
		show()
	end)
	if press then
		button.Activated:Connect(press)
	end
	show()
end

return Make
