//! Instance events replayed from the DOM's change log.
//!
//! Scripts write the DOM through plain property writes, so events are not
//! raised at the write: the host reads the changes a run made once it has
//! run and hands them to [`fire_changes`].

use std::collections::HashMap;

use mlua::{Lua, MultiValue, Result, Value};
use rbx_dom::{CFrameData, Change, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::engine;
use super::events::{game_signal, instance_key, read_attributes, ATTRIBUTES};
use super::{scheduler, signal};
use crate::ctx::{AttachmentWrite, Ctx};
use crate::plugin::api::Arg;

/// Drains `dom`'s change log, with the number [`fire_changes`] needs: the
/// first change's place in the DOM's mutation count.
pub(crate) fn take_changes(dom: &mut WeakDom) -> (Vec<Change>, Option<u64>) {
    let changes = dom.take_changes();
    let first = first_number(dom, changes.len());
    (changes, Some(first))
}

/// The mutation number of the first of the last `count` changes logged.
pub(crate) fn first_number(dom: &WeakDom, count: usize) -> u64 {
    dom.mutations() + 1 - count as u64
}

/// `start` and every ancestor above it, nearest first.
pub(crate) fn chain(dom: &WeakDom, start: Option<Ref>) -> Vec<Ref> {
    let mut out = Vec::new();
    let mut at = start;
    while let Some(r) = at {
        if dom.get(r).is_none() {
            break;
        }
        out.push(r);
        at = dom.parent(r);
    }
    out
}

/// `root` and everything under it.
fn subtree(dom: &WeakDom, root: Ref) -> Vec<Ref> {
    let mut out = vec![root];
    let mut i = 0;
    while i < out.len() {
        if let Some(instance) = dom.get(out[i]) {
            out.extend_from_slice(instance.children());
        }
        i += 1;
    }
    out
}

/// The running scripts among `roots` and everything under them; none in a
/// VM that runs no scripts (a plugin's, the command bar's).
pub(crate) fn scripts_under(lua: &Lua, ctx: &Ctx, roots: &[Ref]) -> Vec<Ref> {
    let engine = lua.app_data_ref::<std::rc::Rc<super::Engine>>();
    let Some(engine) = engine else {
        return Vec::new();
    };
    let scheduler = engine.scheduler.borrow();
    if scheduler.started.is_empty() {
        return Vec::new();
    }
    let dom = ctx.dom();
    let mut under: Vec<Ref> = roots.iter().flat_map(|r| subtree(&dom, *r)).collect();
    under.retain(|r| scheduler.started.contains(r));
    under
}

/// One change being fired, with what [`signal::fire_at`] filters
/// connections by.
struct Firing<'a> {
    lua: &'a Lua,
    change: Option<u64>,
    /// This change's place in its batch, and where each instance's last
    /// parenting in the batch is: a descendant parented after this change
    /// wasn't under the instance yet, so its own change fires it.
    index: usize,
    last_parented: &'a HashMap<Ref, usize>,
}

