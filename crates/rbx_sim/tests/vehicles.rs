//! Vehicles: a seated character rides its seat's assembly, and one
//! assembly has one network owner whatever is welded into it.

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_lua::server::{Device, Services};
use rbx_sim::{conformance, Peer, Session};

mod common;

const FLOOR: &str = "local floor = Instance.new('Part') floor.Anchored = true \
     floor.Size = Vector3.new(400, 1, 400) floor.Position = Vector3.new(0, -0.5, 0) floor.Parent = workspace \
     local player = game:GetService('Players'):GetPlayers()[1] \
     or game:GetService('Players').PlayerAdded:Wait() \
     local character = player.Character or player.CharacterAdded:Wait() ";

fn service(dom: &WeakDom, class: &str) -> Ref {
    dom.root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
        .unwrap_or_else(|| panic!("no {class}"))
}

fn session(server: &str, client: &str) -> Session {
    session_on(Device::default(), server, client)
}

/// [`session`] with `device` in the player's hands.
fn session_on(device: Device, server: &str, client: &str) -> Session {
    let mut dom = conformance::bare_place();
    let sss = service(&dom, "ServerScriptService");
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(format!("{FLOOR}{server}")),
    );
    let starter_player = service(&dom, "StarterPlayer");
    let starter = dom.get(starter_player).unwrap().children()[0];
    let local = dom.new_instance("LocalScript", "Client", Some(starter));
    let _ = dom.set_property(local, "Source", Variant::String(client.into()));
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.set_services(Services {
        device,
        ..Services::default()
    });
    session.start();
    session.join("Player1", -1, None).expect("joins");
    session
}

fn run(session: &mut Session, frames: usize) -> Vec<(Peer, String)> {
    let mut lines = Vec::new();
    for _ in 0..frames {
        session.step();
        for (peer, output) in session.take_output() {
            lines.extend(
                output
                    .lines()
                    .iter()
                    .filter(|l| !common::animation_warning(l))
                    .map(|l| (peer, l.clone())),
            );
        }
    }
    lines
}

fn has(lines: &[(Peer, String)], peer: Peer, text: &str) -> bool {
    lines.iter().any(|(p, l)| *p == peer && l == text)
}

const LIFT: &str = "local lift = Instance.new('Part') lift.Size = Vector3.new(6, 1, 6) \
     lift.Position = Vector3.new(20, 0.5, 0) lift.Parent = workspace \
     local seat = Instance.new('Seat') seat.Size = Vector3.new(2, 1, 2) \
     seat.Position = Vector3.new(20, 1.5, 0) seat.Parent = workspace \
     local weld = Instance.new('WeldConstraint') weld.Part0 = lift weld.Part1 = seat weld.Parent = lift \
     local a = Instance.new('Attachment') a.Parent = lift \
     local lv = Instance.new('LinearVelocity') lv.Attachment0 = a lv.MaxForce = 100000 \
     lv.VectorVelocity = Vector3.zero lv.Parent = lift \
     local humanoid = character.Humanoid local root = character.HumanoidRootPart ";

/// A seated Humanoid is welded mass in its seat's assembly: it neither
/// stands nor walks, so a lift carries the seat and the character up and
/// along, whether the seat or a script made the weld.
#[test]
fn a_seated_character_rides_its_lifted_seat() {
    let mut s = session(
        &format!(
            "{LIFT} task.wait(1) \
             local sw = Instance.new('Weld') sw.Name = 'SeatWeld' sw.Part0 = seat sw.Part1 = root \
             sw.C0 = CFrame.new(0, 0.5, 0) sw.C1 = CFrame.new(0, -1.5, 0) sw.Parent = seat \
             humanoid.Sit = true task.wait(1) \
             local p0 = root.Position lv.VectorVelocity = Vector3.new(8, 8, 0) task.wait(2) \
             print('seated', humanoid:GetState() == Enum.HumanoidStateType.Seated) \
             print('carried', math.floor(root.Position.Y - p0.Y + 0.5), math.floor(root.Position.X - p0.X + 0.5))"
        ),
        "",
    );
    let lines = run(&mut s, 300);
    assert!(has(&lines, Peer::Server, "seated true"), "{lines:#?}");
    // 8 stud/s up and along for 2 s.
    assert!(has(&lines, Peer::Server, "carried 16 16"), "{lines:#?}");
}

/// Jumping out of a seat on the client frees it on the server, as
/// Roblox's seat does: the weld goes, `Occupant` and `Sit` clear.
#[test]
fn jumping_out_of_a_seat_frees_it_on_the_server() {
    let mut s = session(
        &format!(
            "{LIFT} task.wait(1) seat:Sit(humanoid) task.wait(0.5) \
             print('sat', humanoid.Sit, seat.Occupant == humanoid, seat:FindFirstChild('SeatWeld') ~= nil) \
             seat:GetPropertyChangedSignal('Occupant'):Wait() task.wait() \
             print('left', humanoid.Sit, seat.Occupant == nil, seat:FindFirstChild('SeatWeld') == nil)"
        ),
        "local player = game:GetService('Players').LocalPlayer \
         local character = player.Character or player.CharacterAdded:Wait() \
         local humanoid = character:WaitForChild('Humanoid') \
         humanoid:GetPropertyChangedSignal('SeatPart'):Wait() task.wait(1) humanoid.Jump = true",
    );
    let lines = run(&mut s, 300);
    assert!(
        has(&lines, Peer::Server, "sat true true true"),
        "{lines:#?}"
    );
    assert!(
        has(&lines, Peer::Server, "left false true true"),
        "{lines:#?}"
    );
}

