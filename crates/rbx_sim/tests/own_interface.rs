//! Our own interface over a running game, and the `rbxnative` API.

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_sim::own::{HostRequest, Own, Style, Together};
use rbx_sim::{conformance, Input, Peer, Session};

fn service(dom: &WeakDom, class: &str) -> Ref {
    let mut roots = dom.root_refs().iter().copied();
    roots
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
        .unwrap_or_else(|| panic!("no {class}"))
}

fn play(own: Own, client: &str) -> Session {
    let mut dom = conformance::bare_place();
    let starter_player = service(&dom, "StarterPlayer");
    let starter = dom.get(starter_player).unwrap().children()[0];
    let local = dom.new_instance("LocalScript", "Client", Some(starter));
    let _ = dom.set_property(local, "Source", Variant::String(client.into()));
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.set_own(own);
    session.start();
    session.join("Player1", -1, None).expect("joins");
    let sim = session.sim_mut(Peer::Client(0)).unwrap();
    sim.set_viewport([1280., 720.]);
    session
}

fn own(style: Style) -> Own {
    Own {
        title: "Test Game".into(),
        version: "1.0".into(),
        platform: "Linux".into(),
        exported: true,
        windowed: true,
        style,
        ..Own::default()
    }
}

fn run(session: &mut Session, frames: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for _ in 0..frames {
        session.step();
        for (_, output) in session.take_output() {
            lines.extend(output.lines().iter().cloned());
        }
    }
    lines
}

fn key(session: &mut Session, code: &str) {
    for down in [true, false] {
        session.sim_mut(Peer::Client(0)).unwrap().input(Input::Key {
            code: code.into(),
            down,
        });
    }
}

fn asked(session: &mut Session) -> Vec<HostRequest> {
    let sim = session.sim_mut(Peer::Client(0)).unwrap();
    sim.take_own_requests()
}

/// The names under the `CoreGui`, and whether one called `name` is there.
fn there(session: &mut Session, name: &str) -> bool {
    let sim = session.sim_mut(Peer::Client(0)).unwrap();
    let dom = sim.dom();
    let mut left = vec![service(&dom, "CoreGui")];
    while let Some(at) = left.pop() {
        let instance = dom.get(at).unwrap();
        if instance.name() == name {
            return true;
        }
        left.extend(instance.children());
    }
    false
}

fn clean(lines: &[String]) {
    let bad = lines
        .iter()
        .find(|l| l.contains("rbxnative.") || l.contains("Error"));
    assert_eq!(bad, None, "{lines:#?}");
}

#[test]
fn escape_opens_and_shuts_the_menu_in_both_styles() {
    for style in [Style::RbxNative, Style::Classic] {
        let mut session = play(
            own(style),
            "rbxnative.CoreGui.MenuOpened:Connect(function() print('up', rbxnative.CoreGui:IsMenuOpen(), game:GetService('GuiService').MenuIsOpen) end) \
             rbxnative.CoreGui.MenuClosed:Connect(function() print('down') end)",
        );
        clean(&run(&mut session, 60));
        assert!(there(&mut session, "MenuButton"));
        assert!(!there(&mut session, "Menu"));
        key(&mut session, "Escape");
        let lines = run(&mut session, 60);
        clean(&lines);
        assert!(lines.iter().any(|l| l.starts_with("up true")), "{lines:?}");
        assert!(there(&mut session, "Menu"));
        key(&mut session, "Escape");
        let lines = run(&mut session, 60);
        clean(&lines);
        assert!(lines.iter().any(|l| l == "down"), "{lines:?}");
        assert!(!there(&mut session, "Menu"));
    }
}

#[test]
fn quitting_asks_first_then_tells_the_host() {
    let mut session = play(own(Style::RbxNative), "");
    run(&mut session, 60);
    key(&mut session, "Escape");
    run(&mut session, 30);
    // From Resume up is the last entry, Quit.
    key(&mut session, "Up");
    key(&mut session, "Return");
    clean(&run(&mut session, 30));
    assert!(there(&mut session, "Question"));
    assert!(!asked(&mut session).contains(&HostRequest::Leave));
    key(&mut session, "Right");
    key(&mut session, "Return");
    clean(&run(&mut session, 5));
    assert!(asked(&mut session).contains(&HostRequest::Leave));
}