impl Firing<'_> {
    fn emit(&self, referent: Ref, event: &str, args: &[Arg]) -> Result<()> {
        // A character streaming in asks for a dozen signals of each of its
        // instances and theirs above, nearly all without a listener.
        if !engine(self.lua).signals.borrow().may_listen(referent) {
            return Ok(());
        }
        signal::fire_at(self.lua, &instance_key(referent, event), args, self.change)
    }

    /// One reparenting, in a live server's order (rbx_sim's ReparentOrder
    /// golden): the old ancestors' `DescendantRemoving` for the instance
    /// and each of its descendants, the old parent's `ChildRemoved`; the
    /// new ancestors' `DescendantAdded` the same way, the new parent's
    /// `ChildAdded`; then `AncestryChanged`, deepest first, and last the
    /// instance's `Changed("Parent")` and `Changed:Parent`.
    fn parent(&self, referent: Ref, old: Option<Ref>, new: Option<Ref>) -> Result<()> {
        let (moved, old_chain, new_chain) = {
            let ctx = engine(self.lua).ctx.clone();
            let dom = ctx.dom();
            let mut moved = subtree(&dom, referent);
            moved.retain(|r| {
                *r == referent || self.last_parented.get(r).is_none_or(|i| *i <= self.index)
            });
            (moved, chain(&dom, old), chain(&dom, new))
        };
        // A script that leaves the game stops before anything hears of it.
        let running: Vec<Ref> = {
            let engine = engine(self.lua);
            let scheduler = engine.scheduler.borrow();
            let started = &scheduler.started;
            moved
                .iter()
                .copied()
                .filter(|r| started.contains(r))
                .collect()
        };
        if !running.is_empty() && self.in_place(&old_chain) && !self.in_place(&new_chain) {
            let destroying = engine(self.lua).destroyed.borrow().contains(&referent);
            let spared: &[Ref] = if destroying { &moved } else { &[] };
            scheduler::stop_scripts(self.lua, &running, spared)?;
        }
        let child = [Arg::Instance(referent)];
        let up = |chain: &[Ref], name: &str, parent: Option<Ref>, last: &str| -> Result<()> {
            let in_place = self.in_place(chain);
            for &r in &moved {
                let it = [Arg::Instance(r)];
                if in_place {
                    let key = game_signal(name).0;
                    signal::fire_at(self.lua, &key, &it, self.change)?;
                }
                for &a in chain {
                    self.emit(a, name, &it)?;
                }
            }
            if let Some(parent) = parent {
                self.emit(parent, last, &child)?;
            }
            Ok(())
        };
        up(&old_chain, "DescendantRemoving", old, "ChildRemoved")?;
        up(&new_chain, "DescendantAdded", new, "ChildAdded")?;
        super::collection::changed(self.lua, &[referent])?;
        self.host_signals(referent, old, new, false)?;
        let parent = new.map_or(Arg::Nil, Arg::Instance);
        for &r in moved.iter().rev() {
            self.emit(
                r,
                "AncestryChanged",
                &[Arg::Instance(referent), parent.clone()],
            )?;
        }
        // A value object's `Changed` fires for its `Value` only.
        let value_object = {
            let ctx = engine(self.lua).ctx.clone();
            let dom = ctx.dom();
            dom.get(referent)
                .is_some_and(|i| ctx.database().is_subclass_of(i.class(), "ValueBase"))
        };
        if !value_object {
            self.emit(referent, "Changed", &[Arg::String("Parent".into())])?;
        }
        self.emit(referent, "Changed:Parent", &[])?;
        self.host_signals(referent, old, new, true)
    }

    fn host_signals(
        &self,
        child: Ref,
        old: Option<Ref>,
        new: Option<Ref>,
        after: bool,
    ) -> Result<()> {
        let fire = engine(self.lua).host.reparented(child, old, new, after);
        for (owner, name, args) in fire {
            signal::fire(self.lua, &instance_key(owner, name.as_str()), &args)?;
        }
        Ok(())
    }

    /// Whether an ancestor chain (nearest first) ends at one of the place's
    /// services rather than at the host's own parked instances.
    fn in_place(&self, chain: &[Ref]) -> bool {
        let Some(&top) = chain.last() else {
            return false;
        };
        let engine = engine(self.lua);
        let service = engine
            .ctx
            .dom()
            .get(top)
            .is_some_and(|i| engine.ctx.database().is_service(i.class()));
        service && !engine.host.is_parked(top)
    }

    fn property(&self, ctx: &Ctx, referent: Ref, raw: &str) -> Result<()> {
        if raw == "Tags" {
            super::collection::changed(self.lua, &[referent])?;
        }
        // The log holds the spelling a file stores (`size`,
        // `Color3uint8`); a script hears `Size`, `Color`.
        let (name, value_object, hidden) = {
            let dom = ctx.dom();
            let instance = dom.get(referent);
            let name = instance.map_or_else(
                || raw.to_owned(),
                |i| ctx.database().canonical_name(i.class(), raw).to_owned(),
            );
            let value_object =
                instance.is_some_and(|i| ctx.database().is_subclass_of(i.class(), "ValueBase"));
            // A property scripts can't see (`MaterialService.BrickName`,
            // which `SetBaseMaterialOverride` writes) fires no `Changed`.
            let hidden = instance
                .and_then(|i| ctx.database().resolve_property(i.class(), &name))
                .is_some_and(|d| d.tags.iter().any(|tag| tag == "NotScriptable"));
            (name, value_object, hidden)
        };
        if hidden {
            return Ok(());
        }
        // A value object's `Changed` passes the new `Value` instead of a
        // property name, and fires for nothing else.
        if value_object {
            if name == "Value" {
                let value =
                    crate::property::get(self.lua, ctx, referent, "Value")?.unwrap_or(Value::Nil);
                signal::fire_values_at(
                    self.lua,
                    &instance_key(referent, "Changed"),
                    MultiValue::from_vec(vec![value]),
                    self.change,
                )?;
            }
            self.emit(referent, &format!("Changed:{name}"), &[])?;
        } else {
            let scripted = self.change.and_then(|n| ctx.take_script_write(n));
            let (derived, frame) = {
                let dom = ctx.dom();
                let instance = dom.get(referent);
                let derived = instance.and_then(|i| derived(ctx.database(), i.class(), &name));
                let frame = match instance.map(|i| i.properties().get("CFrame")) {
                    Some(Some(Variant::CFrame(frame))) => Some(*frame),
                    _ => None,
                };
                (derived, frame)
            };
            let names = match (scripted, derived) {
                (Some(Some(write)), _) => attachment_moved(write, frame.as_ref()),
                (Some(None), Some(names)) => names.to_vec(),
                _ => vec![name.as_str()],
            };
            for name in names {
                self.emit(referent, "Changed", &[Arg::String(name.into())])?;
                self.emit(referent, &format!("Changed:{name}"), &[])?;
            }
        }
        if name == ATTRIBUTES || name == "Attributes" {
            self.attributes(ctx, referent)?;
        }
        Ok(())
    }

    /// `AttributeChanged` for each attribute whose value a write changed,
    /// a removed one included, against what was last heard of; every
    /// attribute present when nothing listened before.
    fn attributes(&self, ctx: &Ctx, referent: Ref) -> Result<()> {
        let now = read_attributes(ctx, referent);
        let changed: Vec<String> = {
            let engine = engine(self.lua);
            let mut seen = engine.attributes.borrow_mut();
            match seen.get_mut(&referent) {
                Some(old) => {
                    let mut changed: Vec<String> = now
                        .iter()
                        .filter(|(k, v)| old.get(*k) != Some(*v))
                        .map(|(k, _)| k.clone())
                        .chain(old.keys().filter(|k| !now.contains_key(*k)).cloned())
                        .collect();
                    changed.sort();
                    *old = now;
                    changed
                }
                None => now.into_keys().collect(),
            }
        };
        for attribute in changed {
            self.emit(
                referent,
                "AttributeChanged",
                &[Arg::String(attribute.clone())],
            )?;
            self.emit(referent, &format!("AttributeChanged:{attribute}"), &[])?;
        }
        Ok(())
    }
}

