//! What scripts change in a running world: welds, constraints and whole
//! models coming and going. Each must take effect as it would on a fresh
//! build, without building the whole world again (a city of 100k parts
//! with a car spawner stepped at a few frames a second when every weld
//! rebuilt it).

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

/// Runs `source` for `seconds`; what it printed, and how many whole-world
/// builds happened between its `ready` and `done` lines.
fn run(source: &str, seconds: f64) -> (Vec<String>, Option<u64>) {
    let mut sim = Simulation::new(place(source)).expect("the place runs");
    sim.start();
    let mut lines = sim.take_output().lines().to_vec();
    let mut ready = None;
    let mut builds = None;
    for _ in 0..(seconds * rbx_sim::FRAME_HZ) as usize {
        sim.step();
        for line in sim.take_output().lines() {
            if line == "ready" {
                ready = Some(sim.full_rebuilds());
            }
            if line == "done" {
                builds = ready.map(|at| sim.full_rebuilds() - at);
            }
            lines.push(line.clone());
        }
    }
    (lines, builds)
}

#[test]
fn welds_constraints_and_models_change_without_a_whole_rebuild() {
    let (lines, builds) = run(
        r#"
        local city = Instance.new("Folder")
        for i = 1, 400 do
            local p = Instance.new("Part")
            p.Anchored = true
            p.Size = Vector3.new(4, 1, 4)
            p.Position = Vector3.new((i % 20) * 5, 0, math.floor(i / 20) * 5 + 200)
            p.Parent = city
        end
        city.Parent = workspace

        local floor = Instance.new("Part")
        floor.Anchored = true
        floor.Size = Vector3.new(10, 1, 10)
        floor.Position = Vector3.new(0, 50, 0)
        floor.Parent = workspace
        local bar = Instance.new("Part")
        bar.Size = Vector3.new(3, 1, 1)
        bar.Position = Vector3.new(0, 51, 0)
        bar.Parent = workspace
        local hook = Instance.new("Part")
        hook.Anchored = true
        hook.Size = Vector3.new(1, 1, 1)
        hook.Position = Vector3.new(0, 53, 0)
        hook.Parent = workspace

        local ball = Instance.new("Part")
        ball.Size = Vector3.new(1, 1, 1)
        ball.Position = Vector3.new(20, 51, 0)
        ball.Parent = workspace
        local ballFloor = floor:Clone()
        ballFloor.Position = Vector3.new(20, 50, 0)
        ballFloor.Parent = workspace

        local car = Instance.new("Model")
        local chassis = Instance.new("Part")
        chassis.Name = "Chassis"
        chassis.Size = Vector3.new(6, 1, 10)
        chassis.Position = Vector3.new(-40, 3, 0)
        chassis.Parent = car
        local roof = Instance.new("Part")
        roof.Name = "Roof"
        roof.Size = Vector3.new(6, 1, 6)
        roof.Position = Vector3.new(-40, 5, 0)
        roof.Parent = car
        local weld = Instance.new("WeldConstraint")
        weld.Part0 = chassis
        weld.Part1 = roof
        weld.Parent = car
        local a0 = Instance.new("Attachment")
        a0.Parent = chassis
        local spin = Instance.new("AngularVelocity")
        spin.Attachment0 = a0
        spin.AngularVelocity = Vector3.new(0, 3, 0)
        spin.MaxTorque = 1e9
        spin.Parent = car
        task.wait(0.5)
        local barY, ballY = bar.Position.Y, ball.Position.Y
        print("ready")

        -- A weld between built parts holds the bar to the anchored hook.
        local hold = Instance.new("WeldConstraint")
        hold.Part0 = hook
        hold.Part1 = bar
        hold.Parent = workspace
        floor:Destroy()
        task.wait(0.5)
        print("welded", math.abs(bar.Position.Y - barY) < 0.1)
        -- Moved to another part, then broken: it falls.
        hold.Part0 = ball
        task.wait(0.1)
        hold:Destroy()
        task.wait(0.5)
        print("dropped", bar.Position.Y < barY - 10)

        -- A rope made between built parts holds the ball up; gone, it falls.
        local top = Instance.new("Attachment")
        top.Parent = hook
        hook.Position = Vector3.new(20, 53, 0)
        local under = Instance.new("Attachment")
        under.Parent = ball
        local rope = Instance.new("RopeConstraint")
        rope.Attachment0 = top
        rope.Attachment1 = under
        rope.Length = 3
        rope.Parent = workspace
        ballFloor:Destroy()
        task.wait(0.5)
        print("hung", ball.Position.Y > ballY - 2)
        under.CFrame = CFrame.new(0, 0.2, 0)
        task.wait(0.1)
        rope:Destroy()
        task.wait(0.5)
        print("let go", ball.Position.Y < ballY - 10)

        -- Cars come and go, welded and spinning.
        local cars = {}
        for i = 1, 3 do
            local c = car:Clone()
            c:PivotTo(CFrame.new(-40 + i * 15, 30, 40))
            c.Parent = workspace
            table.insert(cars, c)
        end
        car.Parent = workspace
        task.wait(0.5)
        local gap = (car.Roof.Position - car.Chassis.Position).Magnitude
        print("one piece", math.abs(gap - 2) < 0.05)
        print("spinning", math.abs(car.Chassis.AssemblyAngularVelocity.Y - 3) < 0.3)
        for _, c in cars do
            c:Destroy()
        end
        task.wait(0.1)
        print("done")
        "#,
        4.5,
    );
    for line in [
        "welded true",
        "dropped true",
        "hung true",
        "let go true",
        "one piece true",
        "spinning true",
        "done",
    ] {
        assert!(
            lines.iter().any(|l| l == line),
            "missing {line:?} in {lines:#?}"
        );
    }
    assert_eq!(builds, Some(0), "whole-world builds while running");
}

