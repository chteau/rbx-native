//! The second behaviour study's leftover API gaps (dev 1862406a against
//! Studio 0.751): the same Luau ran in Studio and here, and each test
//! asserts what Studio printed.

mod study2;

use study2::*;

/// The probe's `E`: `ok` and the results, or `ERR` and the message.
const E: &str = r#"
local function E(k, f)
    local r = table.pack(pcall(f))
    for i = 2, r.n do r[i] = tostring(r[i]) end
    print("S|" .. k .. "|" .. (r[1] and "ok " or "ERR ") .. table.concat(r, " ", 2, r.n))
end
local function R(c) local t = { c:GetComponents() } for i, v in t do t[i] = string.format("%.4f", v) end return table.concat(t, ",") end
"#;

fn run_e(body: &str) -> Vec<(String, String)> {
    run(&format!("{E}{body}"), 0.2, false)
}

/// `Capabilities` reads as an empty set, and a read the API dump keeps
/// for plugins errors even when ordinary capabilities share its list.
#[test]
fn capabilities_and_plugin_only_reads() {
    let lines = run_e(
        r#"
E("caps", function() local c = Instance.new("Part").Capabilities return typeof(c), c end)
E("sink", function() return Instance.new("ScreenGui").InputSinkEnabled end)
E("ban", function() return game:GetService("Players").BanningEnabled end)
E("strafe", function() return game:GetService("Players").UseStrafingAnimations end)
E("listener", function() return game:GetService("SoundService").DefaultListenerLocation end)
E("module", function() return game:GetService("StarterPlayer").CreateDefaultPlayerModule end)
"#,
    );
    assert_eq!(value(&lines, "caps"), "ok SecurityCapabilities ");
    for key in ["sink", "ban", "strafe", "listener", "module"] {
        assert!(
            value(&lines, key).starts_with("ERR The current thread cannot read"),
            "{key}: {}",
            value(&lines, key)
        );
    }
}

/// `PhysicalProperties` prints Studio's `%.9g` numbers, `AcousticAbsorption`
/// last, and keeps its clamps.
#[test]
fn physical_properties_print_like_studio() {
    let lines = run_e(
        r#"
E("current", function() return Instance.new("Part").CurrentPhysicalProperties end)
E("props", function() return PhysicalProperties.new(Enum.Material.Wood), PhysicalProperties.new(Enum.Material.Ice), PhysicalProperties.new(1000, 5, 5), PhysicalProperties.new(0, -1, -1, 200, 200) end)
"#,
    );
    assert_eq!(
        value(&lines, "current"),
        "ok 0.699999988, 0.300000012, 0.5, 1, 1, 0.300000012"
    );
    assert_eq!(
        value(&lines, "props"),
        "ok 0.349999994, 0.479999989, 0.200000003, 1, 1, 0.25 0.91900003, 0.0199999996, 0.150000006, 3, 1, 0.200000003 100, 2, 1, 1, 1, 1 9.99999975e-05, 0, 0, 100, 100, 1"
    );
}

