//! Instances a plugin holds that the editor takes out of the place between
//! dispatches stay alive for it, as Studio leaves them: an Explorer delete
//! parents one to nil, and an undo or Stop that puts back an older copy of
//! the place does not touch what the plugin made since.

use std::path::PathBuf;

use rbx_dom::{Change, WeakDom};
use rbx_lua::plugin::{
    Context, Input, Origin, Outcome, OutputKind, PluginHost, PluginSource, SourceBody,
};
use rbx_reflection::ReflectionDatabase;

const SCRIPT: &str = r#"
local part = workspace:WaitForChild("Part")
local value = Instance.new("NumberValue")
game:GetService("RunService").Heartbeat:Connect(function()
    value.Value += 1
    if value.Value == 4 then
        part.Parent = workspace
    end
    print(part.Name, part.Parent, value.Value)
end)
"#;

fn send(host: &mut PluginHost, dom: &mut WeakDom, now: f64, input: Input) -> Outcome {
    let ctx = Context {
        now,
        ..Context::default()
    };
    host.dispatch(dom, ctx, input)
}

fn texts(out: &Outcome, kind: OutputKind) -> Vec<String> {
    out.output
        .iter()
        .filter(|line| line.kind == kind)
        .map(|line| line.text.clone())
        .collect()
}

#[test]
fn held_instances_outlive_editor_removals() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let part = dom.new_instance("Part", "Part", Some(workspace));
    dom.take_changes();
    let opened = dom.clone();
    let mut host = PluginHost::new(ReflectionDatabase::embedded(), None);
    host.add(PluginSource {
        name: "Holder".to_string(),
        body: SourceBody::Luau(SCRIPT.to_string()),
        origin: Origin::Roblox {
            path: PathBuf::from("Holder.lua"),
        },
    });
    let mut now = 100.0;
    send(&mut host, &mut dom, now, Input::Start);
    let mut tick = |host: &mut PluginHost, dom: &mut WeakDom| {
        now += 0.05;
        let out = send(host, dom, now, Input::Tick);
        assert!(
            texts(&out, OutputKind::Error).is_empty(),
            "{:?}",
            out.output
        );
        (texts(&out, OutputKind::Print), out.changes)
    };
    assert_eq!(tick(&mut host, &mut dom).0, ["Part Workspace 1"]);

    // Undo (or Stop) puts back the place as it was before the plugin made
    // its NumberValue.
    dom = opened.clone();
    assert_eq!(tick(&mut host, &mut dom).0, ["Part Workspace 2"]);

    // The Explorer deletes the part the plugin holds.
    dom.remove(part);
    assert_eq!(tick(&mut host, &mut dom).0, ["Part nil 3"]);

    // Parented back, it is in the place again, for the editor too.
    let (printed, changes) = tick(&mut host, &mut dom);
    assert_eq!(printed, ["Part Workspace 4"]);
    assert_eq!(dom.parent(part), Some(workspace));
    assert!(changes.contains(&Change::Added(part)), "{changes:?}");
}
