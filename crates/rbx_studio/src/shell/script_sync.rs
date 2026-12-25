//! Studio's own **Script Sync** (not Argon/Rojo): a two-way sync between a
//! container's scripts in the place and `.luau` files in a directory, matching
//! <https://create.roblox.com/docs/scripting/sync>.
//!
//! Right-clicking a `Folder` (or any script container) in the Explorer offers
//! **Sync with Directory…**; picking a directory writes the subtree out under
//! the suffix convention in [`naming`] and starts watching it. From then on an
//! edit in the script editor writes the file, and an edit to the file updates
//! the script in the place, live. **Stop Sync** ends it.
//!
//! The model is a single [`tree::Tree`] both sides agree on (`synced`). An
//! editor edit regenerates the DOM's tree and writes the difference to disk
//! ([`Shell::forward_to_sync`], hooked off `reflect_changes` exactly as
//! `argon_sync`'s own write-back is); a file-system event regenerates the
//! disk's tree and applies the difference to the DOM as one undo step
//! ([`Shell::drain_sync_events`], the same `push_history`/`take_changes`/
//! `reflect_changes`/`record_history_change` skeleton `argon_sync::apply`
//! uses). `applying` is held for the DOM-write pass so the editor edit it
//! makes is not read straight back out; a file we wrote matches the `disk`
//! cache, so the watcher tick it causes reconciles to a no-op.
//!
//! **Conflict handling.** When sync starts and a non-empty directory differs
//! from the place, the two cannot both be kept, so one side wins: **Keep
//! Studio** by default (the place overwrites the directory), or **Keep Disk**
//! with `RBX_STUDIO_SYNC_RESOLVE=disk`, matching the resolution dialog the
//! docs describe. While running, a script edited in both the editor and the
//! file between reconciles is last-writer-wins — the file-system event is the
//! later writer, so disk wins — and a clear line is printed to the Output.

