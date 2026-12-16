//! DataStore fault injection for headless test sessions: the `rbxnative`
//! table a test gets queues failures or throttling for the next calls of a
//! DataStore method, which the emulation (`services/datastore.luau`) takes
//! in its request path through `host.fault`. Only a VM [`install`] ran on
//! has a queue, so Local Run's calls never fail this way.

use std::collections::{HashMap, VecDeque};

use mlua::{Lua, Table};

/// The methods that make a request, as `request` in `datastore.luau`
/// names them.
const METHODS: &[&str] = &[
    "GetAsync",
    "BatchGetAsync",
    "SetAsync",
    "UpdateAsync",
    "IncrementAsync",
    "RemoveAsync",
    "GetSortedAsync",
    "ListKeysAsync",
    "ListVersionsAsync",
    "GetVersionAsync",
    "GetVersionAtTimeAsync",
    "RemoveVersionAsync",
    "ListDataStoresAsync",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Fault {
    /// API Services rejects the request (a 502).
    Error,
    /// The throttle queue is full: the request is dropped (a 30x).
    Dropped,
    /// The request waits in the throttle queue, then goes through: this
    /// long, or as long as the budget takes to refill.
    Throttle(Option<f64>),
}

impl Fault {
    /// What `host.fault` hands the Luau side.
    pub(crate) fn parts(self) -> (&'static str, Option<f64>) {
        match self {
            Fault::Error => ("error", None),
            Fault::Dropped => ("dropped", None),
            Fault::Throttle(seconds) => ("throttle", seconds),
        }
    }
}

#[derive(Default)]
struct Faults(HashMap<String, VecDeque<Fault>>);

/// Gives `lua` a fault queue and returns the `rbxnative` table over it:
/// `datastore.failNext(method, count?, kind?)` (`"error"`, the default,
/// or `"throttle"`), `datastore.throttleNext(method, count?, seconds?)`
/// and `datastore.reset()`.
pub fn install(lua: &Lua) -> mlua::Result<Table> {
    lua.set_app_data(Faults::default());
    let datastore = lua.create_table()?;
    datastore.set(
        "failNext",
        lua.create_function(
            |lua, (method, count, kind): (String, Option<u32>, Option<String>)| {
                let fault = match kind.as_deref().unwrap_or("error") {
                    "error" => Fault::Error,
                    "throttle" => Fault::Dropped,
                    other => return Err(unknown_kind(other)),
                };
                queue(lua, "failNext", method, count, fault)
            },
        )?,
    )?;
    datastore.set(
        "throttleNext",
        lua.create_function(
            |lua, (method, count, seconds): (String, Option<u32>, Option<f64>)| {
                queue(lua, "throttleNext", method, count, Fault::Throttle(seconds))
            },
        )?,
    )?;
    datastore.set(
        "reset",
        lua.create_function(|lua, ()| {
            if let Some(mut faults) = lua.app_data_mut::<Faults>() {
                faults.0.clear();
            }
            Ok(())
        })?,
    )?;
    let api = lua.create_table()?;
    api.set("datastore", datastore)?;
    Ok(api)
}

fn unknown_kind(kind: &str) -> mlua::Error {
    mlua::Error::runtime(format!(
        "rbxnative.datastore.failNext: unknown kind '{kind}' (error or throttle)"
    ))
}

fn queue(
    lua: &Lua,
    call: &str,
    method: String,
    count: Option<u32>,
    fault: Fault,
) -> mlua::Result<()> {
    if !METHODS.contains(&method.as_str()) {
        return Err(mlua::Error::runtime(format!(
            "rbxnative.datastore.{call}: no DataStore method named '{method}'"
        )));
    }
    let mut faults = lua
        .app_data_mut::<Faults>()
        .ok_or_else(|| mlua::Error::runtime("rbxnative is not installed on this VM"))?;
    let queued = faults.0.entry(method).or_default();
    queued.extend(std::iter::repeat_n(fault, count.unwrap_or(1) as usize));
    Ok(())
}

/// The next fault queued for `method`, taking it off the queue.
pub(crate) fn take(lua: &Lua, method: &str) -> Option<Fault> {
    lua.app_data_mut::<Faults>()?.0.get_mut(method)?.pop_front()
}
