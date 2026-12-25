//! The boundary between the editor and the session's thread: what crosses
//! it keeps the editor's copy of a peer's DataModel what the old in-thread
//! mirror made it, and a session stepped over there runs exactly as one
//! stepped here did.

use std::collections::BTreeMap;

use futures::executor::block_on;
use rbx_dom::{Change, Ref, Variant, WeakDom};
use rbx_sim::replay::Action;
use rbx_sim::{Peer, Session};

use super::super::worker::{Side, Slot, Worker};
use super::super::{changes_between, mirror};
use super::{mirror_shown, snapshots, whole_moves, Frame, McpTree, Step, ViewAsk};

fn service(dom: &WeakDom, class: &str) -> Ref {
    *dom.root_refs()
        .iter()
        .find(|r| dom.get(**r).is_some_and(|i| i.class() == class))
        .expect("the place has it")
}

/// A place whose server makes, moves, drops and unparents instances every
/// frame, and prints as it goes.
fn busy_place() -> WeakDom {
    let mut place = rbx_sim::conformance::bare_place();
    let scripts = service(&place, "ServerScriptService");
    let script = place.new_instance("Script", "Busy", Some(scripts));
    let source = r#"
        local n = 0
        game:GetService("RunService").Heartbeat:Connect(function()
            n += 1
            print("frame", n)
            local part = Instance.new("Part")
            part.Name = "P" .. n
            part.Anchored = true
            part.Position = Vector3.new(n, 10, 0)
            part.Parent = workspace
            local loose = Instance.new("Folder")
            loose.Name = "Loose" .. n
            if n % 3 == 0 then
                workspace["P" .. (n - 1)]:Destroy()
            end
            if n % 4 == 0 then
                part.Parent = nil
            end
        end)
    "#;
    let _ = place.set_property(script, "Source", Variant::String(source.into()));
    place
}

/// Name, class, parent and properties, by instance.
type Tree = BTreeMap<Ref, (String, String, Option<Ref>, BTreeMap<String, Variant>)>;

/// Every instance in `dom`'s tree: name, class, parent and properties
/// (bar `Stats`' rates, engine readings no copy ever got).
fn tree(dom: &WeakDom) -> Tree {
    let mut out = BTreeMap::new();
    let mut stack: Vec<Ref> = dom.root_refs().to_vec();
    while let Some(at) = stack.pop() {
        let Some(instance) = dom.get(at) else {
            continue;
        };
        stack.extend(instance.children().iter().copied());
        let props = (instance.properties().iter())
            .filter(|_| instance.class() != "Stats")
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        let entry = (
            instance.name().to_owned(),
            instance.class().to_owned(),
            dom.parent(at),
            props,
        );
        out.insert(at, entry);
    }
    out
}

fn main_view(peer: Peer) -> ViewAsk {
    ViewAsk {
        slot: Slot::Main,
        peer,
        reset: false,
        input: false,
        perf: false,
        clear_authority: false,
        authority: false,
        leaks: false,
    }
}

fn lines(output: Vec<(Peer, rbx_lua::Output)>) -> Vec<String> {
    output
        .into_iter()
        .flat_map(|(_, output)| output.lines().to_vec())
        .collect()
}

/// `place`'s session on its own thread, the server shown in the main slot,
/// and the editor's copy of the server's DataModel.
fn threaded(place: WeakDom) -> (Worker, WeakDom) {
    let (worker, started) = Worker::spawn(move || {
        let mut session = Session::new(place)?;
        session.start();
        session.server.watch_view_changes();
        let mut side = Side::new(session);
        side.slots = vec![(Slot::Main, Peer::Server)];
        let shown = side.shown(Peer::Server);
        Ok((side, shown))
    });
    let shown = block_on(started)
        .expect("the thread runs")
        .expect("the place runs");
    (worker, shown)
}

fn step(worker: &Worker, target: u64, views: Vec<ViewAsk>) -> Frame {
    let step = Step {
        target,
        most: 4,
        views,
        ..Step::default()
    };
    block_on(worker.ask(move |side| side.step(step))).expect("the thread runs")
}