#[test]
fn get_tagged_follows_tags_and_the_tree() {
    let (lines, _) = run(
        r#"
        local CS = game:GetService("CollectionService")
        local folder = Instance.new("Folder")
        folder.Parent = workspace
        local a = Instance.new("Part")
        a.Name = "a"
        a:AddTag("T")
        a.Parent = folder
        local b = Instance.new("Part")
        b.Name = "b"
        b.Parent = workspace
        b:AddTag("T")
        local c = Instance.new("Part")
        c.Name = "c"
        c:AddTag("T")
        local function names()
            local out = {}
            for _, x in CS:GetTagged("T") do
                table.insert(out, x.Name)
            end
            return table.concat(out, ",")
        end
        print("1", names())
        c.Parent = game:GetService("ReplicatedStorage")
        print("2", names())
        a:RemoveTag("T")
        print("3", names())
        b:Destroy()
        print("4", names())
        folder.Parent = nil
        a:AddTag("T")
        print("5", names())
        folder.Parent = workspace
        print("6", names())
        "#,
        0.1,
    );
    for line in ["1 a,b", "2 a,b,c", "3 b,c", "4 c", "5 c", "6 a,c"] {
        assert!(
            lines.iter().any(|l| l == line),
            "missing {line:?} in {lines:#?}"
        );
    }
}

/// What holds an R15 character's accessory: a crowd being dressed writes
/// one for every hat, and each has to join without a whole build.
#[test]
fn a_rigid_constraint_joins_and_lets_go_without_a_whole_rebuild() {
    let (lines, builds) = run(
        r#"
        local function part(at, anchored)
            local p = Instance.new("Part")
            p.Size = Vector3.one
            p.Position = at
            p.Anchored = anchored
            -- Held, they sit in each other.
            p.CanCollide = false
            p.Parent = workspace
            local a = Instance.new("Attachment")
            a.Parent = p
            return p, a
        end
        local _, hook = part(Vector3.new(0, 60, 0), true)
        local hat, held = part(Vector3.new(0, 61, 0), false)
        local rigid = Instance.new("RigidConstraint")
        rigid.Attachment0 = held
        rigid.Parent = workspace
        task.wait(0.1)
        print("ready")
        rigid.Attachment1 = hook
        task.wait(0.5)
        print("held", math.abs(hat.Position.Y - 60) < 1.1)
        rigid.Enabled = false
        task.wait(0.5)
        print("let go", hat.Position.Y < 55)
        print("done")
        "#,
        3.0,
    );
    assert_eq!(lines, ["ready", "held true", "let go true", "done"]);
    assert_eq!(builds, Some(0));
}

