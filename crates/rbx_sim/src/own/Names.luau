-- Names and health bars over heads: players' and those of every other model
-- with a Humanoid. Who has one is worked out by the engine, from what the
-- Humanoid says about it; here is only what it looks like.

local Theme = import("Theme")
local Make = import("Make")
local T, new = Theme.T, Make.new

local LIFT = 1 -- studs from the head's top to the line the name stands on
local WIDE, TALL = 300, 40 -- pixels, that line across the middle
local LETTERS = 16
local ASCENT = 14 -- of the letters, over the line
local GAP = 5 -- from the line to the bar
local BAR = Vector2.new(60, 6)
local WHITE = Color3.new(1, 1, 1)
local EDGE = Color3.fromRGB(51, 58, 64)

-- The bar's colour by the share that is left.
local HEALTH = {
	{ 0, Color3.fromRGB(232, 48, 48) },
	{ 0.3, Color3.fromRGB(250, 170, 20) },
	{ 0.6, Color3.fromRGB(207, 232, 20) },
	{ 1, Color3.fromRGB(60, 220, 90) },
}

local Names = {}

local screen = nil
local over = {} -- head -> { gui, name, bar, fill }

local function colour(share)
	for i = 2, #HEALTH do
		local low, high = HEALTH[i - 1], HEALTH[i]
		if share <= high[1] then
			return low[2]:Lerp(high[2], (share - low[1]) / (high[1] - low[1]))
		end
	end
	return HEALTH[#HEALTH][2]
end

local function build(head)
	if not screen then
		screen = new("ScreenGui", {
			Name = "Names",
			ResetOnSpawn = false,
			Parent = game:GetService("CoreGui"),
		})
	end
	local label = {}
	label.name = Make.text("", LETTERS, WHITE, Enum.FontWeight.SemiBold, {
		Position = UDim2.new(0, 0, 0.5, -ASCENT),
		Size = UDim2.new(1, 0, 0, 18),
		TextXAlignment = Enum.TextXAlignment.Center,
		TextStrokeColor3 = EDGE,
		TextStrokeTransparency = 0,
	})
	label.fill = new("Frame", { Size = UDim2.fromScale(1, 1) }, { Make.round() })
	label.bar = new("Frame", {
		AnchorPoint = Vector2.new(0.5, 0),
		Position = UDim2.new(0.5, 0, 0.5, GAP),
		Size = UDim2.fromOffset(BAR.X, BAR.Y),
		BackgroundColor3 = Color3.new(0, 0, 0),
		BackgroundTransparency = 0.37,
	}, { Make.round(), label.fill })
	label.gui = new("BillboardGui", {
		Name = "Name",
		Adornee = head,
		AlwaysOnTop = true,
		LightInfluence = 0,
		Active = false,
		Size = UDim2.fromOffset(WIDE, TALL),
		ExtentsOffsetWorldSpace = Vector3.new(0, 1, 0),
		StudsOffsetWorldSpace = Vector3.new(0, LIFT, 0),
		Parent = screen,
	}, { label.name, label.bar })
	return label
end

-- `list` is everything there is to show: `{ head, text, health }`, without
-- `health` for one with no bar.
function Names.update(list)
	local still = {}
	for _, row in list do
		local label = over[row.head] or build(row.head)
		over[row.head] = label
		still[row.head] = true
		label.name.Text = row.text
		label.bar.Visible = row.health ~= nil
		if row.health then
			label.fill.Size = UDim2.fromScale(row.health, 1)
			label.fill.BackgroundColor3 = colour(row.health)
		end
	end
	for head, label in over do
		if not still[head] then
			label.gui:Destroy()
			over[head] = nil
		end
	end
end

return Names
