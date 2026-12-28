//! State shared between every binding.

use std::cell::{RefCell, RefMut};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::output::{LineKind, Output};
use crate::printed::PrintPart;

/// Handle to the DOM, the reflection data and the captured output.
///
/// Every userdata needs the same three things, and mlua requires userdata to own
/// its state (`'static`), so they are shared through `Rc`. `RefCell` rather than
/// a lock because a `Runtime` is single-threaded by construction: mlua is built
/// without its `send` feature, so nothing here can cross a thread boundary.
#[derive(Clone)]
pub(crate) struct Ctx {
    dom: Rc<RefCell<WeakDom>>,
    database: Rc<ReflectionDatabase>,
    output: Rc<RefCell<Output>>,
    guard: Option<WriteGuard>,
    /// Told about every write before it is checked; see `WriteHook`.
    on_write: Option<WriteHook>,
    /// Class and name of instances scripts destroyed: Roblox keeps a
    /// destroyed instance readable (`Parent` nil), so a handler that gets
    /// one late can still ask what it was.
    tombstones: Rc<RefCell<HashMap<Ref, (String, String)>>>,
    /// What scripts hold; see `Remains`.
    remains: Rc<RefCell<Remains>>,
    /// Lets host objects that are instances in Roblox but handles here fill
    /// an `Instance` property; see [`HandleBridge`].
    handles: Rc<RefCell<Option<Rc<dyn HandleBridge>>>>,
    /// Where `print`/`warn` lines are recorded for `GetLogHistory`, when
    /// the VM keeps a history (see `log_history`).
    log: Rc<RefCell<Option<crate::LogHistory>>>,
    /// The change numbers of scripts' own property writes, with what an
    /// attachment's `CFrame` write replaced; see [`Ctx::script_write`].
    script_writes: Rc<RefCell<BTreeMap<u64, Option<AttachmentWrite>>>>,
    /// The object properties that hold `game`; see [`Ctx::point_at_game`].
    at_game: Rc<RefCell<HashSet<(Ref, String)>>>,
}

/// An attachment's frame before a script wrote it, and whether the write
/// named one of its axes (`Axis`, `WorldSecondaryAxis`), which Studio
/// answers with both axes' signals.
#[derive(Clone, Copy)]
pub(crate) struct AttachmentWrite {
    pub(crate) before: CFrameData,
    pub(crate) axis: bool,
}

/// Stands host handles in for instances in `Instance`-typed properties
/// (`ObjectValue.Value = toolbar`): a handle gets a placeholder instance of
/// its class when assigned, and reading the property gives the handle back.
pub(crate) trait HandleBridge {
    /// The placeholder for `data`, made on first use; `None` when `data` is
    /// not a handle.
    fn referent(&self, ctx: &Ctx, data: &mlua::AnyUserData) -> Option<Ref>;
    /// The handle `referent` stands for, if it is a placeholder.
    fn value(&self, lua: &mlua::Lua, referent: Ref) -> Option<mlua::Result<mlua::Value>>;
}

/// Decides whether a script may write to an instance; `Err` carries the
/// reason. The third argument is the instance being parented under it,
/// when that is the write.
pub(crate) type WriteGuard = Rc<dyn Fn(&WeakDom, Ref, Option<Ref>) -> Result<(), String>>;

/// Sees the DOM as it stands just before a write to an instance (the
/// plugin host's undo point copies the place here, see `plugin::undo`).
pub(crate) type WriteHook = Rc<dyn Fn(&WeakDom, Ref)>;

impl Ctx {
    /// Remembers whether `referent`'s object property `name` holds `game`,
    /// which has no DOM node to refer to.
    pub(crate) fn point_at_game(&self, referent: Ref, name: &str, on: bool) {
        let mut at_game = self.at_game.borrow_mut();
        if on {
            at_game.insert((referent, name.to_owned()));
        } else if !at_game.is_empty() {
            at_game.remove(&(referent, name.to_owned()));
        }
    }

    pub(crate) fn holds_game(&self, referent: Ref, name: &str) -> bool {
        let at_game = self.at_game.borrow();
        !at_game.is_empty() && at_game.contains(&(referent, name.to_owned()))
    }