/// A joint whose part comes after it (a character streaming in piece by
/// piece), and an attachment taken away once nothing hangs on it, only
/// touch what they join.
#[test]
fn a_late_part_and_a_spent_attachment_need_no_whole_rebuild() {
    let (lines, builds) = run(
        r#"
        local function part(name, x, anchored)
            local p = Instance.new("Part")
            p.Name = name
            p.Size = Vector3.new(2, 2, 2)
            p.Position = Vector3.new(x, 50, 0)
            p.Anchored = anchored
            return p
        end
        local held = part("Held", 2, false)
        local holder = part("Holder", 0, true)
        local weld = Instance.new("WeldConstraint")
        weld.Part0, weld.Part1 = holder, held
        local hook = Instance.new("Attachment")
        hook.Parent = holder
        task.wait(0.2)
        print("ready")
        held.Parent = workspace
        weld.Parent = held
        holder.Parent = workspace
        task.wait(0.5)
        print("held", math.abs(held.Position.Y - 50) < 0.01)

        local bob = part("Bob", 0, false)
        bob.Position = Vector3.new(0, 45, 0)
        local eye = Instance.new("Attachment")
        eye.Parent = bob
        local rope = Instance.new("RopeConstraint")
        rope.Attachment0, rope.Attachment1, rope.Length = hook, eye, 6
        rope.Parent = bob
        bob.Parent = workspace
        task.wait(1)
        print("hangs", bob.Position.Y > 42)
        rope:Destroy()
        task.wait(0.1)
        eye:Destroy()
        hook:Destroy()
        task.wait(1)
        print("falls", bob.Position.Y < 40)
        weld:Destroy()
        task.wait(0.5)
        print("let go", held.Position.Y < 49.5)
        print("done")
        "#,
        5.0,
    );
    for want in ["held true", "hangs true", "falls true", "let go true"] {
        assert!(lines.iter().any(|l| l == want), "{want}: {lines:?}");
    }
    assert_eq!(builds, Some(0), "{lines:?}");
}

/// A ragdoll getting up writes the attachments its joints hang on, those of
/// joints that are switched off for the moment too: only that body is built
/// again, not the city around it.
#[test]
fn moving_a_joints_attachment_needs_no_whole_rebuild() {
    let (lines, builds) = run(
        r#"
        local function part(at, anchored)
            local p = Instance.new("Part")
            p.Size = Vector3.one
            p.Position = at
            p.Anchored = anchored
            p.CanCollide = false
            p.Parent = workspace
            local a = Instance.new("Attachment")
            a.Parent = p
            return p, a
        end
        local body, hip = part(Vector3.new(0, 60, 0), true)
        local leg, top = part(Vector3.new(0, 59, 0), false)
        local joint = Instance.new("AnimationConstraint")
        joint.IsKinematic = true
        joint.Attachment0, joint.Attachment1 = hip, top
        joint.Parent = leg
        local hat, brim = part(Vector3.new(0, 61, 0), false)
        local pin = Instance.new("RigidConstraint")
        pin.Attachment0, pin.Attachment1 = brim, hip
        pin.Parent = hat
        task.wait(0.2)
        print("ready")
        for i = 1, 5 do
            hip.CFrame = CFrame.new(0, -0.1 * i, 0)
            top.CFrame = CFrame.new(0, 0.1 * i, 0)
            task.wait(0.1)
        end
        print("held", leg.Position.Y > 57, hat.Position.Y > 57)
        joint.Enabled = false
        task.wait(0.1)
        top.CFrame = CFrame.new(0, 0.2, 0)
        task.wait(0.5)
        print("let go", leg.Position.Y < 56, hat.Position.Y > 57)
        joint:Destroy()
        pin:Destroy()
        task.wait(0.1)
        hip.CFrame = CFrame.identity
        task.wait(0.5)
        print("off", hat.Position.Y < 57)
        print("done")
        "#,
        3.0,
    );
    assert_eq!(
        lines,
        [
            "ready",
            "held true true",
            "let go true true",
            "off true",
            "done"
        ]
    );
    assert_eq!(builds, Some(0));
}
