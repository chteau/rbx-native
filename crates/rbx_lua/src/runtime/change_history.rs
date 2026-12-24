//! `ChangeHistoryService` for the command bar. The editor owns the undo
//! history and hands in, before each resume, the names of the steps an undo
//! and a redo would take.
//!
//! In Studio 0.751 every command bar run (and every MCP `execute_luau`) is a
//! recording of its own: until the run first yields `IsRecordingInProgress()`
//! is true and a nested `TryBeginRecording` answers `nil`; after it, the
//! recording is over. `GetCanUndo`/`GetCanRedo` name the editor's steps, and
//! the run's own edits only become one once it is over.

use mlua::{Lua, MultiValue, Result, Value, Variadic};

/// What the editor last handed in, kept as app data.
#[derive(Default)]
pub(super) struct History {
    undo: Option<String>,
    redo: Option<String>,
    recording: bool,
}

pub(super) fn load(lua: &Lua, undo: Option<String>, redo: Option<String>) {
    let recording = read(lua, |h| h.recording);
    lua.set_app_data(History {
        undo,
        redo,
        recording,
    });
}

/// A run was queued (`true`), or a resume is over (`false`).
pub(super) fn set_recording(lua: &Lua, recording: bool) {
    match lua.app_data_mut::<History>() {
        Some(mut history) => history.recording = recording,
        None => {
            lua.set_app_data(History {
                recording,
                ..History::default()
            });
        }
    }
}

fn read<T>(lua: &Lua, f: impl FnOnce(&History) -> T) -> T {
    match lua.app_data_ref::<History>() {
        Some(history) => f(&history),
        None => f(&History::default()),
    }
}

/// `true` and the step's name, or a lone `false`, as Studio answers.
fn can(lua: &Lua, name: Option<String>) -> Result<MultiValue> {
    Ok(match name {
        Some(name) => MultiValue::from_iter([
            Value::Boolean(true),
            Value::String(lua.create_string(name)?),
        ]),
        None => MultiValue::from_iter([Value::Boolean(false)]),
    })
}

/// The members answered here; anything else is left to the generic path.
pub(super) fn member(lua: &Lua, key: &str) -> Result<Option<Value>> {
    let function = match key {
        "GetCanUndo" => {
            lua.create_function(|lua, _: Variadic<Value>| can(lua, read(lua, |h| h.undo.clone())))?
        }
        "GetCanRedo" => {
            lua.create_function(|lua, _: Variadic<Value>| can(lua, read(lua, |h| h.redo.clone())))?
        }
        // The run's own recording has no identifier a script could know.
        "IsRecordingInProgress" => {
            lua.create_function(|lua, (_, id): (Value, Option<String>)| {
                Ok(id.is_none() && read(lua, |h| h.recording))
            })?
        }
        "TryBeginRecording" if read(lua, |h| h.recording) => {
            lua.create_function(|_, _: Variadic<Value>| Ok(Value::Nil))?
        }
        // The editor makes one step of a whole run by itself, so there is
        // nothing to mark in the middle of one and no recording to end.
        "SetWaypoint" | "FinishRecording" => lua.create_function(|_, _: Variadic<Value>| Ok(()))?,
        _ => return Ok(None),
    };
    Ok(Some(Value::Function(function)))
}

#[cfg(test)]
mod tests {
    use rbx_dom::WeakDom;
    use rbx_reflection::ReflectionDatabase;

    use crate::Runtime;

    const PROBE: &str = r#"
        local C = game:GetService("ChangeHistoryService")
        print(C:GetCanUndo())
        print(C:GetCanRedo())
        print(C:IsRecordingInProgress(), C:IsRecordingInProgress("x"), C:TryBeginRecording("a"))
        task.wait()
        print(C:IsRecordingInProgress())
    "#;

    fn probe(undo: Option<&str>, redo: Option<&str>) -> Vec<String> {
        let mut dom = WeakDom::new();
        dom.new_instance("Workspace", "Workspace", None);
        let mut runtime = Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
        runtime.set_history(undo.map(Into::into), redo.map(Into::into));
        let mut lines = runtime.run(PROBE).unwrap().lines().to_vec();
        lines.retain(|line| !line.contains("isn't implemented"));
        lines
    }

    /// What Studio 0.751's command bar printed on a fresh place, and after
    /// an earlier run and an undo.
    #[test]
    fn a_run_is_a_recording_until_it_yields() {
        assert_eq!(
            probe(None, None),
            ["false", "false", "true false nil", "false"]
        );
        assert_eq!(
            probe(Some("Command Bar Run"), Some("Insert")),
            [
                "true Command Bar Run",
                "true Insert",
                "true false nil",
                "false"
            ]
        );
    }
}
