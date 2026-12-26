//! The engine limits a game script runs into (the ScriptLimits golden):
//! re-entrancy caps reported through `LogService.MessageOut`, and frames
//! that overrun under wall clock pacing (FrameOverrun).

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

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
    let script = dom.new_instance("Script", "Limits", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    dom
}

/// What the server printed over `frames` frames.
fn run(source: &str, frames: usize) -> Vec<String> {
    let mut session = Session::new(place(source)).expect("the place runs");
    session.start();
    for _ in 0..frames {
        session.step();
    }
    session
        .take_output()
        .into_iter()
        .flat_map(|(_, output)| output.lines().to_vec())
        .collect()
}

#[test]
fn a_defer_chain_stops_at_80_and_says_so() {
    let lines = run(
        r#"
        local logs = {}
        game:GetService("LogService").MessageOut:Connect(function(message, kind)
            table.insert(logs, kind.Name .. " " .. message)
        end)
        local count = 0
        local function again()
            count += 1
            task.defer(again)
        end
        task.defer(again)
        task.wait(0.1)
        print("count", count)
        print("log", logs[1])
        "#,
        20,
    );
    assert!(lines.iter().any(|l| l == "count 80"), "{lines:?}");
    let log = lines.iter().find(|l| l.starts_with("log ")).unwrap();
    assert!(
        log.starts_with(
            "log MessageError Maximum re-entrancy depth (80) exceeded calling task.defer\n    \
             Stack Begin\n    Script 'ServerScriptService.Limits', Line 9 - function again"
        ),
        "{log}"
    );
}

#[test]
fn an_event_firing_itself_stops_at_6() {
    let lines = run(
        r#"
        local fired, changes = 0, 0
        local event = Instance.new("BindableEvent")
        event.Event:Connect(function()
            fired += 1
            event:Fire()
        end)
        event:Fire()
        local value = Instance.new("IntValue")
        value.Changed:Connect(function()
            changes += 1
            value.Value += 1
        end)
        value.Value = 1
        task.wait(0.1)
        print("counts", fired, changes)
        "#,
        20,
    );
    assert!(lines.iter().any(|l| l == "counts 6 6"), "{lines:?}");
    assert!(lines.iter().any(|l| l
        == "Maximum event re-entrancy depth exceeded for BindableEvent.Event when calling \
            anonymous function on line 4 in ServerScriptService.Limits"));
    assert!(lines.iter().any(|l| l
        == "Maximum event re-entrancy depth exceeded for IntValue.Changed when calling \
            anonymous function on line 10 in ServerScriptService.Limits"));
}

#[test]
fn an_overrun_frame_stretches_the_next_step_only() {
    let source = r#"
        local RunService = game:GetService("RunService")
        local seen = {}
        local frame = 0
        RunService.Heartbeat:Connect(function(dt)
            frame += 1
            if frame == 3 then
                local t = os.clock()
                while os.clock() - t < 0.2 do end
            end
            if frame >= 3 and frame <= 5 then
                table.insert(seen, string.format("%.2f", dt))
            end
            if frame == 5 then
                print(table.concat(seen, " "), string.format("%.3f", time()))
            end
        end)
    "#;
    let mut session = Session::new(place(source)).expect("the place runs");
    session.set_pacing(rbx_sim::Pacing::Scripts);
    session.start();
    for _ in 0..6 {
        session.step();
    }
    let lines: Vec<String> = session
        .take_output()
        .into_iter()
        .flat_map(|(_, output)| output.lines().to_vec())
        .collect();
    let line = lines
        .iter()
        .find(|l| l.starts_with("0.02 "))
        .expect("printed");
    // The step after the stall reports its real length; the world moves
    // on 3 frames (7 frames in all by frame 5's Heartbeat: 1+1+1+3+1).
    let parts: Vec<&str> = line.split(' ').collect();
    assert!(parts[1].parse::<f64>().unwrap() >= 0.2, "{line}");
    assert_eq!(parts[3], "0.117", "{line}");
}

/// What the server printed once it printed `done`, stepping `session` at
/// most `steps` times.
fn run_until(session: &mut Session, steps: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for _ in 0..steps {
        session.step();
        lines.extend(
            session
                .take_output()
                .into_iter()
                .flat_map(|(_, output)| output.lines().to_vec()),
        );
        if lines.iter().any(|l| l.starts_with("done")) {
            break;
        }
    }
    lines
}