/// A server-made NPC welded into a car its player owns joins the car's
/// assembly and so its owner: the client drives the lot and the server
/// sees it move.
#[test]
fn a_client_owned_car_with_a_welded_npc_moves_on_the_server() {
    let mut s = session(
        "local car = Instance.new('Part') car.Name = 'Car' car.Size = Vector3.new(8, 1, 4) \
         car.Position = Vector3.new(30, 0.5, 0) car.Parent = workspace \
         local a = Instance.new('Attachment') a.Parent = car \
         local lv = Instance.new('LinearVelocity') lv.Name = 'Drive' lv.Attachment0 = a \
         lv.MaxForce = math.huge lv.VectorVelocity = Vector3.zero lv.Parent = car \
         car:SetNetworkOwner(player) task.wait(0.5) \
         local seat = Instance.new('Seat') seat.Size = Vector3.new(2, 1, 2) seat.Position = Vector3.new(30, 1.5, 0) seat.Parent = workspace \
         local weld = Instance.new('WeldConstraint') weld.Part0 = car weld.Part1 = seat weld.Parent = car \
         local npc = Instance.new('Model') npc.Name = 'Npc' \
         local root = Instance.new('Part') root.Name = 'HumanoidRootPart' root.Size = Vector3.new(2, 2, 1) \
         root.Position = Vector3.new(36, 2, 0) root.Parent = npc \
         local humanoid = Instance.new('Humanoid') humanoid.Parent = npc npc.PrimaryPart = root npc.Parent = workspace \
         task.wait(0.5) seat:Sit(humanoid) \
         task.wait(1) \
         print('owner', car:GetNetworkOwner() == player, root:GetNetworkOwner() == player) \
         local x0 = car.Position.X task.wait(2) \
         print('server moved', math.floor(car.Position.X - x0 + 0.5) >= 15, math.floor(root.Position.X - x0 + 0.5) >= 15)",
        "local car = workspace:WaitForChild('Car') task.wait(1.5) \
         local x0 = car.Position.X car.Drive.VectorVelocity = Vector3.new(10, 0, 0) task.wait(2) \
         print('client moved', math.floor(car.Position.X - x0 + 0.5) >= 15)",
    );
    let lines = run(&mut s, 300);
    assert!(has(&lines, Peer::Server, "owner true true"), "{lines:#?}");
    assert!(
        has(&lines, Peer::Client(0), "client moved true"),
        "{lines:#?}"
    );
    assert!(
        has(&lines, Peer::Server, "server moved true true"),
        "{lines:#?}"
    );
}

/// A seated rider doesn't double the weight of what they ride: a script on
/// their client holds it up with a `VectorForce` as strong as its weight,
/// and without one it falls as fast as any part.
#[test]
fn a_ridden_part_weighs_what_it_weighs() {
    const RIDE: &str = "local ride = Instance.new('Part') ride.Name = 'Ride' \
         ride.Size = Vector3.new(2, 2, 4) ride.Position = Vector3.new(20, 200, 20) ride.Anchored = true \
         local a = Instance.new('Attachment') a.Parent = ride \
         local seat = Instance.new('Seat') seat.Position = Vector3.new(20, 201.5, 20) seat.CanCollide = false \
         local weld = Instance.new('WeldConstraint') weld.Part0 = ride weld.Part1 = seat weld.Parent = seat \
         ride.Parent = workspace seat.Parent = workspace task.wait(1) \
         seat:Sit(character:WaitForChild('Humanoid')) ride.Anchored = false ride:SetNetworkOwner(player)";
    for (lift, expected) in [("1", "0"), ("0", "-62")] {
        let client = "local player = game:GetService('Players').LocalPlayer \
             local character = player.Character or player.CharacterAdded:Wait() \
             local humanoid = character:WaitForChild('Humanoid') \
             local ride = workspace:WaitForChild('Ride') \
             repeat task.wait() until humanoid.SeatPart and not ride.Anchored \
             local lift = Instance.new('VectorForce') lift.ApplyAtCenterOfMass = true \
             lift.RelativeTo = Enum.ActuatorRelativeTo.World \
             lift.Attachment0 = ride.Attachment lift.Parent = ride \
             lift.Force = Vector3.new(0, ride.AssemblyMass * workspace.Gravity * LIFT, 0) \
             ride.AssemblyLinearVelocity = Vector3.zero \
             for _ = 1, 20 do game:GetService('RunService').Heartbeat:Wait() end \
             print('speed', math.round(ride.AssemblyLinearVelocity.Y))"
            .replace("LIFT", lift);
        let mut s = session(RIDE, &client);
        let lines = run(&mut s, 240);
        let said = lines
            .iter()
            .find(|(p, l)| *p != Peer::Server && l.starts_with("speed"));
        assert_eq!(
            said.map(|(_, l)| l.as_str()),
            Some(format!("speed {expected}").as_str()),
            "lift {lift}: {lines:#?}"
        );
    }
}

