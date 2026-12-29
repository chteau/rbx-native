-- Colours, fonts and rounding, by name. What is drawn holds on to the name
-- (`T.Accent`), so changing the theme repaints everything there is.

local TweenService = game:GetService("TweenService")

local FONT = "rbxasset://rbxnative/fonts/Manrope.json"

local MONO = "rbxasset://rbxnative/fonts/JetBrainsMono.json"

local STYLES = {
	RbxNative = {
		-- The editor's own colours.
		Accent = Color3.fromRGB(124, 143, 236),
		AccentText = Color3.fromRGB(10, 10, 11),
		Background = Color3.fromRGB(10, 10, 11),
		Surface = Color3.fromRGB(18, 18, 19),
		Raised = Color3.fromRGB(32, 33, 35),
		Line = Color3.fromRGB(255, 255, 255),
		Text = Color3.fromRGB(236, 236, 240),
		Muted = Color3.fromRGB(150, 150, 158),
		Danger = Color3.fromRGB(255, 139, 139),
		Good = Color3.fromRGB(143, 224, 176),
		CornerRadius = 9,
		SurfaceTransparency = 0.06,
		Font = FONT,
		MonoFont = MONO,
	},
	Classic = {
		Accent = Color3.fromRGB(0, 162, 255),
		AccentText = Color3.new(1, 1, 1),
		Background = Color3.fromRGB(0, 0, 0),
		Surface = Color3.fromRGB(31, 33, 38),
		Raised = Color3.fromRGB(62, 66, 74),
		Line = Color3.fromRGB(255, 255, 255),
		Text = Color3.fromRGB(255, 255, 255),
		Muted = Color3.fromRGB(184, 187, 194),
		Danger = Color3.fromRGB(232, 74, 80),
		Good = Color3.fromRGB(27, 252, 107),
		CornerRadius = 8,
		SurfaceTransparency = 0.25,
		Font = FONT,
		MonoFont = MONO,
	},
}

local Theme = { style = "RbxNative", still = false }

local own = {} -- what the game set
local bound = {} -- instance -> property -> token

local T = setmetatable({}, {
	__index = function(_, name)
		return { token = name }
	end,
})
Theme.T = T

function T.Weight(weight)
	return { token = "Font", weight = weight }
end

function T.Mono(weight)
	return { token = "MonoFont", weight = weight }
end

-- `CornerRadius` times `share`, for what is smaller or larger than a panel.
function T.Corner(share)
	return { token = "CornerRadius", share = share or 1 }
end

function Theme.get(name)
	local value = own[name]
	if value == nil then
		value = STYLES[Theme.style][name]
	end
	return value
end

local function resolve(value)
	if type(value) ~= "table" or not value.token then
		return value
	end
	local got = Theme.get(value.token)
	if value.token == "Font" or value.token == "MonoFont" then
		if typeof(got) == "EnumItem" then
			got = Font.fromEnum(got).Family
		elseif typeof(got) == "Font" then
			got = got.Family
		end
		return Font.new(got, value.weight or Enum.FontWeight.Medium)
	elseif value.token == "CornerRadius" then
		return UDim.new(0, math.round(got * (value.share or 1)))
	end
	return got
end
Theme.resolve = resolve

function Theme.set(instance, name, value)
	local tokens = bound[instance]
	if type(value) == "table" and value.token then
		if not tokens then
			tokens = {}
			bound[instance] = tokens
			instance.Destroying:Connect(function()
				bound[instance] = nil
			end)
		end
		tokens[name] = value
	elseif tokens then
		tokens[name] = nil
	end
	instance[name] = resolve(value)
end

local EASE = Enum.EasingStyle.Quint
local OUT = Enum.EasingDirection.Out

-- Moves `instance` to `goal` (tokens allowed) in `time` seconds.
function Theme.tween(instance, time, goal, style, direction, delay)
	local plain = {}
	for name, value in goal do
		if type(value) == "table" and value.token then
			bound[instance] = bound[instance] or {}
			bound[instance][name] = value
		elseif bound[instance] then
			bound[instance][name] = nil
		end
		plain[name] = resolve(value)
	end
	if Theme.still or time <= 0 then
		for name, value in plain do
			instance[name] = value
		end
		return nil
	end
	local info = TweenInfo.new(time, style or EASE, direction or OUT, 0, false, delay or 0)
	local tween = TweenService:Create(instance, info, plain)
	tween:Play()
	return tween
end

local function repaint()
	for instance, tokens in bound do
		for name, token in tokens do
			instance[name] = resolve(token)
		end
	end
end

local KINDS = {
	CornerRadius = "number",
	SurfaceTransparency = "number",
}

-- Changes what `values` names; `false` gives a name its default back.
function Theme.change(values)
	for name, value in values do
		if STYLES.RbxNative[name] == nil then
			error(`{tostring(name)} is not a theme value`, 3)
		end
		local kind = typeof(value)
		local wanted = KINDS[name] or "Color3"
		local fits = kind == wanted or value == false
		if name == "Font" or name == "MonoFont" then
			fits = kind == "Font" or kind == "EnumItem" or kind == "string" or value == false
		end
		if not fits then
			error(`{name} takes a {if name == "Font" or name == "MonoFont" then "Font" else wanted}, not a {kind}`, 3)
		end
	end
	for name, value in values do
		own[name] = if value == false then nil else value
	end
	repaint()
end

function Theme.all()
	local all = {}
	for name in STYLES.RbxNative do
		all[name] = Theme.get(name)
	end
	return all
end

function Theme.isStyle(name)
	return STYLES[name] ~= nil
end

function Theme.use(style)
	Theme.style = style
	repaint()
end

return Theme
