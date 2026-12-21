//! The second behaviour study's API differences (datatypes, defaults,
//! signals, GUI): the same Luau ran in Studio and here, and each test
//! asserts the values Studio printed.

mod study2;

use study2::*;

/// `Random.new(seed)` gives Roblox's sequence (Luau's PCG32, seeded like
/// `math.random`), its integer mapping, unit vectors and shuffle.
#[test]
fn random_matches_roblox_sequences() {
    let lines = run(
        r#"
local function g(x) return string.format("%.6g", x) end
local r = Random.new(42)
print("S|num|" .. g(r:NextNumber()) .. " " .. g(r:NextNumber()) .. " " .. g(r:NextNumber()))
print("S|int|" .. r:NextInteger(1, 100) .. " " .. r:NextInteger(1, 100) .. " " .. r:NextInteger(-5, 5))
local u = (function() local n = r:NextNumber(5, 10) local v = r:NextUnitVector() return g(n) .. " " .. g(v.X) .. "," .. g(v.Y) .. "," .. g(v.Z) end)()
print("S|range|" .. u)
local r0 = Random.new(0)
print("S|seed0|" .. g(r0:NextNumber()) .. " " .. r0:NextInteger(1, 1000000))
local sh = { 1, 2, 3, 4, 5, 6, 7, 8 }
Random.new(3):Shuffle(sh)
print("S|shuffle|" .. table.concat(sh, ","))
print("S|seeds|" .. g(Random.new(2 ^ 40 + 3):NextNumber()) .. " " .. g(Random.new(-1):NextNumber()) .. " " .. g(Random.new(1.5):NextNumber()))
"#,
        0.2,
        false,
    );
    assert_eq!(value(&lines, "num"), "0.22073 0.920274 0.76355");
    assert_eq!(value(&lines, "int"), "56 53 3");
    assert_eq!(
        value(&lines, "range"),
        "8.1673 -0.715704,-0.683337,0.144288"
    );
    assert_eq!(value(&lines, "seed0"), "0.551456 107634");
    assert_eq!(value(&lines, "shuffle"), "4,6,7,3,5,8,2,1");
    assert_eq!(value(&lines, "seeds"), "0.977483 0.00371557 0.948434");
}

/// DateTime's ISO parser, `fromUniversalTime`'s range check and the
/// localized and named format tokens, as Studio printed them.
#[test]
fn date_time_matches_roblox() {
    let lines = run(
        r#"
print("S|iso|" .. tostring(DateTime.fromIsoDate("2024-02-30T00:00:00Z")) .. " " .. DateTime.fromIsoDate("2024-02-29T12:34:56.789Z").UnixTimestampMillis .. " " .. DateTime.fromIsoDate("2024-02-29T12:00:00+02:00").UnixTimestamp)
print("S|univ|" .. DateTime.fromUniversalTime(2024, 2, 29, 12).UnixTimestamp .. " " .. select(2, pcall(DateTime.fromUniversalTime, 2024, 13, 1)))
local d = DateTime.fromUnixTimestamp(1700000000)
print("S|format|" .. d:FormatUniversalTime("LLL", "en-us") .. "|" .. d:FormatUniversalTime("dddd, MMMM Do YYYY, h:mm:ss a", "en-us") .. "|" .. d:FormatUniversalTime("L", "fr-fr") .. "|" .. d:FormatUniversalTime("LT", "de-de"))
print("S|more|" .. d:FormatUniversalTime("YY Q DDD DDDD w ww HH hh A Z ZZ X x", "en-us") .. "|" .. DateTime.fromUnixTimestamp(0):FormatUniversalTime("LL", "xx-yy"))
"#,
        0.2,
        false,
    );
    assert_eq!(value(&lines, "iso"), "nil 1709210096789 1709200800");
    assert_eq!(
        value(&lines, "univ"),
        "1709208000 Error interpreting year, month, day, hour, minute, second as a precise point in time. Fields out of range."
    );
    assert_eq!(
        value(&lines, "format"),
        "November 14, 2023 10:13 PM|Tuesday, November 14o 2023, 10:13:20 pm|14/11/2023|22:13"
    );
    assert_eq!(
        value(&lines, "more"),
        "23 Q 318 318 w ww 22 10 PM Z ZZ X x|January 1, 1970"
    );
}