/// `CFrame`'s errors, coercions, exact `Lerp` end, NaN for a look at
/// nothing or a zero axis, and the signs of its zeros.
#[test]
fn cframe_edges_match_studio() {
    let lines = run_e(
        r#"
local a = CFrame.new(1, 2, 3) * CFrame.Angles(0.3, 1.2, -0.4)
local b = CFrame.new(4, 5, 6) * CFrame.Angles(-1, 0.2, 2)
E("str", function() return CFrame.new("1", "2", "3") end)
E("nil", function() return CFrame.new(nil) end)
E("mul", function() return a * 2 end)
E("index", function() return a.Nope end)
E("set", function() a.X = 1 end)
E("lerp", function() return a:Lerp(b, 1) == b end)
E("same", function() local c = CFrame.lookAt(Vector3.one, Vector3.one) return c.XVector.X ~= c.XVector.X end)
E("zero", function() local c = CFrame.fromAxisAngle(Vector3.zero, 0.5) return c.XVector.X ~= c.XVector.X end)
E("down", function() return R(CFrame.lookAt(Vector3.zero, Vector3.new(0, -10, 0))) end)
E("up", function() return R(CFrame.lookAt(Vector3.zero, Vector3.new(0, 10, 0))) end)
E("legacy", function() return R(CFrame.new(Vector3.zero, Vector3.new(0, 5, 0))) end)
E("along", function() return R(CFrame.lookAlong(Vector3.zero, Vector3.new(1, 1, 0))) end)
E("axis", function() local ax, an = CFrame.Angles(0, 4, 0):ToAxisAngle() return R(CFrame.new(ax)), string.format("%.4f", an) end)
"#,
    );
    assert_eq!(
        value(&lines, "str"),
        "ok 1, 2, 3, 1, 0, 0, 0, 1, 0, 0, 0, 1"
    );
    assert!(value(&lines, "nil")
        .ends_with(": invalid argument #1 to 'new' (Vector3 expected, got nil)"));
    assert!(value(&lines, "mul").ends_with(": invalid argument #2 (Vector3 expected, got number)"));
    assert_eq!(
        value(&lines, "index"),
        "ERR Nope is not a valid member of CFrame"
    );
    assert_eq!(
        value(&lines, "set"),
        "ERR X member of CFrame is read-only and cannot be assigned to"
    );
    assert_eq!(value(&lines, "lerp"), "ok true");
    assert_eq!(value(&lines, "same"), "ok true");
    assert_eq!(value(&lines, "zero"), "ok true");
    assert_eq!(
        value(&lines, "down"),
        "ok 0.0000,0.0000,0.0000,-0.0000,1.0000,-0.0000,0.0000,0.0000,1.0000,1.0000,0.0000,-0.0000"
    );
    assert_eq!(
        value(&lines, "up"),
        "ok 0.0000,0.0000,0.0000,0.0000,1.0000,-0.0000,0.0000,-0.0000,-1.0000,-1.0000,0.0000,-0.0000"
    );
    assert_eq!(
        value(&lines, "legacy"),
        "ok 0.0000,0.0000,0.0000,-0.0000,1.0000,-0.0000,-0.0000,0.0000,-1.0000,-1.0000,0.0000,-0.0000"
    );
    assert_eq!(
        value(&lines, "along"),
        "ok 0.0000,0.0000,0.0000,0.0000,-0.7071,-0.7071,0.0000,0.7071,-0.7071,1.0000,0.0000,-0.0000"
    );
    assert_eq!(
        value(&lines, "axis"),
        "ok 0.0000,-1.0000,0.0000,1.0000,0.0000,0.0000,0.0000,1.0000,0.0000,0.0000,0.0000,1.0000 2.2832"
    );
}

/// What Studio refuses, and what it lets through, around values and
/// the standard library.
#[test]
fn validation_matches_studio() {
    let lines = run_e(
        r##"
local PS = game:GetService("PhysicsService")
E("enum", function() local p = Instance.new("Part") p.Material = 99999 return p.Material end)
E("range", function() return NumberRange.new(5, 1) end)
E("seq", function() return NumberSequence.new({ NumberSequenceKeypoint.new(0.2, 1), NumberSequenceKeypoint.new(1, 2) }) end)
E("cg_name", function() PS:RegisterCollisionGroup("") end)
E("cg_unknown", function() PS:RegisterCollisionGroup("Alpha") return PS:CollisionGroupsAreCollidable("Alpha", "Nope") end)
E("pcs", function() return Instance.new("Part"):GetPropertyChangedSignal("Nope") end)
E("unpack", function() return select("#", table.unpack({}, 1, 10000)) end)
E("unpack_ok", function() return select("#", table.unpack({}, 1, 7000)) end)
E("date", function() return os.date("!%Y", -86400) end)
E("meta", function() return getmetatable("").__index == string end)
E("v3", function() return Vector3.new(1, 2, 3) + 1 end)
E("ray", function() local r = Ray.new(Vector3.zero, Vector3.new(10, 0, 0)) return r:ClosestPoint(Vector3.new(5, 5, 0)), r:Distance(Vector3.new(20, 0, 0)) end)
"##,
    );
    assert_eq!(
        value(&lines, "enum"),
        "ERR Unable to assign property Material. Invalid value 99999 for enum Material"
    );
    assert_eq!(value(&lines, "range"), "ERR NumberRange: invalid range");
    assert_eq!(
        value(&lines, "seq"),
        "ERR NumberSequence must start at time=0.0"
    );
    assert_eq!(
        value(&lines, "cg_name"),
        "ERR Collision group requires a valid name."
    );
    assert_eq!(value(&lines, "cg_unknown"), "ok true");
    assert_eq!(
        value(&lines, "pcs"),
        "ERR Nope is not a valid property name."
    );
    assert!(value(&lines, "unpack").ends_with(": too many results to unpack"));
    assert_eq!(value(&lines, "unpack_ok"), "ok 7000");
    assert_eq!(value(&lines, "date"), "ok nil");
    assert_eq!(value(&lines, "meta"), "ok false");
    assert!(value(&lines, "v3")
        .ends_with(": attempt to perform arithmetic (add) on Vector3 and number"));
    assert_eq!(value(&lines, "ray"), "ok 5, 0, 0 0");
}

