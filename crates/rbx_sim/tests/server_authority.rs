//! Server Authority in a Local Run (`Workspace.AuthorityMode` `Server`):
//! the client predicting its character ahead of the server, the server's
//! state rolling it back, and the script API, across the simulated link.

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_sim::link::{Network, Way};
use rbx_sim::{conformance, Input, Peer, Session};

fn service(dom: &WeakDom, class: &str) -> Ref {
    dom.root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
        .unwrap_or_else(|| panic!("no {class}"))
}

/// A bare place, Server Authority on unless `automatic`, with a server
/// Script and a LocalScript in StarterPlayerScripts.
fn place(server: &str, client: &str, automatic: bool) -> WeakDom {
    let mut dom = conformance::bare_place();
    if !automatic {
        conformance::set_server_authority(&mut dom);
    }
    let sss = service(&dom, "ServerScriptService");
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(server.into()));
    let starter_player = service(&dom, "StarterPlayer");
    let starter = dom.get(starter_player).unwrap().children()[0];
    let local = dom.new_instance("LocalScript", "Client", Some(starter));
    let _ = dom.set_property(local, "Source", Variant::String(client.into()));
    dom.take_changes();
    dom
}

fn even(latency: f64) -> Network {
    let way = Way {
        latency,
        jitter: 0.0,
        loss: 0.0,
    };
    Network { down: way, up: way }
}

struct Run {
    session: Session,
    lines: Vec<(Peer, String)>,
}

impl Run {
    fn new(dom: WeakDom, network: Network) -> Run {
        let mut session = Session::new(dom).expect("the place runs");
        session.set_network(network);
        session.start();
        session.join("Player1", -1, None).expect("joins");
        Run {
            session,
            lines: Vec::new(),
        }
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.session.step();
            for (peer, output) in self.session.take_output() {
                self.lines
                    .extend(output.lines().iter().map(|l| (peer, l.clone())));
            }
        }
    }

    fn printed(&self, peer: Peer, prefix: &str) -> Vec<String> {
        self.lines
            .iter()
            .filter(|(p, _)| *p == peer)
            .filter_map(|(_, l)| l.strip_prefix(prefix).map(|r| r.trim().to_owned()))
            .collect()
    }

    fn root_z(&self, peer: Peer) -> f32 {
        let sim = self.session.sim(peer).unwrap();
        let (player, _) = self.session.clients[0].sim.local_player().unwrap();
        let dom = sim.dom();
        let Some(Variant::Ref(character)) = dom.get(player).unwrap().properties().get("Character")
        else {
            panic!("no character")
        };
        let root = dom
            .get(*character)
            .unwrap()
            .children()
            .iter()
            .copied()
            .find(|c| dom.get(*c).is_some_and(|i| i.name() == "HumanoidRootPart"))
            .unwrap();
        match dom.get(root).unwrap().properties().get("CFrame") {
            Some(Variant::CFrame(cf)) => cf.position.z,
            _ => panic!("no CFrame"),
        }
    }
}

const STATUS: &str = r#"
local RunService = game:GetService("RunService")
local player = game:GetService("Players").LocalPlayer or game:GetService("Players"):GetPlayers()[1]
    or game:GetService("Players").PlayerAdded:Wait()
local character = player.Character or player.CharacterAdded:Wait()
local root = character:WaitForChild("HumanoidRootPart")
task.wait(1)
print("status", RunService:GetPredictionStatus(root).Name, RunService:GetPredictionStatus(workspace.Baseplate).Name)
"#;

#[test]
fn prediction_status_follows_the_authority_mode() {
    let mut run = Run::new(place(STATUS, STATUS, false), Network::default());
    run.frames(180);
    assert_eq!(
        run.printed(Peer::Server, "status"),
        ["Authoritative Authoritative"]
    );
    assert_eq!(run.printed(Peer::Client(0), "status"), ["Predicted None"]);

    let mut run = Run::new(place(STATUS, STATUS, true), Network::default());
    run.frames(180);
    assert_eq!(run.printed(Peer::Server, "status"), ["None None"]);
    assert_eq!(run.printed(Peer::Client(0), "status"), ["None None"]);
}

