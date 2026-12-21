"""The probe place and the scenes built into it.

The driver writes one small .rbxlx (`base_place`) that both editors open. A
Workspace attribute marks it, and every scene checks for that mark first, so
the probe never builds into anything else. Faces that should show point at the camera, which looks down -Z from +Z:
that is a part's Back face. Each scene is a Luau script run
through `execute_luau` in Edit: it resets Lighting, clears the previous
scene's folder and builds its own, the same text in both editors.
"""

import base64
import struct

MARK = "ParityProbeBase"
FOLDER = "ParityProbe"
# Where every shot is taken from, in studs.
EYE = (0, 16, 44)
TARGET = (0, 5, 0)

PRELUDE = f"""
assert(workspace:GetAttribute("{MARK}") == true, "not the parity probe place: open probe-base.rbxlx")
local Lighting = game:GetService("Lighting")
for _, child in Lighting:GetChildren() do child:Destroy() end
local old = workspace:FindFirstChild("{FOLDER}")
if old then old:Destroy() end
for _, gui in game:GetService("StarterGui"):GetChildren() do
\tif gui.Name == "{FOLDER}" then gui:Destroy() end
end
local notes = {{}}
local function set(object, property, value)
\tlocal ok, err = pcall(function() object[property] = value end)
\tif not ok then table.insert(notes, property .. ": " .. tostring(err)) end
end
local defaults = {{
\tAmbient = Color3.fromRGB(70, 70, 70), Brightness = 2, ClockTime = 14,
\tColorShift_Bottom = Color3.new(0, 0, 0), ColorShift_Top = Color3.new(0, 0, 0),
\tEnvironmentDiffuseScale = 1, EnvironmentSpecularScale = 1, ExposureCompensation = 0,
\tFogColor = Color3.fromRGB(192, 192, 192), FogEnd = 100000, FogStart = 0,
\tGeographicLatitude = 0, GlobalShadows = true, OutdoorAmbient = Color3.fromRGB(70, 70, 70),
\tShadowSoftness = 0.2, Technology = Enum.Technology.Future,
}}
local function lighting(overrides)
\tfor property, value in defaults do
\t\tif overrides[property] ~= nil then set(Lighting, property, overrides[property])
\t\telse pcall(function() Lighting[property] = value end) end
\tend
\tfor property, value in overrides do if defaults[property] == nil then set(Lighting, property, value) end end
end
local root = Instance.new("Folder")
root.Name = "{FOLDER}"
local function part(props)
\tlocal p = Instance.new(props.ClassName or "Part")
\tp.Anchored = true
\tp.TopSurface = Enum.SurfaceType.Smooth
\tp.BottomSurface = Enum.SurfaceType.Smooth
\tfor k, v in props do if k ~= "ClassName" and k ~= "Parent" then set(p, k, v) end end
\tp.Parent = props.Parent or root
\treturn p
end
local function floor()
\treturn part({{Name = "Floor", Size = Vector3.new(160, 1, 160), Position = Vector3.new(0, -0.5, 0), Color = Color3.fromRGB(99, 95, 98), Material = Enum.Material.Plastic}})
end
local function props()
\tfloor()
\tlocal colours = {{Color3.fromRGB(196, 40, 28), Color3.fromRGB(13, 105, 172), Color3.fromRGB(75, 151, 75), Color3.fromRGB(245, 205, 48), Color3.fromRGB(242, 243, 243), Color3.fromRGB(27, 42, 53)}}
\tfor i, colour in colours do
\t\tpart({{Name = "Block" .. i, Size = Vector3.new(4, 4 + i, 4), Position = Vector3.new(-20 + i * 6, (4 + i) / 2, 0), Color = colour}})
\t\tpart({{Name = "Ball" .. i, Shape = Enum.PartType.Ball, Size = Vector3.new(4, 4, 4), Position = Vector3.new(-20 + i * 6, 2, 9), Color = colour, Material = Enum.Material.SmoothPlastic}})
\tend
\tpart({{ClassName = "WedgePart", Name = "Wedge", Size = Vector3.new(6, 6, 10), Position = Vector3.new(-26, 3, -10), Color = Color3.fromRGB(163, 162, 165)}})
\tpart({{Name = "Cylinder", Shape = Enum.PartType.Cylinder, Size = Vector3.new(10, 6, 6), Position = Vector3.new(24, 3, -10), Color = Color3.fromRGB(218, 133, 65)}})
\tpart({{Name = "Wall", Size = Vector3.new(50, 14, 1), Position = Vector3.new(0, 7, -18), Color = Color3.fromRGB(161, 165, 162)}})
end
local function camera()
\tlocal cam = workspace.CurrentCamera
\tcam.FieldOfView = 70
\tcam.CFrame = CFrame.lookAt(Vector3.new({EYE[0]}, {EYE[1]}, {EYE[2]}), Vector3.new({TARGET[0]}, {TARGET[1]}, {TARGET[2]}))
end
"""

