//! The plugin host through its public API only: scripts go in as plugins,
//! editor inputs are dispatched, and the outcome, UI and DOM are inspected.

use std::path::PathBuf;

use rbx_dom::{Change, Ref, Variant, Vector3Data, WeakDom};
use rbx_lua::plugin::{
    Answer, Capability, Context, GuiEvent, GuiEventKind, HandleEvent, HandleEventKind, Input,
    LayoutBox, Manifest, Origin, Outcome, OutputKind, Permission, PluginHost, PluginSource,
    PromptKind, Request, SourceBody,
};
use rbx_reflection::ReflectionDatabase;

struct Fixture {
    host: PluginHost,
    dom: WeakDom,
    part: Ref,
    workspace: Ref,
    now: f64,
    _dir: tempdir::Dir,
}

mod tempdir {
    use std::path::PathBuf;

    pub struct Dir(pub PathBuf);

    impl Dir {
        pub fn new(tag: &str) -> Dir {
            let path = std::env::temp_dir().join(format!(
                "rbx_lua_plugin_host_{}_{}",
                tag,
                std::process::id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Dir(path)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

fn roblox(src: &str) -> PluginSource {
    PluginSource {
        name: "TestPlugin".to_string(),
        body: SourceBody::Luau(src.to_string()),
        origin: Origin::Roblox {
            path: PathBuf::from("TestPlugin.lua"),
        },
    }
}

fn fixture(tag: &str, source: PluginSource) -> Fixture {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let part = dom.new_instance("Part", "Part", Some(workspace));
    dom.set_property(
        part,
        "Size",
        Variant::Vector3(Vector3Data {
            x: 4.0,
            y: 1.0,
            z: 2.0,
        }),
    )
    .unwrap();
    dom.take_changes();
    let dir = tempdir::Dir::new(tag);
    let mut host = PluginHost::new(ReflectionDatabase::embedded(), Some(dir.0.clone()));
    host.add(source);
    let mut f = Fixture {
        host,
        dom,
        part,
        workspace,
        now: 100.0,
        _dir: dir,
    };
    f.send(Input::Start);
    f
}

impl Fixture {
    fn context(&self) -> Context {
        Context {
            now: self.now,
            ..Context::default()
        }
    }

    fn send(&mut self, input: Input) -> Outcome {
        let ctx = self.context();
        self.host.dispatch(&mut self.dom, ctx, input)
    }

    /// `input` to another host over this fixture's DOM: a later session.
    fn send_with(&mut self, host: &mut PluginHost, input: Input) -> Outcome {
        let ctx = self.context();
        host.dispatch(&mut self.dom, ctx, input)
    }

    fn send_ctx(&mut self, ctx: Context, input: Input) -> Outcome {
        self.host.dispatch(&mut self.dom, ctx, input)
    }
}

fn started(tag: &str, src: &str) -> (Fixture, Outcome) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let part = dom.new_instance("Part", "Part", Some(workspace));
    dom.take_changes();
    let dir = tempdir::Dir::new(tag);
    let mut host = PluginHost::new(ReflectionDatabase::embedded(), Some(dir.0.clone()));
    host.add(roblox(src));
    let mut f = Fixture {
        host,
        dom,
        part,
        workspace,
        now: 100.0,
        _dir: dir,
    };
    let mut out = f.send(Input::Start);
    // Creating a dock widget yields one step (as in Studio), so what a
    // script does after it runs on a later tick: a few, for a script
    // that makes several.
    for _ in 0..4 {
        let tick = f.send(Input::Tick);
        out.output.extend(tick.output);
        out.requests.extend(tick.requests);
        out.changes.extend(tick.changes);
        out.ui_changed |= tick.ui_changed;
    }
    (f, out)
}

fn texts(out: &Outcome, kind: OutputKind) -> Vec<String> {
    out.output
        .iter()
        .filter(|l| l.kind == kind)
        .map(|l| l.text.clone())
        .collect()
}

fn all_refs(dom: &WeakDom) -> Vec<Ref> {
    let mut out = Vec::new();
    let mut stack: Vec<Ref> = dom.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        out.push(r);
        if let Some(i) = dom.get(r) {
            stack.extend_from_slice(i.children());
        }
    }
    out
}

#[test]
fn layout_feeds_absolute_size() {
    let src = r#"
        local info = DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Float, true, false, 200, 100, 100, 50)
        local gui = plugin:CreateDockWidgetPluginGui("w", info)
        local frame = Instance.new("Frame")
        frame.Name = "Box"
        frame.Parent = gui
        frame:GetPropertyChangedSignal("AbsoluteSize"):Connect(function()
            local s = frame.AbsoluteSize
            print(string.format("%.0f %.0f", s.X, s.Y))
        end)
    "#;
    let (mut f, _) = started("layout", src);
    let widget = f.host.ui().widgets[0].id;
    let wdom = f.host.widget_dom(widget).unwrap();
    let frame = all_refs(&wdom)
        .into_iter()
        .find(|r| wdom.get(*r).is_some_and(|i| i.name() == "Box"))
        .unwrap();
    let out = f.send(Input::Layout(vec![LayoutBox {
        referent: frame,
        position: [10.0, 20.0],
        size: [120.0, 40.0],
    }]));
    let lines: Vec<String> = texts(&out, OutputKind::Print);
    assert_eq!(lines, vec!["120 40".to_string()]);
}

#[test]
fn canvas_scrolls_add_up_within_the_range_and_fire_changed() {
    let src = r#"
        local info = DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Float, true, false, 200, 100, 100, 50)
        local gui = plugin:CreateDockWidgetPluginGui("w", info)
        local list = Instance.new("ScrollingFrame")
        list.Name = "List"
        list.CanvasPosition = Vector2.new(0, 1e9)
        list.Parent = gui
        list:GetPropertyChangedSignal("CanvasPosition"):Connect(function()
            print(string.format("%.0f", list.CanvasPosition.Y))
        end)
    "#;
    let (mut f, _) = started("scroll_canvas", src);
    let widget = f.host.ui().widgets[0].id;
    let wdom = f.host.widget_dom(widget).unwrap();
    let list = all_refs(&wdom)
        .into_iter()
        .find(|r| wdom.get(*r).is_some_and(|i| i.name() == "List"))
        .unwrap();
    let mut scroll = |by: f32| {
        let kind = GuiEventKind::ScrollCanvas {
            axis: 1,
            by,
            range: 250.0,
        };
        let out = f.send(Input::Gui(GuiEvent {
            referent: list,
            kind,
        }));
        texts(&out, OutputKind::Print)
    };
    // A position past the end (the "stick to the bottom" idiom) is the end:
    // one notch up leaves the bottom, two more reach the top and stop there.
    assert_eq!(scroll(-100.0), ["150"]);
    assert_eq!(scroll(-100.0), ["50"]);
    assert_eq!(scroll(-100.0), ["0"]);
    assert!(scroll(-100.0).is_empty());
    assert_eq!(scroll(100.0), ["100"]);
}

#[test]
fn native_plugin_without_dom_write_cannot_edit_place() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let part = dom.new_instance("Part", "Part", Some(workspace));
    dom.take_changes();
    let dir = tempdir::Dir::new("guard_denied");
    let mut host = PluginHost::new(ReflectionDatabase::embedded(), Some(dir.0.clone()));
    host.add(native_source(vec![]));
    let ctx = Context {
        now: 100.0,
        ..Context::default()
    };
    let out = host.dispatch(&mut dom, ctx, Input::Start);
    assert_eq!(texts(&out, OutputKind::Print), vec!["Mine".to_string()]);
    assert!(!texts(&out, OutputKind::Error).is_empty());
    assert_eq!(dom.get(part).unwrap().name(), "Part");
}

