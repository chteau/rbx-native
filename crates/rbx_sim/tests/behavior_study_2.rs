//! Differences from Roblox found by the second side-by-side behaviour
//! study: the same Luau ran in Studio and here, and each test asserts the
//! values Studio printed.

mod study2;

use study2::*;

/// Rapier's 400 stud/s and 188 rad/s caps are gone: Roblox keeps 1000
/// stud/s and 1000 rad/s (993 after damping), and a free fall keeps
/// accelerating past 2 s.
#[test]
fn fast_parts_keep_their_speed() {
    let lines = run(
        r#"
local RS = game:GetService("RunService")
local function part(y)
    local p = Instance.new("Part") p.Position = Vector3.new(0, y, 0) p.CanCollide = false p.Parent = workspace
    return p
end
local fast, spin, fall = part(1500), part(3000), part(5000)
local hold = Instance.new("BodyForce") hold.Force = Vector3.new(0, fast.AssemblyMass * workspace.Gravity, 0) hold.Parent = fast
RS.Heartbeat:Wait()
fast.AssemblyLinearVelocity = Vector3.new(1000, 0, 0)
spin.AssemblyAngularVelocity = Vector3.new(0, 1000, 0)
local t0 = os.clock()
task.wait(0.1)
print("S|fast|" .. fast.AssemblyLinearVelocity.X .. " " .. spin.AssemblyAngularVelocity.Magnitude)
task.wait(3.9)
print("S|fall|" .. fall.AssemblyLinearVelocity.Y)
"#,
        4.3,
        false,
    );
    let fast = numbers(value(&lines, "fast"));
    assert!(fast[0] >= 990.0, "linear {fast:?}");
    assert!(fast[1] >= 990.0, "angular {fast:?}");
    let fall = numbers(value(&lines, "fall"))[0];
    assert!((-800.0..=-770.0).contains(&fall), "4 s fall {fall}");
}

/// `Lighting:SetMinutesAfterMidnight(600)` fires `ClockTime` and
/// `TimeOfDay`, reads ClockTime 10, and the Get returns 600.
#[test]
fn lighting_minutes_after_midnight() {
    let lines = run(
        r#"
local L = game:GetService("Lighting")
local fired = {}
L.Changed:Connect(function(n) table.insert(fired, n) end)
L:SetMinutesAfterMidnight(600)
task.wait()
table.sort(fired)
print("S|minutes|" .. L.ClockTime .. " " .. L.TimeOfDay .. " " .. L:GetMinutesAfterMidnight() .. " " .. table.concat(fired, ","))
L:SetMinutesAfterMidnight(L:GetMinutesAfterMidnight() + 1441)
print("S|wrapped|" .. L:GetMinutesAfterMidnight())
"#,
        0.5,
        false,
    );
    assert_eq!(
        value(&lines, "minutes"),
        "10 10:00:00 600 ClockTime,TimeOfDay"
    );
    assert_eq!(value(&lines, "wrapped"), "601");
}

/// Falling below FallenPartsDestroyHeight: the server's `Died` runs with
/// Health 0 and the humanoid reads Dead; losing the Head does the same.
#[test]
fn falling_off_the_map_kills_on_the_server() {
    let lines = run(
        r#"
local Players = game:GetService("Players")
local plr = Players:GetPlayers()[1] or Players.PlayerAdded:Wait()
local char = plr.Character or plr.CharacterAdded:Wait()
local hum = char:WaitForChild("Humanoid")
local root = char:WaitForChild("HumanoidRootPart")
task.wait(2)
local died = {}
hum.Died:Connect(function() table.insert(died, string.format("%.2f", hum.Health)) end)
root.CFrame = CFrame.new(root.Position.X, workspace.FallenPartsDestroyHeight + 20, root.Position.Z)
task.wait(2.5)
print("S|fpdh|" .. table.concat(died, ",") .. " " .. string.format("%.2f", hum.Health) .. " " .. hum:GetState().Name)
"#,
        5.0,
        true,
    );
    assert_eq!(value(&lines, "fpdh"), "0.00 0.00 Dead");
}