FINISH = """
root.Parent = workspace
camera()
return "<<PP>>" .. (#notes == 0 and "ok" or table.concat(notes, "\\n")) .. "<<PP>>"
"""


def scene(body):
    return PRELUDE + body + FINISH


LIGHTING = {
    "future_noon": "lighting({}) props()",
    "shadowmap_noon": "lighting({Technology = Enum.Technology.ShadowMap}) props()",
    "voxel_noon": "lighting({Technology = Enum.Technology.Voxel}) props()",
    "compatibility_noon": "lighting({Technology = Enum.Technology.Compatibility}) props()",
    "future_sunset": "lighting({ClockTime = 17.8, GeographicLatitude = 41}) props()",
    "bright_exposure": "lighting({Brightness = 5, ExposureCompensation = 1.5}) props()",
    "dim_flat": "lighting({Brightness = 0.5, EnvironmentDiffuseScale = 0, EnvironmentSpecularScale = 0, GlobalShadows = false}) props()",
    "ambient_colours": (
        "lighting({Ambient = Color3.fromRGB(150, 40, 40), OutdoorAmbient = Color3.fromRGB(40, 60, 160),"
        " ColorShift_Top = Color3.fromRGB(255, 200, 120), ColorShift_Bottom = Color3.fromRGB(0, 80, 0)}) props()"
    ),
    "fog": "lighting({FogStart = 15, FogEnd = 90, FogColor = Color3.fromRGB(200, 170, 140)}) props()",
    "atmosphere_sky": """lighting({ClockTime = 16})
local atmosphere = Instance.new("Atmosphere")
atmosphere.Density, atmosphere.Offset, atmosphere.Haze, atmosphere.Glare = 0.45, 0.25, 2, 1
atmosphere.Color, atmosphere.Decay = Color3.fromRGB(199, 170, 107), Color3.fromRGB(92, 60, 13)
atmosphere.Parent = Lighting
Instance.new("Sky").Parent = Lighting
props()
-- look up a little so the sky is in frame
part({Name = "Mast", Size = Vector3.new(1, 30, 1), Position = Vector3.new(30, 15, -40), Color = Color3.fromRGB(40, 40, 40)})""",
    "post_effects": """lighting({})
local cc = Instance.new("ColorCorrectionEffect")
cc.Saturation, cc.Contrast, cc.Brightness, cc.TintColor = -0.4, 0.3, 0.05, Color3.fromRGB(255, 230, 200)
cc.Parent = Lighting
local bloom = Instance.new("BloomEffect")
bloom.Intensity, bloom.Size, bloom.Threshold = 1, 40, 0.8
bloom.Parent = Lighting
local rays = Instance.new("SunRaysEffect")
rays.Intensity, rays.Spread = 0.25, 1
rays.Parent = Lighting
local dof = Instance.new("DepthOfFieldEffect")
dof.FarIntensity, dof.FocusDistance, dof.InFocusRadius, dof.NearIntensity = 0.6, 30, 12, 0.4
dof.Parent = Lighting
props()
part({Name = "Glow", Size = Vector3.new(30, 2, 2), Position = Vector3.new(0, 16, -10), Material = Enum.Material.Neon, Color = Color3.fromRGB(255, 120, 40)})""",
    "night_lights": """lighting({ClockTime = 0, Brightness = 0, Ambient = Color3.fromRGB(10, 10, 14), OutdoorAmbient = Color3.fromRGB(20, 20, 28)})
props()
local function lamp(class, position, colour, extra)
\tlocal holder = part({Name = class .. "Holder", Size = Vector3.new(1, 1, 1), Position = position, Transparency = 1, CanCollide = false})
\tlocal light = Instance.new(class)
\tlight.Color, light.Shadows, light.Brightness, light.Range = colour, true, 3, 30
\tfor k, v in extra or {} do light[k] = v end
\tlight.Parent = holder
end
lamp("PointLight", Vector3.new(-12, 8, 4), Color3.fromRGB(255, 170, 80))
lamp("SpotLight", Vector3.new(10, 14, 6), Color3.fromRGB(120, 180, 255), {Face = Enum.NormalId.Bottom, Angle = 70})
local panel = part({Name = "Panel", Size = Vector3.new(8, 4, 0.4), Position = Vector3.new(0, 10, -17), Color = Color3.fromRGB(255, 255, 255)})
local surface = Instance.new("SurfaceLight")
surface.Face, surface.Color, surface.Brightness, surface.Range, surface.Angle, surface.Shadows = Enum.NormalId.Back, Color3.fromRGB(160, 255, 160), 4, 24, 90, true
surface.Parent = panel""",
    "materials": """lighting({})
floor()
local names = {"Plastic", "SmoothPlastic", "Neon", "Glass", "ForceField", "Metal", "DiamondPlate", "Foil",
\t"CorrodedMetal", "Wood", "WoodPlanks", "Brick", "Cobblestone", "Concrete", "Granite", "Marble",
\t"Slate", "Pebble", "Rock", "Sand", "Grass", "Fabric", "Ice", "Glacier", "Asphalt", "LeafyGrass",
\t"Limestone", "Pavement", "Salt", "Sandstone", "Basalt", "Cardboard", "Carpet", "CeramicTiles",
\t"ClayRoofTiles", "Leather", "Plaster", "RoofShingles", "Rubber"}
for i, name in names do
\tlocal column, row = (i - 1) % 8, (i - 1) // 8
\tlocal ok, material = pcall(function() return Enum.Material[name] end)
\tif ok then
\t\tpart({Name = name, Size = Vector3.new(5, 5, 5), Position = Vector3.new(-21 + column * 6, 2.5, -14 + row * 7), Material = material, Color = Color3.fromRGB(163, 162, 165), Reflectance = name == "Metal" and 0.4 or 0})
\telse
\t\ttable.insert(notes, "no material " .. name)
\tend
end""",
    "transparency": """lighting({})
props()
local colours = {Color3.fromRGB(255, 60, 60), Color3.fromRGB(60, 255, 60), Color3.fromRGB(60, 60, 255)}
for i, colour in colours do
\tpart({Name = "Pane" .. i, Size = Vector3.new(10, 10, 0.5), Position = Vector3.new(-8 + i * 5, 6, 14 - i * 3), Color = colour, Transparency = i * 0.25})
end
part({Name = "GlassPane", Size = Vector3.new(12, 8, 0.5), Position = Vector3.new(12, 5, 18), Material = Enum.Material.Glass, Transparency = 0.4, Color = Color3.fromRGB(180, 220, 255)})
part({Name = "NeonBehind", Size = Vector3.new(4, 6, 1), Position = Vector3.new(12, 3, 12), Material = Enum.Material.Neon, Color = Color3.fromRGB(255, 0, 200)})""",
    "decals_textures": """lighting({})
floor()
local board = part({Name = "Board", Size = Vector3.new(20, 12, 1), Position = Vector3.new(-12, 6, 0), Color = Color3.fromRGB(240, 240, 240)})
local decal = Instance.new("Decal")
decal.Texture, decal.Face = "rbxasset://textures/face.png", Enum.NormalId.Back
decal.Parent = board
local tiled = part({Name = "Tiled", Size = Vector3.new(20, 12, 1), Position = Vector3.new(12, 6, 0), Color = Color3.fromRGB(200, 200, 255)})
local texture = Instance.new("Texture")
texture.Texture, texture.Face, texture.StudsPerTileU, texture.StudsPerTileV = "rbxasset://textures/SpawnLocation.png", Enum.NormalId.Back, 4, 4
texture.Transparency, texture.Color3 = 0.2, Color3.fromRGB(255, 200, 200)
texture.Parent = tiled""",
    "gui_text": """lighting({})
floor()
local sign = part({Name = "Sign", Size = Vector3.new(24, 12, 1), Position = Vector3.new(-10, 7, 0), Color = Color3.fromRGB(40, 44, 52)})
local surface = Instance.new("SurfaceGui")
surface.Face, surface.PixelsPerStud, surface.SizingMode = Enum.NormalId.Back, 25, Enum.SurfaceGuiSizingMode.PixelsPerStud
surface.Parent = sign
local label = Instance.new("TextLabel")
label.Size, label.Position = UDim2.fromScale(0.8, 0.5), UDim2.fromScale(0.1, 0.25)
label.Text, label.TextScaled, label.Font = "Parity Probe", true, Enum.Font.GothamBold
label.BackgroundColor3, label.TextColor3 = Color3.fromRGB(255, 196, 0), Color3.fromRGB(20, 20, 20)
Instance.new("UICorner", label).CornerRadius = UDim.new(0, 24)
local stroke = Instance.new("UIStroke")
stroke.Thickness, stroke.Color, stroke.ApplyStrokeMode = 6, Color3.fromRGB(255, 255, 255), Enum.ApplyStrokeMode.Border
stroke.Parent = label
label.Parent = surface
local post = part({Name = "Post", Size = Vector3.new(2, 8, 2), Position = Vector3.new(14, 4, 4), Color = Color3.fromRGB(120, 80, 40)})
local billboard = Instance.new("BillboardGui")
billboard.Size, billboard.StudsOffset, billboard.AlwaysOnTop = UDim2.fromOffset(220, 60), Vector3.new(0, 7, 0), true
billboard.Parent = post
local tag = Instance.new("TextLabel")
tag.Size, tag.BackgroundTransparency, tag.Text, tag.TextSize = UDim2.fromScale(1, 1), 0.2, "Billboard", 32
tag.Font, tag.TextColor3, tag.BackgroundColor3 = Enum.Font.SourceSansBold, Color3.new(1, 1, 1), Color3.fromRGB(30, 120, 220)
local tagStroke = Instance.new("UIStroke")
tagStroke.Thickness, tagStroke.Color = 3, Color3.new(0, 0, 0)
tagStroke.Parent = tag
tag.Parent = billboard
local screen = Instance.new("ScreenGui")
screen.Name = "ParityProbe"
local hud = Instance.new("Frame")
hud.Size, hud.Position, hud.BackgroundColor3 = UDim2.fromOffset(260, 70), UDim2.new(0.5, -130, 0, 24), Color3.fromRGB(240, 60, 90)
Instance.new("UICorner", hud).CornerRadius = UDim.new(0.5, 0)
local hudStroke = Instance.new("UIStroke")
hudStroke.Thickness, hudStroke.Color = 4, Color3.fromRGB(60, 0, 20)
hudStroke.Parent = hud
local hudText = Instance.new("TextLabel")
hudText.Size, hudText.BackgroundTransparency, hudText.Text, hudText.TextSize, hudText.Font = UDim2.fromScale(1, 1), 1, "HUD 123", 30, Enum.Font.FredokaOne
hudText.TextColor3 = Color3.new(1, 1, 1)
hudText.Parent = hud
hud.Parent = screen
screen.Parent = game:GetService("StarterGui")""",
}