#[test]
fn native_plugin_with_dom_write_renames_part() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let part = dom.new_instance("Part", "Part", Some(workspace));
    dom.take_changes();
    let dir = tempdir::Dir::new("guard_allowed");
    let mut host = PluginHost::new(ReflectionDatabase::embedded(), Some(dir.0.clone()));
    host.add(native_source(vec![Permission::Capability(
        Capability::EditPlace,
    )]));
    let ctx = Context {
        now: 100.0,
        ..Context::default()
    };
    let out = host.dispatch(&mut dom, ctx, Input::Start);
    assert!(texts(&out, OutputKind::Error).is_empty());
    assert_eq!(dom.get(part).unwrap().name(), "Renamed");
}

fn native_source(permissions: Vec<Permission>) -> PluginSource {
    PluginSource {
        name: "Native".to_string(),
        body: SourceBody::Luau(
            r#"
            local mine = Instance.new("Folder")
            mine.Name = "Mine"
            print(mine.Name)
            workspace.Part.Name = "Renamed"
            "#
            .to_string(),
        ),
        origin: Origin::Native {
            path: PathBuf::from("Native"),
            manifest: Manifest {
                name: "Native".to_string(),
                permissions,
                ..Manifest::default()
            },
        },
    }
}

/// A Roblox plugin that injects a script when its button is clicked, over
/// `store`; returns the fixture and the button.
fn injector(tag: &str, store: rbx_permissions::Shared) -> (Fixture, u32) {
    let src = r#"
        local tb = plugin:CreateToolbar("Tools")
        local btn = tb:CreateButton("inject", "Inject", "", "Inject")
        btn.Click:Connect(function()
            local ok, err = pcall(function()
                local s = Instance.new("Script")
                s.Name = "Injected"
                s.Source = "print('hi')"
                s.Parent = workspace
            end)
            print(ok and "injected" or err)
        end)
    "#;
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let part = dom.new_instance("Part", "Part", Some(workspace));
    dom.take_changes();
    let dir = tempdir::Dir::new(tag);
    let mut host = PluginHost::new(ReflectionDatabase::embedded(), Some(dir.0.clone()));
    host.set_permissions(store);
    host.add(roblox(src));
    let mut f = Fixture {
        host,
        dom,
        part,
        workspace,
        now: 100.0,
        _dir: dir,
    };
    f.send(Input::Start);
    let button = f.host.ui().toolbars[0].buttons[0].id;
    (f, button)
}

