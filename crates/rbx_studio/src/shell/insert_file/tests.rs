use std::path::{Path, PathBuf};

use rbx_dom::{CFrameData, Change, Ref, Variant, Vector3Data, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::super::toolbox::{graft_placed, Aim};
use super::{is_model_file, read};
use crate::history::{History, DEFAULT_CAP};

/// A Toolbox-style model: a `Model` holding a part and a script.
fn tree() -> WeakDom {
    let mut dom = WeakDom::new();
    let model = dom.new_instance("Model", "Tree", None);
    let trunk = dom.new_instance("Part", "Trunk", Some(model));
    let cframe = CFrameData {
        position: Vector3Data {
            x: 3.,
            y: 5.,
            z: 7.,
        },
        rotation: [1., 0., 0., 0., 1., 0., 0., 0., 1.],
    };
    dom.set_property(trunk, "CFrame", Variant::CFrame(cframe))
        .unwrap();
    dom.new_instance("Script", "Sway", Some(model));
    dom
}

/// `bytes` written to a file of its own under the system temp folder.
struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let dir = std::env::temp_dir().join(format!("rbx-insert-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn place() -> (WeakDom, Ref) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("Part", "Baseplate", Some(workspace));
    (dom, workspace)
}

fn names(dom: &WeakDom, of: Ref) -> Vec<String> {
    dom.get(of)
        .map(|i| i.children().to_vec())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| dom.get(r).map(|i| i.name().to_owned()))
        .collect()
}

fn reads_back(path: &Path) {
    let model = read(path).expect("readable");
    let [root] = model.root_refs() else {
        panic!("one root: {:?}", model.root_refs());
    };
    assert_eq!(model.get(*root).unwrap().class(), "Model");
    assert_eq!(names(&model, *root), ["Trunk", "Sway"]);
}

#[test]
fn a_binary_model_file_reads_as_its_roots() {
    let fixture = Fixture::new("tree.rbxm", &rbx_binary::serialize(&tree()).unwrap());
    reads_back(&fixture.0);
}

#[test]
fn an_xml_model_file_reads_as_its_roots() {
    let fixture = Fixture::new(
        "tree.rbxmx",
        rbx_xml::serialize(&tree()).unwrap().as_bytes(),
    );
    reads_back(&fixture.0);
}

#[test]
fn a_file_that_cannot_be_read_names_itself() {
    let broken = Fixture::new("broken.rbxm", b"<roblox!\x89\xff not really");
    let err = read(&broken.0).unwrap_err();
    assert!(err.contains("broken.rbxm"), "{err}");
    let missing = read(Path::new("/nowhere/gone.rbxm")).unwrap_err();
    assert!(missing.contains("gone.rbxm"), "{missing}");
    let other = read(Path::new("notes.txt")).unwrap_err();
    assert!(other.contains("not a .rbxm or .rbxmx file"), "{other}");
}

#[test]
fn only_model_files_are_inserted() {
    for name in ["a.rbxm", "b.RBXMX", "dir/c.RbxM"] {
        assert!(is_model_file(Path::new(name)), "{name}");
    }
    for name in ["a.rbxl", "a.rbxlx", "a.fbx", "a.rbxrepro", "rbxm"] {
        assert!(!is_model_file(Path::new(name)), "{name}");
    }
}

#[test]
fn an_insert_is_one_undo_step_under_its_parent() {
    let fixture = Fixture::new("undo.rbxm", &rbx_binary::serialize(&tree()).unwrap());
    let model = read(&fixture.0).unwrap();
    let (mut dom, workspace) = place();
    let database = ReflectionDatabase::shared();
    let mut history = History::new(DEFAULT_CAP);
    dom.take_changes();
    history.push(dom.clone());

    let roots = graft_placed(
        &mut dom,
        database,
        &[&model],
        workspace,
        &Aim::default(),
        true,
        true,
    );
    let [root] = roots[..] else {
        panic!("one root: {roots:?}");
    };
    assert_eq!(names(&dom, workspace), ["Baseplate", "Tree"]);
    assert_eq!(names(&dom, root), ["Trunk", "Sway"]);
    history.record_changes(dom.take_changes());

    let (previous, changes) = history.undo(dom.clone()).expect("something to undo");
    assert!(changes.contains(&Change::Added(root)), "{changes:?}");
    assert_eq!(names(&previous, workspace), ["Baseplate"]);
    assert!(history.undo(previous).is_none(), "the insert was one step");
}
