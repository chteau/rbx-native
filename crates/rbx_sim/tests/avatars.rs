//! `Players:GetHumanoidDescriptionFromUserId`, `Humanoid:ApplyDescription`
//! and `Players:CreateHumanoidModelFromDescription` through an app's avatars.

use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};
use rbx_sim::{conformance, Avatars, Simulation};

/// One user, 7, whose description names a hat; a character dressed by it
/// wears the hat welded to its head, 1 stud above it.
struct OneUser;

impl Avatars for OneUser {
    fn description(&self, user_id: i64) -> Result<WeakDom, String> {
        if user_id != 7 {
            return Err(format!("no user {user_id}"));
        }
        let mut dom = WeakDom::new();
        let description = dom.new_instance("HumanoidDescription", "HumanoidDescription", None);
        let _ = dom.set_property(description, "HatAccessory", Variant::String("123".into()));
        Ok(dom)
    }

    fn character(&self, description: &WeakDom, r6: bool) -> Result<WeakDom, String> {
        let root = description.root_refs()[0];
        let hat = matches!(
            description.get(root).and_then(|d| d.properties().get("HatAccessory")),
            Some(Variant::String(s)) if s == "123"
        );
        let mut dom = WeakDom::new();
        let name = if r6 { "Fresh R6" } else { "Fresh" };
        let model = dom.new_instance("Model", name, None);
        let head = part(&mut dom, "Head", model, 10.0);
        // A bigger head than the noob's: the body takes the description's
        // shape as well as its clothes.
        let _ = dom.set_property(
            head,
            "size",
            Variant::Vector3(Vector3Data {
                x: 4.0,
                y: 2.0,
                z: 2.0,
            }),
        );
        dom.new_instance("Humanoid", "Humanoid", Some(model));
        if hat {
            let accessory = dom.new_instance("Accessory", "Hat", Some(model));
            let handle = part(&mut dom, "Handle", accessory, 11.0);
            let weld = dom.new_instance("Weld", "AccessoryWeld", Some(handle));
            let _ = dom.set_property(weld, "Part0", Variant::Ref(handle));
            let _ = dom.set_property(weld, "Part1", Variant::Ref(head));
            let grip = dom.new_instance("Attachment", "HatAttachment", Some(handle));
            let at = CFrameData {
                position: Vector3Data {
                    x: 0.0,
                    y: -0.5,
                    z: 0.0,
                },
                rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            };
            let _ = dom.set_property(grip, "CFrame", Variant::CFrame(at));
        }
        dom.new_instance("Shirt", "Shirt", Some(model));
        Ok(dom)
    }
}

/// A turn for the thread the avatars load on: steps that aren't paced can
/// all go by before a busy machine has run it.
fn let_avatars_load() {
    std::thread::sleep(std::time::Duration::from_millis(5));
}

fn part(dom: &mut WeakDom, name: &str, parent: Ref, y: f32) -> Ref {
    let part = dom.new_instance("Part", name, Some(parent));
    let _ = dom.set_property(
        part,
        "CFrame",
        Variant::CFrame(CFrameData {
            position: Vector3Data { x: 0.0, y, z: 0.0 },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
    );
    part
}

#[test]
fn a_description_from_the_avatars_dresses_the_character() {
    let mut dom = conformance::bare_place();
    let service = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Dress", Some(service));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local Players = game:GetService("Players")
local player = Players:GetPlayers()[1] or Players.PlayerAdded:Wait()
local character = player.Character or player.CharacterAdded:Wait()
local humanoid = character:WaitForChild("Humanoid")
local description = Players:GetHumanoidDescriptionFromUserId(7)
print("hat", description.HatAccessory)
print("missing", pcall(Players.GetHumanoidDescriptionFromUserId, Players, 8))
humanoid:ApplyDescription(description)
local hat = character:FindFirstChild("Hat")
local weld = hat and hat.Handle.AccessoryWeld
print("worn", hat ~= nil, character:FindFirstChildOfClass("Shirt") ~= nil)
print("welded", weld and weld.Part1 == character.Head)
print("above", hat and math.floor(hat.Handle.Position.Y - character.Head.Position.Y + 0.5))
print("gripped", hat and hat.Handle.HatAttachment.Position == Vector3.new(0, -0.5, 0))
print("applied", humanoid:GetAppliedDescription().HatAccessory)
print("head", character.Head.Size.X)
local built = Players:CreateHumanoidModelFromDescription(description, Enum.HumanoidRigType.R15)
print("built", built.Parent == nil, built:FindFirstChild("Hat") ~= nil, built.Humanoid:GetAppliedDescription().HatAccessory)
print("done")
"#
            .into(),
        ),
    );
    dom.take_changes();
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.set_avatars(std::sync::Arc::new(OneUser));
    sim.join("Player1", 1, None);
    sim.start();
    let mut lines = Vec::new();
    // Ends on "done"; the cap is only there to fail rather than hang, and
    // no script may time out however loaded the machine is.
    sim.set_script_timeout(std::time::Duration::from_secs(86_400));
    while sim.time() < 120.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        let_avatars_load();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    let has = |want: &str| lines.iter().any(|l| l == want);
    assert!(has("hat 123"), "{lines:#?}");
    assert!(
        lines.iter().any(|l| l.starts_with("missing false")),
        "{lines:#?}"
    );
    assert!(has("worn true true"), "{lines:#?}");
    assert!(has("welded true"), "{lines:#?}");
    assert!(has("above 1"), "{lines:#?}");
    // Its attachments stay where they are in it.
    assert!(has("gripped true"), "{lines:#?}");
    assert!(has("applied 123"), "{lines:#?}");
    assert!(has("head 4"), "{lines:#?}");
    assert!(has("built true true 123"), "{lines:#?}");
}