/// Clamps on humanoid and sound writes, `Velocity` read back through
/// `AssemblyLinearVelocity`, and a loose part's missing assembly.
#[test]
fn clamps_and_legacy_velocity() {
    let lines = run_e(
        r#"
local m = Instance.new("Model")
local hum = Instance.new("Humanoid", m)
m.Parent = workspace
E("hum", function()
    hum.MaxSlopeAngle = 120 hum.HipHeight = -3 hum.JumpHeight = -1 hum.MaxHealth = -5
    return string.format("%.6g", hum.MaxSlopeAngle), hum.HipHeight, hum.JumpHeight, hum.MaxHealth
end)
E("sound", function() local s = Instance.new("Sound") s.RollOffMaxDistance = -5 return s.RollOffMaxDistance end)
E("root", function() return Instance.new("Part").AssemblyRootPart end)
E("vel", function()
    local p = Instance.new("Part") p.Parent = workspace
    p.AssemblyLinearVelocity = Vector3.new(0, 50, 0)
    p.Velocity = Vector3.new(0, 20, 0)
    return p.AssemblyLinearVelocity, p.Velocity
end)
E("rotation", function() return Instance.new("Part").Rotation end)
"#,
    );
    assert_eq!(value(&lines, "hum"), "ok 89.9 -3 0 0");
    assert_eq!(value(&lines, "sound"), "ok 0");
    assert_eq!(value(&lines, "root"), "ok nil");
    assert_eq!(value(&lines, "vel"), "ok 0, 20, 0 0, 20, 0");
    assert_eq!(value(&lines, "rotation"), "ok 0, 0, 0");
}

/// The `Changed` names a write fires, as Studio listed them.
#[test]
fn derived_changed_names() {
    let lines = run_e(
        r#"
local function chg(inst, f)
    local seen = {}
    local c = inst.Changed:Connect(function(n) seen[n] = true end)
    f()
    task.wait()
    c:Disconnect()
    local t = {}
    for n in seen do table.insert(t, n) end
    table.sort(t)
    return table.concat(t, ",")
end
local base = Instance.new("Part") base.Anchored = true base.Parent = workspace
local att = Instance.new("Attachment", base)
print("S|position|" .. chg(att, function() att.Position = Vector3.new(1, 0, 0) end))
print("S|orientation|" .. chg(att, function() att.Orientation = Vector3.new(0, 90, 0) end))
print("S|cframe|" .. chg(att, function() att.CFrame = CFrame.new(0, 1, 0) end))
print("S|axis|" .. chg(att, function() att.Axis = Vector3.new(0, 0, 1) end))
local cam = Instance.new("Camera", workspace)
print("S|cam|" .. chg(cam, function() cam.CFrame = CFrame.new(0, 50, 0) end))
local snd = Instance.new("Sound", workspace)
print("S|play|" .. chg(snd, function() snd:Stop() snd:Play() end))
local tool = Instance.new("Tool")
print("S|grip|" .. chg(tool, function() tool.GripPos = Vector3.new(0, 1, 0) end) .. " " .. tostring(tool.Grip.Position))
local label = Instance.new("TextLabel")
print("S|font|" .. chg(label, function() label.Font = Enum.Font.Arial end))
"#,
    );
    assert_eq!(
        value(&lines, "position"),
        "CFrame,Position,WorldCFrame,WorldPosition"
    );
    assert_eq!(
        value(&lines, "orientation"),
        "Axis,CFrame,Orientation,WorldAxis,WorldCFrame,WorldOrientation"
    );
    assert_eq!(
        value(&lines, "cframe"),
        "Axis,CFrame,Orientation,Position,WorldAxis,WorldCFrame,WorldOrientation,WorldPosition"
    );
    assert_eq!(
        value(&lines, "axis"),
        "Axis,CFrame,Orientation,SecondaryAxis,WorldAxis,WorldCFrame,WorldOrientation,WorldSecondaryAxis"
    );
    assert_eq!(value(&lines, "cam"), "CFrame,CoordinateFrame");
    assert_eq!(value(&lines, "play"), "Playing");
    assert_eq!(value(&lines, "grip"), "Grip 0, 1, 0");
    assert!(value(&lines, "font").starts_with("Font,FontFace"));
}

