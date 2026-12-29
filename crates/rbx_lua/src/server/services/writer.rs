//! `TextGenerator:GenerateTextAsync` (`writer.luau`): the request as a
//! script made it, and whoever writes the text.

use std::rc::Rc;

use mlua::{Lua, Result, Table};
use serde_json::Value;

use super::{checked, in_background, scheduler, Runtime};

/// One request for text, checked for its types and for nothing else.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextAsk {
    /// The user ids of the players whose words may be in it.
    pub players: Vec<i64>,
    pub system: String,
    pub prompt: String,
    /// What an earlier answer gave to go on from, or empty.
    pub context: String,
    /// The JSON schema the answer has to follow, or empty.
    pub schema: String,
    /// The longest answer in tokens, 0 when the script didn't say.
    pub most: u32,
    pub temperature: f64,
    pub top: f64,
    pub seed: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextAnswer {
    pub text: String,
    pub context: String,
    pub model: String,
}

/// Who writes the text. Called off the script thread, and may take its time;
/// the error is the script's to read.
pub trait TextModel: Send + Sync + std::fmt::Debug {
    fn write(&self, ask: &TextAsk) -> std::result::Result<TextAnswer, String>;
}

fn read(text: &str) -> Option<TextAsk> {
    let value: Value = serde_json::from_str(text).ok()?;
    let text = |name: &str| value[name].as_str().unwrap_or_default().to_owned();
    let number = |name: &str| value[name].as_f64().unwrap_or_default();
    let players = value["players"].as_array()?.iter();
    Some(TextAsk {
        players: players
            .filter_map(|id| id.as_f64())
            .map(|id| id as i64)
            .collect(),
        system: text("system"),
        prompt: text("prompt"),
        context: text("context"),
        schema: text("schema"),
        most: number("most") as u32,
        temperature: number("temperature"),
        top: number("top"),
        seed: number("seed") as i64,
    })
}

/// Gives `host` what the module calls.
pub(super) fn host(lua: &Lua, runtime: &Rc<Runtime>, host: &Table) -> Result<()> {
    let runtime = runtime.clone();
    let write = lua.create_function(move |lua, ask: String| {
        let model = runtime.config.borrow().text.clone();
        Ok(in_background(lua, &runtime, move || {
            let model = model.ok_or("GenerateTextAsync isn't available in this game")?;
            let ask = read(&ask).ok_or("GenerateTextAsync: the request can't be read")?;
            let answer = model.write(&ask)?;
            Ok(serde_json::json!({
                "text": answer.text, "context": answer.context, "model": answer.model,
            }))
        }))
    })?;
    host.set(
        "write_text",
        checked(lua, scheduler::yielding(lua, write)?)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_reads_as_the_module_writes_it() {
        let ask = read(
            r#"{"players":[4503599627370497],"system":"Be a troll.","prompt":"hi","most":50,
                "temperature":0.7,"top":0.9,"seed":3,"context":"","schema":""}"#,
        )
        .unwrap();
        assert_eq!(ask.players, [4_503_599_627_370_497]);
        assert_eq!((ask.most, ask.seed), (50, 3));
        assert_eq!(ask.system, "Be a troll.");
        assert_eq!(read("[1]"), None);
        assert_eq!(read(r#"{"players":[]}"#).unwrap().players, [0i64; 0]);
    }
}