# Built in Edit, then measured in Edit and (unless skipped) in Play.
PERF = {
    "perf_empty": "lighting({})",
    "perf_props": "lighting({}) props()",
    "perf_parts_5000": """lighting({})
floor()
local materials = {Enum.Material.Plastic, Enum.Material.SmoothPlastic, Enum.Material.Wood, Enum.Material.Metal, Enum.Material.Brick}
for i = 0, 4999 do
\tlocal x, z, y = i % 50, (i // 50) % 50, i // 2500
\tpart({Name = "P", Size = Vector3.new(1.6, 1.6, 1.6), Position = Vector3.new(-40 + x * 1.7, 1 + y * 2, -60 + z * 1.7),
\t\tColor = Color3.fromHSV((i % 97) / 97, 0.6, 0.9), Material = materials[i % #materials + 1]})
\tif i % 1000 == 999 then task.wait() end
end""",
    "perf_physics_800": """lighting({})
floor()
for i = 0, 799 do
\tlocal x, z, y = i % 10, (i // 10) % 10, i // 100
\tlocal p = part({Name = "Falling", Size = Vector3.new(2, 2, 2), Position = Vector3.new(-10 + x * 2.2, 10 + y * 2.4, -10 + z * 2.2),
\t\tColor = Color3.fromHSV((i % 31) / 31, 0.7, 0.9)})
\tp.Anchored = false
end""",
    "perf_lights_guis": """lighting({ClockTime = 20})
floor()
for i = 0, 199 do
\tlocal x, z = i % 20, i // 20
\tlocal post = part({Name = "Lamp", Size = Vector3.new(1, 4, 1), Position = Vector3.new(-38 + x * 4, 2, -40 + z * 6), Color = Color3.fromRGB(80, 80, 80)})
\tlocal light = Instance.new("PointLight")
\tlight.Shadows, light.Range, light.Color = true, 12, Color3.fromHSV(i / 200, 0.5, 1)
\tlight.Parent = post
\tif i < 150 then
\t\tlocal billboard = Instance.new("BillboardGui")
\t\tbillboard.Size, billboard.StudsOffset = UDim2.fromOffset(80, 24), Vector3.new(0, 3, 0)
\t\tlocal label = Instance.new("TextLabel")
\t\tlabel.Size, label.Text, label.TextScaled = UDim2.fromScale(1, 1), "Lamp " .. i, true
\t\tInstance.new("UIStroke", label).Thickness = 1
\t\tlabel.Parent = billboard
\t\tbillboard.Parent = post
\tend
end""",
}