#[test]
fn losing_the_head_dies_with_health_zero() {
    let lines = run(
        r#"
local Players = game:GetService("Players")
local plr = Players:GetPlayers()[1] or Players.PlayerAdded:Wait()
local char = plr.Character or plr.CharacterAdded:Wait()
local hum = char:WaitForChild("Humanoid")
task.wait(2)
local died = {}
hum.Died:Connect(function() table.insert(died, string.format("%.2f", hum.Health) .. "/" .. hum:GetState().Name) end)
char.Head:Destroy()
task.wait(1)
print("S|head|" .. table.concat(died, ",") .. " " .. string.format("%.2f", hum.Health) .. " " .. hum:GetState().Name)
"#,
        3.5,
        true,
    );
    assert_eq!(value(&lines, "head"), "0.00/Dead 0.00 Dead");
}

/// `Humanoid.Sit = false` and destroying the `SeatWeld` both unseat:
/// SeatPart and Occupant nil, Sit false, state Running.
#[test]
fn sit_false_and_seat_weld_destroy_unseat() {
    let lines = run(
        r#"
local Players = game:GetService("Players")
local plr = Players:GetPlayers()[1] or Players.PlayerAdded:Wait()
local char = plr.Character or plr.CharacterAdded:Wait()
local hum = char:WaitForChild("Humanoid")
local root = char:WaitForChild("HumanoidRootPart")
task.wait(2)
local function seat()
    local s = Instance.new("Seat") s.Anchored = true s.Position = root.Position + Vector3.new(8, -2, 0) s.Parent = workspace
    s:Sit(hum)
    task.wait(1)
    return s
end
local function report(key, s)
    print("S|" .. key .. "|" .. tostring(hum.SeatPart) .. " " .. tostring(hum.Sit) .. " " .. hum:GetState().Name .. " " .. tostring(s.Occupant))
end
local a = seat()
report("seated", a)
hum.Sit = false
task.wait(0.5)
report("unsit", a)
a:Destroy()
task.wait(1)
local b = seat()
b.SeatWeld:Destroy()
task.wait(1)
report("weld_destroyed", b)
"#,
        7.5,
        true,
    );
    assert_eq!(value(&lines, "seated"), "Seat true Seated Humanoid");
    assert_eq!(value(&lines, "unsit"), "nil false Running nil");
    assert_eq!(value(&lines, "weld_destroyed"), "nil false Running nil");
}

/// Legacy BodyPosition reaches its target under gravity, and rises at
/// Roblox's rate: Studio's samples at the same physics time, within 0.1.
#[test]
fn body_position_rises_like_roblox() {
    let lines = physics(
        r#"
local o = Vector3.new(2100, 100, 0)
local p = part({ Size = Vector3.new(2, 2, 2), Position = o })
local bp = Instance.new("BodyPosition") bp.Position = o + Vector3.new(0, 10, 0) bp.Parent = p
local q = part({ Size = Vector3.new(2, 2, 2), Position = o + Vector3.new(10, 0, 0) })
local bp2 = Instance.new("BodyPosition") bp2.Position = o + Vector3.new(10, 10, 0) bp2.MaxForce = Vector3.new(math.huge, math.huge, math.huge) bp2.P = 3000 bp2.D = 500 bp2.Parent = q
local s = part({ Size = Vector3.new(2, 2, 2), Position = o + Vector3.new(20, 0, 0) })
local hold = Instance.new("BodyForce") hold.Force = Vector3.new(0, s.AssemblyMass * workspace.Gravity, 0) hold.Parent = s
local bp3 = Instance.new("BodyPosition") bp3.Position = o + Vector3.new(30, 0, 0) bp3.MaxForce = Vector3.new(4000, 0, 0) bp3.Parent = s
timeline({ 0.28, 0.52, 1.05, 3.05 }, function(m)
    S("bp_" .. m, p.Position.Y - o.Y, q.Position.Y - o.Y, s.Position.X - o.X - 20)
end)
"#,
        4.0,
    );
    let roblox = [
        ("bp_0.28", [4.74, 7.20, 4.81]),
        ("bp_0.52", [7.01, 9.01, 7.05]),
        ("bp_1.05", [9.18, 9.91, 9.19]),
        ("bp_3.05", [9.99, 10.0, 9.99]),
    ];
    for (key, want) in roblox {
        near(&numbers(value(&lines, key)), &want, 0.1, key);
    }
}