mod naming;
#[cfg(test)]
mod tests;
mod tree;
mod watch;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::{Context, PathPromptOptions};
use rbx_dom::{Change, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::command_bar::Feedback;
use crate::script_editor::source;
use naming::ScriptKind;
use tree::{Entry, Tree};

use super::Shell;

/// How often the poll loop drains the watcher — the same shape as
/// `argon_sync`'s `POLL_INTERVAL`.
const POLL_INTERVAL: Duration = Duration::from_millis(300);
/// The Output source label for sync's own lines.
const SOURCE: &str = key!("scriptsync-source");
/// `RBX_STUDIO_SYNC_DIR=<dir>` skips the directory chooser (there is no file
/// portal in a headless run), the same screenshot/test aid `export`'s
/// `RBX_STUDIO_EXPORT_DIR` is.
const DIR_VARIABLE: &str = "RBX_STUDIO_SYNC_DIR";
/// `RBX_STUDIO_SYNC_RESOLVE=disk` resolves a start-time conflict by keeping
/// the directory instead of the place.
const RESOLVE_VARIABLE: &str = "RBX_STUDIO_SYNC_RESOLVE";
/// `RBX_STUDIO_SYNC_START=1` starts a sync on the selected instance at
/// startup (directory from `RBX_STUDIO_SYNC_DIR`), the screenshot aid
/// `RBX_STUDIO_ARGON_CONNECT` is — nothing else clicks the menu for us.
const START_VARIABLE: &str = "RBX_STUDIO_SYNC_START";

/// One live sync. Holds the watcher (dropping it stops watching), the agreed
/// tree, the path→instance map, and the files/directories last written, so a
/// reconcile knows what to create, change and delete on each side.
struct Session {
    root: Ref,
    dir: PathBuf,
    watcher: watch::DirWatcher,
    synced: Tree,
    refs: HashMap<Vec<String>, Ref>,
    disk_files: BTreeMap<PathBuf, String>,
    disk_dirs: BTreeSet<PathBuf>,
}

#[derive(Default)]
pub(crate) struct Sync {
    session: Option<Session>,
    generation: u64,
    /// Held while a disk→DOM batch is being applied, so the editor edit it
    /// makes is not forwarded straight back to disk.
    applying: bool,
}

/// Whether any of `changes` can alter what is synced, which is names,
/// scripts and folders: a property of anything but a script is neither.
fn reaches_sync(database: &ReflectionDatabase, dom: &WeakDom, changes: &[Change]) -> bool {
    changes.iter().any(|change| match change {
        Change::Property { referent, name } => {
            name == "Name"
                || dom
                    .get(*referent)
                    .is_some_and(|at| naming::is_script_class(database, at.class()))
        }
        _ => true,
    })
}

impl Shell {
    /// Whether `referent` can be a sync root: a `Folder` or any script
    /// container (what Studio offers **Sync with Directory…** on).
    pub(super) fn can_start_sync(&self, referent: Ref) -> bool {
        self.sync.session.is_none()
            && self.dom.get(referent).is_some_and(|instance| {
                instance.class() == "Folder"
                    || naming::is_script_class(&self.database, instance.class())
            })
    }

    /// Whether `referent` is the root of the live sync — the row that then
    /// offers **Stop Sync** instead.
    pub(super) fn is_sync_root(&self, referent: Ref) -> bool {
        self.sync
            .session
            .as_ref()
            .is_some_and(|session| session.root == referent)
    }

    /// **Script Sync › Sync with Directory…**: picks a directory, then starts.
    pub(super) fn start_sync(&mut self, root: Ref, cx: &mut Context<Self>) {
        if !self.can_start_sync(root) {
            return;
        }
        if let Ok(dir) = std::env::var(DIR_VARIABLE) {
            self.begin_sync(root, PathBuf::from(dir), cx);
            return;
        }
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("scriptsync-prompt").into()),
        });
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else {
                return;
            };
            let Some(dir) = paths.into_iter().next() else {
                return;
            };
            let _ = shell.update(cx, |shell, cx| shell.begin_sync(root, dir, cx));
        })
        .detach();
    }

    /// Starts a sync on the selected instance at startup when
    /// `RBX_STUDIO_SYNC_START` is set — see [`START_VARIABLE`].
    pub(super) fn apply_debug_sync(&mut self, cx: &mut Context<Self>) {
        if std::env::var(START_VARIABLE).is_err() {
            return;
        }
        if let Some(&root) = self.selected_all().first() {
            self.start_sync(root, cx);
        }
    }

    fn begin_sync(&mut self, root: Ref, dir: PathBuf, cx: &mut Context<Self>) {
        if self.sync.session.is_some() {
            return;
        }
        if let Some(name) = duplicate_name(&self.database, &self.dom, root) {
            self.sync_log(Feedback::Error(t!(
                "scriptsync-duplicate-name",
                name = name
            )));
            return;
        }
        let dom_tree = tree::from_dom(&self.database, &self.dom, root);
        let dom_refs = dom_refs(&self.database, &self.dom, root);
        let disk_tree = match tree::from_disk(&dir) {
            Ok(tree) => tree,
            Err(err) => {
                self.sync_log(Feedback::Error(t!(
                    "scriptsync-read-failed",
                    path = dir.display(),
                    error = err
                )));
                return;
            }
        };

        // Start-time conflict: a non-empty directory that differs from the
        // place. One side wins (Keep Studio by default).
        let keep_disk = matches!(std::env::var(RESOLVE_VARIABLE).as_deref(), Ok("disk"))
            && !disk_tree.is_empty();
        let conflict = !disk_tree.is_empty() && disk_tree != dom_tree;

        let watcher = match watch::DirWatcher::new(&dir) {
            Ok(watcher) => watcher,
            Err(err) => {
                self.sync_log(Feedback::Error(t!(
                    "scriptsync-watch-failed",
                    path = dir.display(),
                    error = err
                )));
                return;
            }
        };

        let (synced, refs) = if keep_disk {
            // Keep Disk: the directory becomes the place.
            if conflict {
                self.sync_log(Feedback::Output(t!("scriptsync-kept-directory").into()));
            }
            // Diff against the place as it stands, so a script in both is
            // updated in place rather than duplicated.
            let (new_refs, _) = self.apply_disk(root, &dom_refs, &dom_tree, &disk_tree, cx);
            (disk_tree.clone(), new_refs)
        } else {
            if conflict {
                self.sync_log(Feedback::Output(t!("scriptsync-kept-studio").into()));
            }
            // Keep Studio: the place becomes the directory, overwriting any
            // stray files the old directory held.
            self.write_disk_now(&dir, &dom_tree, &disk_tree);
            (dom_tree, dom_refs)
        };

        let (disk_files, disk_dirs) = tree::materialize(&synced);
        self.sync.session = Some(Session {
            root,
            dir: dir.clone(),
            watcher,
            synced,
            refs,
            disk_files,
            disk_dirs,
        });
        self.sync_log(Feedback::Output(t!(
            "scriptsync-syncing",
            path = dir.display()
        )));
        self.sync.generation = self.sync.generation.wrapping_add(1);
        self.spawn_sync_poll(self.sync.generation, cx);
        cx.notify();
    }

    /// **Script Sync › Stop Sync**: drops the watcher and clears the session.
    pub(super) fn stop_sync(&mut self, cx: &mut Context<Self>) {
        if self.sync.session.take().is_some() {
            self.sync.generation = self.sync.generation.wrapping_add(1);
            self.sync_log(Feedback::Output(t!("scriptsync-stopped").into()));
            cx.notify();
        }
    }

    // ---------------------------------------------------- editor → disk

    /// `reflect_changes`'s hook: a genuine editor edit under the synced root
    /// writes the directory to match. Skipped while a disk batch is being
    /// applied, so a change sync just made is not written straight back.
    ///
    /// The synced tree is read whole to be compared, so only for `changes`
    /// that can be in it (see [`reaches_sync`]): not for each step of a drag.
    pub(in crate::shell) fn forward_to_sync(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        if self.sync.applying || !reaches_sync(&self.database, &self.dom, changes) {
            return;
        }
        let Some(session) = self.sync.session.as_ref() else {
            return;
        };
        let root = session.root;
        // The root going away stops the sync.
        if self.dom.get(root).is_none() {
            self.stop_sync(cx);
            return;
        }
        let dom_tree = tree::from_dom(&self.database, &self.dom, root);
        let session = self.sync.session.as_ref().unwrap();
        if dom_tree == session.synced {
            return;
        }
        let dom_refs = dom_refs(&self.database, &self.dom, root);
        let dir = session.dir.clone();
        let old = session.disk_files.clone();
        let old_dirs = session.disk_dirs.clone();
        let (files, dirs) = tree::materialize(&dom_tree);
        write_disk(&dir, &files, &dirs, &old, &old_dirs);
        let session = self.sync.session.as_mut().unwrap();
        session.synced = dom_tree;
        session.refs = dom_refs;
        session.disk_files = files;
        session.disk_dirs = dirs;
    }

    fn write_disk_now(&self, dir: &Path, desired: &Tree, previous: &Tree) {
        let (files, dirs) = tree::materialize(desired);
        let (old_files, old_dirs) = tree::materialize(previous);
        write_disk(dir, &files, &dirs, &old_files, &old_dirs);
    }

    // ---------------------------------------------------- disk → editor

    fn spawn_sync_poll(&self, generation: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |shell, cx| loop {
            cx.background_executor().timer(POLL_INTERVAL).await;
            let alive = shell
                .update(cx, |shell, cx| {
                    if shell.sync.generation != generation {
                        return false;
                    }
                    shell.drain_sync_events(cx);
                    true
                })
                .unwrap_or(false);
            if !alive {
                break;
            }
        })
        .detach();
    }

    fn drain_sync_events(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.sync.session.as_ref() else {
            return;
        };
        if !session.watcher.drain() {
            return;
        }
        let root = session.root;
        let dir = session.dir.clone();
        let disk_tree = match tree::from_disk(&dir) {
            Ok(tree) => tree,
            Err(_) => return,
        };
        let session = self.sync.session.as_ref().unwrap();
        // Our own write echoing back: the disk already matches what we agreed.
        if disk_tree == session.synced {
            return;
        }
        if self.dom.get(root).is_none() {
            self.stop_sync(cx);
            return;
        }
        let synced = session.synced.clone();
        let refs = session.refs.clone();
        let (refs, conflicts) = self.apply_disk(root, &refs, &synced, &disk_tree, cx);
        let (disk_files, disk_dirs) = tree::materialize(&disk_tree);
        if let Some(session) = self.sync.session.as_mut() {
            session.synced = disk_tree;
            session.refs = refs;
            session.disk_files = disk_files;
            session.disk_dirs = disk_dirs;
        }
        for name in conflicts {
            self.sync_log(Feedback::Warning(t!("scriptsync-conflict", name = name)));
        }
    }

    /// Applies `disk` onto the DOM as one undo step, diffing against `synced`
    /// and the current path→ref map. Returns the new map and the names of any
    /// scripts that were in conflict (edited on both sides, file kept).
    fn apply_disk(
        &mut self,
        root: Ref,
        refs: &HashMap<Vec<String>, Ref>,
        synced: &Tree,
        disk: &Tree,
        cx: &mut Context<Self>,
    ) -> (HashMap<Vec<String>, Ref>, Vec<String>) {
        self.push_history();
        self.sync.applying = true;
        let mut refs = refs.clone();
        let mut conflicts = Vec::new();

        // Deletions first, deepest paths first so a child never outlives the
        // parent that owned it.
        let mut removed: Vec<&Vec<String>> = synced
            .keys()
            .filter(|path| !disk.contains_key(*path))
            .collect();
        removed.sort_by_key(|path| std::cmp::Reverse(path.len()));
        for path in removed {
            if let Some(referent) = refs.remove(path) {
                self.dom.remove(referent);
            }
        }

        // Then additions and updates, parents before children (BTreeMap order).
        for (path, entry) in disk {
            match refs.get(path).copied() {
                Some(referent) if same_kind(synced.get(path), entry) => {
                    if let Entry::Script { kind, source } = entry {
                        let changed_on_disk = synced.get(path) != Some(entry);
                        let live = source::read(&self.dom, referent);
                        let editor_changed = live.as_deref() != synced_source(synced.get(path));
                        if changed_on_disk && editor_changed {
                            conflicts.push(path.last().cloned().unwrap_or_default());
                        }
                        source::write(&mut self.dom, referent, source);
                        self.set_run_context(referent, *kind);
                    }
                }
                _ => {
                    if let Some(old) = refs.remove(path) {
                        self.dom.remove(old);
                    }
                    let parent = parent_ref(&refs, path).unwrap_or(root);
                    let referent = self.create_entry(path, entry, parent);
                    refs.insert(path.clone(), referent);
                }
            }
        }

        let log = self.dom.take_changes();
        self.sync_explorer(&log, cx);
        self.reflect_changes(&log, cx);
        self.sync.applying = false;
        self.record_history_change(log);
        cx.notify();
        (refs, conflicts)
    }

    fn create_entry(&mut self, path: &[String], entry: &Entry, parent: Ref) -> Ref {
        let name = path.last().map(String::as_str).unwrap_or("Script");
        match entry {
            Entry::Folder => self.dom.new_instance("Folder", name, Some(parent)),
            Entry::Script { kind, source } => {
                let referent = self.dom.new_instance(kind.class(), name, Some(parent));
                self.set_run_context(referent, *kind);
                source::write(&mut self.dom, referent, source);
                referent
            }
        }
    }

    fn set_run_context(&mut self, referent: Ref, kind: ScriptKind) {
        if let Some(value) = naming::run_context_value(&self.database, kind) {
            let _ = self
                .dom
                .set_property(referent, "RunContext", Variant::Enum(value));
        }
    }

    fn sync_log(&mut self, feedback: Feedback) {
        self.output.push(crate::i18n::text(SOURCE), feedback);
    }
}

