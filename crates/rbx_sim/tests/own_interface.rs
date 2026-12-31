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

/// A game on a server with logins and an AI, one player in it.
fn online(style: Style, server: &str, client: &str) -> Session {
    let mut dom = conformance::bare_place();
    let scripts = service(&dom, "ServerScriptService");
    let player = service(&dom, "StarterPlayer");
    let folder = dom.get(player).unwrap().children()[0];
    for (parent, class, source) in [(scripts, "Script", server), (folder, "LocalScript", client)] {
        let script = dom.new_instance(class, class, Some(parent));
        let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    }
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.set_own(Own {
        mode: "Server",
        logins: vec!["Google".into(), "Apple".into()],
        ai: "Echo Inc.".into(),
        ..own(style)
    });
    session.start();
    session.join("Player1", 7, None).expect("joins");
    let sim = session.sim_mut(Peer::Client(0)).unwrap();
    sim.set_viewport([1280., 720.]);
    session
}

fn say(session: &mut Session, said: serde_json::Value) {
    session.tell_server(&serde_json::json!({ "said": [said] }));
}

#[test]
fn a_player_logs_in_on_a_page_and_scripts_learn_only_that() {
    for style in [Style::RbxNative, Style::Classic] {
        let mut session = online(
            style,
            "rbxnative.Account.Changed:Connect(function(player)
                print('server', player.UserId, rbxnative.Account:GetProviders(player)[1])
            end)
            game.Players.PlayerAdded:Connect(function(player)
                task.wait(1)
                print('first', rbxnative.Account:IsLoggedIn(player))
                rbxnative.Account:Prompt(player)
            end)",
            "rbxnative.Account.Changed:Connect(function()
                print('client', rbxnative.Account:GetProvider())
            end)",
        );
        let guest = serde_json::json!({
            "what": "Status", "user": 7, "logins": [], "privacy": "https://example.com/privacy",
        });
        say(&mut session, guest);
        let lines = run(&mut session, 180);
        clean(&lines);
        assert!(lines.iter().any(|l| l == "first false"), "{lines:?}");
        for name in [
            "Continue with Google",
            "Continue with Apple",
            "Privacy policy",
        ] {
            assert!(there(&mut session, name), "{name}");
        }

        // A link the player didn't ask for just now opens nothing.
        let url = "https://play.example.com/login/abc";
        let browser = serde_json::json!({
            "what": "Step", "user": 7, "step": "Browser", "login": "Google", "url": url,
        });
        say(&mut session, browser);
        clean(&run(&mut session, 30));
        assert!(there(&mut session, "The six digits"));
        assert!(!asked(&mut session).contains(&HostRequest::Open(url.into())));

        let choose = serde_json::json!({
            "what": "Step", "user": 7, "step": "Choose", "login": "Google",
        });
        say(&mut session, choose);
        clean(&run(&mut session, 30));
        assert!(there(&mut session, "Keep the account's"));
        assert!(there(&mut session, "Keep this device's"));

        let linked = serde_json::json!({ "what": "Status", "user": 7, "logins": ["Google"] });
        say(&mut session, linked);
        let done = serde_json::json!({ "what": "Step", "user": 7, "step": "Idle", "why": "Done" });
        say(&mut session, done);
        let lines = run(&mut session, 30);
        clean(&lines);
        assert!(lines.iter().any(|l| l == "server 7 Google"), "{lines:?}");
        assert!(lines.iter().any(|l| l == "client Google"), "{lines:?}");
        assert!(there(&mut session, "Log out"));
        assert!(there(&mut session, "Delete my account"));
        assert!(!there(&mut session, "Continue with Google"));
    }
}

#[test]
fn deleting_waits_for_every_script_to_have_done_it() {
    let mut session = online(
        Style::RbxNative,
        "local tries = 0
        rbxnative.Account.Deleting:Connect(function(id)
            tries += 1
            task.wait(0.1)
            if tries == 1 then error('the store is busy') end
            print('deleted', id)
        end)",
        "",
    );
    run(&mut session, 30);
    let delete = serde_json::json!({ "what": "Delete", "user": 9 });
    let said = |session: &mut Session| -> Vec<serde_json::Value> {
        let requests = session.take_server_requests().into_iter();
        let mine = requests.filter(|request| request.name == "Deleted");
        mine.map(|request| request.value).collect()
    };
    say(&mut session, delete.clone());
    let lines = run(&mut session, 60);
    assert!(lines.iter().any(|l| l.contains("the store is busy")));
    assert!(said(&mut session).is_empty(), "asked again later");
    say(&mut session, delete);
    let lines = run(&mut session, 60);
    assert!(lines.iter().any(|l| l == "deleted 9"), "{lines:?}");
    let done = said(&mut session);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0]["done"], true);
}

