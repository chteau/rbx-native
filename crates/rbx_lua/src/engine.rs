//! The Roblox runtime both VMs share, the command bar's [`crate::Runtime`]
//! and each plugin's: the scheduler behind `task`, signals and instance
//! events, `require` of `ModuleScript`s, JSON and `CollectionService`.
//!
//! A VM carries one [`Engine`] as app data. What differs between the two
//! hosts (where time comes from, where output goes, which root instances
//! are the host's own rather than the place's) is behind [`Host`].

mod attribute_types;
pub(crate) mod changes;
pub(crate) mod collection;
pub(crate) mod edit;
pub(crate) mod edit_physics;
pub(crate) mod events;
pub(crate) mod frame;
pub(crate) mod json;
pub(crate) mod parallel;
pub(crate) mod require;
pub(crate) mod scheduler;
pub(crate) mod signal;
pub(crate) mod simulation;
pub(crate) mod thread_error;
pub(crate) mod variant_physics;

use std::cell::RefCell;
use std::rc::Rc;

use mlua::{Lua, Thread};
use rbx_dom::Ref;

use crate::ctx::Ctx;
use crate::output::LineKind;
use require::Modules;
use scheduler::Scheduler;
use signal::Signals;

pub(crate) trait Host {
    /// Seconds on the VM's clock: `time()` and every timer.
    fn now(&self) -> f64;

    /// Told the time `scheduler::tick` runs at.
    fn set_now(&self, _now: f64) {}

    /// Whether the clock only moves from frame to frame (a local Run). A
    /// timer is then never over in the frame it was set in, so
    /// `task.wait(0)` waits for the next frame, as in Roblox.
    fn frame_clock(&self) -> bool {
        false
    }

    /// A fresh id, for an await and for anything else the host numbers.
    fn next_id(&self) -> u32;

    fn output(&self, kind: LineKind, text: String);

    /// The DataModel's `LogService:GetLogHistory()` lines; `None` keeps
    /// none.
    fn log_history(&self) -> Option<crate::LogHistory> {
        None
    }

    /// `thread` raised `error` while the scheduler resumed it outside the
    /// runner (a script's main chunk, a raw coroutine that waited).
    fn thread_failed(&self, _thread: &Thread, error: mlua::Error) {
        self.output(LineKind::Error, thread_error::roblox_error(&error));
    }

    /// The signals the host adds to a reparenting (see
    /// `server::Physics::reparented`).
    fn reparented(
        &self,
        _child: Ref,
        _old: Option<Ref>,
        _new: Option<Ref>,
        _after: bool,
    ) -> Vec<(Ref, String, Vec<crate::plugin::api::Arg>)> {
        Vec::new()
    }

    /// Whether a root of the DOM belongs to the host rather than to the
    /// place (a plugin's parked instances): `DescendantAdded` on `game` and
    /// `CollectionService:GetTagged` leave those out.
    fn is_parked(&self, _root: Ref) -> bool {
        false
    }
}

pub(crate) struct Engine {
    pub(crate) ctx: Ctx,
    pub(crate) host: Rc<dyn Host>,
    pub(crate) scheduler: RefCell<Scheduler>,
    pub(crate) signals: RefCell<Signals>,
    pub(crate) modules: RefCell<Modules>,
    /// Whether `TweenService` has a tween playing, which needs frames.
    pub(crate) tweening: std::cell::Cell<bool>,
    /// Instances whose `Destroying` already fired from `Destroy` itself
    /// (see `changes::destroying`), so their `Removed` doesn't fire it again.
    pub(crate) destroyed: RefCell<std::collections::HashSet<Ref>>,
    /// The attributes last heard of on each instance something listens to
    /// attributes on, so a change fires only for the names it changed (see
    /// `changes::Firing::attributes`).
    pub(crate) attributes: RefCell<
        std::collections::HashMap<Ref, std::collections::BTreeMap<String, rbx_dom::Variant>>,
    >,
}

impl Engine {
    pub(crate) fn new(ctx: Ctx, host: Rc<dyn Host>) -> Rc<Self> {
        Rc::new(Engine {
            ctx,
            host,
            scheduler: RefCell::default(),
            signals: RefCell::default(),
            modules: RefCell::default(),
            tweening: Default::default(),
            destroyed: RefCell::default(),
            attributes: RefCell::default(),
        })
    }
}

/// The [`Engine`] of the VM running this callback; every binding that
/// needs one is only installed by [`install`], so a missing one is a bug.
pub(crate) fn engine(lua: &Lua) -> Rc<Engine> {
    lua.app_data_ref::<Rc<Engine>>()
        .expect("engine binding called in a VM without an engine")
        .clone()
}

/// Makes `engine` the VM's and installs the scheduler's globals. Call
/// before sandboxing.
pub(crate) fn install(lua: &Lua, engine: Rc<Engine>) -> mlua::Result<()> {
    lua.set_app_data(engine);
    simulation::install(lua);
    scheduler::install(lua)?;
    parallel::install(lua)?;
    crate::luau::lock_metatables(lua)
}