#[test]
fn a_client_dresses_its_own_dummy_but_not_a_replicated_humanoid() {
    let mut dom = conformance::bare_place();
    let starter = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterPlayer"))
        .and_then(|s| dom.get(s).map(|i| i.children()[0]))
        .expect("StarterPlayerScripts");
    let script = dom.new_instance("LocalScript", "Lobby", Some(starter));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local Players = game:GetService("Players")
local character = Players.LocalPlayer.Character or Players.LocalPlayer.CharacterAdded:Wait()
local description = Players:GetHumanoidDescriptionFromUserId(7)
print("replicated", pcall(character:WaitForChild("Humanoid").ApplyDescription, character.Humanoid, description))
local dummy = Instance.new("Model")
Instance.new("Humanoid", dummy)
local head = Instance.new("Part", dummy)
head.Name = "Head"
dummy.Parent = workspace
dummy.Humanoid:ApplyDescription(description)
print("dummy", dummy:FindFirstChild("Hat") ~= nil)
"#
            .into(),
        ),
    );
    dom.take_changes();
    let mut session = rbx_sim::Session::new(dom).expect("the place runs");
    session.set_avatars(std::sync::Arc::new(OneUser));
    session.start();
    session.join("Player1", 1, None).expect("joins");
    let mut lines = Vec::new();
    for _ in 0..2000 {
        session.step();
        let_avatars_load();
        for (_, output) in session.take_output() {
            lines.extend(output.lines().iter().cloned());
        }
        let said = |start: &str| lines.iter().any(|l| l.starts_with(start));
        if said("replicated") && said("dummy") {
            break;
        }
    }
    assert!(
        lines.iter().any(|l| l
            == "replicated false Humanoid::ApplyDescription() can only be called by the backend server"),
        "{lines:#?}"
    );
    assert!(lines.iter().any(|l| l == "dummy true"), "{lines:#?}");
}

/// Counts the characters it builds.
struct Counting(std::sync::Arc<std::sync::atomic::AtomicU32>);

impl Avatars for Counting {
    fn description(&self, user_id: i64) -> Result<WeakDom, String> {
        OneUser.description(user_id)
    }

    fn character(&self, description: &WeakDom, r6: bool) -> Result<WeakDom, String> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        OneUser.character(description, r6)
    }
}