    pub(crate) fn set_handle_bridge(&self, bridge: Rc<dyn HandleBridge>) {
        *self.handles.borrow_mut() = Some(bridge);
    }

    pub(crate) fn handle_referent(&self, data: &mlua::AnyUserData) -> Option<Ref> {
        let bridge = self.handles.borrow().clone()?;
        bridge.referent(self, data)
    }

    pub(crate) fn handle_value(
        &self,
        lua: &mlua::Lua,
        referent: Ref,
    ) -> Option<mlua::Result<mlua::Value>> {
        let bridge = self.handles.borrow().clone()?;
        bridge.value(lua, referent)
    }

    pub(crate) fn with_guard(mut self, guard: WriteGuard) -> Self {
        self.guard = Some(guard);
        self
    }

    pub(crate) fn with_write_hook(mut self, hook: WriteHook) -> Self {
        self.on_write = Some(hook);
        self
    }

    /// Borrows the DOM immutably, so call it before `dom_mut()`.
    pub(crate) fn check_write(&self, referent: Ref) -> mlua::Result<()> {
        if let Some(hook) = &self.on_write {
            hook(&self.dom.borrow(), referent);
        }
        self.guarded(referent, None)
    }

    /// [`Ctx::check_write`] for parenting `child` under `parent`.
    pub(crate) fn check_adopt(&self, parent: Ref, child: Ref) -> mlua::Result<()> {
        if let Some(hook) = &self.on_write {
            hook(&self.dom.borrow(), parent);
        }
        self.guarded(parent, Some(child))
    }

    fn guarded(&self, referent: Ref, child: Option<Ref>) -> mlua::Result<()> {
        match &self.guard {
            Some(guard) => guard(&self.dom.borrow(), referent, child).map_err(mlua::Error::runtime),
            None => Ok(()),
        }
    }

    pub(crate) fn new(
        dom: Rc<RefCell<WeakDom>>,
        database: Rc<ReflectionDatabase>,
        output: Rc<RefCell<Output>>,
    ) -> Self {
        Ctx {
            dom,
            database,
            output,
            guard: None,
            on_write: None,
            tombstones: Rc::default(),
            remains: Rc::default(),
            handles: Rc::default(),
            log: Rc::default(),
            script_writes: Rc::default(),
            at_game: Rc::default(),
        }
    }

    /// Runs `write`, a script's own write to `referent`, marking what it
    /// logs on `referent`: Roblox fires the properties such a write
    /// derives (`Position` for `CFrame`), and not for a part a model's
    /// `PivotTo` carried or the engine moved (see `changes::derived`).
    /// `written` is the name the script wrote (`Axis`), which may be
    /// stored under another (`CFrame`).
    pub(crate) fn script_write<T>(
        &self,
        referent: Ref,
        written: &str,
        write: impl FnOnce() -> T,
    ) -> T {
        let (before, frame) = {
            let dom = self.dom.borrow();
            // Which of an attachment's views fire depends on what moved.
            let frame = dom
                .get(referent)
                .filter(|i| self.database.is_subclass_of(i.class(), "Attachment"))
                .map(|i| match i.properties().get("CFrame") {
                    Some(Variant::CFrame(frame)) => *frame,
                    _ => CFrameData {
                        position: Vector3Data {
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        },
                        rotation: rbx_dom::rotation::IDENTITY,
                    },
                });
            (dom.mutations(), frame)
        };
        let out = write();
        let dom = self.dom.borrow();
        let logged = dom.changes().iter().rev();
        let mut marks = self.script_writes.borrow_mut();
        for (number, change) in (before + 1..=dom.mutations()).rev().zip(logged) {
            if let rbx_dom::Change::Property { referent: r, name } = change {
                if *r == referent {
                    let axis = written.ends_with("Axis");
                    let attachment = frame
                        .filter(|_| name == "CFrame")
                        .map(|before| AttachmentWrite { before, axis });
                    marks.insert(number, attachment);
                }
            }
        }
        out
    }

