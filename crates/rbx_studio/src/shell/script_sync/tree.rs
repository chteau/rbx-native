//! The shape shared by both sides of a sync: a map from an instance's path
//! (its chain of names below the synced root) to what lives there. The same
//! [`Tree`] is read out of the DOM ([`from_dom`]) and off disk
//! ([`from_disk`]), and turned back into a set of files and directories to
//! write ([`materialize`]); reconciling a sync is then diffing two trees.
//!
//! Directories map to `Folder` instances, nested directories to nested
//! folders; a directory with an `init.*.luau` is itself a script with those
//! children. Only `Script`, `LocalScript`, `ModuleScript` and `Folder` are
//! represented — every other instance is ignored, as Studio's own sync
//! ignores non-script, non-folder instances in a synced tree.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::naming::{self, ScriptKind};
use crate::script_editor::source;

/// What sits at one path in a synced tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Entry {
    Folder,
    Script { kind: ScriptKind, source: String },
}

/// A whole synced tree, keyed by the path (names from the root down). A
/// `BTreeMap` so a parent path always sorts before its children, which is
/// what lets the DOM side create instances parent-first.
pub(super) type Tree = BTreeMap<Vec<String>, Entry>;

/// The tree the DOM holds under `root` (whose own instance is not written —
/// its children are the top-level entries).
pub(super) fn from_dom(db: &ReflectionDatabase, dom: &WeakDom, root: Ref) -> Tree {
    let mut tree = Tree::new();
    if let Some(instance) = dom.get(root) {
        for &child in instance.children() {
            walk_dom(db, dom, child, &mut Vec::new(), &mut tree);
        }
    }
    tree
}

fn walk_dom(
    db: &ReflectionDatabase,
    dom: &WeakDom,
    referent: Ref,
    path: &mut Vec<String>,
    tree: &mut Tree,
) {
    let Some(instance) = dom.get(referent) else {
        return;
    };
    let entry = if naming::is_script_class(db, instance.class()) {
        let Some(kind) = naming::kind_of(db, dom, referent) else {
            return;
        };
        Entry::Script {
            kind,
            source: source::read(dom, referent).unwrap_or_default(),
        }
    } else if instance.class() == "Folder" {
        Entry::Folder
    } else {
        // Not a script and not a folder: Studio leaves it (and its subtree)
        // out of the sync entirely.
        return;
    };
    path.push(instance.name().to_string());
    // First writer of a path wins; a duplicate name is reported by the
    // caller before sync starts (Studio refuses duplicate synced names).
    tree.entry(path.clone()).or_insert(entry);
    for &child in instance.children() {
        walk_dom(db, dom, child, path, tree);
    }
    path.pop();
}

/// The tree on disk under `dir`.
pub(super) fn from_disk(dir: &Path) -> std::io::Result<Tree> {
    let mut tree = Tree::new();
    walk_disk(dir, &mut Vec::new(), &mut tree)?;
    Ok(tree)
}

fn walk_disk(dir: &Path, path: &mut Vec<String>, tree: &mut Tree) -> std::io::Result<()> {
    let mut subdirs = Vec::new();
    let mut init: Option<ScriptKind> = None;
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            subdirs.push(name);
        } else if file_type.is_file() {
            if let Some(kind) = naming::init_kind(&name) {
                init = Some(kind);
            } else if let Some(parsed) = naming::parse_file_name(&name) {
                files.push((name, parsed));
            }
        }
    }

    // The directory's own entry: a script when it carries an init file (but
    // the root, `path` empty, is the synced container itself and is not an
    // entry), otherwise a folder.
    if !path.is_empty() {
        let entry = match init {
            Some(kind) => Entry::Script {
                kind,
                source: read_init(dir, kind)?,
            },
            None => Entry::Folder,
        };
        tree.insert(path.clone(), entry);
    }

    for (file, (name, kind)) in files {
        path.push(name);
        let source = std::fs::read_to_string(dir.join(&file))?;
        tree.insert(path.clone(), Entry::Script { kind, source });
        path.pop();
    }

    subdirs.sort();
    for sub in subdirs {
        path.push(sub.clone());
        walk_disk(&dir.join(&sub), path, tree)?;
        path.pop();
    }
    Ok(())
}

fn read_init(dir: &Path, kind: ScriptKind) -> std::io::Result<String> {
    std::fs::read_to_string(dir.join(naming::init_file_name(kind)))
}

/// The files (relative path -> contents) and directories a tree becomes on
/// disk. A script with children is a directory plus an `init.*.luau`; a
/// childless script is a file; a folder is a directory.
pub(super) fn materialize(tree: &Tree) -> (BTreeMap<PathBuf, String>, BTreeSet<PathBuf>) {
    let mut files = BTreeMap::new();
    let mut dirs = BTreeSet::new();
    for (path, entry) in tree {
        let has_children = has_children(tree, path);
        match entry {
            Entry::Folder => {
                dirs.insert(join(path));
            }
            Entry::Script { kind, source } => {
                if has_children {
                    let dir = join(path);
                    files.insert(dir.join(naming::init_file_name(*kind)), source.clone());
                    dirs.insert(dir);
                } else {
                    let (name, parent) = split(path);
                    files.insert(parent.join(naming::file_name(name, *kind)), source.clone());
                }
            }
        }
    }
    (files, dirs)
}

fn has_children(tree: &Tree, path: &[String]) -> bool {
    tree.keys()
        .any(|other| other.len() == path.len() + 1 && other.starts_with(path))
}

fn join(path: &[String]) -> PathBuf {
    path.iter().collect()
}

fn split(path: &[String]) -> (&str, PathBuf) {
    let (last, head) = path.split_last().expect("a tree path is never empty");
    (last, head.iter().collect())
}
