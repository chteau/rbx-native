//! A reported run in a game's DataModel: `execute_luau` and the input
//! tools during a Local Run, answered with what the code produced.

use std::cell::RefCell;
use std::rc::Rc;

use mlua::{Function, MultiValue, Value};

use super::ServerVm;
use crate::engine::Host;
use crate::output::LineKind;
use crate::Reported;

/// Studio's name for code run over MCP, as on the Edit side.
const CHUNK: &str = "=AssistantCommand";

/// As `Runtime::start_reported`'s: errors raised after a yield are caught too.
const WRAPPER: &str = "local f, serialize, done = ...; \
    done(xpcall(function() return serialize((f())) end, function(e) return tostring(e) end))";

impl ServerVm {
    /// Queues `source` with the deferred threads, REPL-style (`return
    /// <source>` first, so a bare expression yields its value). Its first
    /// return value goes through `serializer` (a chunk returning
    /// `function(value): string`) into the slot as Ok; an error lands as
    /// Err and in this peer's Output. A compile error fills the slot at once.
    pub fn start_reported(&self, source: &str, serializer: &str) -> Reported {
        let slot: Reported = Rc::new(RefCell::new(None));
        if let Err(error) = self.queue_reported(source, serializer, &slot) {
            let text = error.to_string();
            self.host.output(LineKind::Error, text.clone());
            *slot.borrow_mut() = Some(Err(text));
        }
        slot
    }

    fn queue_reported(&self, source: &str, serializer: &str, slot: &Reported) -> mlua::Result<()> {
        let scope = self.lua.create_table()?;
        let meta = self.lua.create_table()?;
        meta.set("__index", self.lua.globals())?;
        scope.set_metatable(Some(meta))?;
        let load = |text: &str| {
            self.lua
                .load(text)
                .set_name(CHUNK)
                .set_environment(scope.clone())
                .into_function()
        };
        let chunk = load(&format!("return {source}")).or_else(|_| load(source))?;
        let serialize: Function = self.lua.load(serializer).call(())?;
        let target = slot.clone();
        let host = self.host.clone();
        let done = self
            .lua
            .create_function(move |_, (ok, value): (bool, Value)| {
                let text = match &value {
                    Value::String(text) => text.to_string_lossy().to_string(),
                    other => format!("{other:?}"),
                };
                if !ok {
                    host.output(LineKind::Error, text.clone());
                }
                *target.borrow_mut() = Some(if ok { Ok(text) } else { Err(text) });
                Ok(())
            })?;
        let wrapper = self.lua.load(WRAPPER).set_name("=run").into_function()?;
        self.spawn(
            wrapper,
            MultiValue::from_iter([
                Value::Function(chunk),
                Value::Function(serialize),
                Value::Function(done),
            ]),
        )
        .map_err(|error| mlua::Error::runtime(error.to_string()))
    }
}