#[test]
fn the_client_runs_ahead_by_its_uplink_and_the_server_walks_its_inputs() {
    let mut run = Run::new(place("", "", false), even(0.1));
    run.frames(150);
    // The client's frames are the server's, 9 ahead: the 6 its inputs take
    // and the 3 frame margin.
    let ahead = run.session.clients[0].sim.frame() - run.session.server.frame();
    assert_eq!(ahead, 9);

    run.session.input(
        0,
        Input::Key {
            code: "W".into(),
            down: true,
        },
    );
    run.frames(60);
    let (client, server) = (run.root_z(Peer::Client(0)), run.root_z(Peer::Server));
    // The server ran the same inputs on the same frames: it trails by the
    // 9 frames the client is ahead, 16 studs/s × 0.15 s.
    assert!(
        (2.0..3.0).contains(&(server - client)),
        "client z {client}, server z {server}"
    );
    // Walking is predicted right: nothing was rolled back.
    assert!(run.printed(Peer::Client(0), "mis").is_empty());
}

/// A client script logging what Server Authority lets scripts see of a
/// correction: Rollback, Misprediction, and a bound function run again.
const WATCH: &str = r#"
    local RunService = game:GetService("RunService")
    RunService:BindToSimulation(function()
        if RunService:IsResimulating() then
            print("seen resimulating")
        end
    end, Enum.StepFrequency.Hz60)
    RunService.Rollback:Connect(function()
        print("seen rollback")
    end)
    RunService.Misprediction:Connect(function()
        print("seen misprediction")
    end)
"#;

const CHARACTER: &str = r#"
    local Players = game:GetService("Players")
    local RunService = game:GetService("RunService")
    local player = Players:GetPlayers()[1] or Players.PlayerAdded:Wait()
    local character = player.Character or player.CharacterAdded:Wait()
    local root = character:WaitForChild("HumanoidRootPart")
    task.wait(1.5)
"#;

/// Runs `server` against the watching client and checks the client's
/// character ends up 20 studs further along z, as the server put it, with
/// nothing seen by its scripts.
fn lands_unseen(server: &str) {
    let mut run = Run::new(place(server, WATCH, false), even(0.05));
    run.frames(60);
    let before = run.root_z(Peer::Client(0));
    run.frames(90);
    assert!(
        run.printed(Peer::Client(0), "seen").is_empty(),
        "{:?}",
        run.lines
    );
    let after = run.root_z(Peer::Client(0));
    assert!((after - before - 20.0).abs() < 1.0, "{before} -> {after}");
}

#[test]
fn a_server_script_teleport_lands_unseen() {
    // The golden's `teleport.*`: the character moves, no Rollback, no
    // Misprediction, nothing resimulated.
    lands_unseen(&format!(
        "{CHARACTER}\nroot.CFrame += Vector3.new(0, 0, 20)"
    ));
}

#[test]
fn a_server_only_simulation_change_is_corrected_unseen() {
    // A server binding the client doesn't run pushes the character: the
    // client finds out a round trip later and goes back to the server's
    // state, as the golden's `impulse.*` and `push.*`.
    lands_unseen(&format!(
        "{CHARACTER}
        local done = false
        RunService:BindToSimulation(function()
            if not done then
                done = true
                root.CFrame += Vector3.new(0, 0, 20)
            end
        end, Enum.StepFrequency.Hz60)"
    ));
}

#[test]
fn a_client_only_push_is_put_back() {
    // The golden's `push_client_dz_*`: a client binding moves its own
    // character 3 studs, it shows at once, and the server's state puts it
    // back.
    let client = r#"
        local RunService = game:GetService("RunService")
        local player = game:GetService("Players").LocalPlayer
        local root = (player.Character or player.CharacterAdded:Wait()):WaitForChild("HumanoidRootPart")
        task.wait(1.5)
        local start = root.Position.Z
        local done = false
        RunService:BindToSimulation(function()
            if not done then
                done = true
                root.CFrame += Vector3.new(0, 0, 3)
            end
        end, Enum.StepFrequency.Hz60)
        task.wait(2 / 60)
        print("soon", math.floor((root.Position.Z - start) * 10 + 0.5) / 10)
        task.wait(40 / 60)
        print("later", math.floor((root.Position.Z - start) * 10 + 0.5) / 10)
    "#;
    let mut run = Run::new(place("", client, false), even(1.0 / 120.0));
    run.frames(220);
    assert_eq!(run.printed(Peer::Client(0), "soon"), ["3"]);
    assert_eq!(run.printed(Peer::Client(0), "later"), ["0"]);
}

/// Rows of `ours` off from `golden` (a ServerAuthority recording), the
/// link's own rows (the client's ping and lead) within the recording's
/// spread.
fn off(golden: &serde_json::Value, ours: &serde_json::Value) -> Vec<String> {
    off_in("ServerAuthority", golden, ours)
}