#[test]
fn script_injection_asks_once_and_the_answer_is_stored() {
    let store = rbx_permissions::Store::default().shared();
    let (mut f, button) = injector("inject", store.clone());
    let out = f.send(Input::ButtonClicked(button));
    assert!(texts(&out, OutputKind::Print)[0].contains("Script injection"));
    let prompt = out
        .requests
        .iter()
        .find_map(|r| match r {
            Request::Prompt {
                id,
                kind: PromptKind::Permission(Permission::Capability(Capability::EditScripts)),
                ..
            } => Some(*id),
            _ => None,
        })
        .expect("script injection prompt");
    // A second refusal while the prompt is up asks nothing more.
    let again = f.send(Input::ButtonClicked(button));
    assert!(!again
        .requests
        .iter()
        .any(|r| matches!(r, Request::Prompt { .. })));

    f.send(Input::PromptAnswered(prompt, Answer::Allow(true)));
    assert_eq!(
        store
            .borrow()
            .policy()
            .stored("TestPlugin", Capability::EditScripts),
        Some(rbx_permissions::Decision::Allow)
    );
    let out = f.send(Input::ButtonClicked(button));
    assert_eq!(texts(&out, OutputKind::Print), vec!["injected".to_string()]);
}

#[test]
fn edit_your_game_can_be_taken_from_a_roblox_plugin() {
    let mut policy = rbx_permissions::Policy::default();
    policy.set(
        "TestPlugin",
        Capability::EditPlace,
        Some(rbx_permissions::Decision::Deny),
    );
    policy.set(
        "TestPlugin",
        Capability::EditScripts,
        Some(rbx_permissions::Decision::Allow),
    );
    let store = rbx_permissions::Store::in_memory(policy).shared();
    let (mut f, button) = injector("revoked", store);
    let out = f.send(Input::ButtonClicked(button));
    assert!(texts(&out, OutputKind::Print)[0].contains("Edit your game"));
    assert!(out.requests.is_empty());
}

