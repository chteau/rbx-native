//! `LogService` and `ChangeHistoryService` in the plugin host, against what
//! Studio 0.751 does: the history entries and `MessageOut`'s arguments,
//! `GetCanUndo`/`GetCanRedo` before and after a waypoint and an undo, and
//! the `ChangeHistoryService` signals with their arguments.

use std::path::PathBuf;

use rbx_dom::WeakDom;
use rbx_lua::plugin::{
    Context, HistorySignal, Input, Origin, Outcome, OutputKind, PluginHost, PluginSource, Request,
    SourceBody,
};
use rbx_lua::{LogHistory, MessageType};
use rbx_reflection::ReflectionDatabase;

struct Fixture {
    host: PluginHost,
    dom: WeakDom,
    history: LogHistory,
}

impl Fixture {
    /// A host with one plugin running `src`, started with `context`.
    fn new(src: &str, context: Context) -> (Fixture, Outcome) {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        dom.new_instance("Part", "Part", Some(workspace));
        dom.take_changes();
        let mut host = PluginHost::new(ReflectionDatabase::embedded(), None);
        let history = LogHistory::default();
        history.push(MessageType::Info, "from the editor");
        host.set_log_history(history.clone());
        host.add(PluginSource {
            name: "Probe".to_string(),
            body: SourceBody::Luau(src.to_string()),
            origin: Origin::Roblox {
                path: PathBuf::from("Probe.lua"),
            },
        });
        let mut f = Fixture { host, dom, history };
        let out = f.host.dispatch(&mut f.dom, context, Input::Start);
        (f, out)
    }

    fn send(&mut self, input: Input) -> Outcome {
        self.host.dispatch(&mut self.dom, Context::default(), input)
    }
}

