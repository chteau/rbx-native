//! Which assets an exported game may carry.
//!
//! A place names assets by id or by path, and neither says who owns them.
//! So nothing is packed on the strength of a reference: an asset goes in
//! only when the person exporting hands over its file and says it is theirs
//! ([`Claims`]), which a file they keep beside their place is. What Roblox made stays out even then, and everything else
//! is blocked, listed with who uses it, and replaced where the player has
//! something of its own (see [`rbx_own`]).
//!
//! What this can't see: a file claimed as one's own that isn't, and content
//! of others already inside the place file (a pasted script, a union's
//! geometry). That stays with the person who exports.

use std::collections::{BTreeMap, BTreeSet};

use rbx_assets::{beside, refs, sniff, AssetRef};
use rbx_dom::{Content, Instance, Ref, Variant, WeakDom};
use rbx_materials::Set;
use rbx_reflection::ReflectionDatabase;
use rbx_sim::character::animate;

use crate::report::{Entry, Report, Users};
use rbx_own as replace;

pub use rbx_own::OWN_PREFIX;

/// Classes whose references nothing loads: a package keeps the id it came
/// from, and its instances are in the place already.
const NOT_LOADED: &[&str] = &["PackageLink"];

/// Files that may go along, by asset id, and why the others may not.
#[derive(Debug, Default)]
pub struct Claims {
    files: BTreeMap<u64, Vec<u8>>,
    others: BTreeMap<u64, String>,
    /// Asked about, and Roblox named no maker.
    unanswered: BTreeSet<u64>,
    /// They may go along, but didn't download, with what went wrong.
    failed: BTreeMap<u64, String>,
    beside: BTreeMap<String, Vec<u8>>,
}

impl Claims {
    /// `bytes` are asset `id`, and either the caller has the user's word that
    /// they own it or may redistribute it, or Roblox said its maker is who
    /// the game belongs to (`rbx_cloud::ExportRights`). Never call this for
    /// an id alone: that it can be downloaded says nothing.
    pub fn confirm(&mut self, id: u64, bytes: Vec<u8>) {
        self.others.remove(&id);
        self.unanswered.remove(&id);
        self.failed.remove(&id);
        self.files.insert(id, bytes);
    }

    /// Asset `id` is `maker`'s, who the game doesn't belong to.
    pub fn made_by(&mut self, id: u64, maker: &str) {
        if !self.files.contains_key(&id) {
            self.others.insert(id, maker.to_owned());
        }
    }

    /// Roblox was asked about asset `id` and didn't say who made it.
    pub fn not_answered(&mut self, id: u64) {
        self.unanswered.insert(id);
    }

    /// Asset `id` may go along, but its file couldn't be had.
    pub fn not_loaded(&mut self, id: u64, why: &str) {
        self.failed.insert(id, why.to_owned());
    }

    /// Forgets what went wrong last time, so it is asked again.
    pub fn try_again(&mut self) {
        self.unanswered.clear();
        self.failed.clear();
    }

    /// Takes the files kept beside the place, from `folder`: the user put
    /// them there for their game to carry, and Roblox has no part in them.
    pub fn beside(&mut self, folder: &std::path::Path) {
        self.beside = beside::list(folder)
            .into_iter()
            .filter_map(|name| Some((name.clone(), std::fs::read(folder.join(name)).ok()?)))
            .collect();
    }

    fn file(&self, reference: &AssetRef) -> Option<&Vec<u8>> {
        match reference {
            AssetRef::Id(id) => self.files.get(id),
            _ => self.beside.get(beside::name_of(reference)?),
        }
    }

