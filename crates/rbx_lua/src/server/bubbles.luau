--!nonstrict
-- The bubble TextChatService:DisplayBubble puts over a part or a character.
-- Our own, from the creator docs: it follows the place's
-- BubbleChatConfiguration, then what OnBubbleAdded answered for this one
-- (BubbleChatMessageProperties). The latest MaxBubbles stand over a head,
-- newest at the bottom, each for BubbleDuration seconds, and past
-- MinimizeDistance they shrink to dots. They live in CoreGui, out of the
-- game's PlayerGui, where Roblox keeps its own.
local TextChatService = game:GetService("TextChatService")
local TextService = game:GetService("TextService")

local WIDEST = 300 -- pixels
local PAD = Vector2.new(14, 9)
local TAIL = 7
local LOOK_EVERY = 0.2 -- seconds between looks at who is far or gone

local screen
local heads = {} -- part -> { gui, bubbles }
local watching = false

local function configuration()
	return TextChatService:FindFirstChildOfClass("BubbleChatConfiguration")
end

-- Where a bubble over `adornee` hangs: a character's head, any other
-- model's main part, or the part itself.
local function hook(adornee)
	if adornee:IsA("Model") then
		local head = adornee:FindFirstChild("Head")
		return head or adornee.PrimaryPart or adornee:FindFirstChildWhichIsA("BasePart", true)
	end
	return (adornee:IsA("BasePart") or adornee:IsA("Attachment")) and adornee or nil
end

local function stack(part, config)
	local head = heads[part]
	if head and head.gui.Parent then
		return head
	end
	if not screen or not screen.Parent then
		screen = Instance.new("ScreenGui")
		screen.Name = "ExperienceChat"
		screen.ResetOnSpawn = false
		screen.Parent = game:GetService("CoreGui")
	end
	local gui = Instance.new("BillboardGui")
	gui.Name = "BubbleChat"
	gui.AlwaysOnTop = true
	gui.LightInfluence = 0
	gui.Adornee = part
	gui.SizeOffset = Vector2.new(0, 0.5) -- stands on its foot
	gui.ExtentsOffsetWorldSpace = Vector3.new(0, 1, 0)
	gui.MaxDistance = config and config.MaxDistance or 100
	gui.StudsOffsetWorldSpace = Vector3.new(0, 0.3 + (config and config.VerticalStudsOffset or 0), 0)
	gui.Parent = screen
	head = { gui = gui, part = part, bubbles = {}, near = true }
	heads[part] = head
	return head
end

-- Puts every bubble of `head` where it stands, from the bottom up.
local function arrange(head, spacing)
	local up, wide = 0, 1
	for i = #head.bubbles, 1, -1 do
		local b = head.bubbles[i]
		local size = head.near and b.size or b.small
		b.label.Text = head.near and b.text or "..."
		b.frame.Size = UDim2.fromOffset(size.X, size.Y)
		b.tail.Visible = b.hasTail and i == #head.bubbles
		up += (i == #head.bubbles) and TAIL or spacing
		b.frame.Position = UDim2.new(0.5, 0, 1, -up)
		up += size.Y
		wide = math.max(wide, size.X)
	end
	head.gui.Size = UDim2.fromOffset(wide, math.max(up, 1))
end

local function drop(part, head)
	head.gui:Destroy()
	heads[part] = nil
end

local function watch()
	if watching then
		return
	end
	watching = true
	task.spawn(function()
		while next(heads) do
			local config = configuration()
			local spacing = config and config.BubblesSpacing or 6
			local minimize = config and config.MinimizeDistance or 40
			local camera = workspace.CurrentCamera
			local now = time()
			for part, head in heads do
				if not part:IsDescendantOf(workspace) then
					drop(part, head)
					continue
				end
				local changed = false
				for i = #head.bubbles, 1, -1 do
					if now >= head.bubbles[i].ends then
						head.bubbles[i].frame:Destroy()
						table.remove(head.bubbles, i)
						changed = true
					end
				end
				if #head.bubbles == 0 then
					drop(part, head)
					continue
				end
				local at = part:IsA("Attachment") and part.WorldPosition or part.Position
				local near = not camera or (camera.CFrame.Position - at).Magnitude <= minimize
				if near ~= head.near then
					head.near = near
					changed = true
				end
				if changed then
					arrange(head, spacing)
				end
			end
			task.wait(LOOK_EVERY)
		end
		watching = false
	end)
end

return function(adornee, text, style)
	local config = configuration()
	local part = hook(adornee)
	if not part or text == "" or (config and not config.Enabled) then
		return
	end
	local function setting(name, otherwise)
		local value
		if style then
			value = style[name]
		end
		if value == nil and config then
			value = config[name]
		end
		if value == nil then
			return otherwise
		end
		return value
	end
	local size = setting("TextSize", 16)
	local color = setting("BackgroundColor3", Color3.fromRGB(250, 250, 250))
	local clear = setting("BackgroundTransparency", 0.1)

	local head = stack(part, config)
	local frame = Instance.new("Frame")
	frame.Name = "Bubble"
	frame.AnchorPoint = Vector2.new(0.5, 1)
	frame.BackgroundColor3 = color
	frame.BackgroundTransparency = clear
	frame.BorderSizePixel = 0
	Instance.new("UICorner", frame).CornerRadius = UDim.new(0, 12)

	local tail = Instance.new("Frame")
	tail.Name = "Tail"
	tail.AnchorPoint = Vector2.new(0.5, 0)
	tail.Position = UDim2.new(0.5, 0, 1, 0)
	tail.Size = UDim2.fromOffset(9, TAIL - 2)
	tail.BackgroundColor3 = color
	tail.BackgroundTransparency = clear
	tail.BorderSizePixel = 0
	Instance.new("UICorner", tail).CornerRadius = UDim.new(0, 2)
	tail.Parent = frame

	local label = Instance.new("TextLabel")
	label.Name = "Text"
	label.Size = UDim2.fromScale(1, 1)
	label.BackgroundTransparency = 1
	label.TextColor3 = setting("TextColor3", Color3.fromRGB(57, 59, 61))
	label.TextSize = size
	label.TextWrapped = true
	local face = setting("FontFace", nil)
	if face then
		label.FontFace = face
	else
		label.Font = Enum.Font.BuilderSansMedium
	end
	label.Parent = frame

	-- A shade over the measured width, so a face a little wider than the one
	-- measured doesn't break its last word off.
	local function box(words)
		local at = TextService:GetTextSize(words, size, Enum.Font.GothamMedium, Vector2.new(WIDEST - 2 * PAD.X, 1000))
		return Vector2.new(math.ceil(at.X), math.ceil(at.Y)) + 2 * PAD
	end
	table.insert(head.bubbles, {
		frame = frame,
		label = label,
		tail = tail,
		text = text,
		hasTail = setting("TailVisible", true),
		size = box(text),
		small = box("..."),
		ends = time() + (config and config.BubbleDuration or 15),
	})
	while #head.bubbles > math.max(1, config and config.MaxBubbles or 3) do
		table.remove(head.bubbles, 1).frame:Destroy()
	end
	arrange(head, config and config.BubblesSpacing or 6)
	frame.Parent = head.gui
	watch()
end