/// `CreateHumanoidModelFromDescription` yields as Roblox's does, and a
/// second model from an identical description is a copy of the first build
/// rather than a build of its own: a crowd of NPCs no longer stalls the
/// server frame once per NPC.
#[test]
fn a_model_from_a_description_yields_and_reuses_a_build() {
    let mut dom = conformance::bare_place();
    let service = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Crowd", Some(service));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local Players = game:GetService("Players")
local description = Instance.new("HumanoidDescription")
description.HatAccessory = "123"
local ran = false
task.defer(function() ran = true end)
local first = Players:CreateHumanoidModelFromDescription(description)
print("yielded", ran)
local second = Players:CreateHumanoidModelFromDescription(description:Clone())
print("two", first ~= second, second:FindFirstChild("Hat") ~= nil)
print("r6", first.Name, Players:CreateHumanoidModelFromDescription(description, Enum.HumanoidRigType.R6).Name)
print("done")
"#
            .into(),
        ),
    );
    dom.take_changes();
    let builds = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.set_avatars(std::sync::Arc::new(Counting(builds.clone())));
    sim.start();
    sim.set_script_timeout(std::time::Duration::from_secs(86_400));
    let mut lines = Vec::new();
    while sim.time() < 30.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        let_avatars_load();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    let has = |want: &str| lines.iter().any(|l| l == want);
    assert!(has("yielded true"), "{lines:#?}");
    assert!(has("two true true"), "{lines:#?}");
    // The rig type is part of what is asked for: a build of its own.
    assert!(has("r6 Fresh Fresh R6"), "{lines:#?}");
    assert_eq!(
        builds.load(std::sync::atomic::Ordering::SeqCst),
        2,
        "{lines:#?}"
    );
}

/// Dresses as `OneUser` does, the hat's handle carrying a legacy
/// `BrickColor` as old asset files do and the head none.
struct LegacyHat;

impl Avatars for LegacyHat {
    fn description(&self, user_id: i64) -> Result<WeakDom, String> {
        OneUser.description(user_id)
    }

    fn character(&self, description: &WeakDom, r6: bool) -> Result<WeakDom, String> {
        let mut dom = OneUser.character(description, r6)?;
        let model = dom.root_refs()[0];
        let hat = dom.get(model).unwrap().children().to_vec();
        for at in hat {
            if dom.get(at).is_some_and(|i| i.class() == "Accessory") {
                let handle = dom.get(at).unwrap().children()[0];
                let _ = dom.set_property(handle, "BrickColor", Variant::BrickColor(21));
            }
        }
        Ok(dom)
    }
}

/// In a recorded run (every Local Run), a hat whose handle has a legacy
/// `BrickColor` builds again and again: the recording once kept the failed
/// save of the first build as every later build's answer. Each model is
/// its own copy: editing one's hat leaves the next build's alone.
#[test]
fn a_recorded_run_builds_the_same_hat_again_after_one_is_edited() {
    let mut dom = conformance::bare_place();
    let service = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Crowd", Some(service));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local Players = game:GetService("Players")
local description = Instance.new("HumanoidDescription")
description.HatAccessory = "123"
local first = Players:CreateHumanoidModelFromDescription(description)
local hat = first.Hat
hat.Handle.AccessoryWeld:Destroy()
hat.Parent = nil
first.Parent = workspace
print("applied", pcall(first.Humanoid.ApplyDescription, first.Humanoid, description))
local ok, second = pcall(Players.CreateHumanoidModelFromDescription, Players, description:Clone())
print("second", ok, ok and second.Hat ~= hat, ok and second.Hat.Handle:FindFirstChild("AccessoryWeld") ~= nil)
print("done")
"#
            .into(),
        ),
    );
    dom.take_changes();
    let mut session = rbx_sim::Session::new(dom).expect("the place runs");
    session.record(1);
    session.set_avatars(std::sync::Arc::new(LegacyHat));
    session.start();
    let mut lines = Vec::new();
    for _ in 0..2000 {
        session.step();
        let_avatars_load();
        for (_, output) in session.take_output() {
            lines.extend(output.lines().iter().cloned());
        }
        if lines.iter().any(|l| l == "done") {
            break;
        }
    }
    let has = |want: &str| lines.iter().any(|l| l == want);
    assert!(has("applied true"), "{lines:#?}");
    assert!(has("second true true true"), "{lines:#?}");
}