/// A client whose frames take 30 ms (a busy LocalScript, as a big game's
/// client is) slows the session's frames, not the server's clock: a part
/// dropped on the server falls as far in a wall second as on Roblox. Three
/// goes at it: another process taking the CPU can only make it fall behind.
#[test]
fn a_slow_client_frame_keeps_the_fall_on_the_wall_clock() {
    let mut line = String::new();
    let kept = (0..3).any(|_| {
        line = fall_beside_a_slow_client();
        let parts: Vec<f64> = line
            .split(' ')
            .skip(1)
            .map(|n| n.parse().unwrap())
            .collect();
        let (wall, game, vy) = (parts[0], parts[1], parts[2]);
        // Free fall in Studio: 196.2 stud/s² over the wall second.
        (game / wall - 1.0).abs() < 0.1 && (vy / (-196.2 * wall) - 1.0).abs() < 0.1
    });
    assert!(kept, "{line}");
}

/// `done`, the wall and game seconds the fall took, and its speed after.
fn fall_beside_a_slow_client() -> String {
    let mut dom = place(
        r#"
        task.wait(0.5)
        local p = Instance.new("Part")
        p.Size = Vector3.new(2, 2, 2)
        p.Position = Vector3.new(0, 5000, 0)
        p.Parent = workspace
        p:SetNetworkOwner(nil)
        local t0, g0 = os.clock(), time()
        while os.clock() - t0 < 1 do
            task.wait()
        end
        print(string.format("done %.4f %.4f %.3f", os.clock() - t0, time() - g0, p.AssemblyLinearVelocity.Y))
        "#,
    );
    let starter = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterPlayer"))
        .expect("StarterPlayer");
    let scripts = dom
        .get(starter)
        .unwrap()
        .children()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "StarterPlayerScripts")
        });
    let busy = dom.new_instance("LocalScript", "Busy", scripts);
    let _ = dom.set_property(
        busy,
        "Source",
        Variant::String(
            r#"game:GetService("RunService").Heartbeat:Connect(function()
                local t = os.clock()
                while os.clock() - t < 0.03 do end
            end)"#
                .into(),
        ),
    );
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.set_wall_clock(true);
    session.start();
    session.join("Player1", 1, None).expect("joins");
    let lines = run_until(&mut session, 600);
    lines
        .into_iter()
        .find(|l| l.starts_with("done"))
        .expect("printed")
}

/// On a light place paced like the editor's Local Run, one `task.wait()`
/// is a frame, as in Studio. Compared with the frames the test really got:
/// a virtual machine can wake up 30 ms late from a 16 ms sleep, so 1/60 s
/// on the clock isn't something it can promise.
#[test]
fn task_wait_is_one_frame_on_a_light_place() {
    let mut session = Session::new(place(
        r#"
        task.wait(0.5)
        local waits = {}
        for i = 1, 31 do
            local t = os.clock()
            task.wait()
            waits[i] = os.clock() - t
        end
        table.sort(waits)
        print(string.format("done %.4f", waits[16]))
        "#,
    ))
    .expect("the place runs");
    session.set_wall_clock(true);
    session.start();
    let mut starts = Vec::new();
    let mut lines = Vec::new();
    for _ in 0..600 {
        // From this frame, not from a schedule: catching up would run the
        // next frames back to back.
        std::thread::sleep(std::time::Duration::from_secs_f64(1.0 / 60.0));
        starts.push(std::time::Instant::now());
        lines.extend(run_until(&mut session, 1));
        if lines.iter().any(|l| l.starts_with("done")) {
            break;
        }
    }
    let line = lines
        .iter()
        .find(|l| l.starts_with("done"))
        .expect("printed");
    let median: f64 = line[5..].parse().unwrap();
    let mut frames: Vec<f64> = starts
        .windows(2)
        .rev()
        .take(31)
        .map(|w| (w[1] - w[0]).as_secs_f64())
        .collect();
    frames.sort_by(f64::total_cmp);
    let frame = frames[frames.len() / 2];
    assert!(
        (median / frame - 1.0).abs() < 0.2,
        "{line}, frames of {frame:.4}"
    );
}