/// Legacy BodyGyro turns a part resting on a floor as it does in the air
/// (Roblox: 60, 79.6 and 89.2 degrees at 0.28, 0.52 and 1.05 s), and rights
/// a tilted part at Roblox's rate.
#[test]
fn body_gyro_turns_on_a_floor() {
    let lines = physics(
        r#"
local o = Vector3.new(2200, 0, 0)
floor(o)
local q = part({ Size = Vector3.new(2, 2, 4), Position = o + Vector3.new(10, 1, 0) })
local g = Instance.new("BodyGyro") g.CFrame = CFrame.Angles(0, math.rad(90), 0) g.MaxTorque = Vector3.new(math.huge, math.huge, math.huge) g.Parent = q
local tilt = part({ Size = Vector3.new(2, 6, 2), CFrame = CFrame.new(o + Vector3.new(20, 8, 0)) * CFrame.Angles(0, 0, math.rad(40)) })
local g3 = Instance.new("BodyGyro") g3.CFrame = CFrame.new() g3.Parent = tilt
local function yaw(c) local l = c.LookVector return math.deg(math.atan2(-l.X, -l.Z)) end
local function tiltdeg(c) return math.deg(math.acos(math.clamp(c.UpVector.Y, -1, 1))) end
timeline({ 0.28, 0.52, 1.05 }, function(m) S("bg_" .. m, yaw(q.CFrame), tiltdeg(tilt.CFrame)) end)
"#,
        2.0,
    );
    let roblox = [
        ("bg_0.28", [60.01, 11.07]),
        ("bg_0.52", [79.64, 3.75]),
        ("bg_1.05", [89.17, 0.34]),
    ];
    for (key, want) in roblox {
        near(&numbers(value(&lines, key)), &want, 2.0, key);
    }
    assert!(numbers(value(&lines, "bg_1.05"))[0] >= 89.0);
}

/// A BodyForce or VectorForce of the part's weight holds it exactly where
/// it was put (Roblox: 0.000 from the first frame).
#[test]
fn gravity_cancelled_parts_hold_still() {
    let lines = physics(
        r#"
local o = Vector3.new(2300, 100, 0)
local p = part({ Size = Vector3.new(2, 2, 2), Position = o })
local f = Instance.new("BodyForce") f.Force = Vector3.new(0, p.AssemblyMass * workspace.Gravity, 0) f.Parent = p
local q = part({ Size = Vector3.new(2, 2, 2), Position = o + Vector3.new(10, 0, 0) })
local vf = Instance.new("VectorForce") vf.Attachment0 = Instance.new("Attachment", q) vf.RelativeTo = Enum.ActuatorRelativeTo.World vf.Force = Vector3.new(0, q.AssemblyMass * workspace.Gravity, 0) vf.Parent = q
local r = part({ Size = Vector3.new(2, 2, 2), Position = o + Vector3.new(20, 0, 0) })
local side = Instance.new("BodyForce") side.Force = Vector3.new(r.AssemblyMass * 10, r.AssemblyMass * workspace.Gravity, 0) side.Parent = r
timeline({ 0.5, 1, 2 }, function(m) S("anti_" .. m, p.Position.Y - o.Y, q.Position.Y - o.Y, r.Position.Y - o.Y) end)
"#,
        3.0,
    );
    for key in ["anti_0.5", "anti_1", "anti_2"] {
        near(&numbers(value(&lines, key)), &[0.0, 0.0, 0.0], 0.005, key);
    }
}