/// What Roblox fires for a script's write to `name` on a `class`, measured
/// in Studio (each write's `Changed` names): a part's move fires its
/// views and the assembly's centre of mass, a colour its `BrickColor`, what
/// weighs its assembly's mass, a text its derived text. `TextBounds` is
/// left out: it fires on its own when the bounds move.
fn derived(db: &ReflectionDatabase, class: &str, name: &str) -> Option<&'static [&'static str]> {
    let is = |base| db.is_subclass_of(class, base);
    Some(match name {
        "CFrame" if is("BasePart") => &[
            "CFrame",
            "Position",
            "AssemblyCenterOfMass",
            "Orientation",
            "Rotation",
        ],
        "Color" if is("BasePart") => &["BrickColor", "Color"],
        "Size" if is("BasePart") => &["Size", "AssemblyMass", "Mass"],
        "Anchored" if is("BasePart") => &["Anchored", "AssemblyCenterOfMass", "AssemblyMass"],
        "Massless" if is("BasePart") => &["AssemblyMass", "Massless"],
        "Shape" if is("BasePart") => &["AssemblyCenterOfMass", "AssemblyMass", "Shape"],
        "CustomPhysicalProperties" if is("BasePart") => &[
            "AssemblyCenterOfMass",
            "AssemblyMass",
            "CurrentPhysicalProperties",
            "CustomPhysicalProperties",
        ],
        "Material" if is("BasePart") => &["CurrentPhysicalProperties", "Material"],
        "Text" if matches!(class, "TextLabel" | "TextButton" | "TextBox") => {
            &["ContentText", "Text", "TextFits"]
        }
        "TextSize" if matches!(class, "TextLabel" | "TextButton" | "TextBox") => {
            &["FontSize", "TextSize"]
        }
        "BackgroundColor3" if is("GuiObject") => &["BackgroundColor", "BackgroundColor3"],
        "CFrame" if class == "Camera" => &["CFrame", "CoordinateFrame"],
        // The two are written together, `FontFace` first: it tells for both.
        "FontFace" if has_font(class) => &["Font", "FontFace"],
        "Font" if has_font(class) => &[],
        "FieldOfView" if class == "Camera" => {
            &["DiagonalFieldOfView", "FieldOfView", "MaxAxisFieldOfView"]
        }
        "Disabled" if is("BaseScript") => &["Disabled", "Enabled"],
        _ => return None,
    })
}