# Measures the frame loop from inside the editor: frame times off the
# frame-rate event, then the Stats service's own numbers.
MEASURE = """
local RunService = game:GetService("RunService")
local Stats = game:GetService("Stats")
local seconds = %s
local samples = {}
local event = "Heartbeat"
local ok, conn = pcall(function()
	return RunService.RenderStepped:Connect(function(dt) table.insert(samples, dt) end)
end)
if ok then event = "RenderStepped" else
	conn = RunService.Heartbeat:Connect(function(dt) table.insert(samples, dt) end)
end
local started = os.clock()
while os.clock() - started < seconds do task.wait() end
conn:Disconnect()
local elapsed = os.clock() - started
table.sort(samples)
local function pick(q) if #samples == 0 then return -1 end return samples[math.max(1, math.ceil(#samples * q))] * 1000 end
local function stat(f) local good, value = pcall(f) return good and tonumber(value) or -1 end
local parts = 0
for _, d in workspace:GetDescendants() do if d:IsA("BasePart") then parts += 1 end end
return string.format("<<PP>>event=%%s\\nframes=%%d\\nfps=%%.2f\\nframe_p50_ms=%%.2f\\nframe_p95_ms=%%.2f\\nframe_max_ms=%%.2f\\nphysics_fps=%%.2f\\nmemory_mb=%%.1f\\nheartbeat_ms=%%.2f\\nrender_cpu_ms=%%.2f\\nparts=%%d<<PP>>",
	event, #samples, #samples / elapsed, pick(0.5), pick(0.95), pick(1),
	stat(function() return workspace:GetRealPhysicsFPS() end),
	stat(function() return Stats:GetTotalMemoryUsageMb() end),
	stat(function() return Stats.HeartbeatTimeMs end),
	stat(function() return Stats.RenderCPUFrameTime * 1000 end),
	parts)
"""


