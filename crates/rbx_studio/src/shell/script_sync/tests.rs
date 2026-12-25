//! Focused tests for the suffix<->class mapping, the tree<->directory
//! mapping, and a round-trip edit on each side. The live watcher and the DOM
//! apply run on a `Shell`; here the reconcile is exercised at the tree level,
//! which is where the mapping it depends on lives.

use std::path::{Path, PathBuf};

use rbx_dom::{Change, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::naming::{self, ScriptKind};
use super::tree::{self, Entry};

fn db() -> &'static ReflectionDatabase {
    ReflectionDatabase::shared()
}

/// A scratch directory removed on drop (the repo avoids a `tempfile` dep).
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "rbxn-sync-test-{tag}-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_tree(dir: &Path, tree: &tree::Tree) {
    let (files, dirs) = tree::materialize(tree);
    for rel in &dirs {
        std::fs::create_dir_all(dir.join(rel)).unwrap();
    }
    for (rel, content) in &files {
        if let Some(parent) = rel.parent() {
            std::fs::create_dir_all(dir.join(parent)).unwrap();
        }
        std::fs::write(dir.join(rel), content).unwrap();
    }
}

// ----------------------------------------------------- suffix <-> class

#[test]
fn file_name_follows_the_suffix_table() {
    assert_eq!(naming::file_name("Mod", ScriptKind::Module), "Mod.luau");
    assert_eq!(naming::file_name("S", ScriptKind::Server), "S.server.luau");
    assert_eq!(naming::file_name("C", ScriptKind::Client), "C.client.luau");
    assert_eq!(naming::file_name("L", ScriptKind::Local), "L.local.luau");
    assert_eq!(
        naming::file_name("Lg", ScriptKind::Legacy),
        "Lg.legacy.luau"
    );
    assert_eq!(naming::file_name("P", ScriptKind::Plugin), "P.plugin.luau");
}

#[test]
fn parse_file_name_round_trips_every_kind() {
    for kind in [
        ScriptKind::Module,
        ScriptKind::Server,
        ScriptKind::Client,
        ScriptKind::Local,
        ScriptKind::Legacy,
        ScriptKind::Plugin,
    ] {
        let file = naming::file_name("Thing", kind);
        assert_eq!(
            naming::parse_file_name(&file),
            Some(("Thing".to_string(), kind)),
            "{file}"
        );
    }
}

#[test]
fn unknown_infix_is_a_module_keeping_the_extra_segment() {
    assert_eq!(
        naming::parse_file_name("config.settings.luau"),
        Some(("config.settings".to_string(), ScriptKind::Module))
    );
    assert_eq!(naming::parse_file_name("notluau.txt"), None);
    assert_eq!(naming::parse_file_name(".luau"), None);
}

#[test]
fn init_kind_only_fires_on_init_files() {
    assert_eq!(naming::init_kind("init.luau"), Some(ScriptKind::Module));
    assert_eq!(
        naming::init_kind("init.server.luau"),
        Some(ScriptKind::Server)
    );
    assert_eq!(
        naming::init_kind("init.client.luau"),
        Some(ScriptKind::Client)
    );
    assert_eq!(naming::init_kind("Other.luau"), None);
}

#[test]
fn kind_of_reads_run_context() {
    let mut dom = WeakDom::new();
    let module = dom.new_instance("ModuleScript", "M", None);
    let local = dom.new_instance("LocalScript", "L", None);
    let server = dom.new_instance("Script", "S", None);
    dom.set_property(
        server,
        "RunContext",
        Variant::Enum(naming::run_context_value(db(), ScriptKind::Server).unwrap()),
    )
    .unwrap();
    let bare = dom.new_instance("Script", "B", None);

    assert_eq!(
        naming::kind_of(db(), &dom, module),
        Some(ScriptKind::Module)
    );
    assert_eq!(naming::kind_of(db(), &dom, local), Some(ScriptKind::Local));
    assert_eq!(
        naming::kind_of(db(), &dom, server),
        Some(ScriptKind::Server)
    );
    // A Script with no RunContext is Legacy, as a bare Script is in Studio.
    assert_eq!(naming::kind_of(db(), &dom, bare), Some(ScriptKind::Legacy));
}

// ----------------------------------------------------- tree <-> directory

/// A folder with a module, a server script, a nested folder with a local
/// script, and a script-with-children (an init file plus a child module).
fn sample_dom() -> (WeakDom, Ref) {
    let mut dom = WeakDom::new();
    let root = dom.new_instance("Folder", "Root", None);

    put_script(&mut dom, root, "Shared", ScriptKind::Module, "return {}");
    put_script(
        &mut dom,
        root,
        "Main",
        ScriptKind::Server,
        "print('server')",
    );

    let nested = dom.new_instance("Folder", "Client", Some(root));
    put_script(&mut dom, nested, "UI", ScriptKind::Local, "print('ui')");

    // A script that has children becomes a directory with an init file.
    let container = put_script(&mut dom, root, "System", ScriptKind::Module, "-- init");
    put_script(
        &mut dom,
        container,
        "Helper",
        ScriptKind::Module,
        "return 1",
    );

    (dom, root)
}