#[test]
fn a_session_on_its_thread_runs_as_one_stepped_here() {
    let mut here = Session::new(busy_place()).expect("the place runs");
    here.start();
    here.act(Peer::Server, Action::Command("print('acted')".into()));
    for _ in 0..30 {
        here.step();
    }
    let printed_here = lines(here.take_output());

    let (worker, mut copy) = threaded(busy_place());
    worker.post(|side| {
        side.session
            .act(Peer::Server, Action::Command("print('acted')".into()))
    });
    let mut printed = Vec::new();
    let mut frame = 0;
    while frame < 30 {
        let shown = step(&worker, (frame + 4).min(30), vec![main_view(Peer::Server)]);
        frame = shown.status.frame;
        printed.extend(lines(shown.output));
        for view in shown.views {
            assert!(view.reset.is_none(), "the slot was set up at the start");
            let mut snapshots = view.snapshots;
            mirror_shown(&mut copy, &mut snapshots);
        }
    }
    assert_eq!(frame, 30);
    assert_eq!(printed, printed_here);

    // The editor's copy is the server's tree, instance for instance.
    let server = block_on(worker.ask(|side| side.shown(Peer::Server))).expect("the thread runs");
    assert_eq!(tree(&copy), tree(&server));
    assert!(tree(&copy)
        .values()
        .all(|(name, ..)| !name.starts_with("Loose")));
    // The session lives on its thread.
    let on = block_on(worker.ask(|_| std::thread::current().name().map(str::to_owned)));
    assert_eq!(on.expect("the thread runs").as_deref(), Some("local-run"));
}

/// The snapshots take a copy where the old mirror took it: what a script
/// parents to nil leaves the copy, what it never parents or makes at the
/// root level (an `InputObject`) never enters it, even once it changes.
#[test]
fn snapshots_bring_a_copy_where_the_mirror_did() {
    let mut dom = rbx_sim::conformance::bare_place();
    let workspace = service(&dom, "Workspace");
    let kept = dom.new_instance("Part", "Kept", Some(workspace));
    let dropped = dom.new_instance("Part", "Dropped", Some(workspace));
    dom.take_changes();
    let mut old = dom.clone();
    let mut new = dom.clone();

    let _ = dom.set_property(kept, "Transparency", Variant::Float32(0.5));
    let _ = dom.set_name(kept, "Renamed");
    let added = dom.new_instance("Model", "Added", Some(workspace));
    dom.new_instance("Part", "Inside", Some(added));
    let loose = dom.new_instance("Folder", "Loose", None);
    dom.unparent(loose);
    dom.unparent(dropped);
    let gone = dom.new_instance("Part", "Gone", Some(workspace));
    dom.remove(gone);
    let input = dom.new_instance("InputObject", "InputObject", None);
    let changes = dom.take_changes();
    mirror(&dom, &mut old, &changes);
    mirror_shown(&mut new, &mut snapshots(&dom, &changes));
    assert_eq!(tree(&new), tree(&old));

    let _ = dom.set_property(input, "Position", Variant::Float32(1.0));
    let _ = dom.set_property(workspace, "Gravity", Variant::Float32(10.0));
    let changes = dom.take_changes();
    mirror(&dom, &mut old, &changes);
    mirror_shown(&mut new, &mut snapshots(&dom, &changes));
    assert_eq!(tree(&new), tree(&old));
    assert!(new.get(input).is_none());
    assert!(new.get(loose).is_none() && new.get(dropped).is_none());
    assert_eq!(new.get(kept).map(|i| i.name()), Some("Renamed"));
}

/// Prompt cards and chat bubbles hang in a `CoreGui` the run itself makes:
/// it reaches the shown copy, unlike the other services a script asks for.
#[test]
fn what_the_run_puts_in_core_gui_is_shown() {
    let mut dom = rbx_sim::conformance::bare_place();
    dom.take_changes();
    let mut copy = dom.clone();
    let core = dom.new_instance("CoreGui", "CoreGui", None);
    let screen = dom.new_instance("ScreenGui", "ProximityPrompts", Some(core));
    let changes = dom.take_changes();
    mirror_shown(&mut copy, &mut snapshots(&dom, &changes));
    let card = dom.new_instance("BillboardGui", "Prompt", Some(screen));
    let changes = dom.take_changes();
    mirror_shown(&mut copy, &mut snapshots(&dom, &changes));
    assert_eq!(copy.parent(card), Some(screen));
    assert_eq!(copy.parent(screen), Some(core));
}