def measure(seconds):
    return MEASURE % seconds


def clear():
    return PRELUDE + 'lighting({})\nreturn "<<PP>>cleared<<PP>>"'


def attributes(values):
    """Roblox's binary attribute blob, for booleans only (all the mark needs)."""
    out = struct.pack("<I", len(values))
    for name, value in values.items():
        raw = name.encode()
        out += struct.pack("<I", len(raw)) + raw + bytes((0x03, 1 if value else 0))
    return base64.b64encode(out).decode()


def base_place():
    """A nearly empty place, marked as the probe's, with the shot's camera."""
    x, y, z = EYE
    return f"""<roblox xmlns:xmime="http://www.w3.org/2005/05/xmlmime" version="4">
<Item class="Workspace" referent="RBX0">
<Properties>
<string name="Name">Workspace</string>
<Ref name="CurrentCamera">RBX1</Ref>
<BinaryString name="AttributesSerialize">{attributes({MARK: True})}</BinaryString>
</Properties>
<Item class="Camera" referent="RBX1">
<Properties>
<string name="Name">Camera</string>
<float name="FieldOfView">70</float>
<CoordinateFrame name="CFrame"><X>{x}</X><Y>{y}</Y><Z>{z}</Z><R00>1</R00><R01>0</R01><R02>0</R02><R10>0</R10><R11>0.9701</R11><R12>0.2425</R12><R20>0</R20><R21>-0.2425</R21><R22>0.9701</R22></CoordinateFrame>
</Properties>
</Item>
</Item>
<Item class="Lighting" referent="RBX2">
<Properties>
<string name="Name">Lighting</string>
<token name="Technology">4</token>
</Properties>
</Item>
</roblox>
"""