/// A CylindricalConstraint motor spins its wheel on the axle and a
/// PlaneConstraint keeps its part in the plane (Roblox: 5 rad/s, wheel
/// where it was; the box slides at height 0).
#[test]
fn cylindrical_and_plane_constraints_hold() {
    let lines = run(
        r#"
local o = Vector3.new(2500, 100, 0)
local function part(props) local p = Instance.new("Part") for k, v in props do p[k] = v end p.Parent = workspace return p end
local base = part({ Anchored = true, Size = Vector3.new(2, 2, 2), Position = o })
local wheel = part({ Size = Vector3.new(1, 4, 4), Shape = Enum.PartType.Cylinder, Position = o + Vector3.new(3, 0, 0) })
local a0 = Instance.new("Attachment", base) a0.Position = Vector3.new(3, 0, 0)
local a1 = Instance.new("Attachment", wheel)
local c = Instance.new("CylindricalConstraint")
c.Attachment0 = a0 c.Attachment1 = a1
c.AngularActuatorType = Enum.ActuatorType.Motor c.AngularVelocity = 5 c.MotorMaxTorque = 1e9
c.Parent = base
local slider = part({ Size = Vector3.new(2, 2, 2), Position = o + Vector3.new(0, 0, 10) })
local pb = part({ Anchored = true, Size = Vector3.new(1, 1, 1), Position = o + Vector3.new(0, 0, 10), CanCollide = false })
local b0 = Instance.new("Attachment", pb) b0.Axis = Vector3.new(0, 1, 0)
local b1 = Instance.new("Attachment", slider) b1.Axis = Vector3.new(0, 1, 0)
local pc = Instance.new("PlaneConstraint") pc.Attachment0 = b0 pc.Attachment1 = b1 pc.Parent = pb
slider.AssemblyLinearVelocity = Vector3.new(5, 5, 0)
task.wait(1)
local w, at, s = wheel.AssemblyAngularVelocity, wheel.Position - o, slider.Position - o
print(string.format("S|cyl|%.2f %.2f %.2f %.2f %.2f", w.X, at.X, at.Y, s.X, s.Y))
local a = c.CurrentAngle
task.wait(0.1)
print("S|cyl_angle|" .. tostring(c.CurrentAngle ~= a))
"#,
        1.5,
        false,
    );
    near(
        &numbers(value(&lines, "cyl")),
        &[5.0, 3.0, 0.0],
        0.05,
        "wheel spin and place",
    );
    let slid = numbers(value(&lines, "cyl"));
    assert!(slid[3] > 3.0 && slid[4].abs() < 0.05, "plane box {slid:?}");
    assert_eq!(value(&lines, "cyl_angle"), "true");
}

