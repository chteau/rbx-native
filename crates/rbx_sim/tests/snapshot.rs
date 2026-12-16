//! Snapshot and restore of a running session: the DataModels, the
//! DataStores and the MemoryStores go back, the scripts keep running.

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_sim::replay::Action;
use rbx_sim::{conformance, Peer, Session};

mod common;

const SERVER: &str = "
local ds = game:GetService('DataStoreService'):GetDataStore('S')
local ms = game:GetService('MemoryStoreService'):GetHashMap('M')
ds:SetAsync('k', 1)
ms:SetAsync('k', 1, 600)
local queue = game:GetService('MemoryStoreService'):GetQueue('Q', 30)
queue:AddAsync('job', 600)
local box = Instance.new('Part')
box.Name = 'Box'
box.Anchored = true
box.Parent = workspace
game.ReplicatedStorage.Ping.OnServerEvent:Connect(function()
	box:Destroy()
	local extra = Instance.new('Folder')
	extra.Name = 'Extra'
	extra.Parent = workspace
	ds:SetAsync('k', 2)
	ms:SetAsync('k', 2, 600)
	queue:ReadAsync(1, false, 0)
	workspace:SetAttribute('Score', 5)
	print('pinged')
end)
";

/// The DataStore key, the hash map key and how
/// many queue items are visible: a read hides one.
const READ_STORES: &str = "local ms = game:GetService('MemoryStoreService') print('stores', \
    game:GetService('DataStoreService'):GetDataStore('S'):GetAsync('k'), \
    ms:GetHashMap('M'):GetAsync('k'), ms:GetQueue('Q'):GetSizeAsync(true))";

fn service(dom: &WeakDom, class: &str) -> Ref {
    dom.root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
        .unwrap_or_else(|| panic!("no {class}"))
}

fn place() -> WeakDom {
    let mut dom = conformance::bare_place();
    let sss = service(&dom, "ServerScriptService");
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(SERVER.into()));
    let rs = service(&dom, "ReplicatedStorage");
    dom.new_instance("RemoteEvent", "Ping", Some(rs));
    dom.take_changes();
    dom
}

fn session(players: usize) -> Session {
    let mut session = Session::new(place()).expect("the place runs");
    session.start();
    for n in 1..=players {
        session
            .join(&format!("Player{n}"), -(n as i64), None)
            .expect("joins");
    }
    session
}

/// `workspace.<name>` in `peer`'s DataModel.
fn in_workspace(session: &Session, peer: Peer, name: &str) -> Option<Ref> {
    let dom = session.sim(peer).unwrap().dom();
    let workspace = service(&dom, "Workspace");
    dom.get(workspace)?
        .children()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.name() == name))
}

fn run(session: &mut Session, frames: usize, lines: &mut Vec<(Peer, String)>) {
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
}

/// Fires Ping from the client and makes a folder only the client has.
fn play_on(session: &mut Session) {
    session.act(
        Peer::Client(0),
        Action::Command("game.ReplicatedStorage.Ping:FireServer()".into()),
    );
    session.act(
        Peer::Client(0),
        Action::Command(
            "local f = Instance.new('Folder') f.Name = 'Mine' f.Parent = workspace".into(),
        ),
    );
}

fn stores_read(session: &mut Session, lines: &mut Vec<(Peer, String)>) -> String {
    lines.clear();
    session.act(Peer::Server, Action::Command(READ_STORES.into()));
    run(session, 10, lines);
    lines
        .iter()
        .find(|(peer, line)| *peer == Peer::Server && line.starts_with("stores"))
        .map(|(_, line)| line.clone())
        .unwrap_or_else(|| panic!("{lines:#?}"))
}

#[test]
fn a_restore_puts_the_game_and_its_stores_back_and_scripts_keep_running() {
    let mut s = session(1);
    let mut lines = Vec::new();
    run(&mut s, 90, &mut lines);
    let server_box = in_workspace(&s, Peer::Server, "Box").expect("the server made Box");
    assert!(in_workspace(&s, Peer::Client(0), "Box").is_some());
    let snapshot = s.snapshot("a").unwrap();
    assert_eq!(snapshot.players(), 1);

    for round in 0..2 {
        lines.clear();
        play_on(&mut s);
        run(&mut s, 30, &mut lines);
        assert!(
            lines.contains(&(Peer::Server, "pinged".into())),
            "round {round}: {lines:#?}"
        );
        assert!(in_workspace(&s, Peer::Server, "Box").is_none());
        assert!(in_workspace(&s, Peer::Server, "Extra").is_some());
        assert!(in_workspace(&s, Peer::Client(0), "Mine").is_some());
        assert_eq!(stores_read(&mut s, &mut lines), "stores 2 2 0");

        let restored = s.restore("a", &snapshot).unwrap();
        assert!(
            restored.server_edits > 0 && restored.client_edits > 0,
            "{restored:?}"
        );
        assert!(restored.stores.data_stores && restored.stores.memory_stores);
        assert!(restored.now > restored.taken);
        run(&mut s, 30, &mut lines);

        // The same Box, by id, on both sides; what came after is gone.
        assert_eq!(in_workspace(&s, Peer::Server, "Box"), Some(server_box));
        assert_eq!(in_workspace(&s, Peer::Client(0), "Box"), Some(server_box));
        for peer in [Peer::Server, Peer::Client(0)] {
            assert!(in_workspace(&s, peer, "Extra").is_none(), "{peer:?}");
            assert!(in_workspace(&s, peer, "Mine").is_none(), "{peer:?}");
        }
        assert_eq!(stores_read(&mut s, &mut lines), "stores 1 1 1");
    }
}

#[test]
fn a_restore_needs_the_same_players() {
    let mut s = session(1);
    let mut lines = Vec::new();
    run(&mut s, 30, &mut lines);
    let snapshot = s.snapshot("a").unwrap();
    s.join("Player2", -2, None).expect("joins");
    run(&mut s, 30, &mut lines);
    let refused = s.restore("a", &snapshot).unwrap_err();
    assert!(refused.contains("same players"), "{refused}");
    s.forget_snapshot("a").unwrap();
}