fn synced_source(entry: Option<&Entry>) -> Option<&str> {
    match entry {
        Some(Entry::Script { source, .. }) => Some(source),
        _ => None,
    }
}

fn same_kind(a: Option<&Entry>, b: &Entry) -> bool {
    match (a, b) {
        (Some(Entry::Folder), Entry::Folder) => true,
        (Some(Entry::Script { kind: x, .. }), Entry::Script { kind: y, .. }) => x == y,
        _ => false,
    }
}

fn parent_ref(refs: &HashMap<Vec<String>, Ref>, path: &[String]) -> Option<Ref> {
    (path.len() > 1).then(|| refs.get(&path[..path.len() - 1].to_vec()).copied())?
}

/// The DOM's path→ref map under `root`, parallel to [`tree::from_dom`].
fn dom_refs(db: &ReflectionDatabase, dom: &WeakDom, root: Ref) -> HashMap<Vec<String>, Ref> {
    let mut refs = HashMap::new();
    if let Some(instance) = dom.get(root) {
        for &child in instance.children() {
            walk_refs(db, dom, child, &mut Vec::new(), &mut refs);
        }
    }
    refs
}

fn walk_refs(
    db: &ReflectionDatabase,
    dom: &WeakDom,
    referent: Ref,
    path: &mut Vec<String>,
    refs: &mut HashMap<Vec<String>, Ref>,
) {
    let Some(instance) = dom.get(referent) else {
        return;
    };
    let class = instance.class();
    if !naming::is_script_class(db, class) && class != "Folder" {
        return;
    }
    path.push(instance.name().to_string());
    refs.entry(path.clone()).or_insert(referent);
    for &child in instance.children() {
        walk_refs(db, dom, child, path, refs);
    }
    path.pop();
}