#[test]
fn button_click_renames_part() {
    let src = r#"
        local tb = plugin:CreateToolbar("Tools")
        local btn = tb:CreateButton("rename", "Rename it", "", "Rename")
        btn.Click:Connect(function() workspace.Part.Name = "Renamed" end)
    "#;
    let mut f = fixture("click", roblox(src));
    let ui = f.host.ui();
    assert_eq!(ui.toolbars.len(), 1);
    assert_eq!(ui.toolbars[0].name, "Tools");
    assert_eq!(ui.toolbars[0].buttons.len(), 1);
    assert_eq!(ui.toolbars[0].buttons[0].key, "rename");
    assert_eq!(ui.toolbars[0].buttons[0].tooltip, "Rename it");
    let id = ui.toolbars[0].buttons[0].id;
    let out = f.send(Input::ButtonClicked(id));
    assert!(out.changes.contains(&Change::Property {
        referent: f.part,
        name: "Name".to_string()
    }));
    assert_eq!(f.dom.get(f.part).unwrap().name(), "Renamed");
}

#[test]
fn plugin_instances_never_reach_the_place() {
    let src = r#"
        local info = DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Float, true, false, 200, 100, 100, 50)
        local w = plugin:CreateDockWidgetPluginGui("w", info)
        local b = Instance.new("TextButton")
        b.Parent = w
        local loose = Instance.new("Part")
        loose.Name = "Loose"
    "#;
    let (f, out) = started("hidden", src);
    assert!(texts(&out, OutputKind::Error).is_empty());
    for r in all_refs(&f.dom) {
        let class = f.dom.get(r).unwrap().class();
        let name = f.dom.get(r).unwrap().name();
        assert_ne!(class, "Script");
        assert_ne!(class, "DockWidgetPluginGui");
        assert_ne!(class, "TextButton");
        assert_ne!(name, "Loose");
    }
    assert_eq!(f.host.ui().widgets.len(), 1);
}

#[test]
fn selection_set_and_changed() {
    let src = r#"
        local Selection = game:GetService("Selection")
        Selection:Set({workspace.Part})
        Selection.SelectionChanged:Connect(function() print("selection changed") end)
    "#;
    let (mut f, out) = started("selection", src);
    assert_eq!(out.selection, Some(vec![f.part]));
    let ctx = Context {
        now: f.now,
        selection: vec![f.part],
        ..Context::default()
    };
    let out = f.send_ctx(ctx, Input::SelectionChanged);
    assert!(texts(&out, OutputKind::Print)
        .iter()
        .any(|t| t.contains("selection changed")));
}

#[test]
fn wait_resolves_on_tick_after_time_passes() {
    let src = r#"
        task.wait(0.5)
        print("woke")
    "#;
    let (mut f, out) = started("wait", src);
    assert!(texts(&out, OutputKind::Print).is_empty());
    assert!(f.host.wants_tick(f.now + 0.6) || f.host.wants_tick(f.now));
    f.now += 0.1;
    let out = f.send(Input::Tick);
    assert!(texts(&out, OutputKind::Print).is_empty());
    assert!(f.host.wants_tick(f.now));
    f.now += 0.6;
    let out = f.send(Input::Tick);
    assert!(texts(&out, OutputKind::Print)
        .iter()
        .any(|t| t.contains("woke")));
}

// Dropped, the renderer fell back to `Global` and drew what the plugin put
// behind its boxes over them.
#[test]
fn a_widgets_copy_keeps_its_zindex_behavior() {
    let src = r#"
        local info = DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Float, true, false, 200, 100, 100, 50)
        plugin:CreateDockWidgetPluginGui("w", info).ZIndexBehavior = Enum.ZIndexBehavior.Sibling
    "#;
    let (f, _) = started("widget_zindex", src);
    let widget = f.host.ui().widgets[0].clone();
    let wdom = f.host.widget_dom(widget.id).unwrap();
    let order = wdom
        .get(widget.root)
        .unwrap()
        .properties()
        .get("ZIndexBehavior")
        .cloned();
    assert_eq!(order, Some(Variant::Enum(1)));
}