/// `CFrame.lookAt` straight down and up have Roblox's roll, and
/// `CFrame.lookAlong` exists.
#[test]
fn look_at_vertical_and_look_along() {
    let lines = run(
        r#"
local function rows(c) local t = { select(4, c:GetComponents()) } for i, v in t do t[i] = string.format("%.4f", v + 0) end return table.concat(t, " ") end
print("S|down|" .. rows(CFrame.lookAt(Vector3.zero, Vector3.new(0, -10, 0))))
print("S|up|" .. rows(CFrame.lookAt(Vector3.zero, Vector3.new(0, 10, 0))))
print("S|along|" .. rows(CFrame.lookAlong(Vector3.zero, Vector3.new(1, 1, 0))))
"#,
        0.2,
        false,
    );
    let clean = |s: &str| s.replace("-0.0000", "0.0000");
    assert_eq!(
        clean(value(&lines, "down")),
        "0.0000 1.0000 0.0000 0.0000 0.0000 1.0000 1.0000 0.0000 0.0000"
    );
    assert_eq!(
        clean(value(&lines, "up")),
        "0.0000 1.0000 0.0000 0.0000 0.0000 -1.0000 -1.0000 0.0000 0.0000"
    );
    assert_eq!(
        clean(value(&lines, "along")),
        "0.0000 -0.7071 -0.7071 0.0000 0.7071 -0.7071 1.0000 0.0000 0.0000"
    );
}

/// `Instance.new` names and defaults Studio gives: `Value`, `Bloom`,
/// `Mesh`, `Truss` (2x2x2), a text object's ContentText, a button's
/// InputSink, and a camera's field of view kept within [1, 120].
#[test]
fn new_instance_defaults_match_roblox() {
    let lines = run(
        r#"
local names = {}
for _, c in { "IntValue", "ObjectValue", "BloomEffect", "BlurEffect", "ColorCorrectionEffect", "SunRaysEffect", "DepthOfFieldEffect", "SpecialMesh", "WedgePart", "TrussPart", "Part" } do
    table.insert(names, Instance.new(c).Name)
end
print("S|names|" .. table.concat(names, ","))
print("S|truss|" .. tostring(Instance.new("TrussPart").Size))
print("S|content|" .. Instance.new("TextLabel").ContentText .. "," .. Instance.new("TextButton").ContentText .. "," .. Instance.new("TextBox").ContentText)
print("S|sink|" .. Instance.new("TextButton").InputSink.Name .. "," .. Instance.new("ImageButton").InputSink.Name .. "," .. Instance.new("TextBox").InputSink.Name)
local cam = Instance.new("Camera")
cam.FieldOfView = 200 local hi = cam.FieldOfView
cam.FieldOfView = 0
print("S|fov|" .. hi .. " " .. cam.FieldOfView)
print("S|lut|" .. Instance.new("ColorCorrectionEffect").ColorLutIntensity)
"#,
        0.2,
        false,
    );
    assert_eq!(
        value(&lines, "names"),
        "Value,Value,Bloom,Blur,ColorCorrection,SunRays,DepthOfField,Mesh,Wedge,Truss,Part"
    );
    assert_eq!(value(&lines, "truss"), "2, 2, 2");
    assert_eq!(value(&lines, "content"), "Label,Button,TextBox");
    assert_eq!(value(&lines, "sink"), "Activate,Activate,Activate");
    assert_eq!(value(&lines, "fov"), "120 1");
    assert_eq!(value(&lines, "lut"), "1");
}

