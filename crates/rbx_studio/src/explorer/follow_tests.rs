use std::path::PathBuf;

use rbx_dom::Vector3Data;

use super::*;

/// The editor's place and its rows, kept in step as `Shell::sync_explorer`
/// keeps them.
struct Edited {
    dom: WeakDom,
    explorer: Explorer,
    colors: FolderColors,
    place: PathBuf,
}

impl Edited {
    fn new(mut dom: WeakDom) -> Edited {
        dom.take_changes();
        let colors = FolderColors::default();
        let place = PathBuf::from("/tmp/edited.rbxl");
        Edited {
            explorer: Explorer::from_dom(&dom, IconPack::Dark, &colors, &place),
            dom,
            colors,
            place,
        }
    }

    /// Follows `changes`; whether any row had to be touched.
    fn follow(&mut self, changes: &[Change]) -> bool {
        let mut stale = Stale::default();
        self.explorer.catch_up(&self.dom, changes, &mut stale);
        stale.retain_listed(&self.explorer, &self.dom);
        assert!(!stale.whole());
        if !stale.is_empty() {
            self.explorer
                .refresh(&self.dom, &stale, &self.colors, &self.place);
        }
        self.explorer
            .assert_as_rebuilt(&self.dom, &self.colors, &self.place);
        assert_eq!(self.explorer.rows.borrow().seen, Seen::of(&self.dom));
        !stale.is_empty()
    }

    fn open(&self) -> HashSet<SharedString> {
        let mut open = HashSet::new();
        expanded_ids(&self.explorer.rows.borrow().all_items, &mut open);
        open
    }
}

fn place() -> (WeakDom, Ref, Ref, Ref) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("Lighting", "Lighting", None);
    let model = dom.new_instance("Model", "Model", Some(workspace));
    let part = dom.new_instance("Part", "Part", Some(model));
    (dom, workspace, model, part)
}

fn move_to(dom: &mut WeakDom, part: Ref, x: f32) {
    let at = Variant::Vector3(Vector3Data { x, y: 0., z: 0. });
    dom.set_property(part, "Position", at).unwrap();
}

#[test]
fn an_edit_no_row_shows_touches_none() {
    let (dom, _, _, part) = place();
    let mut edited = Edited::new(dom);
    move_to(&mut edited.dom, part, 4.0);
    let changes = edited.dom.take_changes();
    assert!(!edited.follow(&changes));
    // Nor does an instance parented to nil, a plugin's window say.
    let gui = edited.dom.new_instance("ScreenGui", "Dock", None);
    edited.dom.unparent(gui);
    let frame = edited.dom.new_instance("Frame", "Row", Some(gui));
    edited.dom.set_name(frame, "Other").unwrap();
    let changes = edited.dom.take_changes();
    assert!(!edited.follow(&changes));
}

#[test]
fn a_log_not_drained_yet_is_read_where_it_is() {
    let (dom, workspace, ..) = place();
    let mut edited = Edited::new(dom);
    edited.dom.new_instance("Part", "New", Some(workspace));
    assert!(edited.follow(&[]));
    // Still in the log, and already shown.
    assert!(!edited.follow(&[]));
    edited.dom.new_instance("Part", "Newer", Some(workspace));
    assert!(edited.follow(&[]));
}

/// The case no caller should make and none can get wrong: changes drained
/// and thrown away, then an edit that says nothing of them.
#[test]
fn changes_nobody_handed_over_are_found_out() {
    let (dom, workspace, model, part) = place();
    let mut edited = Edited::new(dom);
    edited.dom.set_name(model, "Renamed").unwrap();
    edited.dom.new_instance("Folder", "Lost", Some(workspace));
    edited.dom.set_parent(part, Some(workspace));
    edited.dom.take_changes();
    move_to(&mut edited.dom, part, 1.0);
    let changes = edited.dom.take_changes();
    assert!(edited.follow(&changes));

    // A rename alone moves no `tree_version`, and is found all the same.
    edited.dom.set_name(model, "Again").unwrap();
    edited.dom.take_changes();
    assert!(edited.follow(&[]));
}

#[test]
fn a_nil_parented_row_leaves_and_comes_back() {
    let (dom, workspace, model, _) = place();
    let mut edited = Edited::new(dom);
    edited.dom.unparent(model);
    let changes = edited.dom.take_changes();
    assert!(edited.follow(&changes));
    assert!(!edited.explorer.has(model));
    edited.dom.set_parent(model, Some(workspace));
    let changes = edited.dom.take_changes();
    assert!(edited.follow(&changes));
    assert!(edited.explorer.has(model));
}

