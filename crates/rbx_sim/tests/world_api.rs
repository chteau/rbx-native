//! The 3D world's script API in a running server: Workspace, WorldRoot,
//! BasePart, Model, constraints, terrain, Camera queries, Path2D.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Simulation};

fn place(source: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let sss = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "ServerScriptService")
        })
        .expect("ServerScriptService");
    let script = dom.new_instance("Script", "Test", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    dom
}

/// Runs `place` in a server for `seconds` and returns what it printed.
fn run(place: WeakDom, seconds: f64) -> Vec<String> {
    let mut sim = Simulation::new(place).expect("the place runs");
    sim.start();
    let mut lines = sim.take_output().lines().to_vec();
    for _ in 0..(seconds * rbx_sim::FRAME_HZ) as usize {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    lines
}

fn expect(source: &str, seconds: f64, wanted: &[&str]) {
    expect_in(place(source), seconds, wanted);
}

fn expect_in(place: WeakDom, seconds: f64, wanted: &[&str]) {
    let lines = run(place, seconds);
    for line in wanted {
        assert!(
            lines.iter().any(|l| l == line),
            "missing {line:?} in {lines:#?}"
        );
    }
}

#[test]
fn workspace_counters_and_clock() {
    expect(
        r#"
        local t = workspace:GetServerTimeNow()
        print("time", math.abs(t - os.time()) < 5)
        print("fps", workspace:GetRealPhysicsFPS())
        print("throttle", workspace:GetPhysicsThrottling(), workspace:PGSIsEnabled())
        print("signal", typeof(workspace.PersistentLoaded))
        local p = Instance.new("Part")
        p.Position = Vector3.new(0, 50, 0)
        p.Parent = workspace
        task.wait(0.1)
        print("awake", workspace:GetNumAwakeParts())
        "#,
        0.3,
        &[
            "time true",
            "fps 60",
            "throttle 100 true",
            "signal RBXScriptSignal",
            "awake 1",
        ],
    );
}

#[test]
fn collision_groups_on_workspace_rename_and_collide() {
    expect(
        r#"
        workspace:RegisterCollisionGroup("A")
        workspace:CollisionGroupSetCollidable("A", "Default", false)
        workspace:RenameCollisionGroup("A", "B")
        print("renamed", workspace:IsCollisionGroupRegistered("A"), workspace:IsCollisionGroupRegistered("B"))
        print("apart", workspace:CollisionGroupsAreCollidable("B", "Default"))
        print("default", pcall(workspace.RenameCollisionGroup, workspace, "Default", "X"))
        local floor = Instance.new("Part")
        floor.Anchored = true
        floor.Size = Vector3.new(20, 1, 20)
        floor.Parent = workspace
        local ghost = Instance.new("Part")
        ghost.Size = Vector3.one
        ghost.Position = Vector3.new(0, 3, 0)
        ghost.CollisionGroup = "B"
        ghost.Parent = workspace
        task.wait(1)
        print("fell", ghost.Position.Y < -1)
        "#,
        1.3,
        &[
            "renamed false true",
            "apart false",
            "default false Can not use/change the Default collision group.",
            "fell true",
        ],
    );
}

#[test]
fn bulk_move_and_touching_others() {
    expect(
        r#"
        local function part(pos, size)
            local p = Instance.new("Part")
            p.Anchored = true
            p.Size = size or Vector3.one
            p.Position = pos
            p.Parent = workspace
            return p
        end
        local a, b = part(Vector3.zero), part(Vector3.zero)
        workspace:BulkMoveTo({ a, b }, { CFrame.new(0, 5, 0), CFrame.new(3, 5, 0) })
        print("moved", a.Position, b.Position)
        print("mismatch", pcall(workspace.BulkMoveTo, workspace, { a, b }, { CFrame.new() }))
        part(Vector3.new(0, 80, 0), Vector3.new(10, 1, 10))
        local flush = part(Vector3.new(0, 81, 0))
        local sunk = part(Vector3.new(3, 80.9, 0))
        print("touch", workspace:ArePartsTouchingOthers({ flush }), workspace:ArePartsTouchingOthers({ sunk }), workspace:ArePartsTouchingOthers({ sunk }, 0.2))
        "#,
        0.1,
        &["moved 0, 5, 0 3, 5, 0", "touch false true false"],
    );
}

#[test]
fn part_mass_helpers() {
    expect(
        r#"
        local p = Instance.new("Part")
        p.Size = Vector3.new(2, 4, 6)
        p.Position = Vector3.new(0, 100, 0)
        p.Parent = workspace
        local m = p:GetMass()
        local a = p:TorqueToAngularAcceleration(Vector3.new(1, 0, 0))
        print("inertia", math.abs(1 / a.X - m * (16 + 36) / 12) < 1e-3)
        local t = p:AngularAccelerationToTorque(a)
        print("roundtrip", math.abs(t.X - 1) < 1e-4, math.abs(t.Y) < 1e-6)
        p.AssemblyLinearVelocity = Vector3.new(1, 0, 0)
        p.AssemblyAngularVelocity = Vector3.new(0, 2, 0)
        local v = p:GetVelocityAtPosition(p.Position + Vector3.new(0, 0, 3))
        print("velocity", math.abs(v.X - 7) < 0.2, math.abs(v.Z) < 0.2)
        print("com", p.AssemblyCenterOfMass == p.Position, p.CenterOfMass == Vector3.zero)
        local floor = Instance.new("Part")
        floor.Anchored = true
        floor.Parent = workspace
        local w = Instance.new("WeldConstraint")
        local q = Instance.new("Part")
        q.Parent = workspace
        w.Part0, w.Part1 = floor, q
        w.Parent = floor
        print("grounded", q:IsGrounded(), p:IsGrounded())
        "#,
        0.1,
        &[
            "inertia true",
            "roundtrip true true",
            "velocity true true",
            "com true true",
            "grounded true false",
        ],
    );
}

#[test]
fn model_scale_and_translate() {
    expect(
        r#"
        local model = Instance.new("Model")
        local a = Instance.new("Part")
        a.Anchored = true
        a.Size = Vector3.new(2, 2, 2)
        a.Position = Vector3.new(0, 10, 0)
        a.Parent = model
        local b = a:Clone()
        b.Position = Vector3.new(4, 10, 0)
        b.Parent = model
        local att = Instance.new("Attachment")
        att.Position = Vector3.new(0, 1, 0)
        att.Parent = b
        model.PrimaryPart = a
        model.Parent = workspace
        print("scale", model:GetScale())
        model:ScaleTo(2)
        print("scaled", model:GetScale(), a.Size, b.Position, att.Position)
        print("zero", (pcall(model.ScaleTo, model, 0)))
        model:TranslateBy(Vector3.new(1, 0, 0))
        print("translated", a.Position)
        "#,
        0.1,
        &[
            "scale 1",
            "scaled 2 4, 4, 4 8, 10, 0 0, 2, 0",
            "zero false",
            "translated 1, 10, 0",
        ],
    );
}

#[test]
fn attachment_constraints() {
    expect(
        r#"
        local p = Instance.new("Part")
        p.Parent = workspace
        local a0, a1 = Instance.new("Attachment"), Instance.new("Attachment")
        a0.Parent, a1.Parent = p, p
        local rope = Instance.new("RopeConstraint")
        rope.Attachment0, rope.Attachment1 = a0, a1
        rope.Parent = p
        local hinge = Instance.new("HingeConstraint")
        hinge.Attachment1 = a1
        hinge.Parent = workspace
        print("a0", #a0:GetConstraints(), "a1", #a1:GetConstraints())
        "#,
        0.0,
        &["a0 1 a1 2"],
    );
}

#[test]
fn terrain_channels_regions_and_counts() {
    expect(
        r#"
        local t = workspace.Terrain
        print("empty", t:CountCells())
        local region = Region3.new(Vector3.new(0, 0, 0), Vector3.new(8, 4, 4))
        t:FillBlock(CFrame.new(2, 2, 2), Vector3.new(4, 4, 4), Enum.Material.Rock)
        local ch = t:ReadVoxelChannels(region, 4, { "SolidMaterial", "LiquidOccupancy" })
        print("read", ch.SolidMaterial[1][1][1], ch.SolidMaterial[2][1][1], ch.LiquidOccupancy[1][1][1], ch.SolidOccupancy)
        t:WriteVoxelChannels(region, 4, { SolidMaterial = { { { Enum.Material.Air } }, { { Enum.Material.Air } } }, LiquidOccupancy = { { { 0 } }, { { 1 } } } })
        local m = t:ReadVoxels(region, 4)
        print("written", m[1][1][1], m[2][1][1])
        t:FillBlock(CFrame.new(2, 2, 2), Vector3.new(4, 4, 4), Enum.Material.Grass)
        local copy = t:CopyRegion(Region3int16.new(Vector3int16.new(0, 0, 0), Vector3int16.new(1, 0, 0)))
        t:PasteRegion(copy, Vector3int16.new(0, 2, 0), true)
        local pasted = t:ReadVoxels(Region3.new(Vector3.new(0, 8, 0), Vector3.new(8, 12, 4)), 4)
        print("pasted", copy.SizeInCells, pasted[1][1][1], pasted[2][1][1], t:CountCells())
        print("extents", typeof(t.MaxExtents))
        "#,
        0.0,
        &[
            "empty 0",
            "read Enum.Material.Rock Enum.Material.Air 0 nil",
            "written Enum.Material.Air Enum.Material.Water",
            "pasted 2, 1, 1 Enum.Material.Grass Enum.Material.Water 4",
            "extents Region3int16",
        ],
    );
}

#[test]
fn path2d_points_and_curve() {
    expect(
        r#"
        local gui = Instance.new("ScreenGui")
        local frame = Instance.new("Frame")
        frame.Size = UDim2.fromOffset(200, 100)
        frame.Parent = gui
        gui.Parent = workspace
        local path = Instance.new("Path2D")
        path.Parent = frame
        local P = Path2DControlPoint.new
        local fired = 0
        path.ControlPointChanged:Connect(function() fired += 1 end)
        path:SetControlPoints({ P(UDim2.fromOffset(0, 0)), P(UDim2.fromOffset(100, 0)) })
        print("count", #path:GetControlPoints(), path:GetControlPoint(2).Position)
        print("mid", path:GetPositionOnCurve(0.5), path:GetLength())
        local tangent = path:GetTangentOnCurve(0.5)
        print("tangent", tangent.X, tangent.Y)
        path:InsertControlPoint(1, P(UDim2.fromOffset(-100, 0)))
        path:RemoveControlPoint(3)
        print("edited", #path:GetControlPoints(), path:GetControlPoint(1).Position)
        task.wait()
        print("fired", fired)
        "#,
        0.1,
        &[
            "count 2 {0, 100}, {0, 0}",
            "mid {0.25, 0}, {0, 0} 100",
            "tangent 100 0",
            "edited 2 {0, -100}, {0, 0}",
            "fired 3",
        ],
    );
}

#[test]
fn camera_queries() {
    expect(
        r#"
        local camera = Instance.new("Camera")
        camera.Parent = workspace
        local function wall(z, name)
            local p = Instance.new("Part")
            p.Anchored = true
            p.Name = name
            p.Size = Vector3.new(10, 10, 1)
            p.Position = Vector3.new(0, 0, z)
            p.Parent = workspace
            return p
        end
        local w1, w2 = wall(-10, "W1"), wall(-20, "W2")
        camera.CFrame = CFrame.new()
        local found = camera:GetPartsObscuringTarget({ Vector3.new(0, 0, -30) }, {})
        print("obscuring", #found, found[1].Name, found[2].Name)
        print("ignored", #camera:GetPartsObscuringTarget({ Vector3.new(0, 0, -30) }, { w1 }))
        camera:ZoomToExtents(CFrame.new(0, 0, -30), Vector3.new(4, 4, 4))
        print("focus", camera.Focus.Position)
        "#,
        0.0,
        &["obscuring 2 W1 W2", "ignored 1", "focus 0, 0, -30"],
    );
}

#[test]
fn part_resize_and_extents() {
    expect(
        r#"
        local p = Instance.new("Part")
        p.Anchored = true
        p.Size = Vector3.new(2, 2, 2)
        p.Position = Vector3.new(0, 60, 0)
        p.Parent = workspace
        print("resize", p:Resize(Enum.NormalId.Top, 3), p.Size, p.Position)
        print("extents", p.ExtentsSize, p.ExtentsCFrame.Position, p.ResizeIncrement)
        "#,
        0.0,
        &[
            "resize true 2, 5, 2 0, 61.5, 0",
            "extents 2, 5, 2 0, 61.5, 0 1",
        ],
    );
}

#[test]
fn explosion_hits_breaks_and_goes() {
    expect(
        r#"
        local function part(x, name)
            local p = Instance.new("Part")
            p.Name = name
            p.Size = Vector3.one
            p.Position = Vector3.new(x, 200, 0)
            p.Anchored = true
            p.Parent = workspace
            return p
        end
        local a, b = part(2, "A"), part(3, "B")
        part(30, "Far")
        local weld = Instance.new("WeldConstraint")
        weld.Part0, weld.Part1 = a, b
        weld.Parent = a
        a.Anchored, b.Anchored = false, false
        local e = Instance.new("Explosion")
        e.Position = Vector3.new(0, 200, 0)
        e.BlastRadius = 10
        local hits = {}
        e.Hit:Connect(function(p, d) table.insert(hits, p.Name .. "@" .. d) end)
        e.Parent = workspace
        task.wait()
        table.sort(hits)
        print("hits", table.concat(hits, " "), weld.Parent == nil, a.AssemblyLinearVelocity.X > 50)
        task.wait(2.5)
        print("gone", e.Parent == nil)
        "#,
        3.0,
        &["hits A@2 B@3 true true", "gone true"],
    );
}

/// An R15-shaped rig whose Motor6Ds are swapped for AnimationConstraint
/// muscles over limited BallSocketConstraints, its limbs overlapping at
/// every joint as an R15's do, stands on a floor (well above the place's own
/// Baseplate, whose top is over this one's): nothing launches (it went 190
/// studs up when the jointed parts collided).
#[test]
fn an_active_ragdoll_rig_stands() {
    expect(
        r#"
        local function part(name, size, y, x)
            local p = Instance.new("Part")
            p.Name, p.Size, p.Position = name, size, Vector3.new(x or 0, 300 + y, 0)
            p.Anchored = name == "Base"
            p.Parent = workspace
            return p
        end
        part("Base", Vector3.new(50, 1, 50), 0)
        local upper = part("UpperTorso", Vector3.new(2, 1.6, 1), 4.2)
        local parts = { upper }
        local function joint(parent, child, at)
            at += Vector3.new(0, 300, 0)
            local a0 = Instance.new("Attachment")
            a0.Position = parent.CFrame:PointToObjectSpace(at)
            a0.Parent = parent
            local a1 = Instance.new("Attachment")
            a1.Position = child.CFrame:PointToObjectSpace(at)
            a1.Parent = child
            local socket = Instance.new("BallSocketConstraint")
            socket.LimitsEnabled, socket.TwistLimitsEnabled = true, true
            socket.Attachment0, socket.Attachment1, socket.Parent = a0, a1, child
            local muscle = Instance.new("AnimationConstraint")
            muscle.Attachment0, muscle.Attachment1, muscle.Parent = a0, a1, child
            table.insert(parts, child)
        end
        joint(upper, part("LowerTorso", Vector3.new(2, 0.8, 1), 3.2), Vector3.new(0, 3.4, 0))
        joint(upper, part("Head", Vector3.new(1.2, 1.2, 1.2), 5.5), Vector3.new(0, 5, 0))
        for _, side in { -1, 1 } do
            local x = 1.4 * side
            local arm = part("UpperArm", Vector3.new(1, 1.2, 1), 4.4, x)
            joint(upper, arm, Vector3.new(x, 4.8, 0))
            local fore = part("LowerArm", Vector3.new(1, 1.2, 1), 3.3, x)
            joint(arm, fore, Vector3.new(x, 3.8, 0))
            joint(fore, part("Hand", Vector3.new(1, 0.4, 1), 2.6, x), Vector3.new(x, 2.7, 0))
            local lower = parts[2]
            local thigh = part("UpperLeg", Vector3.new(1, 1.2, 1), 2.4, 0.5 * side)
            joint(lower, thigh, Vector3.new(0.5 * side, 2.9, 0))
            local shin = part("LowerLeg", Vector3.new(1, 1.2, 1), 1.3, 0.5 * side)
            joint(thigh, shin, Vector3.new(0.5 * side, 1.8, 0))
            joint(shin, part("Foot", Vector3.new(1, 0.4, 1), 0.75, 0.5 * side), Vector3.new(0.5 * side, 0.85, 0))
        end
        local highest, fastest = 0, 0
        for _ = 1, 120 do
            task.wait()
            for _, p in parts do
                highest = math.max(highest, p.Position.Y)
                fastest = math.max(fastest, p.AssemblyLinearVelocity.Magnitude)
            end
        end
        print("launched", highest > 307, fastest > 30)
        "#,
        3.0,
        &["launched false false"],
    );
}

#[test]
fn linear_velocity_holds_a_line_a_plane_or_a_vector_within_its_limits() {
    // Unit blocks (mass 0.7) falling free, each with one LinearVelocity,
    // read after 0.5 s. Only the directions the mode names are held; the
    // rest fall or coast as they would. A capped axis speeds up at its cap
    // over the mass (10 and 20 stud/s²). Relative to an attachment turned
    // a quarter about Y, the plane is its Axis (world Z) and SecondaryAxis
    // (Y, held at 0).
    expect(
        r#"
        local function block(x, props, attachment)
            local p = Instance.new("Part")
            p.Size = Vector3.one
            p.Position = Vector3.new(x, 400, 0)
            p.Parent = workspace
            local a = Instance.new("Attachment")
            a.CFrame = attachment or CFrame.new()
            a.Parent = p
            local c = Instance.new("LinearVelocity")
            c.Attachment0 = a
            for k, v in props do c[k] = v end
            c.Parent = p
            return p
        end
        local line = block(0, { VelocityConstraintMode = Enum.VelocityConstraintMode.Line,
            LineDirection = Vector3.new(2, 0, 0), LineVelocity = 5, ForceLimitsEnabled = false })
        local plane = block(10, { VelocityConstraintMode = Enum.VelocityConstraintMode.Plane,
            PrimaryTangentAxis = Vector3.xAxis, SecondaryTangentAxis = Vector3.zAxis,
            PlaneVelocity = Vector2.new(3, 4), ForceLimitsEnabled = false })
        local capped = block(20, { VelocityConstraintMode = Enum.VelocityConstraintMode.Plane,
            PrimaryTangentAxis = Vector3.xAxis, SecondaryTangentAxis = Vector3.zAxis,
            PlaneVelocity = Vector2.new(100, 100), ForceLimitMode = Enum.ForceLimitMode.PerAxis,
            MaxPlanarAxesForce = Vector2.new(7, 14) })
        local axes = block(30, { VectorVelocity = Vector3.new(100, 0, 5),
            ForceLimitMode = Enum.ForceLimitMode.PerAxis, MaxAxesForce = Vector3.new(7, math.huge, 0) })
        local turned = block(40, { VelocityConstraintMode = Enum.VelocityConstraintMode.Plane,
            RelativeTo = Enum.ActuatorRelativeTo.Attachment0, PlaneVelocity = Vector2.new(5, 0),
            ForceLimitsEnabled = false }, CFrame.Angles(0, math.rad(-90), 0))
        task.wait(0.5)
        local function show(name, p)
            local v = p.AssemblyLinearVelocity
            print(name, math.round(v.X) + 0, if v.Y < -50 then "falls" else math.round(v.Y) + 0, math.round(v.Z) + 0)
        end
        show("line", line)
        show("plane", plane)
        show("capped", capped)
        show("axes", axes)
        show("turned", turned)
        "#,
        0.6,
        &[
            "line 5 falls 0",
            "plane 3 falls 4",
            "capped 5 falls 10",
            "axes 5 0 0",
            "turned 0 0 5",
        ],
    );
}

/// What Studio 0.751 answers, word for word.
#[test]
fn terrain_slots_are_set_read_and_refused_as_in_studio() {
    let mut dom = place(
        r#"
        local t = workspace.Terrain
        local variant = game:GetService("MaterialService").Lava
        local function slot(i)
            local base, name, color = t:GetMaterialSlot(i)
            if not base then return "nothing" end
            return `{base.Name} [{name}] {math.round(color.R * 255)}`
        end
        local function try(label, ...)
            local ok, why = pcall(t.SetMaterialSlot, t, ...)
            print(label, ok, ok or (string.gsub(why, "^.-:%d+: ", "")))
        end
        local red = Color3.fromRGB(200, 40, 10)
        print("unset", slot(23), slot(0), slot(1))
        try("set", 23, Enum.Material.Basalt, "Lava", red)
        try("plain", 24, Enum.Material.Ice, "", red)
        try("water slot", 1, Enum.Material.Ice, "", red)
        try("range", 64, Enum.Material.Ice, "", red)
        try("base", 25, Enum.Material.Plastic, "", red)
        try("air", 25, Enum.Material.Air, "", red)
        try("wrong base", 25, Enum.Material.Ice, "Lava", red)
        try("short", 25, Enum.Material.Ice)
        print("slots", slot(23), slot(23.6))
        variant.Name = "Else"
        print("renamed", slot(23))

        -- Voxels of both, and a ray at each.
        local region = Region3.new(Vector3.new(0, 0, 0), Vector3.new(8, 4, 4))
        local function write(a, b)
            return pcall(t.WriteVoxelChannels, t, region, 4, {
                SolidMaterialIndex = { { { a } }, { { b } } },
                SolidOccupancy = { { { 1 } }, { { 1 } } },
            })
        end
        print("written", (write(23, 24)))
        print("empty", select(2, write(23, 30)))
        print("far", select(2, write(23, 64)))
        local read = t:ReadVoxelChannels(region, 4, { "SolidMaterial", "SolidMaterialIndex" })
        print("read", read.SolidMaterial[1][1][1].Name, read.SolidMaterialIndex[1][1][1], read.SolidMaterialIndex[2][1][1])
        local function hit(x)
            local found = workspace:Raycast(Vector3.new(x, 20, 2), Vector3.new(0, -40, 0))
            return found and found.Material.Name
        end
        print("hit", hit(1.5), hit(6.5))
        t:ResetMaterialSlot(24)
        print("reset", slot(24), hit(1.5), hit(6.5))
        print("both", select(2, pcall(t.WriteVoxelChannels, t, region, 4, {
            SolidMaterialIndex = { { { 23 } }, { { 23 } } },
            SolidMaterial = { { { Enum.Material.Ice } }, { { Enum.Material.Ice } } },
        })))

        -- A material's colour is its own slot's, as long as it is made of it.
        t:SetMaterialColor(Enum.Material.Basalt, Color3.fromRGB(9, 9, 9))
        print("colour", slot(13), slot(23))
        "#,
    );
    let service = (dom.root_refs().iter().copied())
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "MaterialService"))
        .unwrap_or_else(|| dom.new_instance("MaterialService", "MaterialService", None));
    let variant = dom.new_instance("MaterialVariant", "Lava", Some(service));
    // Basalt.
    let _ = dom.set_property(variant, "BaseMaterial", Variant::Enum(788));
    dom.take_changes();
    expect_in(
        dom,
        0.2,
        &[
            "unset nothing Air [] 0 Water [] 0",
            "set true true",
            "plain true true",
            "water slot false Air and water slots cannot be set",
            "range false slotIndex is out of range",
            "base false baseMaterial is not a terrain material",
            "air false Custom air and water slots cannot be set",
            "wrong base false MaterialVariant 'Lava' not found for the specified base material",
            "short false Argument 3 missing or nil",
            "slots Basalt [Lava] 200 Ice [] 200",
            "renamed Basalt [] 200",
            "written true",
            "empty Empty slot can not be written",
            "far Out-of-bounds slot index can not be written",
            "read Grass 23 24",
            "hit Basalt Ice",
            "reset nothing Basalt Grass",
            "both Cannot specify both SolidMaterial and SolidMaterialIndex in the same write",
            "colour Basalt [] 9 Basalt [] 200",
        ],
    );
}