#[test]
fn a_game_adds_its_own_entries_pages_and_settings() {
    let mut kept = own(Style::RbxNative);
    kept.kept = serde_json::json!({ "music": 0.25, "mode": "gone" });
    let mut session = play(
        kept,
        r#"
        local gui = rbxnative.CoreGui
        gui:SetTheme({ Accent = Color3.new(1, 0, 0), CornerRadius = 4 })
        print("theme", gui:GetTheme().Accent == Color3.new(1, 0, 0))
        gui:AddMenuItem({ Text = "Shop", Callback = function() print("shop") end })
        gui:AddPage({ Name = "Skins", Order = 1, Build = function(frame) print("page", frame.ClassName) return function() print("gone") end end })
        local music = gui:AddSetting({ Kind = "Slider", Text = "Music", Id = "music", Default = 1, Callback = function(v) print("music", v) end })
        local mode = gui:AddSetting({ Kind = "Choice", Text = "Mode", Id = "mode", Options = { "Easy", "Hard" }, Callback = function() end })
        print("kept", music:Get(), mode:Get())
        music:Set(0.5)
        print("said", select(2, pcall(gui.SetTheme, gui, { Colour = 1 })))
        print("said", select(2, pcall(gui.SetEnabled, gui, "Hotbra", false)))
        gui:Notify({ Title = "Hello", Text = "there", Buttons = { { Text = "OK" } } })
        gui:OpenMenu("Skins")
        task.wait(0.5)
        gui:OpenMenu()
        gui:CloseMenu()
        "#,
    );
    let lines = run(&mut session, 120);
    for wanted in [
        "theme true",
        "kept 0.25 Easy",
        "music 0.25",
        "music 0.5",
        "page ScrollingFrame",
        "gone",
    ] {
        assert!(lines.iter().any(|l| l == wanted), "{wanted}: {lines:#?}");
    }
    let said: Vec<_> = lines.iter().filter(|l| l.starts_with("said")).collect();
    assert!(said[0].contains("Colour is not a theme value"), "{said:?}");
    assert!(said[1].contains("Hotbra is not a part"), "{said:?}");
    assert!(asked(&mut session)
        .iter()
        .any(|r| matches!(r, HostRequest::Save(v) if v["music"] == 0.5)));
}

#[test]
fn a_game_cant_see_the_interface_and_the_menu_takes_the_keys() {
    let mut session = play(
        own(Style::RbxNative),
        "print('hidden', game:GetService('CoreGui')) \
         game:GetService('UserInputService').InputBegan:Connect(function(i, p) print(i.KeyCode.Name, p) end)",
    );
    let lines = run(&mut session, 60);
    assert!(lines.iter().any(|l| l == "hidden nil"), "{lines:?}");
    key(&mut session, "E");
    assert!(run(&mut session, 5).iter().any(|l| l == "E false"));
    key(&mut session, "Escape");
    run(&mut session, 5);
    key(&mut session, "E");
    assert!(run(&mut session, 5).iter().any(|l| l == "E true"));
}

#[test]
fn a_session_without_it_has_no_rbxnative() {
    let mut session = play(own(Style::RbxNative), "print('own', rbxnative ~= nil)");
    assert!(run(&mut session, 30).iter().any(|l| l == "own true"));
    let mut dom = conformance::bare_place();
    let scripts = service(&dom, "ServerScriptService");
    let script = dom.new_instance("Script", "S", Some(scripts));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String("print('own', rbxnative ~= nil)".into()),
    );
    let mut session = Session::new(dom).unwrap();
    session.start();
    assert!(run(&mut session, 30).iter().any(|l| l == "own false"));
}

fn friends(style: Style, server: &str, client: &str, words: &[&str]) -> Session {
    let mut dom = conformance::bare_place();
    let mut add = |parent: Ref, class: &str, source: &str| {
        let script = dom.new_instance(class, class, Some(parent));
        let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    };
    let scripts = service(&conformance::bare_place(), "ServerScriptService");
    let player = service(&conformance::bare_place(), "StarterPlayer");
    let folder = conformance::bare_place().get(player).unwrap().children()[0];
    add(scripts, "Script", server);
    add(folder, "LocalScript", client);
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.set_own(Own {
        mode: "Friends",
        clipboard: true,
        words: words.iter().map(|word| (*word).to_owned()).collect(),
        ..own(style)
    });
    session.start();
    session.join("Player1", -1, None).expect("joins");
    let sim = session.sim_mut(Peer::Client(0)).unwrap();
    sim.set_viewport([1280., 720.]);
    session
}

fn tell(session: &mut Session, state: serde_json::Value) {
    let sim = session.sim_mut(Peer::Client(0)).unwrap();
    sim.set_together(state);
}