#[test]
fn widget_dom_and_gui_click() {
    let src = r#"
        local info = DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Float, true, false, 200, 100, 100, 50)
        local w = plugin:CreateDockWidgetPluginGui("w", info)
        local b = Instance.new("TextButton")
        b.Name = "B"
        b.Parent = w
        b.MouseButton1Click:Connect(function() print("gui clicked") end)
    "#;
    let (mut f, _) = started("widget", src);
    let ui = f.host.ui();
    let widget = &ui.widgets[0];
    let wdom = f.host.widget_dom(widget.id).expect("widget dom");
    let screen = wdom
        .root_refs()
        .iter()
        .copied()
        .find(|&r| wdom.get(r).unwrap().class() == "ScreenGui")
        .expect("ScreenGui");
    assert_eq!(screen, widget.root);
    let button = wdom
        .get(screen)
        .unwrap()
        .children()
        .iter()
        .copied()
        .find(|&r| wdom.get(r).unwrap().class() == "TextButton")
        .expect("button copy");
    let out = f.send(Input::Gui(GuiEvent {
        referent: button,
        kind: GuiEventKind::Click {
            button: 1,
            x: 1.0,
            y: 1.0,
        },
    }));
    assert!(texts(&out, OutputKind::Print)
        .iter()
        .any(|t| t.contains("gui clicked")));
}

#[test]
fn part_parented_to_workspace_is_added() {
    let src = r#"
        local p = Instance.new("Part")
        p.Name = "Made"
        p.Parent = workspace
    "#;
    let (f, out) = started("added", src);
    let made = f
        .dom
        .get(f.workspace)
        .unwrap()
        .children()
        .iter()
        .copied()
        .find(|&r| f.dom.get(r).unwrap().name() == "Made")
        .expect("part in workspace");
    assert!(out.changes.contains(&Change::Added(made)));
}

#[test]
fn print_warn_error_outputs() {
    let src = r#"
        print("hello")
        warn("careful")
        error("boom")
    "#;
    let (_, out) = started("output", src);
    assert!(texts(&out, OutputKind::Print)
        .iter()
        .any(|t| t.contains("hello")));
    assert!(texts(&out, OutputKind::Warn)
        .iter()
        .any(|t| t.contains("careful")));
    assert!(texts(&out, OutputKind::Error)
        .iter()
        .any(|t| t.contains("boom")));
    assert!(out.output.iter().all(|l| l.source == "TestPlugin"));
}

#[test]
fn unload_fires_unloading_and_removes_ui() {
    let src = r#"
        local tb = plugin:CreateToolbar("Tools")
        tb:CreateButton("k", "tip", "", "K")
        plugin.Unloading:Connect(function() print("bye") end)
    "#;
    let (mut f, _) = started("unload", src);
    assert_eq!(f.host.ui().toolbars.len(), 1);
    let id = f.host.plugins()[0].id;
    let out = f.send(Input::Unload(id));
    assert!(texts(&out, OutputKind::Print)
        .iter()
        .any(|t| t.contains("bye")));
    assert!(f.host.ui().toolbars.is_empty());
}

#[test]
fn dom_changed_fires_changed_connection() {
    let src = r#"
        workspace.Part.Changed:Connect(function(prop) print("changed " .. prop) end)
    "#;
    let (mut f, _) = started("domchanged", src);
    f.dom
        .set_property(f.part, "Anchored", Variant::Bool(true))
        .unwrap();
    let changes = f.dom.take_changes();
    assert!(f.host.watches(&changes));
    let out = f.send(Input::DomChanged(changes));
    assert!(texts(&out, OutputKind::Print)
        .iter()
        .any(|t| t.contains("changed Anchored")));
}

#[test]
fn color_prompt_round_trip() {
    let src = r#"
        local c = plugin:PromptColor3(Color3.new(1, 0, 0))
        print("picked " .. tostring(c))
    "#;
    let (mut f, out) = started("prompt", src);
    let (id, kind) = out
        .requests
        .iter()
        .find_map(|r| match r {
            Request::Prompt { id, kind, .. } => Some((*id, kind.clone())),
            _ => None,
        })
        .expect("prompt request");
    assert!(matches!(kind, PromptKind::Color3 { .. }));
    let out = f.send(Input::PromptAnswered(
        id,
        Answer::Color3(Some([0.0, 1.0, 0.0])),
    ));
    assert!(texts(&out, OutputKind::Print)
        .iter()
        .any(|t| t.contains("picked")));
}