/// The first instance name that two siblings share under `root` (so would map
/// to the same file), if any — what Studio refuses to start a sync on.
fn duplicate_name(db: &ReflectionDatabase, dom: &WeakDom, root: Ref) -> Option<String> {
    fn check(db: &ReflectionDatabase, dom: &WeakDom, referent: Ref) -> Option<String> {
        let instance = dom.get(referent)?;
        let mut seen = std::collections::HashSet::new();
        for &child in instance.children() {
            let Some(child_instance) = dom.get(child) else {
                continue;
            };
            let class = child_instance.class();
            if !naming::is_script_class(db, class) && class != "Folder" {
                continue;
            }
            if !seen.insert(child_instance.name().to_string()) {
                return Some(child_instance.name().to_string());
            }
            if let Some(dup) = check(db, dom, child) {
                return Some(dup);
            }
        }
        None
    }
    check(db, dom, root)
}

/// Reconciles the directory to the desired files and dirs, against what was
/// written last: writes changed and new files, makes new dirs, deletes files
/// that are gone, and prunes dirs that emptied. Non-`.luau` files are never
/// touched, matching Studio (it preserves unmanaged files in a synced dir).
fn write_disk(
    dir: &Path,
    files: &BTreeMap<PathBuf, String>,
    dirs: &BTreeSet<PathBuf>,
    old_files: &BTreeMap<PathBuf, String>,
    old_dirs: &BTreeSet<PathBuf>,
) {
    for rel in dirs {
        let _ = std::fs::create_dir_all(dir.join(rel));
    }
    for (rel, content) in files {
        if let Some(parent) = rel.parent() {
            let _ = std::fs::create_dir_all(dir.join(parent));
        }
        if old_files.get(rel) != Some(content) {
            let _ = std::fs::write(dir.join(rel), content);
        }
    }
    for rel in old_files.keys() {
        if !files.contains_key(rel) {
            let _ = std::fs::remove_file(dir.join(rel));
        }
    }
    // Deepest first, so a parent is pruned only after its children.
    let mut gone: Vec<&PathBuf> = old_dirs.iter().filter(|d| !dirs.contains(*d)).collect();
    gone.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for rel in gone {
        let _ = std::fs::remove_dir(dir.join(rel));
    }
}
