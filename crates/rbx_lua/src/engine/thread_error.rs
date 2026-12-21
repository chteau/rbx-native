//! A thread's error the way Roblox's Output prints it.

/// `error`, which a thread died of, as Roblox prints one: the message,
/// with where it was raised in front when a binding raised it (Roblox puts
/// the calling line on those too), then its stack in Roblox's layout,
/// the engine's and mlua's own frames left out.
pub(super) fn roblox_error(error: &mlua::Error) -> String {
    let text = error.to_string();
    let trace = text.split_once("\nstack traceback:").map_or("", |(_, t)| t);
    let frames: Vec<(&str, &str, Option<&str>)> = trace
        .lines()
        .filter_map(|line| {
            let (chunk, rest) = line.trim().split_once(':')?;
            if chunk == "[C]" || super::scheduler::internal_chunk(chunk) {
                return None;
            }
            let (number, what) = rest.split_once(':').unwrap_or((rest, ""));
            let number = number.trim();
            number.parse::<u32>().ok()?;
            let name = what
                .split_once('\'')
                .and_then(|(_, rest)| rest.strip_suffix('\''));
            Some((chunk, number, name))
        })
        .collect();
    let mut message = crate::runtime::globals::error_text(error);
    if let Some((cut, _)) = message.split_once("\nstack traceback:") {
        message = cut.to_owned();
    }
    if let (mlua::Error::CallbackError { .. }, Some((chunk, line, _))) = (error, frames.first()) {
        message = format!("{chunk}:{line}: {message}");
    }
    if frames.is_empty() {
        return message;
    }
    let mut lines = vec![message, "    Stack Begin".to_owned()];
    for (chunk, line, name) in frames {
        lines.push(match name {
            Some(name) => format!("    Script '{chunk}', Line {line} - function {name}"),
            None => format!("    Script '{chunk}', Line {line}"),
        });
    }
    lines.push("    Stack End".to_owned());
    lines.join("\n")
}

/// A stack frame: the script's full name, the line, the function's name.
pub(crate) type Frame<'a> = (&'a str, &'a str, Option<&'a str>);

/// An error line as the scheduler reports one, taken apart: the message,
/// and its stack's frames (script, line, function), innermost first. The
/// stack follows the message either in Roblox's layout ([`roblox_error`])
/// or as Luau's `debug.traceback` lines (`Script:12 function f`).
pub(crate) fn split(text: &str) -> (&str, Vec<Frame<'_>>) {
    if let Some((message, stack)) = text.split_once("\n    Stack Begin") {
        let frames = stack
            .lines()
            .filter_map(|line| {
                let (script, rest) = line
                    .trim()
                    .strip_prefix("Script '")?
                    .split_once("', Line ")?;
                Some(match rest.split_once(" - function ") {
                    Some((line, name)) => (script, line, Some(name)),
                    None => (script, rest, None),
                })
            })
            .collect();
        return (message, frames);
    }
    fn frame(line: &str) -> Option<Frame<'_>> {
        let (head, name) = match line.split_once(" function ") {
            Some((head, name)) => (head, Some(name)),
            None => (line, None),
        };
        let (script, number) = head.rsplit_once(':')?;
        let numbered = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
        (numbered && !script.is_empty()).then_some((script, number, name))
    }
    let mut message = text;
    let mut frames = Vec::new();
    while let Some((rest, last)) = message.rsplit_once('\n') {
        let Some(found) = frame(last) else { break };
        frames.push(found);
        message = rest;
    }
    frames.reverse();
    (message, frames)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::roblox_error;

    // mlua's `CallbackError` holds its cause in an `Arc` whatever the error.
    #[allow(clippy::arc_with_non_send_sync)]
    #[test]
    fn a_binding_error_reads_as_roblox_s() {
        let error = mlua::Error::CallbackError {
            traceback: "stack traceback:\n\t[C]: in ?\n\t__mlua_index:31: in function <__mlua_index:15>\n\tCommandBar:1: in function <CommandBar:1>".into(),
            cause: Arc::new(mlua::Error::runtime(
                "Nope is not a valid member of Workspace \"Workspace\"",
            )),
        };
        assert_eq!(
            roblox_error(&error),
            "CommandBar:1: Nope is not a valid member of Workspace \"Workspace\"\n    \
             Stack Begin\n    Script 'CommandBar', Line 1\n    Stack End"
        );
    }

    #[test]
    fn a_raised_error_keeps_its_own_location() {
        let error = mlua::Error::runtime(
            "Workspace.Script:2: boom\nstack traceback:\n\t[C]: in function 'error'\n\tWorkspace.Script:2: in function 'go'\n\trun:1: in function <run:1>",
        );
        assert_eq!(
            roblox_error(&error),
            "Workspace.Script:2: boom\n    Stack Begin\n    \
             Script 'Workspace.Script', Line 2 - function go\n    Stack End"
        );
    }
}