/// Massless parts (two welded on a floor, MA a 4x1x2 Plastic block, MB a
/// 2x2x2 Metal one): a non-root massless part weighs 0, and when both are
/// massless only the root (MA, the older of two equal blocks) counts.
#[test]
fn massless_bookkeeping_matches_roblox() {
    let lines = run(
        r#"
local o = Vector3.new(2700, 0, 0)
local function part(props) local p = Instance.new("Part") for k, v in props do p[k] = v end p.Parent = workspace return p end
part({ Anchored = true, Size = Vector3.new(60, 2, 60), Position = o - Vector3.new(0, 1, 0) })
local function pair(dx, aProps, bProps)
    local a = part({ Size = Vector3.new(4, 1, 2), Position = o + Vector3.new(dx, 0.5, 0), Name = "MA" })
    local b = part({ Size = Vector3.new(2, 2, 2), Position = o + Vector3.new(dx + 3, 1, 0), Name = "MB", Material = Enum.Material.Metal })
    for k, v in aProps do a[k] = v end
    for k, v in bProps do b[k] = v end
    local w = Instance.new("WeldConstraint") w.Part0 = a w.Part1 = b w.Parent = a
    return a, b
end
cases = { { pair(0, {}, {}) }, { pair(10, {}, { Massless = true }) }, { pair(20, { Massless = true }, {}) }, { pair(30, { Massless = true }, { Massless = true }) } }
task.wait(1)
for i, ab in cases do
    local a, b = ab[1], ab[2]
    local com = a.CFrame:PointToObjectSpace(a.AssemblyCenterOfMass)
    print(string.format("S|mass_%d|%.2f %.2f %.2f %.2f %.2f %.2f,%.2f %s", i, a.Mass, b.Mass, a:GetMass(), b:GetMass(), a.AssemblyMass, com.X, com.Y, a.AssemblyRootPart.Name))
end
"#,
        1.5,
        false,
    );
    assert_eq!(
        value(&lines, "mass_1"),
        "5.60 62.80 5.60 62.80 68.40 2.75,0.46 MA"
    );
    assert_eq!(
        value(&lines, "mass_2"),
        "5.60 0.00 5.60 0.00 5.60 0.00,0.00 MA"
    );
    assert_eq!(
        value(&lines, "mass_3"),
        "0.00 62.80 0.00 62.80 62.80 3.00,0.50 MB"
    );
    assert_eq!(
        value(&lines, "mass_4"),
        "5.60 0.00 5.60 0.00 5.60 0.00,0.00 MA"
    );
}

/// A `Touched` connection gives the part a `TouchInterest`: a part that
/// doesn't collide then reports, and is reported by, what overlaps it.
/// A ray hits a CanQuery = false part that still collides.
#[test]
fn touch_interest_and_can_query() {
    let lines = run(
        r#"
local o = Vector3.new(0, 200, 0)
local function part(props) local p = Instance.new("Part") p.Anchored = true p.Size = Vector3.new(4, 4, 4) for k, v in props do p[k] = v end p.Parent = workspace return p end
local g1 = part({ CanCollide = false, Position = o, Name = "G1" })
part({ CanCollide = false, Position = o + Vector3.new(1, 0, 0), Name = "G2" })
local g3 = part({ Position = o + Vector3.new(-1, 0, 0), Name = "G3" })
local g4 = part({ Position = o + Vector3.new(1, 3, 0), Name = "G4" })
task.wait(0.1)
local function names(list) local t = {} for _, x in list do table.insert(t, x.Name) end table.sort(t) return table.concat(t, ",") end
print("S|before|" .. names(g1:GetTouchingParts()) .. " " .. names(g3:GetTouchingParts()) .. " " .. names(g4:GetTouchingParts()))
g1.Touched:Connect(function() end)
task.wait(0.1)
print("S|after|" .. names(g1:GetTouchingParts()) .. " " .. names(g3:GetTouchingParts()) .. " " .. names(g4:GetTouchingParts()) .. " " .. tostring(g1:FindFirstChild("TouchInterest") ~= nil))
local q = Vector3.new(300, 50, 0)
part({ Position = q, CanQuery = false, Name = "NoQuery" })
part({ Position = q + Vector3.new(0, 0, 10), CanCollide = false, CanQuery = false, Name = "Neither" })
local function ray(z) local r = workspace:Raycast(q + Vector3.new(0, 20, z), Vector3.new(0, -40, 0)) return r and r.Instance.Name or "nil" end
print("S|canquery|" .. ray(0) .. " " .. ray(10))
"#,
        1.0,
        false,
    );
    assert_eq!(value(&lines, "before"), " G4 G3");
    assert_eq!(value(&lines, "after"), "G2,G3,G4 G1,G4 G1,G3 true");
    assert_eq!(value(&lines, "canquery"), "NoQuery nil");
}