    /// Whether change `number` is a script's own write (see
    /// [`Ctx::script_write`]), with the attachment frame it replaced;
    /// marks before it are dropped, as changes fire in order.
    pub(crate) fn take_script_write(&self, number: u64) -> Option<Option<AttachmentWrite>> {
        let mut marks = self.script_writes.borrow_mut();
        *marks = marks.split_off(&number);
        marks.remove(&number)
    }

    /// Records every printed line in `history` from now on.
    pub(crate) fn record_log(&self, history: crate::LogHistory) {
        *self.log.borrow_mut() = Some(history);
    }

    /// Removes `root` and its subtree from `dom`, as every removal a script
    /// may see must: each instance a script holds is kept destroyed (see
    /// `WeakDom::remove_keeping`), as Roblox keeps one readable and
    /// writable for as long as something refers to it.
    pub(crate) fn remove(&self, dom: &mut WeakDom, root: Ref) {
        {
            let mut tombstones = self.tombstones.borrow_mut();
            let mut stack = vec![root];
            while let Some(r) = stack.pop() {
                if let Some(i) = dom.get(r) {
                    tombstones.insert(r, (i.class().to_string(), i.name().to_string()));
                    stack.extend_from_slice(i.children());
                }
            }
        }
        let mut remains = self.remains.borrow_mut();
        remains.settle(dom);
        dom.remove_keeping(root, |r| remains.held.contains_key(&r));
    }

    /// A script now holds `referent` (its one userdata was made).
    pub(crate) fn hold(&self, referent: Ref) {
        let mut remains = self.remains.borrow_mut();
        if let Ok(mut dom) = self.dom.try_borrow_mut() {
            remains.settle(&mut dom);
        }
        *remains.held.entry(referent).or_default() += 1;
    }

    /// A userdata of `referent` was collected. Unless a newer one was made
    /// since (the cache lets one go well before the collector finalizes
    /// it), no script holds it any more: what it was, if it was destroyed,
    /// can go. The DOM may be borrowed mid-collection; it goes at the next
    /// `hold` or `remove` then.
    pub(crate) fn let_go(&self, referent: Ref) {
        if let Ok(mut remains) = self.remains.try_borrow_mut() {
            if let Some(handles) = remains.held.get_mut(&referent) {
                *handles -= 1;
                if *handles > 0 {
                    return;
                }
            }
            remains.held.remove(&referent);
            match self.dom.try_borrow_mut() {
                Ok(mut dom) => remains.release(&mut dom, referent),
                Err(_) => remains.unheld.push(referent),
            }
        }
    }

    /// Lets go of what was removed since with nobody to say whether a
    /// script holds it (see `WeakDom::remove_loose`).
    pub(crate) fn settle(&self) {
        if let (Ok(mut remains), Ok(mut dom)) =
            (self.remains.try_borrow_mut(), self.dom.try_borrow_mut())
        {
            remains.settle(&mut dom);
        }
    }

    /// Every instance a script holds.
    pub(crate) fn held(&self) -> Vec<Ref> {
        self.remains.borrow().held.keys().copied().collect()
    }

    /// Notes the instances scripts hold in `dom` as it leaves their hands
    /// (the plugin host gives the place back to the editor between
    /// dispatches), for [`Ctx::readmit`].
    pub(crate) fn note_held(&self, dom: &WeakDom) {
        let mut remains = self.remains.borrow_mut();
        let seen = remains
            .held
            .keys()
            .filter_map(|&r| {
                let instance = dom.shared(r)?;
                let seen = Seen {
                    parent: dom.parent(r),
                    destroyed: dom.get(r).is_none(),
                    instance,
                };
                Some((r, seen))
            })
            .collect();
        remains.seen = seen;
    }