#[test]
fn handles_adornments_and_drag() {
    let src = r#"
        local h = Instance.new("Handles")
        h.Adornee = workspace.Part
        h.Parent = game:GetService("CoreGui")
        h.MouseDrag:Connect(function(face, dist) print("drag " .. tostring(dist)) end)
    "#;
    let (mut f, _) = started("handles", src);
    let adornments = f.host.adornments();
    let handles = adornments
        .iter()
        .find(|i| i.class() == "Handles")
        .expect("handles adornment");
    let referent = handles.referent();
    let out = f.send(Input::Handle(HandleEvent {
        referent,
        kind: HandleEventKind::Drag {
            face: 1,
            distance: 2.0,
        },
    }));
    assert!(texts(&out, OutputKind::Print)
        .iter()
        .any(|t| t.contains("drag 2")));
}

#[test]
fn rbxnative_only_for_native_plugins() {
    let src = r#"print("native=" .. tostring(rbxnative ~= nil))"#;
    let (_, out) = started("roblox", src);
    assert!(texts(&out, OutputKind::Print)
        .iter()
        .any(|t| t.contains("native=false")));

    let manifest = Manifest {
        name: "Native".to_string(),
        version: "1.0".to_string(),
        entry: "init.luau".to_string(),
        ..Manifest::default()
    };
    let source = PluginSource {
        name: "Native".to_string(),
        body: SourceBody::Luau(src.to_string()),
        origin: Origin::Native {
            path: PathBuf::from("plugin.toml"),
            manifest,
        },
    };
    let f = fixture("native", source);
    assert!(f.host.plugins()[0].started);
    let mut f = f;
    let out = f.send(Input::Tick);
    let _ = out;
    let dir = tempdir::Dir::new("native2");
    let mut host = PluginHost::new(ReflectionDatabase::embedded(), Some(dir.0.clone()));
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    host.add(PluginSource {
        name: "Native".to_string(),
        body: SourceBody::Luau(src.to_string()),
        origin: Origin::Native {
            path: PathBuf::from("plugin.toml"),
            manifest: Manifest {
                name: "Native".to_string(),
                ..Manifest::default()
            },
        },
    });
    let out = host.dispatch(&mut dom, Context::default(), Input::Start);
    assert!(texts(&out, OutputKind::Print)
        .iter()
        .any(|t| t.contains("native=true")));
}

#[test]
fn waypoint_request() {
    let src = r#"
        game:GetService("ChangeHistoryService"):SetWaypoint("my step")
    "#;
    let (_, out) = started("waypoint", src);
    assert!(out
        .requests
        .contains(&Request::Waypoint("my step".to_string())));
}

/// Studio restores a dock widget's last `Enabled` on the next run unless
/// the info overrides it; closing runs a `BindToClose` callback, then
/// closes the widget anyway (both seen in Studio 0.743).
#[test]
fn dock_widgets_restore_and_bind_to_close() {
    let src = r#"
        local function make(id, override)
            return plugin:CreateDockWidgetPluginGui(id, DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Float, false, override, 200, 100, 100, 50))
        end
        local a, b, c = make("a", false), make("b", true), make("c", false)
        print("start", a.Enabled, b.Enabled, c.Enabled)
        a.Enabled, b.Enabled, c.Enabled = true, true, true
        c:BindToClose(function() print("asked to close") end)
    "#;
    let (mut f, out) = started("restore", src);
    assert!(texts(&out, OutputKind::Print).contains(&"start false false false".to_string()));
    let c = f
        .host
        .ui()
        .widgets
        .iter()
        .find(|w| w.key == "c")
        .unwrap()
        .id;
    let out = f.send(Input::WidgetClosed(c));
    assert!(texts(&out, OutputKind::Print).contains(&"asked to close".to_string()));
    assert!(
        !f.host
            .ui()
            .widgets
            .iter()
            .find(|w| w.key == "c")
            .unwrap()
            .enabled
    );
    f.send(Input::WidgetOpened(c));
    assert!(
        f.host
            .ui()
            .widgets
            .iter()
            .find(|w| w.key == "c")
            .unwrap()
            .enabled
    );
    f.send(Input::WidgetClosed(c));

    let mut next = PluginHost::new(ReflectionDatabase::embedded(), Some(f._dir.0.clone()));
    next.add(roblox(src));
    let ctx = f.context();
    let mut out = next.dispatch(&mut f.dom, ctx, Input::Start);
    for _ in 0..4 {
        let ctx = f.context();
        out.output
            .extend(next.dispatch(&mut f.dom, ctx, Input::Tick).output);
    }
    assert!(texts(&out, OutputKind::Print).contains(&"start true false false".to_string()));
}