/// The `Changed` names one script write fires, sorted, as in Studio.
#[test]
fn derived_changed_signals_match_roblox() {
    let lines = run(
        r#"
local function chg(key, inst, f)
    local seen = {}
    local c = inst.Changed:Connect(function(n) seen[n] = true end)
    f()
    task.wait() task.wait()
    c:Disconnect()
    local t = {} for k in seen do table.insert(t, k) end table.sort(t)
    print("S|" .. key .. "|" .. table.concat(t, ","))
end
local p = Instance.new("Part") p.Anchored = true p.Parent = workspace
chg("anchored", p, function() p.Anchored = false p.Anchored = true end)
chg("massless", p, function() p.Massless = true end)
chg("shape", p, function() p.Shape = Enum.PartType.Ball end)
chg("cpp", p, function() p.CustomPhysicalProperties = PhysicalProperties.new(2, 0.3, 0.5) end)
chg("material", p, function() p.Material = Enum.Material.Wood end)
local cam = Instance.new("Camera")
chg("fov", cam, function() cam.FieldOfView = 50 end)
local s = Instance.new("Script") s.Parent = game:GetService("ServerStorage")
chg("enabled", s, function() s.Enabled = false end)
local f = Instance.new("Frame")
chg("bgcolor", f, function() f.BackgroundColor3 = Color3.new(1, 0, 0) end)
local l = Instance.new("TextLabel")
chg("text", l, function() l.Text = "Hello" end)
"#,
        0.5,
        false,
    );
    for (key, want) in [
        ("anchored", "Anchored,AssemblyCenterOfMass,AssemblyMass"),
        ("massless", "AssemblyMass,Massless"),
        ("shape", "AssemblyCenterOfMass,AssemblyMass,Shape"),
        (
            "cpp",
            "AssemblyCenterOfMass,AssemblyMass,CurrentPhysicalProperties,CustomPhysicalProperties",
        ),
        ("material", "CurrentPhysicalProperties,Material"),
        ("fov", "DiagonalFieldOfView,FieldOfView,MaxAxisFieldOfView"),
        ("enabled", "Disabled,Enabled"),
        ("bgcolor", "BackgroundColor,BackgroundColor3"),
    ] {
        assert_eq!(value(&lines, key), want, "{key}");
    }
    // TextBounds fires with them once the label is measured, on a client.
    assert!(value(&lines, "text").starts_with("ContentText,Text"));
    assert!(value(&lines, "text").contains("TextFits"));
}

/// `GetGuiObjectsAtPosition` tests a rotated frame's turned box, and takes
/// a frame's right and bottom edge pixel in.
#[test]
fn gui_objects_at_position_rotation_and_edges() {
    let dom = with_local(
        place(""),
        r#"
local pg = game:GetService("Players").LocalPlayer:WaitForChild("PlayerGui")
local sg = Instance.new("ScreenGui") sg.IgnoreGuiInset = true sg.Parent = pg
local rot = Instance.new("Frame") rot.Name = "Rotated" rot.Size = UDim2.fromOffset(80, 20) rot.Position = UDim2.fromOffset(450, 200) rot.Rotation = 90 rot.Parent = sg
local edge = Instance.new("Frame") edge.Name = "Edge" edge.Size = UDim2.fromOffset(50, 50) edge.Position = UDim2.fromOffset(100, 100) edge.Parent = sg
task.wait(0.5)
local inset = game:GetService("GuiService"):GetGuiInset().Y
local function hit(x, y) local t = {} for _, o in pg:GetGuiObjectsAtPosition(x, y - inset) do table.insert(t, o.Name) end return table.concat(t, ",") end
print("S|gui|" .. hit(490, 210) .. ";" .. hit(520, 210) .. ";" .. hit(490, 180) .. ";" .. hit(150, 150))
"#,
    );
    let lines = run_in(dom, 1.5, true);
    assert_eq!(value(&lines, "gui"), "Rotated;;Rotated;Edge");
}
