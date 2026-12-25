"""Luau probes run the same way in both editors; their printed lines are diffed.

Each probe is a body that calls `p(...)` for every line it wants compared.
A line that errors is caught and kept as `ERR <message>`, with the chunk
name and line number taken off (each editor names the chunk its own way).
"""

HEAD = """
local out = {}
local function p(...)
\tlocal parts = table.pack(...)
\tfor i = 1, parts.n do parts[i] = tostring(parts[i]) end
\ttable.insert(out, table.concat(parts, " "))
end
local function try(label, f)
\tlocal ok, err = pcall(f)
\tif not ok then p(label, "ERR", (tostring(err):gsub("^[^:]*:%d+: ", ""))) end
end
"""
TAIL = '\nreturn "<<PP>>" .. table.concat(out, "\\n") .. "<<PP>>"\n'


def wrap(body):
    """The probe as one script; an error the probe didn't catch ends it with
    an `ERR` line instead of losing every line before it."""
    return HEAD + 'try("PROBE", function()\n' + body + "\nend)" + TAIL


EDIT = {
    "value_printing": """
p(Vector3.new(1, 2.5, -3), Vector2.new(0.1, 1/3), Color3.new(1, 0.5, 0))
p(CFrame.new(1, 2, 3) * CFrame.Angles(0, math.rad(90), 0))
p(UDim2.new(0.5, 10, 1, -4), UDim.new(0.25, 3), BrickColor.new("Bright red"), NumberRange.new(1, 2))
p(Enum.Material.Neon, Enum.KeyCode.E, Enum.Material.Neon.Value, Enum.Material.Neon.Name)
p(1/3, 1e20, -0, 0/0 ~= 0/0, math.huge, 2^53, 123456789.125)
p(string.format("%5.2f|%d|%x|%q", math.pi, 42, 255, "a\\nb"))
p(typeof(Vector3.zero), typeof(Enum.Material), typeof(game), typeof(nil))
""",
    "math_and_cframe": """
local cf = CFrame.lookAt(Vector3.new(0, 5, 10), Vector3.new(3, 0, 0))
local x, y, z = cf:ToEulerAnglesXYZ()
p(string.format("%.4f %.4f %.4f", x, y, z))
p(string.format("%.4f %.4f %.4f", cf.LookVector.X, cf.LookVector.Y, cf.LookVector.Z))
p(cf:PointToObjectSpace(Vector3.new(1, 1, 1)))
p(Vector3.new(3, 4, 0).Magnitude, Vector3.new(1, 2, 3):Cross(Vector3.new(4, 5, 6)), Vector3.new(1, 0, 0):Lerp(Vector3.new(0, 1, 0), 0.25))
p(string.format("%.5f %.5f", math.noise(1.5, 2.5, 3.5), math.noise(0.1)))
local r = Random.new(42)
p(r:NextInteger(1, 1000), string.format("%.6f", r:NextNumber()))
p(math.clamp(5, 1, 3), math.sign(-2), math.round(2.5), math.round(-2.5))
""",
    "property_coercion": """
local part = Instance.new("Part")
try("transparency", function() part.Transparency = 2 p("Transparency", part.Transparency) end)
try("size", function() part.Size = Vector3.new(0, -1, 3000) p("Size", part.Size) end)
try("color", function() part.Color = Color3.new(2, -1, 0.5) p("Color", part.Color) end)
try("brickcolor", function() part.BrickColor = BrickColor.new("Really red") p("Color3", part.Color) end)
try("string material", function() part.Material = "Neon" p("Material", part.Material) end)
try("number material", function() part.Material = 288 p("Material", part.Material) end)
try("bad material", function() part.Material = "Nope" end)
try("name", function() part.Name = 123 p("Name", part.Name, typeof(part.Name)) end)
try("nil parent class", function() part.Parent = Instance.new("Folder") p("Parent", part.Parent.ClassName) end)
try("bad prop", function() part.Nope = 1 end)
try("read only", function() part.ClassName = "Model" end)
local label = Instance.new("TextLabel")
try("textsize", function() label.TextSize = 1000 p("TextSize", label.TextSize) end)
try("zindex", function() label.ZIndex = 2.7 p("ZIndex", label.ZIndex) end)
local humanoid = Instance.new("Humanoid")
try("health", function() humanoid.MaxHealth = 50 humanoid.Health = 80 p("Health", humanoid.Health) end)
""",
    "instance_tree": """
local model = Instance.new("Model")
local a = Instance.new("Part") a.Name = "A" a.Parent = model
local b = Instance.new("Part") b.Name = "B" b.Archivable = false b.Parent = model
local folder = Instance.new("Folder") folder.Parent = a
p("clone children", #model:Clone():GetChildren())
p("descendants", #model:GetDescendants(), model:FindFirstChild("A") == a, model:FindFirstChildOfClass("Folder"))
p("full name", folder:GetFullName(), a:IsDescendantOf(model), model:IsAncestorOf(folder))
try("attr", function() a:SetAttribute("Speed", 5) a:SetAttribute("Tag", "x") p("attrs", a:GetAttribute("Speed"), a:GetAttribute("Tag")) end)
try("bad attr", function() a:SetAttribute("bad name!", 1) end)
try("attr type", function() a:SetAttribute("T", Instance.new("Part")) end)
local events = {}
a.Changed:Connect(function(prop) table.insert(events, prop) end)
a.Transparency = 0.5
a.Name = "A2"
task.wait()
p("changed", table.concat(events, ","))
model:Destroy()
p("destroyed parent", a.Parent, a.Name)
try("reparent destroyed", function() a.Parent = workspace end)
""",
    "events_and_tasks": """
local order = {}
local be = Instance.new("BindableEvent")
local t = {1, 2}
be.Event:Connect(function(v) table.insert(order, "fire " .. tostring(v == t)) end)
be:Fire(t)
task.defer(function() table.insert(order, "defer") end)
task.spawn(function() table.insert(order, "spawn") end)
task.delay(0, function() table.insert(order, "delay0") end)
table.insert(order, "sync")
task.wait(0.1)
p(table.concat(order, " > "))
local bf = Instance.new("BindableFunction")
bf.OnInvoke = function(x) return x * 2, "two" end
p("invoke", bf:Invoke(21))
local got = {}
local signal = Instance.new("BindableEvent")
local conn = signal.Event:Connect(function() table.insert(got, "a") end)
signal.Event:Once(function() table.insert(got, "once") end)
signal:Fire() signal:Fire()
task.wait()
conn:Disconnect()
signal:Fire()
task.wait()
p("signals", table.concat(got, ","), conn.Connected)
""",
    "services_and_strings": """
local http = game:GetService("HttpService")
try("json", function() p(http:JSONEncode({a = 1, b = {true, "x"}, c = 1.5})) end)
try("json decode", function() local v = http:JSONDecode('{"n":3,"l":[1,2]}') p(v.n, #v.l) end)
try("guid", function() p(#http:GenerateGUID(false)) end)
p(string.split("a,b,,c", ",")[3] == "", #string.split("a,b,,c", ","))
p(("Hello"):rep(2, "-"), ("x"):byte(), utf8.len("héllo"), ("abc"):upper())
p(buffer and "buffer" or "no buffer", table.find({5, 6, 7}, 6), table.concat(table.create(3, "z")))
local ok, err = pcall(error, {code = 7})
p("error table", type(err), err.code)
local ok2, err2 = pcall(function() local x = nil; return x.y end)
p("nil index", (tostring(err2):gsub("^[^:]*:%d+: ", "")))
p(game:GetService("Workspace") == workspace, game:GetService("Lighting").ClassName, workspace.Gravity)
p(#game:GetService("CollectionService"):GetTagged("NoSuchTag"))
""",
    "raycast_and_geometry": """
local folder = Instance.new("Folder")
folder.Parent = workspace
local wall = Instance.new("Part")
wall.Anchored, wall.Size, wall.Position, wall.Name = true, Vector3.new(10, 10, 1), Vector3.new(0, 500, -20), "ProbeWall"
wall.Parent = folder
local params = RaycastParams.new()
params.FilterType = Enum.RaycastFilterType.Include
params.FilterDescendantsInstances = {folder}
local hit = workspace:Raycast(Vector3.new(0, 500, 0), Vector3.new(0, 0, -100), params)
p("ray", hit and hit.Instance.Name, hit and hit.Position, hit and hit.Normal, hit and hit.Material)
local miss = workspace:Raycast(Vector3.new(0, 500, 0), Vector3.new(0, 0, 100), params)
p("miss", miss)
local overlap = OverlapParams.new()
overlap.FilterType = Enum.RaycastFilterType.Include
overlap.FilterDescendantsInstances = {folder}
p("box", #workspace:GetPartBoundsInBox(CFrame.new(0, 500, -20), Vector3.new(2, 2, 2), overlap))
local model = Instance.new("Model")
wall.Parent = model
model.Parent = folder
local cf, size = model:GetBoundingBox()
p("bbox", cf.Position, size)
model:PivotTo(CFrame.new(10, 600, 0))
p("pivot", wall.Position)
folder:Destroy()
""",
}