/// The walk keys drive a VehicleSeat, read off live Roblox on 2026-12-29:
/// W is throttle 1, S -1, D steer 1, A -1, two keys are both whole (not a
/// normalised pair), and both peers read the same.
#[test]
fn the_walk_keys_drive_a_vehicle_seat_on_both_peers() {
    const WATCH: &str = "local function read() return seat.Throttle, seat.ThrottleFloat, seat.Steer, seat.SteerFloat end ";
    let mut s = session(
        &format!(
            "local seat = Instance.new('VehicleSeat') seat.Name = 'Car' seat.Anchored = true \
             seat.Position = Vector3.new(20, 1, 0) seat.Parent = workspace {WATCH} \
             task.wait(1) seat:Sit(character.Humanoid) \
             while task.wait() do print('at', read()) end"
        ),
        &format!(
            "local seat = workspace:WaitForChild('Car') {WATCH} while task.wait() do print('at', read()) end"
        ),
    );
    run(&mut s, 120);
    let mut hold = |keys: &[(&str, bool)]| {
        for (code, down) in keys {
            let sim = s.sim_mut(Peer::Client(0)).unwrap();
            sim.input(rbx_sim::Input::Key {
                code: (*code).into(),
                down: *down,
            });
        }
        let lines = run(&mut s, 20);
        [Peer::Client(0), Peer::Server].map(|peer| {
            let last = lines
                .iter()
                .rfind(|(p, l)| *p == peer && l.starts_with("at"));
            last.map(|(_, l)| l.replace("-0", "0")).unwrap_or_default()
        })
    };
    for (keys, expected) in [
        (&[("W", true)][..], "at 1 1 0 0"),
        (&[("A", true)], "at 1 1 -1 -1"),
        (&[("W", false)], "at 0 0 -1 -1"),
        (&[("A", false), ("S", true), ("D", true)], "at -1 -1 1 1"),
        (&[("S", false)], "at 0 0 1 1"),
        // Out of the seat with D still held: it's let go of.
        (&[("Space", true)], "at 0 0 0 0"),
    ] {
        assert_eq!(hold(keys), [expected; 2], "{keys:?}");
    }
}

/// A finger on the thumbstick drives as the keys do.
#[test]
fn the_thumbstick_drives_a_vehicle_seat() {
    let mut s = session_on(
        Device {
            touch: true,
            keyboard: false,
            mouse: false,
            gamepad: false,
        },
        "local seat = Instance.new('VehicleSeat') seat.Name = 'Car' seat.Anchored = true \
         seat.Position = Vector3.new(20, 1, 0) seat.Parent = workspace \
         task.wait(1) seat:Sit(character.Humanoid)",
        "local seat = workspace:WaitForChild('Car') \
         while task.wait() do print('at', seat.Throttle, seat.Steer) end",
    );
    run(&mut s, 120);
    let mut finger = |position, phase| {
        let sim = s.sim_mut(Peer::Client(0)).unwrap();
        sim.input(rbx_sim::Input::Touch {
            id: 1,
            position,
            phase,
        });
        let lines = run(&mut s, 10);
        lines.last().map(|(_, l)| l.replace("-0", "0"))
    };
    finger([120.0, 500.0], rbx_sim::Phase::Began);
    let forward = finger([120.0, 440.0], rbx_sim::Phase::Moved);
    assert_eq!(forward.as_deref(), Some("at 1 0"));
    let let_go = finger([120.0, 440.0], rbx_sim::Phase::Ended);
    assert_eq!(let_go.as_deref(), Some("at 0 0"));
}

/// An anchored seat's rider is nobody's to simulate on the server, and
/// jumping off it still frees the seat there.
#[test]
fn jumping_off_an_anchored_seat_frees_it_on_the_server() {
    let mut s = session(
        "local seat = Instance.new('Seat') seat.Anchored = true seat.Position = Vector3.new(20, 1, 0) \
         seat.Parent = workspace local humanoid = character.Humanoid \
         task.wait(1) seat:Sit(humanoid) task.wait(0.5) print('sat', seat.Occupant == humanoid) \
         seat:GetPropertyChangedSignal('Occupant'):Wait() task.wait() print('left', humanoid.Sit, seat.Occupant, seat:FindFirstChild('SeatWeld'), humanoid.SeatPart)",
        "local player = game:GetService('Players').LocalPlayer \
         local character = player.Character or player.CharacterAdded:Wait() \
         local humanoid = character:WaitForChild('Humanoid') \
         humanoid:GetPropertyChangedSignal('SeatPart'):Wait() task.wait(1) humanoid.Jump = true",
    );
    let lines = run(&mut s, 300);
    assert!(has(&lines, Peer::Server, "sat true"), "{lines:#?}");
    assert!(
        has(&lines, Peer::Server, "left false nil nil nil"),
        "{lines:#?}"
    );
}