/// A drag files only its last step, so its undo comes with a log too short
/// for what it takes back.
#[test]
fn an_undo_with_part_of_its_log_still_ends_right() {
    let (dom, workspace, _, part) = place();
    let mut edited = Edited::new(dom);
    let before = edited.dom.clone();
    let made = edited.dom.new_instance("Part", "Made", Some(workspace));
    let mut last = Vec::new();
    for step in 0..5 {
        move_to(&mut edited.dom, part, step as f32);
        last = edited.dom.take_changes();
        edited.follow(&last);
    }
    assert!(edited.explorer.has(made));
    edited.dom = before;
    assert!(edited.follow(&last));
    assert!(!edited.explorer.has(made));
}

/// A long run of arbitrary edits, some undone and redone, checked against a
/// whole rebuild after each, with what is open staying open.
#[test]
fn random_edits_and_their_undos_match_a_whole_rebuild() {
    let (dom, ..) = place();
    let mut edited = Edited::new(dom);
    let mut undo: Vec<(WeakDom, Vec<Change>)> = Vec::new();
    let mut redo: Vec<(WeakDom, Vec<Change>)> = Vec::new();
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below.max(1) as u64) as usize
    };
    let classes = ["Part", "Folder", "Model", "Script", "Decal", "Sound"];
    let names = ["a", "B", "Part", "10", "9", "alpha"];
    for _ in 0..600 {
        // What was open and is still there stays open, and nothing else is.
        if let Some(row) = {
            let rows: Vec<Ref> = edited
                .explorer
                .rows
                .borrow()
                .known
                .keys()
                .copied()
                .collect();
            (!rows.is_empty()).then(|| rows[random(rows.len())])
        } {
            let _ = edited.explorer.item(row).unwrap().expanded(true);
        }
        let open = edited.open();

        match random(8) {
            0 => {
                if let Some((dom, log)) = undo.pop() {
                    redo.push((std::mem::replace(&mut edited.dom, dom), log.clone()));
                    edited.follow(&log);
                }
            }
            1 => {
                if let Some((dom, log)) = redo.pop() {
                    undo.push((std::mem::replace(&mut edited.dom, dom), log.clone()));
                    edited.follow(&log);
                }
            }
            _ => {
                let before = edited.dom.clone();
                for _ in 0..=random(5) {
                    edit(&mut edited.dom, &mut random, &classes, &names);
                }
                // Now and then nobody hands the log over.
                let log = edited.dom.take_changes();
                let handed = if random(10) == 0 { &[][..] } else { &log[..] };
                edited.follow(handed);
                if !log.is_empty() {
                    undo.push((before, log));
                    redo.clear();
                }
            }
        }
        let still: HashSet<SharedString> = (open.into_iter())
            .filter(|id| item_ref(id).is_some_and(|row| edited.explorer.has(row)))
            .collect();
        assert_eq!(edited.open(), still);
    }
}

fn edit(
    dom: &mut WeakDom,
    random: &mut impl FnMut(usize) -> usize,
    classes: &[&str],
    names: &[&str],
) {
    let mut all: Vec<Ref> = Vec::new();
    let mut stack: Vec<Ref> = dom.root_refs().to_vec();
    while let Some(at) = stack.pop() {
        all.push(at);
        stack.extend_from_slice(dom.get(at).unwrap().children());
    }
    let (pick, other) = (all[random(all.len())], all[random(all.len())]);
    let root = dom.parent(pick).is_none();
    match random(7) {
        0 | 1 => {
            let (class, name) = (classes[random(classes.len())], names[random(names.len())]);
            dom.new_instance(class, name, Some(pick));
        }
        2 if !root => {
            dom.remove(pick);
        }
        3 if !root => {
            let inside = std::iter::successors(Some(other), |&at| dom.parent(at));
            if inside.into_iter().all(|at| at != pick) {
                dom.set_parent(pick, Some(other));
                if random(2) == 0 {
                    let siblings = dom.get(other).unwrap().children();
                    let anchor = siblings[random(siblings.len())];
                    dom.place_after(pick, anchor);
                }
            }
        }
        4 => {
            dom.set_name(pick, names[random(names.len())]).unwrap();
        }
        5 if !root => {
            dom.set_class(pick, classes[random(classes.len())]).unwrap();
        }
        _ => move_to(dom, pick, random(100) as f32),
    }
}