    pub fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.files.keys().copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// Ours to ship, under this licence.
    Ours(&'static str),
    /// The user handed it over as their own.
    Yours,
    Blocked(Reason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// A file of Roblox's client, or an upload known to be Roblox's.
    Roblox,
    /// Only Roblox's web services can answer it.
    RobloxWeb,
    /// Uploaded by somebody the game doesn't belong to.
    Others,
    /// Theirs, but its file couldn't be downloaded.
    NotLoaded,
    /// Roblox was asked who made it and didn't say.
    Unanswered,
    /// Somebody's upload, and nobody asked whose.
    Unconfirmed,
    /// A file that should be beside the place and isn't.
    Gone,
}

impl Reason {
    pub fn text(self) -> &'static str {
        match self {
            Reason::Roblox => "made by Roblox",
            Reason::RobloxWeb => "only Roblox's servers have it",
            Reason::Others => "made by somebody else",
            Reason::NotLoaded => "yours, but didn't download",
            Reason::Unanswered => {
                "Roblox doesn't say who made it (deleted, or private to somebody else)"
            }
            Reason::Unconfirmed => "not looked up, so it isn't known whose it is",
            Reason::Gone => "its file isn't beside the place",
        }
    }
}

/// Whether `reference` is known to be Roblox's. `false` proves nothing.
pub fn is_roblox(reference: &AssetRef) -> bool {
    match reference {
        AssetRef::Native(path) => !is_own(path) && beside::name_of(reference).is_none(),
        AssetRef::Id(id) => {
            rbx_materials::is_builtin_map(*id)
                || rbx_assets::is_roblox_upload(*id)
                || animate::stock_animation(*id).is_some()
        }
        AssetRef::Thumb(_) | AssetRef::Empty => false,
    }
}

fn is_own(path: &str) -> bool {
    replace::own_licence(path).is_some()
}

/// Whether a bundle may hold `reference` at all: a plain asset id that
/// isn't Roblox's, or a file from beside the place. Asked when a game is written and again when it is
/// opened, since the file may come from anywhere.
pub fn may_be_packed(reference: &AssetRef) -> bool {
    let kind = matches!(reference, AssetRef::Id(_)) || beside::name_of(reference).is_some();
    kind && !is_roblox(reference)
}

pub fn judge(reference: &AssetRef, claims: &Claims) -> Verdict {
    match reference {
        AssetRef::Native(path) if is_own(path) => {
            Verdict::Ours(replace::own_licence(path).unwrap_or_default())
        }
        AssetRef::Thumb(_) => Verdict::Blocked(Reason::RobloxWeb),
        _ if is_roblox(reference) => Verdict::Blocked(Reason::Roblox),
        _ if claims.file(reference).is_some() => Verdict::Yours,
        AssetRef::Native(_) => Verdict::Blocked(Reason::Gone),
        AssetRef::Id(id) if claims.others.contains_key(id) => Verdict::Blocked(Reason::Others),
        AssetRef::Id(id) if claims.failed.contains_key(id) => Verdict::Blocked(Reason::NotLoaded),
        AssetRef::Id(id) if claims.unanswered.contains(id) => Verdict::Blocked(Reason::Unanswered),
        _ => Verdict::Blocked(Reason::Unconfirmed),
    }
}

/// What an export packs, and what it says about everything else.
pub struct Sorted {
    pub packed: Vec<(AssetRef, Vec<u8>)>,
    pub report: Report,
}

/// Sorts every asset `dom` needs: what its instances and scripts name, what
/// the files claimed lead to, and what the engine reaches for on its own.
pub fn sort(dom: &WeakDom, claims: &Claims) -> Sorted {
    let mut users: BTreeMap<AssetRef, Users> = BTreeMap::new();
    let mut materials: BTreeMap<&'static str, Users> = BTreeMap::new();
    let mut sky = BTreeMap::new();
    walk(dom, &mut |at| {
        let Some(instance) = dom.get(at) else {
            return;
        };
        if NOT_LOADED.contains(&instance.class()) {
            return;
        }
        if instance.class() == "Sky" {
            sky.extend(sky_pictures(instance));
        }
        let found = refs::in_instance(dom, at);
        let material = builtin_material(instance.properties().get("Material"));
        if found.is_empty() && material.is_none() {
            return;
        }
        let path = path_of(dom, at);
        for reference in found {
            users.entry(reference).or_default().add(&path);
        }
        if let Some(name) = material {
            materials.entry(name).or_default().add(&path);
        }
    });
    for (reference, why) in engine_needs() {
        users.entry(reference).or_default().name(why);
    }
    // All of them: a script may put a file's name together as it runs.
    for name in claims.beside.keys() {
        let file = users.entry(beside::reference(name)).or_default();
        file.name("the files kept beside the place");
    }

    let mut packed = Vec::new();
    let mut entries = Vec::new();
    let mut waiting: Vec<AssetRef> = users.keys().cloned().collect();
    let mut seen: BTreeSet<AssetRef> = waiting.iter().cloned().collect();
    while let Some(reference) = waiting.pop() {
        let verdict = judge(&reference, claims);
        let file = claims.file(&reference);
        if let (Verdict::Yours, Some(bytes)) = (verdict, file) {
            // A model or a font family the user made can still lead to
            // assets that aren't theirs.
            for inner in rbx_sim::offline_pack::nested(bytes, &sniff(bytes)) {
                users
                    .entry(inner.clone())
                    .or_default()
                    .add(&format!("inside {}", reference.uri()));
                if seen.insert(inner.clone()) {
                    waiting.push(inner);
                }
            }
            packed.push((reference, bytes.clone()));
        }
    }
    packed.sort_by(|a, b| a.0.cmp(&b.0));
    for (reference, users) in users {
        entries.push(Entry {
            name: reference.uri(),
            verdict: judge(&reference, claims),
            maker: match &reference {
                AssetRef::Id(id) => claims.others.get(id).cloned(),
                _ => None,
            },
            problem: match &reference {
                AssetRef::Id(id) => claims.failed.get(id).cloned(),
                _ => None,
            },
            replacement: match &reference {
                AssetRef::Id(id) => sky.get(id).map(|file| AssetRef::Native((*file).into())),
                _ => None,
            }
            .as_ref()
            .or(Some(&reference))
            .and_then(replace::describe),
            users,
        });
    }
    for (name, users) in materials {
        entries.push(Entry {
            name: format!("the {name} material"),
            verdict: Verdict::Blocked(Reason::Roblox),
            maker: None,
            problem: None,
            replacement: Some(replace::MATERIAL),
            users,
        });
    }
    let unused = claims
        .ids()
        .filter(|id| !seen.contains(&AssetRef::Id(*id)))
        .collect();
    let refused = claims
        .ids()
        .filter(|id| is_roblox(&AssetRef::Id(*id)))
        .collect();
    Sorted {
        packed,
        report: Report {
            entries,
            unused,
            refused,
        },
    }
}

/// The uploads `sky` is drawn with, and the default sky's file that each is
/// in the place of. The renderer shows our whole sky when any panel of a
/// place's own is left out.
fn sky_pictures(sky: &Instance) -> impl Iterator<Item = (u64, &'static str)> + '_ {
    sky.properties().iter().filter_map(|(name, value)| {
        let file = replace::sky_file(name)?;
        let (Variant::Content(Content::Uri(uri)) | Variant::String(uri)) = value else {
            return None;
        };
        match AssetRef::parse(uri) {
            Ok(AssetRef::Id(id)) => Some((id, file)),
            _ => None,
        }
    })
}

fn walk(dom: &WeakDom, visit: &mut dyn FnMut(Ref)) {
    let mut stack: Vec<Ref> = dom.root_refs().to_vec();
    while let Some(at) = stack.pop() {
        visit(at);
        if let Some(instance) = dom.get(at) {
            stack.extend(instance.children().iter().rev());
        }
    }
}

/// The name of the built-in material `value` picks, if Roblox draws it with
/// pictures of its own.
fn builtin_material(value: Option<&Variant>) -> Option<&'static str> {
    let Some(Variant::Enum(value)) = value else {
        return None;
    };
    let name = ReflectionDatabase::shared().enum_name("Material", *value)?;
    rbx_materials::material(name, Set::Current)
        .filter(|material| !material.is_procedural())
        .map(|material| material.name())
}

/// What a run loads whatever the place says, and who asks for it.
fn engine_needs() -> Vec<(AssetRef, &'static str)> {
    let mut needs: Vec<(AssetRef, &'static str)> = rbx_sim::offline_pack::engine_seeds()
        .into_iter()
        .map(|reference| (reference, "every character"))
        .collect();
    needs.extend(replace::CHARACTER_FILES.map(|path| {
        let file = AssetRef::Native(path.into());
        (file, "the default character")
    }));
    // A place with a sky of its own too: one with a panel left out shows this
    // one whole.
    needs.extend(
        replace::SKY_FILES
            .iter()
            .map(|path| (AssetRef::Native((*path).into()), "the default sky")),
    );
    needs
}

/// `Workspace.House.Door`, as a script would name it.
fn path_of(dom: &WeakDom, at: Ref) -> String {
    let mut names = Vec::new();
    let mut next = Some(at);
    while let Some(at) = next {
        names.push(dom.get(at).map_or("?", |i| i.name()));
        next = dom.parent(at);
    }
    names.reverse();
    names.join(".")
}

#[cfg(test)]
mod tests;