/// `Humanoid:AddAccessory` on a character outside Workspace still holds
/// the handle (with the RigidConstraint a live server makes), and once the
/// character is in, the hat follows a posed head. A joint is `Active` only
/// with both parts set, in Workspace.
#[test]
fn an_accessory_added_outside_workspace_follows_the_posed_head() {
    let mut dom = conformance::bare_place();
    let service = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Hat", Some(service));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local model = Instance.new("Model")
local function part(name, y, parent)
	local p = Instance.new("Part")
	p.Name = name
	p.Size = Vector3.one
	p.CFrame = CFrame.new(0, y, 0)
	p.Parent = parent
	return p
end
local torso = part("Torso", 10, model)
torso.Anchored = true
local head = part("Head", 11.5, model)
local neck = Instance.new("Motor6D")
neck.Part0 = torso
neck.Part1 = head
neck.C0 = CFrame.new(0, 1.5, 0)
neck.Parent = torso
Instance.new("Humanoid", model).RigType = Enum.HumanoidRigType.R15
local at = Instance.new("Attachment")
at.Name = "HatAttachment"
at.Position = Vector3.new(0, 0.5, 0)
at.Parent = head
local hat = Instance.new("Accessory")
local handle = part("Handle", 0, hat)
local held = Instance.new("Attachment")
held.Name = "HatAttachment"
held.Position = Vector3.new(0, -0.5, 0)
held.Parent = handle
model.Humanoid:AddAccessory(hat)
print("held", handle:FindFirstChild("AccessoryRigidConstraint") ~= nil, handle.Position.Y)
local weld = Instance.new("Weld")
weld.Part0 = torso
print("half", weld.Active)
weld.Part1 = part("Arm", 10, model)
weld.Parent = torso
print("outside", weld.Active, neck.Active)
model.Parent = workspace
print("inside", weld.Active, neck.Active)
neck.Transform = CFrame.new(3, 0, 0)
for _ = 1, 3 do
	task.wait()
end
print("followed", head.Position.X, handle.Position.X, handle.Position.Y - head.Position.Y)
print("done")
"#
            .into(),
        ),
    );
    dom.take_changes();
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.start();
    let mut lines = Vec::new();
    while sim.time() < 5.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    let has = |want: &str| lines.iter().any(|l| l == want);
    assert!(has("held true 12.5"), "{lines:#?}");
    assert!(has("half false"), "{lines:#?}");
    assert!(has("outside false false"), "{lines:#?}");
    assert!(has("inside true true"), "{lines:#?}");
    assert!(has("followed 3 3 1"), "{lines:#?}");
}

/// Takes its time over every look, as downloading one does.
struct Slow(std::sync::Arc<std::sync::atomic::AtomicU32>);

impl Avatars for Slow {
    fn description(&self, user_id: i64) -> Result<WeakDom, String> {
        OneUser.description(user_id)
    }

    fn character(&self, description: &WeakDom, r6: bool) -> Result<WeakDom, String> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(400));
        OneUser.character(description, r6)
    }
}