#[test]
fn a_player_is_asked_about_the_ai_and_can_report_what_it_wrote() {
    let mut session = online(
        Style::RbxNative,
        "rbxnative.AI.Reported:Connect(function(player, text) print('told', player.Name, text) end)",
        "task.wait(1.5)
        print('may', rbxnative.AI:IsAvailable())
        print('reported', rbxnative.AI:Report('Hello there'), rbxnative.AI:Report('never said'))",
    );
    run(&mut session, 30);
    say(
        &mut session,
        serde_json::json!({ "what": "Ask", "user": 7 }),
    );
    clean(&run(&mut session, 20));
    assert!(there(&mut session, "Notice"));
    let answer = serde_json::json!({ "what": "Answer", "user": 7, "text": "Hello there" });
    say(&mut session, answer);
    let lines = run(&mut session, 120);
    clean(&lines);
    assert!(lines.iter().any(|l| l == "may true"), "{lines:?}");
    assert!(
        lines.iter().any(|l| l == "reported true false"),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l == "told Player1 Hello there"),
        "{lines:?}"
    );
    say(
        &mut session,
        serde_json::json!({ "what": "Agreed", "user": 7, "yes": false }),
    );
    clean(&run(&mut session, 20));
}

/// Alone or among friends there is no server, so neither is there.
#[test]
fn without_a_server_there_are_no_logins_and_no_ai() {
    let mut session = play(
        own(Style::RbxNative),
        "local writer = Instance.new('TextGenerator')
        print('none', rbxnative.Account:IsAvailable(), rbxnative.Account:IsLoggedIn(), rbxnative.AI:IsAvailable())
        print('fails', not pcall(writer.GenerateTextAsync, writer, { UserPrompt = 'hi' }))",
    );
    let lines = run(&mut session, 60);
    clean(&lines);
    assert!(
        lines.iter().any(|l| l == "none false false false"),
        "{lines:?}"
    );
    assert!(lines.iter().any(|l| l == "fails true"), "{lines:?}");
}

/// What the names over heads say, with how much of its bar is full.
fn names(session: &mut Session) -> Vec<(String, Option<f32>)> {
    let sim = session.sim_mut(Peer::Client(0)).unwrap();
    let dom = sim.dom();
    let core = dom.get(service(&dom, "CoreGui")).unwrap();
    let named = |of: &[Ref], class: &str| -> Vec<Ref> {
        let all = of.iter().copied();
        all.filter(|r| dom.get(*r).is_some_and(|i| i.class() == class))
            .collect()
    };
    let screens = named(core.children(), "ScreenGui");
    let Some(screen) = screens
        .into_iter()
        .find(|r| dom.get(*r).unwrap().name() == "Names")
    else {
        return Vec::new();
    };
    let labels = named(dom.get(screen).unwrap().children(), "BillboardGui");
    let read = |label: Ref| {
        let parts = dom.get(label).unwrap().children().to_vec();
        let text = named(&parts, "TextLabel")[0];
        let text = match dom.get(text).unwrap().properties().get("Text") {
            Some(Variant::String(text)) => text.clone(),
            _ => String::new(),
        };
        let bar = dom.get(named(&parts, "Frame")[0]).unwrap();
        let hidden = matches!(bar.properties().get("Visible"), Some(Variant::Bool(false)));
        let fill = dom.get(named(bar.children(), "Frame")[0]).unwrap();
        let full = match fill.properties().get("Size") {
            Some(Variant::UDim2(size)) => size.x.scale,
            other => panic!("{other:?}"),
        };
        (text, (!hidden).then_some(full))
    };
    labels.into_iter().map(read).collect()
}

/// A guard ahead of the player, whom `rbxnative` shows as the Humanoid says.
#[test]
fn a_name_stands_over_anybody_with_a_humanoid() {
    let guard = "
        local player = game:GetService('Players').LocalPlayer
        local root = (player.Character or player.CharacterAdded:Wait()):WaitForChild('HumanoidRootPart')
        local guard = Instance.new('Model')
        guard.Name = 'Guard'
        local head = Instance.new('Part')
        head.Name, head.Anchored, head.Size = 'Head', true, Vector3.one
        head.Position = root.Position + Vector3.new(0, 3, -10)
        head.Parent = guard
        local humanoid = Instance.new('Humanoid')
        humanoid.Parent = guard
        guard.Parent = workspace
        task.wait(1)
        humanoid.DisplayName = 'Bob'
        humanoid.Health = 25
        task.wait(1)
        humanoid.DisplayDistanceType = Enum.HumanoidDisplayDistanceType.None";
    let mut session = play(own(Style::RbxNative), guard);
    let mut until = |wanted: &[(String, Option<f32>)]| {
        let mut seen = Vec::new();
        for _ in 0..60 {
            clean(&run(&mut session, 5));
            seen = names(&mut session);
            if seen == wanted {
                return;
            }
        }
        panic!("{seen:?} instead of {wanted:?}");
    };
    until(&[("Guard".to_owned(), None)]);
    until(&[("Bob".to_owned(), Some(0.25))]);
    until(&[]);

    // The editor's own window draws them there.
    let editor = Own {
        exported: false,
        ..own(Style::RbxNative)
    };
    let mut session = play(editor, guard);
    clean(&run(&mut session, 100));
    assert!(names(&mut session).is_empty());
}