fn prints(out: &Outcome) -> Vec<String> {
    let errors: Vec<_> = out
        .output
        .iter()
        .filter(|l| l.kind == OutputKind::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    out.output
        .iter()
        .filter(|l| l.kind == OutputKind::Print)
        .map(|l| l.text.clone())
        .collect()
}

#[test]
fn get_log_history_holds_the_edit_sessions_lines() {
    let (f, out) = Fixture::new(
        r#"
        print("plugin line")
        warn("plugin warning")
        for i, e in game:GetService("LogService"):GetLogHistory() do
            print(i, e.message, tostring(e.messageType), typeof(e.timestamp))
        end
        "#,
        Context::default(),
    );
    assert_eq!(
        prints(&out)[1..],
        [
            "1 from the editor Enum.MessageType.MessageInfo number",
            "2 plugin line Enum.MessageType.MessageOutput number",
            "3 plugin warning Enum.MessageType.MessageWarning number",
        ]
    );
    let entries = f.history.entries();
    assert_eq!(entries.len(), 6);
    assert_eq!(entries[2].kind, MessageType::Warning);
}

#[test]
fn message_out_fires_once_for_every_line_with_a_context_table() {
    let (mut f, _) = Fixture::new(
        r#"
        local heard = 0
        game:GetService("LogService").MessageOut:Connect(function(message, kind, context)
            heard += 1
            print("heard", message, kind.Name, typeof(context), next(context) == nil, heard)
        end)
        "#,
        Context::default(),
    );
    assert!(f.host.wants_tick(0.0));
    f.history.push(MessageType::Warning, "from the bar");
    let out = f.send(Input::Tick);
    assert_eq!(
        prints(&out),
        ["heard from the bar MessageWarning table true 1"]
    );
    // What the handler printed is not heard again.
    assert!(prints(&f.send(Input::Tick)).is_empty());
}

#[test]
fn can_undo_and_can_redo_follow_waypoints_and_undo() {
    let context = Context {
        undo: vec!["Insert".to_string()],
        ..Context::default()
    };
    let (_, out) = Fixture::new(
        r##"
        local C = game:GetService("ChangeHistoryService")
        print("start", C:GetCanUndo())
        print("redo", select("#", C:GetCanRedo()), C:GetCanRedo())
        C:SetWaypoint("Nothing")
        print("no edit", C:GetCanUndo())
        workspace.Part.Name = "Moved"
        print("edited", C:GetCanUndo())
        C:SetWaypoint("Move")
        print("waypoint", C:GetCanUndo())
        C:Undo()
        print("undone", C:GetCanUndo())
        print("undone redo", C:GetCanRedo())
        C:Redo()
        print("redone", C:GetCanUndo())
        print("redone redo", C:GetCanRedo())
        "##,
        context,
    );
    assert_eq!(
        prints(&out),
        [
            "start true Insert",
            "redo 1 false",
            "no edit true Insert",
            "edited true Insert",
            "waypoint true Move",
            "undone true Insert",
            "undone redo true Move",
            "redone true Move",
            "redone redo false",
        ]
    );
    assert_eq!(
        out.requests,
        [
            Request::Waypoint("Nothing".into()),
            Request::Waypoint("Move".into()),
            Request::Undo,
            Request::Redo,
        ]
    );
}

const LISTENER: &str = r#"
    local C = game:GetService("ChangeHistoryService")
    for _, name in { "OnUndo", "OnRedo", "OnRecordingStarted", "OnRecordingFinished" } do
        C[name]:Connect(function(...)
            local args = table.pack(...)
            local shown = {}
            for i = 1, args.n do
                local v = args[i]
                shown[i] = if typeof(v) == "table" then "{foo=" .. tostring(v.foo) .. "}"
                    else tostring(v):gsub("recording_%d+", "recording_N")
            end
            print(name, args.n, table.concat(shown, "|"))
        end)
    end
"#;

#[test]
fn recordings_fire_started_and_finished_with_studios_arguments() {
    let src = format!(
        "{LISTENER}{}",
        r#"
        local id = C:TryBeginRecording("Rec", "Rec Display")
        print("id", id:match("^recording_%d+$") ~= nil, C:IsRecordingInProgress(id), C:TryBeginRecording("Nested"))
        workspace.Part.Name = "Renamed"
        C:FinishRecording(id, Enum.FinishRecordingOperation.Commit, { foo = 1 })
        print("after", C:IsRecordingInProgress(), C:GetCanUndo())
        local two = C:TryBeginRecording("Two")
        workspace.Renamed.Name = "Again"
        C:FinishRecording("anything", Enum.FinishRecordingOperation.Cancel)
        print("cancelled", C:IsRecordingInProgress(two), C:GetCanUndo())
        "#
    );
    let (_, out) = Fixture::new(&src, Context::default());
    assert_eq!(
        prints(&out),
        [
            "id true true nil",
            "after false true Rec",
            "cancelled false true Rec",
            "OnRecordingStarted 2 Rec|Rec Display",
            "OnRecordingFinished 5 Rec|Rec Display|recording_N|Enum.FinishRecordingOperation.Commit|{foo=1}",
            "OnRecordingStarted 2 Two|nil",
            "OnRecordingFinished 5 Two|Two|recording_N|Enum.FinishRecordingOperation.Cancel|nil",
        ]
    );
    assert_eq!(
        out.requests,
        [Request::Waypoint("Rec".into()), Request::CancelRecording]
    );
}

#[test]
fn finishing_an_unknown_recording_errors() {
    let (_, out) = Fixture::new(
        r#"game:GetService("ChangeHistoryService"):FinishRecording("nope", Enum.FinishRecordingOperation.Commit)"#,
        Context::default(),
    );
    assert!(out
        .output
        .iter()
        .any(|l| l.kind == OutputKind::Error && l.text.contains("no recording in progress")));
}

#[test]
fn the_editors_undo_and_redo_reach_every_plugin() {
    let (mut f, _) = Fixture::new(LISTENER, Context::default());
    let out = f.send(Input::History(HistorySignal::Undo(
        "Command Bar Run".into(),
    )));
    assert_eq!(prints(&out), ["OnUndo 1 Command Bar Run"]);
    let out = f.send(Input::History(HistorySignal::Redo("Insert".into())));
    assert_eq!(prints(&out), ["OnRedo 1 Insert"]);
}