    /// Brings back each held instance [`Ctx::note_held`] saw that `dom`
    /// lacks now (the editor deleted it, an undo or Stop put back a copy
    /// without it), as Studio leaves one its Explorer deleted or an undo
    /// took out: parented to nil, under the instance it hung under if that
    /// comes back too. A destroyed one stays destroyed.
    pub(crate) fn readmit(&self, dom: &mut WeakDom) {
        let seen = std::mem::take(&mut self.remains.borrow_mut().seen);
        let gone: Vec<(Ref, Seen)> = seen
            .into_iter()
            .filter(|(r, _)| dom.get_or_destroyed(*r).is_none())
            .collect();
        let back: HashSet<Ref> = gone
            .iter()
            .filter(|(_, seen)| !seen.destroyed)
            .map(|(r, _)| *r)
            .collect();
        for (r, seen) in &gone {
            if seen.destroyed {
                dom.keep_destroyed(seen.instance.clone());
                continue;
            }
            let mut instance =
                rbx_dom::Instance::new(*r, seen.instance.class(), seen.instance.name());
            *instance.properties_mut() = seen.instance.properties().clone();
            dom.insert(instance);
        }
        for (r, seen) in &gone {
            match seen.parent.filter(|p| back.contains(p)) {
                Some(parent) => dom.set_parent(*r, Some(parent)),
                None if back.contains(r) => dom.unparent(*r),
                None => {}
            }
        }
    }

    /// The class and name a destroyed instance had.
    pub(crate) fn tombstone(&self, referent: Ref) -> Option<(String, String)> {
        self.tombstones.borrow().get(&referent).cloned()
    }

    pub(crate) fn dom(&self) -> std::cell::Ref<'_, WeakDom> {
        self.dom.borrow()
    }

    /// The cell the DOM lives in, for what reads it on its own (the
    /// simulation an edited place's scripts ask).
    pub(crate) fn dom_cell(&self) -> Rc<RefCell<WeakDom>> {
        self.dom.clone()
    }

    pub(crate) fn dom_mut(&self) -> RefMut<'_, WeakDom> {
        self.dom.borrow_mut()
    }

    pub(crate) fn database(&self) -> &ReflectionDatabase {
        &self.database
    }

    /// A line of `LogService:Info`: printed as any other, but of a kind of
    /// its own to whoever reads the log.
    pub(crate) fn info(&self, text: String) {
        if let Some(history) = &*self.log.borrow() {
            history.push(crate::MessageType::Info, text.clone());
        }
        self.output.borrow_mut().push_text(LineKind::Print, text);
    }

    pub(crate) fn print(&self, kind: LineKind, parts: Vec<PrintPart>) {
        if let Some(history) = &*self.log.borrow() {
            history.push(kind.into(), crate::printed::text(&parts));
        }
        self.output.borrow_mut().push(kind, parts);
    }
}

/// The instances scripts hold, so a removal keeps them (see
/// [`Ctx::remove`]); a destroyed one is let go when its handle is
/// collected, so a game that destroys parts all session long keeps only
/// what it still refers to.
#[derive(Default)]
pub(crate) struct Remains {
    /// With how many userdata each has: a dead one not finalized yet still
    /// counts.
    held: HashMap<Ref, u32>,
    /// Let go while the DOM was borrowed: still to forget.
    unheld: Vec<Ref>,
    /// See [`Ctx::note_held`].
    seen: HashMap<Ref, Seen>,
}

/// A held instance as [`Ctx::note_held`] saw it.
struct Seen {
    instance: std::sync::Arc<rbx_dom::Instance>,
    parent: Option<Ref>,
    destroyed: bool,
}

impl Remains {
    fn settle(&mut self, dom: &mut WeakDom) {
        let unheld = std::mem::take(&mut self.unheld);
        for r in unheld.into_iter().chain(dom.take_loose()) {
            if !self.held.contains_key(&r) {
                self.release(dom, r);
            }
        }
    }

    /// Lets go of destroyed instance `r`, with what was parented under it
    /// since; the instances there a script holds are parented to nil.
    fn release(&self, dom: &mut WeakDom, r: Ref) {
        let mut under = dom
            .destroyed(r)
            .map(|i| i.children().to_vec())
            .unwrap_or_default();
        dom.forget(r);
        let mut unheld = Vec::new();
        while let Some(r) = under.pop() {
            if self.held.contains_key(&r) {
                dom.unparent(r);
            } else {
                under.extend(dom.get(r).iter().flat_map(|i| i.children()));
                unheld.push(r);
            }
        }
        for r in unheld {
            dom.remove(r);
        }
    }
}