fn off_in(name: &str, golden: &serde_json::Value, ours: &serde_json::Value) -> Vec<String> {
    let mut off: Vec<String> = ["_client_ping", "_client_time_ahead"]
        .into_iter()
        .filter(|field| !golden["result"][field].is_null())
        .filter(|field| {
            let (roblox, mine) = (golden["result"][field].as_f64(), ours[field].as_f64());
            let spread = golden["spread"][field].as_f64().unwrap_or(0.0);
            !matches!((roblox, mine), (Some(r), Some(m)) if (r - m).abs() <= spread)
        })
        .map(|field| {
            format!(
                "{field}: roblox {} ours {}",
                golden["result"][field], ours[field]
            )
        })
        .collect();
    let test = conformance::TESTS.iter().find(|t| t.name == name).unwrap();
    off.extend(
        conformance::compare(test, golden, ours)
            .into_iter()
            .filter(|r| !r.pass && r.gap.is_none())
            .map(|r| format!("{}: roblox {} ours {}", r.field, r.golden, r.ours)),
    );
    off
}

#[test]
fn matches_the_recorded_golden_across_a_like_link() {
    // The golden's client had a 1 to 2 frame round trip to the server.
    let only = vec!["ServerAuthority".to_owned()];
    let ours = conformance::run_on_network(600.0, &only, even(1.0 / 120.0)).expect("runs");
    let golden = conformance::golden("ServerAuthority").expect("golden");
    let off = off(&golden, &ours["ServerAuthority"]);
    assert!(off.is_empty(), "{off:#?}");
}

#[test]
fn matches_the_recording_behind_the_network_simulator() {
    // The same test recorded with Sober behind 50 ms each way
    // (`record_goldens --latency 50`, slirp4netns and netem): an 8 frame
    // round trip with the link's own, and the client 11 frames ahead. The
    // same link here (half a frame each way on top) gives the same.
    let only = vec!["ServerAuthority".to_owned()];
    let ours = conformance::run_on_network(600.0, &only, even(0.05 + 1.0 / 120.0)).expect("runs");
    let golden: serde_json::Value =
        serde_json::from_str(include_str!("data/server_authority_latency50.json"))
            .expect("recording");
    let off = off(&golden, &ours["ServerAuthority"]);
    assert!(off.is_empty(), "{off:#?}");
}

/// One of the Server Authority goldens beyond the first, across the same
/// like link.
fn matches_golden(name: &str) {
    let only = vec![name.to_owned()];
    let ours = conformance::run_on_network(600.0, &only, even(1.0 / 120.0)).expect("runs");
    let golden = conformance::golden(name).expect("golden");
    let off = off_in(name, &golden, &ours[name]);
    assert!(off.is_empty(), "{off:#?}");
}

#[test]
fn the_radius_reaches_a_part_as_it_grows() {
    // The PredictionRadius golden: from nothing, 4 studs a second. Its
    // timelines are wall-clock rates that differ pass to pass, so this
    // checks the shape: a loose part 14 studs out isn't predicted at first
    // and is 5 seconds in.
    let server = r#"
        local Players = game:GetService("Players")
        local player = Players:GetPlayers()[1] or Players.PlayerAdded:Wait()
        local character = player.Character or player.CharacterAdded:Wait()
        local root = character:WaitForChild("HumanoidRootPart")
        task.wait(0.2)
        local part = Instance.new("Part")
        part.Name = "Far"
        part.Size = Vector3.new(1, 1, 1)
        part.Position = root.Position + Vector3.new(14, 0, 0)
        part.Parent = workspace
    "#;
    let client = r#"
        local RunService = game:GetService("RunService")
        local part = workspace:WaitForChild("Far")
        task.wait(1)
        print("first", RunService:GetPredictionStatus(part).Name)
        task.wait(4)
        print("later", RunService:GetPredictionStatus(part).Name)
    "#;
    let mut run = Run::new(place(server, client, false), even(1.0 / 120.0));
    run.frames(420);
    assert_eq!(run.printed(Peer::Client(0), "first"), ["None"]);
    assert_eq!(run.printed(Peer::Client(0), "later"), ["Predicted"]);
}

#[test]
fn predicted_attributes_match_their_golden() {
    matches_golden("PredictedAttributes");
}

#[test]
fn instance_stitching_matches_its_golden() {
    matches_golden("InstanceStitching");
}