/// A character that takes a while to fetch holds the script that asked and
/// nothing else, and two scripts asking for one look share it.
#[test]
fn a_slow_look_holds_only_the_scripts_waiting_for_it() {
    let mut dom = conformance::bare_place();
    let service = *dom
        .root_refs()
        .iter()
        .find(|r| {
            dom.get(**r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Waits", Some(service));
    let source = r#"
local Players = game:GetService("Players")
for _, who in { "a", "b" } do
	task.spawn(function()
		print("built", Players:CreateHumanoidModelFromDescription(Instance.new("HumanoidDescription")).Name)
	end)
end
"#;
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    let builds = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.set_avatars(std::sync::Arc::new(Slow(builds.clone())));
    sim.set_script_timeout(std::time::Duration::from_secs(86_400));
    sim.start();
    let mut lines: Vec<String> = Vec::new();
    let mut frames = 0;
    let started = std::time::Instant::now();
    while lines.len() < 2 && started.elapsed().as_secs() < 60 {
        sim.step();
        frames += 1;
        lines.extend(sim.take_output().lines().iter().cloned());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(lines, ["built Fresh", "built Fresh"]);
    assert_eq!(builds.load(std::sync::atomic::Ordering::SeqCst), 1);
    // Held by the fetch, the game would have stepped a handful of times.
    assert!(frames > 5, "{frames} frames went by");
}

/// Studio 0.751: a hat is on once it is in the character, `AddAccessory` or
/// not, held by a `Weld` on an R6 body and by the head when no attachment
/// matches. Worn, it collides with nothing and weighs nothing; off, it is a
/// part like any other.
#[test]
fn an_accessory_parented_to_a_character_is_worn_and_weighs_nothing() {
    let mut dom = conformance::bare_place();
    let service = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Hat", Some(service));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local function hat(attachment)
	local hat = Instance.new("Accessory")
	local handle = Instance.new("Part")
	handle.Name = "Handle"
	handle.Size = Vector3.new(2, 2, 2)
	handle.Parent = hat
	if attachment then
		Instance.new("Attachment", handle).Name = attachment
	end
	return hat, handle
end
for _, rig in { "R15", "R6" } do
	local model = Instance.new("Model")
	local head = Instance.new("Part")
	head.Name = "Head"
	head.Size = Vector3.new(1, 1, 1)
	head.Position = Vector3.new(0, 50, 0)
	head.Parent = model
	local at = Instance.new("Attachment", head)
	at.Name = "HatAttachment"
	at.Position = Vector3.new(0, 0.5, 0)
	Instance.new("Humanoid", model).RigType = Enum.HumanoidRigType[rig]
	model.Parent = workspace
	local first, one = hat("HatAttachment")
	local early
	model.ChildAdded:Once(function() early = #one:GetChildren() end)
	first.Parent = model
	print("at once", one:FindFirstChildWhichIsA(rig == "R15" and "RigidConstraint" or "Weld") ~= nil, early)
	local second, two = hat("HatAttachment")
	second.Parent = model
	local loose, three = hat()
	model.Humanoid:AddAccessory(loose)
	task.wait()
	local function held(handle)
		local rigid = handle:FindFirstChild("AccessoryRigidConstraint")
		local weld = handle:FindFirstChild("AccessoryWeld")
		return rigid and rigid.Attachment1 == at and "rigid" or weld and weld.Part1 == head and "weld"
	end
	print(rig, held(one), held(two), head.HeadWeld.Part1 == three)
	print(one.Mass, three.Mass, one.CanCollide, three.CanCollide, math.round(head.AssemblyMass * 10))
	first.Parent = workspace
	print("off at once", one:FindFirstChildWhichIsA(rig == "R15" and "RigidConstraint" or "Weld") == nil)
	loose.Parent = workspace
	local copy = second:Clone()
	local other = model:Clone()
	other:FindFirstChildWhichIsA("Accessory"):Destroy()
	other.Parent = workspace
	copy.Parent = other
	task.wait()
	print(math.round(one.Mass * 10), one.CanCollide, #one:GetChildren(), head:FindFirstChild("HeadWeld"))
	local joint = copy.Handle:FindFirstChild("AccessoryRigidConstraint")
	print((joint and joint.Attachment1.Parent or copy.Handle.AccessoryWeld.Part1) == other.Head)
end
print("done")
"#
            .into(),
        ),
    );
    dom.take_changes();
    let mut session = rbx_sim::Session::new(dom).expect("the place runs");
    session.start();
    let mut lines = Vec::new();
    for _ in 0..60 {
        session.step();
        for (_, output) in session.take_output() {
            lines.push(output.text().to_owned());
        }
    }
    lines.retain(|line| !line.is_empty());
    assert_eq!(
        lines.join("\n"),
        "at once true 1\nR15 rigid rigid true\n0 0 false false 7\noff at once true\n56 true 2 nil\ntrue\n\
         at once true 1\nR6 weld weld true\n0 0 false false 7\noff at once true\n56 false 2 nil\ntrue\ndone"
    );
}

/// Studio 0.751: an accessory takes its body part's scale over that part's
/// `OriginalSize`, one made for other proportions theirs on top, and starts
/// from its own first size on the next character. A joint it comes in with
/// gives way to the engine's; one a script adds afterwards stays.
#[test]
fn an_accessory_is_sized_to_the_body_and_held_by_the_engine() {
    let mut dom = conformance::bare_place();
    let service = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Hat", Some(service));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local function character(scale)
	local model = Instance.new("Model")
	local head = Instance.new("Part")
	head.Name = "Head"
	head.Size = Vector3.new(1, 1, 1) * scale
	head.Anchored = true
	head.Parent = model
	local original = Instance.new("Vector3Value", head)
	original.Name = "OriginalSize"
	original.Value = Vector3.new(1, 1, 1)
	Instance.new("Attachment", head).Name = "HatAttachment"
	Instance.new("Humanoid", model).RigType = Enum.HumanoidRigType.R15
	model.Parent = workspace
	return model
end
local function hat(kind)
	local hat = Instance.new("Accessory")
	local handle = Instance.new("Part")
	handle.Name = "Handle"
	handle.Size = Vector3.new(2, 2, 2)
	handle.Parent = hat
	local at = Instance.new("Attachment", handle)
	at.Name = "HatAttachment"
	at.Position = Vector3.new(0, 1, 0)
	local value = Instance.new("StringValue", handle)
	value.Name = "AvatarPartScaleType"
	value.Value = kind
	return hat
end
local function weld(hat, head)
	local weld = Instance.new("Weld")
	weld.Name = "Mine"
	weld.Part0, weld.Part1 = hat.Handle, head
	weld.Parent = hat.Handle
end
local big, small = character(2), character(0.5)
local one = hat("Classic")
big.Humanoid:AddAccessory(one)
print(one.Handle.Size, one.Handle.HatAttachment.Position)
one.Parent = small
task.wait()
print(one.Handle.Size, one.Handle.HatAttachment.Position, one.Handle.OriginalSize.Value)
local two = hat("ProportionsNormal")
weld(two, big.Head)
two.Parent = big
task.wait()
print(two.Handle.Size.X * 10 // 1, two.Handle:FindFirstChild("Mine"), two.Handle.AccessoryRigidConstraint.Name)
local three = hat("Classic")
three.Parent = big
weld(three, big.Head)
task.wait()
print(three.Handle.Mine.Name)
print("done")
"#
            .into(),
        ),
    );
    dom.take_changes();
    let mut session = rbx_sim::Session::new(dom).expect("the place runs");
    session.start();
    let mut lines = Vec::new();
    for _ in 0..60 {
        session.step();
        for (_, output) in session.take_output() {
            lines.push(output.text().to_owned());
        }
    }
    lines.retain(|line| !line.is_empty());
    assert_eq!(
        lines.join("\n"),
        "4, 4, 4 0, 2, 0\n1, 1, 1 0, 0.5, 0 2, 2, 2\n\
         64 nil AccessoryRigidConstraint\nMine\ndone"
    );
}

/// An R15 look whose head is a dynamic one, a `MeshPart` with
/// `FaceControls`, when the description names a head.
struct Heads;

impl Avatars for Heads {
    fn description(&self, user_id: i64) -> Result<WeakDom, String> {
        OneUser.description(user_id)
    }

    fn character(&self, description: &WeakDom, _r6: bool) -> Result<WeakDom, String> {
        let root = description.root_refs()[0];
        let named = matches!(
            description.get(root).and_then(|d| d.properties().get("Head")),
            Some(Variant::Int64(id)) if *id > 0
        );
        let mut dom = WeakDom::new();
        let model = dom.new_instance("Model", "Fresh", None);
        part(&mut dom, "HumanoidRootPart", model, 3.0);
        let torso = part(&mut dom, "UpperTorso", model, 3.0);
        let head = if named {
            let head = dom.new_instance("MeshPart", "Head", Some(model));
            let _ = dom.set_property(head, "CFrame", at(4.5));
            dom.new_instance("FaceControls", "FaceControls", Some(head));
            head
        } else {
            part(&mut dom, "Head", model, 4.5)
        };
        neck(&mut dom, torso, head);
        let _ = dom.set_property(model, "PrimaryPart", Variant::Ref(torso));
        dom.new_instance("Humanoid", "Humanoid", Some(model));
        Ok(dom)
    }
}

fn at(y: f32) -> Variant {
    Variant::CFrame(CFrameData {
        position: Vector3Data { x: 0.0, y, z: 0.0 },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    })
}

fn neck(dom: &mut WeakDom, torso: Ref, head: Ref) {
    let neck = dom.new_instance("Motor6D", "Neck", Some(head));
    let _ = dom.set_property(neck, "Part0", Variant::Ref(torso));
    let _ = dom.set_property(neck, "Part1", Variant::Ref(head));
    let _ = dom.set_property(neck, "C0", at(1.5));
}

/// Studio 0.751: another head in the description is another `Head` on an R15
/// character, whatever stood there, clean of what a script did to the old
/// one, jointed and in its place. The same head again, or a colour or a
/// scale, leaves the part alone, and so does an R6 character's head.
#[test]
fn a_described_head_takes_the_place_of_a_plain_one() {
    let mut dom = conformance::bare_place();
    let service = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Heads", Some(service));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local Players = game:GetService("Players")
local model = Players:CreateHumanoidModelFromDescription(Instance.new("HumanoidDescription"), Enum.HumanoidRigType.R15)
model.Parent = workspace
model:PivotTo(CFrame.new(20, 50, 0))
for _, part in model:GetChildren() do
	if part:IsA("BasePart") then part.Anchored = true end
end
local humanoid = model.Humanoid
humanoid.RigType = Enum.HumanoidRigType.R15
local plain = model.Head
local where = plain.Position
Instance.new("BillboardGui", plain).Name = "Tag"
local weld = Instance.new("WeldConstraint")
weld.Part0, weld.Part1 = plain, model.UpperTorso
weld.Parent = model.UpperTorso
local events = {}
model.ChildAdded:Connect(function(c) if c.Name == "Head" then table.insert(events, "+") end end)
model.ChildRemoved:Connect(function(c) if c.Name == "Head" then table.insert(events, "-") end end)

local description = Instance.new("HumanoidDescription")
description.Head = 79
humanoid:ApplyDescription(description)
local head = model.Head
print("swapped", plain.ClassName, plain.Parent, head.ClassName, head:FindFirstChildOfClass("FaceControls") ~= nil, head:FindFirstChild("Tag"))
print("placed", (head.Position - where).Magnitude < 0.01, #model:GetChildren())
local neck = head.Neck
print("jointed", neck.Part0 == model.UpperTorso, neck.Part1 == head, weld.Part0 ~= head)
task.wait()
print("events", table.concat(events))

Instance.new("BillboardGui", head).Name = "Tag"
description.HeadColor = Color3.new(1, 0, 0)
humanoid:ApplyDescription(description)
print("kept", model.Head == head, head:FindFirstChild("Tag") ~= nil)
head:Destroy()
description.Head = 80
humanoid:ApplyDescription(description)
print("back", model:FindFirstChild("Head") ~= nil, (model.Head.Position - where).Magnitude < 0.01)

humanoid.RigType = Enum.HumanoidRigType.R6
head = model.Head
description.Head = 81
humanoid:ApplyDescription(description)
print("r6", model.Head == head)
print("done")
"#
            .into(),
        ),
    );
    dom.take_changes();
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.set_avatars(std::sync::Arc::new(Heads));
    sim.start();
    sim.set_script_timeout(std::time::Duration::from_secs(86_400));
    let mut lines = Vec::new();
    while sim.time() < 120.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        let_avatars_load();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    assert_eq!(
        lines,
        [
            "swapped Part nil MeshPart true nil",
            "placed true 4",
            "jointed true true true",
            "events -+",
            "kept true true",
            "back true true",
            "r6 true",
            "done",
        ]
    );
}

/// Writing a character's `BodyColors` paints it, whichever rig it is, and so
/// does putting one in.
#[test]
fn body_colors_paint_the_parts_they_are_for() {
    let source = r#"
local model = Instance.new("Model")
Instance.new("Humanoid", model)
for _, name in { "Head", "Torso", "LeftUpperArm", "LeftHand" } do
    local part = Instance.new("Part")
    part.Name = name
    part.Parent = model
end
model.Parent = workspace
local colors = Instance.new("BodyColors")
colors.HeadColor3 = Color3.new(1, 0, 0)
colors.Parent = model
task.wait()
print("head", model.Head.Color == Color3.new(1, 0, 0))
colors.LeftArmColor3 = Color3.new(0, 1, 0)
task.wait()
print("arm", model.LeftUpperArm.Color == Color3.new(0, 1, 0), model.LeftHand.Color == Color3.new(0, 1, 0))
model.Torso.Color = Color3.new(0, 0, 1)
colors.HeadColor = BrickColor.new("Bright red")
task.wait()
print("rest", model.Torso.Color == Color3.new(0, 0, 1), model.Head.BrickColor.Name)
"#;
    let mut dom = conformance::bare_place();
    let service = (dom.root_refs().iter().copied())
        .find(|r| dom.get(*r).unwrap().class() == "ServerScriptService")
        .unwrap();
    let script = dom.new_instance("Script", "Paint", Some(service));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    let mut sim = Simulation::new(dom).unwrap();
    sim.start();
    sim.run_for(1.0);
    let output = sim.take_output();
    let lines = output.lines();
    for line in ["head true", "arm true true", "rest true Bright red"] {
        assert!(lines.iter().any(|l| l == line), "no {line} in {lines:#?}");
    }
}