/// Defaults a fresh instance or a running game reads in Studio.
#[test]
fn defaults_match_studio() {
    let lines = run_e(
        r#"
local function S(v) return tostring(v) end
E("align", function() local a = Instance.new("AlignOrientation") return S(a.PrimaryAxis) .. "|" .. S(a.SecondaryAxis) end)
E("ao", function() return game:GetService("Lighting").AmbientOcclusionIntensity end)
E("players", function() local p = game:GetService("Players") return p.ClassicChat, p.PreferredPlayers end)
E("textbox", function() local t = Instance.new("TextBox") return t.CursorPosition, t.SelectionStart end)
E("drag", function() local d = Instance.new("DragDetector") return S(d.Axis) .. "|" .. S(d.SecondaryAxis) end)
E("grid", function() return Instance.new("UIGridLayout").AbsoluteCellSize end)
E("screen", function() return Instance.new("ScreenGui").AbsoluteSize, Instance.new("SurfaceGui").AbsoluteSize, Instance.new("BillboardGui").AbsoluteSize end)
E("prompt", function() return Instance.new("ProximityPrompt").CollisionGroup end)
E("particles", function() local p = Instance.new("ParticleEmitter") return p.WarpContent.Uri, p.DetailContent.Uri end)
"#,
    );
    assert_eq!(value(&lines, "align"), "ok 1, 0, 0|0, 1, 0");
    assert_eq!(value(&lines, "ao"), "ok 1");
    assert_eq!(value(&lines, "players"), "ok true 1");
    assert_eq!(value(&lines, "textbox"), "ok 1 -1");
    assert_eq!(value(&lines, "drag"), "ok 0, 1, 0|1, 0, 0");
    assert_eq!(value(&lines, "grid"), "ok 100, 100");
    assert_eq!(value(&lines, "screen"), "ok 800, 600 800, 600 0, 0");
    assert_eq!(value(&lines, "prompt"), "ok Default");
    assert_eq!(
        value(&lines, "particles"),
        "ok rbxassetid://136564188360271 rbxassetid://114817445425875"
    );
}