#[test]
fn the_page_to_play_together_shows_what_there_is_and_asks_the_host() {
    for style in [Style::RbxNative, Style::Classic] {
        let mut session = friends(
            style,
            "",
            "rbxnative.Multiplayer.Changed:Connect(function(state) print('now', state) end)
            task.wait(0.5)
            rbxnative.CoreGui:OpenMenu('Play together')
            print(rbxnative.Multiplayer:GetMode(), rbxnative.Multiplayer:GetState())",
            &[],
        );
        let alone = serde_json::json!({
            "state": "Alone", "seats": 4, "name": "Ana", "userId": -1, "servers": [],
            "blocked": [{ "userId": 9, "name": "Bo" }],
            "nearby": [{ "name": "Cy's game", "players": 1, "seats": 4, "code": "play1x" }],
        });
        tell(&mut session, alone);
        let lines = run(&mut session, 90);
        clean(&lines);
        assert!(lines.iter().any(|l| l == "Friends Alone"), "{lines:?}");
        for name in ["Let friends in", "Join with an invite", "Cy's game", "Bo"] {
            assert!(there(&mut session, name), "{name}");
        }
        let looked = HostRequest::Together(Together::Look);
        assert!(asked(&mut session).contains(&looked));

        let hosting = serde_json::json!({
            "state": "Hosting", "seats": 4, "invite": "play1y", "name": "Ana",
            "userId": -1, "nearby": [], "servers": [], "blocked": [],
        });
        tell(&mut session, hosting);
        let lines = run(&mut session, 60);
        clean(&lines);
        assert!(lines.iter().any(|l| l == "now Hosting"), "{lines:?}");
        assert!(there(&mut session, "Copy the invite"));
        assert!(!there(&mut session, "Let friends in"));
        assert!(there(&mut session, "TalkButton"));
    }
}

/// Return ends the typing. It once also pressed "Resume", which had the
/// focus since the menu opened.
#[test]
fn a_key_that_ends_typing_presses_nothing() {
    let mut session = friends(
        Style::RbxNative,
        "",
        "local input = game:GetService('UserInputService')
        input.TextBoxFocused:Connect(function() print('typing') end)
        input.TextBoxFocusReleased:Connect(function() print('typed') end)
        task.wait(0.5) rbxnative.CoreGui:OpenMenu('Play together')",
        &[],
    );
    let alone = serde_json::json!({
        "state": "Alone", "seats": 4, "name": "Ana", "userId": -1,
        "servers": [], "blocked": [], "nearby": [],
    });
    tell(&mut session, alone);
    run(&mut session, 90);
    let mut lines = Vec::new();
    // Into the page, down to the address, into its text and out again.
    for code in ["Right", "Down", "Down", "Return", "Return"] {
        key(&mut session, code);
        lines.extend(run(&mut session, 5));
    }
    clean(&lines);
    let typed = |l: &&String| l.starts_with("typ");
    let typed: Vec<&String> = lines.iter().filter(typed).collect();
    assert_eq!(typed, ["typing", "typed"], "{lines:?}");
    run(&mut session, 40);
    assert!(there(&mut session, "Menu"));
}

/// Text goes nowhere until something looks at it, phrases always do.
#[test]
fn others_read_text_only_through_a_filter() {
    let client = "local chat = game:GetService('TextChatService')
        chat.MessageReceived:Connect(function(m) print('got', m.Text) end)
        local general = chat:WaitForChild('TextChannels'):WaitForChild('RBXGeneral')
        task.wait(0.5)
        general:SendAsync('a Darn darning day')";
    let got = |server: &str, words: &[&str]| {
        let lines = run(&mut friends(Style::RbxNative, server, client, words), 240);
        clean(&lines);
        let mut said = lines.iter().filter_map(|l| l.strip_prefix("got "));
        said.next().map(str::to_owned)
    };
    assert_eq!(got("", &[]), None);
    let listed = got("", &["darn"]);
    assert_eq!(listed.as_deref(), Some("a #### darning day"));
    let filter = "rbxnative.Chat:SetFilter(function(text, player)
        return string.upper(text) .. ' ' .. player.UserId
    end)";
    assert_eq!(got(filter, &[]).as_deref(), Some("A DARN DARNING DAY -1"));
    let broken = "rbxnative.Chat:SetFilter(function() return nil end)";
    assert_eq!(got(broken, &["darn"]), None);
}