fn has_font(class: &str) -> bool {
    matches!(class, "TextLabel" | "TextButton" | "TextBox")
}

/// What a script's write to an attachment's frame fires: the frame and its
/// world twin always, and each view (with its world twin) whose value moved.
/// Studio: `Position` fires `CFrame,Position,WorldCFrame,WorldPosition`; a
/// yaw leaves `SecondaryAxis` alone and so doesn't fire it, but a write to
/// either axis fires both once the frame turns.
fn attachment_moved(write: AttachmentWrite, new: Option<&CFrameData>) -> Vec<&'static str> {
    let old = &write.before;
    let new = new.copied().unwrap_or(CFrameData {
        position: rbx_dom::Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        rotation: rbx_dom::rotation::IDENTITY,
    });
    let moved = |a: &[f32], b: &[f32]| a.iter().zip(b).any(|(a, b)| (a - b).abs() > 1e-6);
    let column = |r: &[f32; 9], i: usize| [r[i], r[3 + i], r[6 + i]];
    let (p0, p1) = (old.position, new.position);
    let mut names = vec!["CFrame", "WorldCFrame"];
    if moved(&[p0.x, p0.y, p0.z], &[p1.x, p1.y, p1.z]) {
        names.extend(["Position", "WorldPosition"]);
    }
    let turned = moved(&old.rotation, &new.rotation);
    if turned {
        names.extend(["Orientation", "WorldOrientation"]);
    }
    let axes = turned && write.axis;
    if axes || moved(&column(&old.rotation, 0), &column(&new.rotation, 0)) {
        names.extend(["Axis", "WorldAxis"]);
    }
    if axes || moved(&column(&old.rotation, 1), &column(&new.rotation, 1)) {
        names.extend(["SecondaryAxis", "WorldSecondaryAxis"]);
    }
    names.sort_unstable();
    names
}

/// Fires this VM's instance signals for a change log, reading the DOM as it
/// is now. `first` is the first change's number in the DOM's mutation
/// count (see [`take_changes`]), so each change reaches only connections
/// made before it, as in Roblox, where an event goes to whoever is
/// connected when it fires; `None` for changes made outside any script,
/// which every connection hears.
///
/// `Property` → `Changed(name)` and `Changed:<name>`, with what a
/// script's write to a part derives (see [`derived`]), and
/// `AttributeChanged`/`AttributeChanged:<n>` for each attribute the write
/// changed (see `Firing::attributes`); `Parent` → see
/// `Firing::parent`;
/// `Added` with a parent and no later `Parent` change → as a `Parent`
/// change from nil; `Removed` →
/// `Destroying` on the instance. Only connected signals cost anything.
pub(crate) fn fire_changes(lua: &Lua, changes: &[Change], first: Option<u64>) -> Result<()> {
    let engine = engine(lua);
    let ctx = engine.ctx.clone();
    let mut last_parented = HashMap::new();
    for (index, change) in changes.iter().enumerate() {
        if let Change::Parent { referent, .. } | Change::Added(referent) = change {
            last_parented.insert(*referent, index);
        }
    }
    for (index, change) in changes.iter().enumerate() {
        let firing = Firing {
            lua,
            change: first.map(|first| first + index as u64),
            index,
            last_parented: &last_parented,
        };
        match change {
            // Nothing listens to it: its `Changed` (attribute ones too) would
            // find no handler. Tags also tell CollectionService.
            Change::Property { referent, name }
                if name != "Tags" && !engine.signals.borrow().may_listen(*referent) => {}
            Change::Property { referent, name } => firing.property(&ctx, *referent, name)?,
            // Gone without a trace (an undo took back an insert): a
            // `ChildAdded` handler couldn't even read its `Name`. One a
            // script destroyed since still can, and Studio still tells.
            Change::Parent { referent, .. } if ctx.dom().get_or_destroyed(*referent).is_none() => {}
            Change::Parent { referent, old, new } => firing.parent(*referent, *old, *new)?,
            Change::Added(referent) => {
                // `new_instance` with a parent logs the parenting too; that
                // change fires it, once.
                let reparented = changes[index..].iter().any(
                    |later| matches!(later, Change::Parent { referent: r, .. } if r == referent),
                );
                let parent = ctx.dom().parent(*referent);
                if parent.is_some() && !reparented {
                    firing.parent(*referent, None, parent)?;
                }
            }
            Change::Removed(referent) => {
                // Taken off first: its own `Destroying` handlers still run,
                // but under `Deferred` (see `destroy`).
                let running = engine.scheduler.borrow_mut().started.remove(referent);
                if running && signal::deferred_signals(lua) {
                    scheduler::stop_scripts(lua, &[*referent], &[])?;
                }
                if !engine.destroyed.borrow_mut().remove(referent) {
                    firing.emit(*referent, "Destroying", &[])?;
                }
                if running {
                    scheduler::stop_scripts(lua, &[*referent], &[])?;
                }
            }
            Change::Class(_) => {}
        }
    }
    ctx.settle();
    // The script-write marks of changes skipped above go too.
    if let (Some(first), Some(last)) = (first, changes.len().checked_sub(1)) {
        ctx.take_script_write(first + last as u64);
    }
    Ok(())
}