/// A folder a script keeps aside takes its parts out of the picture, which
/// hears of each one, and brings them all back when it returns, whatever
/// frame that is.
#[test]
fn a_folder_kept_aside_leaves_and_returns_with_its_parts() {
    let mut dom = rbx_sim::conformance::bare_place();
    let workspace = service(&dom, "Workspace");
    let far = dom.new_instance("Folder", "Far", Some(workspace));
    let inner = dom.new_instance("Model", "Inner", Some(far));
    let wall = dom.new_instance("Part", "Wall", Some(inner));
    dom.take_changes();
    let mut copy = dom.clone();

    dom.unparent(far);
    let changes = whole_moves(&dom, dom.changes().to_vec());
    dom.take_changes();
    mirror_shown(&mut copy, &mut snapshots(&dom, &changes));
    assert_eq!(tree(&copy), tree(&dom));
    assert!(copy.get(wall).is_none());
    for gone in [inner, wall] {
        assert!(changes.contains(&Change::Removed(gone)));
    }

    dom.set_parent(far, Some(workspace));
    let changes = whole_moves(&dom, dom.changes().to_vec());
    dom.take_changes();
    mirror_shown(&mut copy, &mut snapshots(&dom, &changes));
    assert_eq!(tree(&copy), tree(&dom));
    assert!(copy.get(wall).is_some());
}

/// Switching the shown peer hands over its whole DataModel, with the
/// changes that turn what showed into it.
#[test]
fn a_view_switch_hands_over_the_new_peers_tree() {
    let (worker, shown) = threaded(busy_place());
    step(&worker, 4, vec![main_view(Peer::Server)]);
    let mut ask = main_view(Peer::Server);
    ask.reset = true;
    let frame = step(&worker, 8, vec![ask]);
    let view = frame.views.into_iter().next().expect("the view came");
    let dom = view.reset.expect("a resync hands the tree over");
    let server = block_on(worker.ask(|side| side.shown(Peer::Server))).expect("the thread runs");
    assert_eq!(tree(&dom), tree(&server));
    // The changes turn the copy as it was asked for into the new one.
    let at_ask = block_on(worker.ask(|side| side.slots.clone())).expect("the thread runs");
    assert_eq!(at_ask, vec![(Slot::Main, Peer::Server)]);
    assert!(!view.changes.is_empty());
    assert!(changes_between(&shown, &dom).len() >= view.changes.len());
}

/// MCP's copy of a tree the editor doesn't show: whole on the first frame
/// asking for it, then only the frame's changes, and the copy kept that way
/// stays the session's tree while the server makes, moves and drops
/// instances every frame. A view resync hands it over whole again.
#[test]
fn mcp_trees_come_whole_once_then_as_changes() {
    let (worker, _) = threaded(busy_place());
    let ask = |target: u64, reset: bool| {
        let mut view = main_view(Peer::Server);
        view.reset = reset;
        let step = Step {
            target,
            most: 4,
            views: vec![view],
            mcp: vec![Peer::Server],
            ..Step::default()
        };
        block_on(worker.ask(move |side| side.step(step))).expect("the thread runs")
    };
    let whole = |frame: &Frame| matches!(frame.mcp.as_slice(), [(Peer::Server, McpTree::Whole(_))]);

    let mut trees = Vec::new();
    for target in (4..=40).step_by(4) {
        let mut frame = ask(target, false);
        assert_eq!(whole(&frame), target == 4, "frame {target}");
        trees = McpTree::apply(trees, std::mem::take(&mut frame.mcp));
    }
    let server = block_on(worker.ask(|side| side.shown(Peer::Server))).expect("the thread runs");
    assert_eq!(tree(&trees[0].1), tree(&server));
    assert!(server
        .root_refs()
        .iter()
        .any(|r| server.get(*r).is_some_and(|i| i.class() == "Workspace")));

    let frame = ask(44, true);
    assert!(whole(&frame), "a resync starts the copy over");
    // Not asked for: the editor drops its copy, and the next ask starts
    // over with a whole tree.
    let frame = block_on(worker.ask(|side| {
        side.step(Step {
            target: 48,
            most: 4,
            ..Step::default()
        })
    }))
    .expect("the thread runs");
    assert!(McpTree::apply(trees, frame.mcp).is_empty());
    assert!(whole(&ask(52, false)));
}

/// A dropped `Worker` ends its thread once the jobs it was given ran;
/// replies to them still come.
#[test]
fn dropping_the_worker_lets_its_jobs_finish() {
    let (worker, _) = threaded(rbx_sim::conformance::bare_place());
    let stopped = worker.ask(|side| {
        side.session.shutdown();
        side.session.time()
    });
    drop(worker);
    assert!(block_on(stopped).is_ok());
}