# Run after start_stop_play: the server side first, then the client side.
PLAY_SERVER = {
    "physics_drop": """
local part = Instance.new("Part")
part.Size, part.Position, part.Anchored = Vector3.new(2, 2, 2), Vector3.new(500, 100, 500), false
part.Parent = workspace
task.wait(1)
-- Gravity from the motion itself (v^2 = 2 g h), so how far the simulation
-- got in that second doesn't count, only how it moves.
local fall, speed = 100 - part.Position.Y, -part.AssemblyLinearVelocity.Y
p("falling", fall > 1, speed > 1)
p("g_from_motion", fall > 1 and math.floor(speed ^ 2 / (2 * fall) / 10 + 0.5) * 10)
p("gravity", workspace.Gravity)
part:Destroy()
""",
    "server_world": """
local Players = game:GetService("Players")
p("players", #Players:GetPlayers())
local player = Players:GetPlayers()[1]
if player then
\tlocal character = player.Character or player.CharacterAdded:Wait()
\tlocal humanoid = character:WaitForChild("Humanoid", 10)
\tp("character", character.Name == player.Name, humanoid and humanoid.Health, humanoid and humanoid.WalkSpeed, humanoid and humanoid.JumpPower, humanoid and humanoid.RigType)
\tp("root", character:FindFirstChild("HumanoidRootPart") ~= nil, #character:GetChildren() > 5)
end
p("run", game:GetService("RunService"):IsServer(), game:GetService("RunService"):IsClient(), game:GetService("RunService"):IsRunning())
""",
}
PLAY_CLIENT = {
    "client_world": """
local player = game:GetService("Players").LocalPlayer
p("local player", player ~= nil, player and player:FindFirstChild("PlayerGui") ~= nil, player and player:FindFirstChild("Backpack") ~= nil)
local camera = workspace.CurrentCamera
p("camera", camera.CameraType, camera.FieldOfView, camera.CameraSubject and camera.CameraSubject.ClassName)
p("run", game:GetService("RunService"):IsServer(), game:GetService("RunService"):IsClient())
local gui = player and player:FindFirstChild("PlayerGui")
p("starter gui copied", gui and gui:FindFirstChild("ParityProbe") ~= nil)
""",
}

# Prints a fixed set of values, then reads them back through get_console_output.
PRINT_MARK = "PARITY-PROBE-PRINT"
PRINT = f"""
print("{PRINT_MARK}-BEGIN")
print(1, 1.5, "s", true, nil, Vector3.new(1, 2, 3))
print({{}} ~= nil, Enum.Material.Grass, Color3.new(0, 1, 0))
warn("{PRINT_MARK} warned", 3)
print(string.format("%.3f", 2/3))
print("{PRINT_MARK}-END")
return "<<PP>>printed<<PP>>"
"""