/// A fired `RocketPropulsion` flies its part to the target 30 studs away
/// and holds it there against gravity, firing `ReachedTarget` once; it
/// does nothing before `Fire()` and lets go after `Abort()` (Studio:
/// `rocket_60 30.00,0,0`, after a small overshoot).
#[test]
fn rocket_propulsion_reaches_and_holds() {
    let lines = run(
        r#"
local function part(props)
    local p = Instance.new("Part")
    for k, v in props do p[k] = v end
    p.Parent = workspace
    return p
end
local o = Vector3.new(0, 100, 0)
local p = part({ Size = Vector3.new(2, 2, 2), Position = o })
local tgt = part({ Anchored = true, Size = Vector3.new(1, 1, 1), Position = o + Vector3.new(30, 0, 0), CanCollide = false })
local rp = Instance.new("RocketPropulsion")
rp.Target = tgt
rp.Parent = p
local reached = 0
rp.ReachedTarget:Connect(function() reached += 1 end)
local function pos() local d = p.Position - o return string.format("%.2f,%.2f,%.2f", d.X, d.Y, d.Z) end
task.wait(0.5)
print("S|idle|" .. pos())
p.Position = o
p.AssemblyLinearVelocity = Vector3.zero
rp:Fire()
task.wait(3)
print("S|held|" .. pos() .. " " .. reached .. " " .. #p:GetAttributes())
rp:Abort()
task.wait(0.5)
print("S|aborted|" .. pos())
"#,
        4.5,
        false,
    );
    let idle = numbers(value(&lines, "idle"));
    assert!(idle[1] < -1.0, "falls before Fire: {idle:?}");
    let held = numbers(value(&lines, "held"));
    assert!((held[0] - 30.0).abs() < 0.05, "{held:?}");
    assert!(held[1].abs() < 0.05 && held[2].abs() < 0.05, "{held:?}");
    assert_eq!(&held[3..], [1.0, 0.0], "reached once, no attributes");
    let aborted = numbers(value(&lines, "aborted"));
    assert!(aborted[1] < -1.0, "falls after Abort: {aborted:?}");
}

/// A label going from the default `Legacy` face to Arial is measured
/// again: Studio fires `Font`, `FontFace` and `TextBounds`.
#[test]
fn a_font_change_moves_text_bounds() {
    let lines = run_in(
        with_local(
            place(""),
            r#"
local sg = Instance.new("ScreenGui")
sg.Parent = game:GetService("Players").LocalPlayer:WaitForChild("PlayerGui")
local lbl = Instance.new("TextLabel")
lbl.Size = UDim2.fromOffset(200, 50)
lbl.TextSize = 30
lbl.RichText = true
lbl.Text = "<b>Hi</b>"
lbl.Parent = sg
task.wait() task.wait()
local seen = {}
local c = lbl.Changed:Connect(function(n) seen[n] = true end)
lbl.Font = Enum.Font.Arial
task.wait() task.wait()
c:Disconnect()
local t = {} for k in seen do table.insert(t, k) end table.sort(t)
print("S|font|" .. table.concat(t, ","))
"#,
        ),
        1.0,
        true,
    );
    assert_eq!(value(&lines, "font"), "Font,FontFace,TextBounds");
}

/// An anchored part `CFrame`d onto a part asleep on the floor: Studio
/// fires no `Touched` on either and leaves the sleeper where it is
/// (`touch_cframe_into_resting 0 1 1.00 -20.00`, its one touch the
/// floor's, from before the move). Taken off again, Studio fires
/// `TouchEnded` on both.
#[test]
fn cframing_onto_a_sleeper_neither_touches_nor_moves_it() {
    let lines = run(
        r#"
local function part(props)
    local p = Instance.new("Part")
    p.TopSurface = Enum.SurfaceType.Smooth
    p.BottomSurface = Enum.SurfaceType.Smooth
    for k, v in props do p[k] = v end
    p.Parent = workspace
    return p
end
local o = Vector3.new(0, 0, 0)
part({ Anchored = true, Size = Vector3.new(60, 2, 60), CFrame = CFrame.new(o - Vector3.new(0, 1, 0)) })
local function counts(p)
    local c = { t = 0, e = 0 }
    p.Touched:Connect(function() c.t += 1 end)
    p.TouchEnded:Connect(function() c.e += 1 end)
    return c
end
task.wait(0.5)
local rest = part({ Size = Vector3.new(2, 2, 2), Position = o + Vector3.new(-20, 1, 0) })
local rc = counts(rest)
task.wait(2)
local mover = part({ Anchored = true, Size = Vector3.new(2, 2, 2), Position = o + Vector3.new(-20, 10, 0) })
local mc = counts(mover)
task.wait(0.3)
local before = rc.t
mover.CFrame = rest.CFrame
task.wait(0.5)
print(string.format("S|resting|%d %d %.2f %.2f", mc.t, rc.t - before, rest.Position.Y - o.Y, rest.Position.X - o.X))
local ended = rc.e
mover.CFrame = rest.CFrame + Vector3.new(0, 20, 0)
task.wait(0.3)
print(string.format("S|out|%d %d", mc.e, rc.e - ended))
"#,
        4.5,
        false,
    );
    assert_eq!(value(&lines, "resting"), "0 0 1.00 -20.00");
    // Moved off again, both end the touch they never began
    // (`touch_anchored_cframe_out 1 1`).
    assert_eq!(value(&lines, "out"), "1 1");
}
