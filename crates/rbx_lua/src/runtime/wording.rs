//! A bad argument in Roblox's words. mlua reports one by the Rust type it
//! wanted ("error converting Lua nil to String"), which says nothing to a
//! script's author, and scripts that match on Roblox's text miss it.

use crate::LuaError;

/// The kinds of value a method says it can't cast to.
fn luau_name(rust: &str) -> &str {
    match rust {
        "String" | "&str" | "BorrowedStr" | "LuaString" | "string" => "string",
        "f32" | "f64" | "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize"
        | "integer" => "number",
        "bool" => "boolean",
        "userdata" | "UserDataRef" | "AnyUserData" => "Instance",
        other => other,
    }
}

/// `error` (a [`LuaError::BadArgument`]'s parts) as Roblox puts it.
/// `line` is the calling line (`Script:3: `), which Roblox's own functions
/// carry and its instance methods don't.
pub(super) fn bad_argument(
    to: Option<&str>,
    position: usize,
    name: Option<&str>,
    cause: &LuaError,
    line: &str,
) -> Option<String> {
    let method = to.and_then(|to| to.rsplit('.').next()).unwrap_or_default();
    if name == Some("self") {
        return Some(format!(
            "Expected ':' not '.' calling member function {method}"
        ));
    }
    let (wanted, got) = wanted_and_got(cause)?;
    let missing = matches!(got.as_str(), "nil" | "missing argument" | "no value");
    let on_instance =
        to.is_some_and(|to| to.starts_with("LuaInstance.") || to.starts_with("LuaGame."));
    Some(match (on_instance, missing) {
        // `self` is their first argument, and they don't count it.
        (true, true) => format!("Argument {} missing or nil", position.saturating_sub(1)),
        (true, false) if wanted == "Instance" => "Unable to cast value to Object".to_owned(),
        (true, false) => format!("Unable to cast {got} to {wanted}"),
        (false, true) => format!("{line}missing argument #{position} ({wanted} expected)"),
        (false, false) => {
            format!("{line}invalid argument #{position} ({wanted} expected, got {got})")
        }
    })
}

fn wanted_and_got(cause: &LuaError) -> Option<(String, String)> {
    match cause {
        LuaError::FromLuaConversionError { from, to, .. } => {
            Some((luau_name(to).to_owned(), luau_name(from).to_owned()))
        }
        // What `datatypes::from_userdata` says.
        LuaError::RuntimeError(message) => {
            let (wanted, got) = message.split_once(" expected, got ")?;
            let one_word = |text: &str| !text.contains([' ', ':']);
            (one_word(wanted) && one_word(got)).then(|| (wanted.to_owned(), got.to_owned()))
        }
        LuaError::BadArgument { cause, .. } | LuaError::CallbackError { cause, .. } => {
            wanted_and_got(cause)
        }
        _ => None,
    }
}

/// The innermost script line of a traceback, as `Script:3: `.
pub(super) fn calling_line(traceback: &str) -> String {
    traceback
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("[C]") && !line.starts_with("stack traceback"))
        .find_map(|line| {
            let (source, rest) = line.split_once(':')?;
            let digits = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            (digits > 0).then(|| format!("{source}:{}: ", &rest[..digits]))
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::calling_line;

    #[test]
    fn the_calling_line_is_the_innermost_script_one() {
        assert_eq!(
            calling_line("[C] in ?\nServer:12 function go\nServer:20"),
            "Server:12: "
        );
        assert_eq!(calling_line("[C] in ?"), "");
    }
}