/// `Instance:Destroy`, in a live server's order (the ReparentOrder golden):
/// `root`'s `Destroying`, then its unparenting with that reparenting's
/// events (fired there and then), then each child destroyed the same way,
/// so a child's `Destroying` still finds the child under `root`. Fusion's
/// cleanup (Lemonade's widget) unparents each child from its `Destroying`;
/// a child that left `root` that way is spared. The `Removed` these leave
/// in the change log fire nothing more in this VM. A VM with no engine
/// (the command bar's) has no listeners to tell. Then, as Roblox's
/// `Destroy` does, every connection to an instance it removed is
/// disconnected.
///
/// The scripts among them stop as `root` leaves the game. Their `Destroying`
/// handlers still run, up to their first yield, and not at all under
/// `Deferred`: whatever those left goes at the end.
pub(crate) fn destroy(lua: &Lua, ctx: &Ctx, root: Ref) -> Result<()> {
    let mut gone = Vec::new();
    let outer = scheduler::set_stopped(lua, Vec::new());
    let mut destroyed = destroy_tree(lua, ctx, root, &mut gone);
    let stopped = scheduler::set_stopped(lua, outer);
    if !stopped.is_empty() {
        destroyed = destroyed.and(scheduler::stop_scripts(lua, &stopped, &[]));
    }
    if let Some(engine) = lua.app_data_ref::<std::rc::Rc<super::Engine>>() {
        if !gone.is_empty() {
            let gone: std::collections::HashSet<Ref> = gone.into_iter().collect();
            engine.signals.borrow_mut().forget(&gone);
            let mut attributes = engine.attributes.borrow_mut();
            for r in &gone {
                attributes.remove(r);
            }
        }
    }
    destroyed
}

fn destroy_tree(lua: &Lua, ctx: &Ctx, root: Ref, gone: &mut Vec<Ref>) -> Result<()> {
    if ctx.dom().get(root).is_none() {
        // Destroyed already: only what was parented under it since goes.
        let since = ctx.dom().destroyed(root).map(|i| i.children().to_vec());
        for child in since.unwrap_or_default() {
            destroy_tree(lua, ctx, child, gone)?;
        }
        return Ok(());
    }
    {
        let mut dom = ctx.dom_mut();
        // A model losing its `PrimaryPart` keeps the pivot it had.
        crate::pivot::keep_pivots(&mut dom, ctx.database(), &[root])
            .map_err(mlua::Error::runtime)?;
    }
    let engine = lua
        .app_data_ref::<std::rc::Rc<super::Engine>>()
        .map(|e| e.clone());
    if let Some(engine) = engine {
        engine.destroyed.borrow_mut().insert(root);
        if signal::deferred_signals(lua) {
            // Under `Deferred` the handlers run at the next resumption
            // point, when the instance is gone and its Parent locked, and
            // its connections are cut at once: its own `Changed` and
            // `AncestryChanged` never hear the unparenting (Studio 0.751).
            signal::fire_deferred(lua, &instance_key(root, "Destroying"), &[])?;
            engine
                .signals
                .borrow_mut()
                .connections
                .retain(|key, _| key.owner != signal::Owner::Instance(root));
        } else {
            signal::fire(lua, &instance_key(root, "Destroying"), &[])?;
        }
        if ctx.dom().get(root).is_none() {
            return Ok(());
        }
        if ctx.dom().parent(root).is_some() {
            ctx.dom_mut().set_parent(root, None);
            crate::hooks::wrote(lua)?;
        }
        let children = ctx
            .dom()
            .get(root)
            .map(|i| i.children().to_vec())
            .unwrap_or_default();
        for child in children {
            if ctx.dom().parent(child) == Some(root) {
                destroy_tree(lua, ctx, child, gone)?;
            }
        }
    }
    ctx.remove(&mut ctx.dom_mut(), root);
    gone.push(root);
    Ok(())
}