/// The Windows retest: a widget left open at quit has to come back open.
/// The saved `Enabled` is restored before the plugin's own code sees the
/// widget, starting up never writes it back as the info's default, and
/// only a write by the plugin itself (Lemonade shuts its widget until its
/// onboarding is done) closes it again, as in Studio.
#[test]
fn a_widget_left_open_is_restored_before_the_plugin_reads_it() {
    let src = r#"
        local w = plugin:CreateDockWidgetPluginGui("w", DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Float, false, false, 200, 100, 100, 50))
        print("restored", w.Enabled)
        if plugin:GetSetting("gate") then w.Enabled = false end
    "#;
    let (mut f, _) = started("restore_order", src);
    let id = f.host.ui().widgets[0].id;
    f.send(Input::WidgetOpened(id));
    let file = f._dir.0.join("TestPlugin.json");
    let saved = |file: &std::path::Path| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
    };
    let rerun = |f: &mut Fixture| {
        let mut next = PluginHost::new(ReflectionDatabase::embedded(), Some(f._dir.0.clone()));
        next.add(roblox(src));
        let mut out = f.send_with(&mut next, Input::Start);
        for _ in 0..4 {
            out.output
                .extend(f.send_with(&mut next, Input::Tick).output);
        }
        (next, out)
    };

    let (next, out) = rerun(&mut f);
    assert!(texts(&out, OutputKind::Print).contains(&"restored true".to_string()));
    assert!(next.ui().widgets[0].enabled);
    assert_eq!(saved(&file)["__rbxnative_widgets"]["w"], true);

    let mut map = saved(&file);
    map["gate"] = serde_json::Value::Bool(true);
    std::fs::write(&file, map.to_string()).unwrap();
    let (next, _) = rerun(&mut f);
    assert!(!next.ui().widgets[0].enabled);
    assert_eq!(saved(&file)["__rbxnative_widgets"]["w"], false);
}

/// Selection To Camera plays a click sound from its widget; that must not
/// stop its script.
#[test]
fn a_widget_sound_plays_without_error() {
    let src = r#"
        local s = Instance.new("Sound")
        s:Play() s:Stop() s:Pause() s:Resume()
        print("sound ok")
    "#;
    let (_f, out) = started("sound", src);
    assert!(texts(&out, OutputKind::Print).contains(&"sound ok".to_string()));
}

#[test]
fn a_gui_parented_to_nil_never_reaches_the_editor() {
    // F3X builds its UI under a `ScreenGui` it never parents, and tears it
    // down later: neither is an edit to the place nor a screen to draw.
    let src = r#"
        local gui = Instance.new("ScreenGui")
        local frame = Instance.new("Frame")
        frame.Size = UDim2.fromOffset(200, 200)
        frame.Parent = gui
        task.wait()
        frame.BackgroundColor3 = Color3.new(1, 0, 0)
        task.wait()
        gui:Destroy()
        print("gone")
    "#;
    let (f, out) = started("nilgui", src);
    assert!(
        texts(&out, OutputKind::Error).is_empty(),
        "{:?}",
        out.output
    );
    assert_eq!(texts(&out, OutputKind::Print), vec!["gone".to_string()]);
    assert!(out.changes.is_empty(), "{:?}", out.changes);
    for r in all_refs(&f.dom) {
        assert_ne!(f.dom.get(r).unwrap().class(), "ScreenGui");
    }
}

#[test]
fn destroying_fires_while_the_children_are_still_there() {
    // Fusion's cleanup (Lemonade) unparents each child from `Destroying`.
    let src = r#"
        local folder = Instance.new("Folder")
        local child = Instance.new("Part")
        child.Parent = folder
        local heard = 0
        folder.Destroying:Connect(function()
            heard += 1
            print(child.Parent == folder)
            child.Parent = nil
        end)
        folder:Destroy()
        task.wait()
        print(heard)
    "#;
    let (_f, out) = started("destroying", src);
    assert!(
        texts(&out, OutputKind::Error).is_empty(),
        "{:?}",
        out.output
    );
    assert_eq!(
        texts(&out, OutputKind::Print),
        vec!["true".to_string(), "1".to_string()]
    );
}