fn put_script(dom: &mut WeakDom, parent: Ref, name: &str, kind: ScriptKind, src: &str) -> Ref {
    let referent = dom.new_instance(kind.class(), name, Some(parent));
    if let Some(value) = naming::run_context_value(db(), kind) {
        dom.set_property(referent, "RunContext", Variant::Enum(value))
            .unwrap();
    }
    dom.set_property(referent, "Source", Variant::String(src.to_string()))
        .unwrap();
    referent
}

#[test]
fn dom_tree_round_trips_through_disk() {
    let (dom, root) = sample_dom();
    let expected = tree::from_dom(db(), &dom, root);

    let temp = TempDir::new("roundtrip");
    write_tree(temp.path(), &expected);
    let from_disk = tree::from_disk(temp.path()).unwrap();

    assert_eq!(from_disk, expected);
}

#[test]
fn script_with_children_writes_an_init_file() {
    let (dom, root) = sample_dom();
    let tree = tree::from_dom(db(), &dom, root);
    let temp = TempDir::new("init");
    write_tree(temp.path(), &tree);

    // System has a child, so it is a directory holding init.luau + Helper.luau.
    assert!(temp.path().join("System").is_dir());
    assert!(temp.path().join("System/init.luau").is_file());
    assert!(temp.path().join("System/Helper.luau").is_file());
    // A childless script is a plain file with its suffix.
    assert!(temp.path().join("Main.server.luau").is_file());
    assert!(temp.path().join("Client/UI.local.luau").is_file());
}

#[test]
fn ignores_non_script_non_folder_instances() {
    let mut dom = WeakDom::new();
    let root = dom.new_instance("Folder", "Root", None);
    dom.new_instance("Part", "Brick", Some(root));
    put_script(&mut dom, root, "Only", ScriptKind::Module, "return 1");

    let tree = tree::from_dom(db(), &dom, root);
    assert_eq!(tree.len(), 1);
    assert!(tree.contains_key(&vec!["Only".to_string()]));
}

// ----------------------------------------------------- round-trip edit

#[test]
fn editing_a_file_shows_up_in_the_disk_tree() {
    let (dom, root) = sample_dom();
    let tree = tree::from_dom(db(), &dom, root);
    let temp = TempDir::new("edit-disk");
    write_tree(temp.path(), &tree);

    std::fs::write(temp.path().join("Shared.luau"), "return 42").unwrap();
    let after = tree::from_disk(temp.path()).unwrap();
    assert_eq!(
        after.get(&vec!["Shared".to_string()]),
        Some(&Entry::Script {
            kind: ScriptKind::Module,
            source: "return 42".to_string(),
        })
    );
}

#[test]
fn editing_a_script_shows_up_in_the_dom_tree_and_on_disk() {
    let (mut dom, root) = sample_dom();
    let main = dom
        .get(root)
        .unwrap()
        .children()
        .iter()
        .copied()
        .find(|&r| dom.get(r).map(|i| i.name()) == Some("Main"))
        .unwrap();
    dom.set_property(main, "Source", Variant::String("print('edited')".into()))
        .unwrap();

    let tree = tree::from_dom(db(), &dom, root);
    assert_eq!(
        tree.get(&vec!["Main".to_string()]),
        Some(&Entry::Script {
            kind: ScriptKind::Server,
            source: "print('edited')".to_string(),
        })
    );

    let temp = TempDir::new("edit-dom");
    write_tree(temp.path(), &tree);
    assert_eq!(
        std::fs::read_to_string(temp.path().join("Main.server.luau")).unwrap(),
        "print('edited')"
    );
}

#[test]
fn only_names_scripts_and_the_tree_reach_the_synced_folder() {
    let database = ReflectionDatabase::shared();
    let mut dom = WeakDom::new();
    let folder = dom.new_instance("Folder", "Synced", None);
    let part = dom.new_instance("Part", "Part", Some(folder));
    let script = dom.new_instance("Script", "Main", Some(folder));
    dom.take_changes();

    let write = |referent, name: &str| Change::Property {
        referent,
        name: name.into(),
    };
    let reaches = |change: Change| super::reaches_sync(database, &dom, &[change]);
    assert!(!reaches(write(part, "CFrame")));
    assert!(reaches(write(folder, "Name")));
    assert!(reaches(write(script, "Source")));
    assert!(reaches(write(script, "Disabled")));
    assert!(reaches(Change::Added(part)));
}
