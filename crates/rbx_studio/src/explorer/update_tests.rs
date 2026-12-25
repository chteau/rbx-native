use std::collections::BTreeMap;
use std::path::PathBuf;

use rbx_dom::Instance;

use super::*;
use crate::folder_colors::FolderColors;

/// A tree's rows, as far as a reader can tell them apart: id, label,
/// whether it is open, and the rows under it.
#[derive(Debug, PartialEq)]
struct Row(String, String, bool, Vec<Row>);

fn shape(items: &[TreeItem]) -> Vec<Row> {
    items
        .iter()
        .map(|item| {
            Row(
                item.id.to_string(),
                item.label.to_string(),
                item.is_expanded(),
                shape(&item.children),
            )
        })
        .collect()
}

/// Everything an `Explorer` holds beside the rows, in a form two of them
/// can be compared in.
type Maps = (
    BTreeMap<u32, (String, Option<u32>)>,
    BTreeMap<String, String>,
    BTreeMap<String, Rgb>,
    BTreeMap<String, String>,
);

fn maps(explorer: &Explorer) -> Maps {
    let rows = explorer.rows.borrow();
    let text = |id: &SharedString| id.to_string();
    (
        (rows.known.iter())
            .map(|(r, known)| {
                let class = rows.kinds[known.kind as usize].0.clone();
                (
                    r.value(),
                    (class, known.parent.map(|parent| parent.value())),
                )
            })
            .collect(),
        (rows.folder_paths.iter())
            .map(|(id, path)| (text(id), path.clone()))
            .collect(),
        rows.tints.iter().map(|(id, c)| (text(id), *c)).collect(),
        (rows.custom_uris.iter())
            .map(|(id, uri)| (text(id), uri.clone()))
            .collect(),
    )
}

/// A place and the Explorer showing it, kept in step the way a run keeps
/// them: each batch of changes noted as it lands.
struct Kept {
    /// The game's DataModel, and the editor's copy of it.
    game: WeakDom,
    dom: WeakDom,
    explorer: Explorer,
    stale: Stale,
    colors: FolderColors,
    place: PathBuf,
}

impl Kept {
    fn new(game: WeakDom, colors: FolderColors) -> Kept {
        let place = PathBuf::from("/tmp/kept.rbxl");
        let mut game = game;
        game.take_changes();
        let dom = game.clone();
        let explorer = Explorer::from_dom(&dom, IconPack::Dark, &colors, &place);
        Kept {
            game,
            dom,
            explorer,
            stale: Stale::default(),
            colors,
            place,
        }
    }

    /// One frame: what the game did since the last reaches the copy.
    fn land(&mut self) {
        let changes = self.game.take_changes();
        self.dom.mirror(self.game.snapshot(&changes));
        self.stale.note(&changes);
    }

    fn refresh(&mut self) {
        let stale = std::mem::take(&mut self.stale);
        assert!(!stale.whole());
        self.explorer
            .refresh(&self.dom, &stale, &self.colors, &self.place);
    }

    /// The rows are what a whole rebuild of the copy gives.
    fn assert_as_rebuilt(&self) {
        let rebuilt = Explorer::from_dom(&self.dom, IconPack::Dark, &self.colors, &self.place);
        // A rebuilt tree starts shut; the comparison is of what is there.
        let shut = |rows: Vec<Row>| -> Vec<Row> {
            fn close(rows: Vec<Row>) -> Vec<Row> {
                rows.into_iter()
                    .map(|Row(id, label, _, under)| Row(id, label, false, close(under)))
                    .collect()
            }
            close(rows)
        };
        let all = ServiceOverrides::new();
        assert_eq!(
            shut(shape(&self.explorer.items(true, &all))),
            shape(&rebuilt.items(true, &all))
        );
        assert_eq!(maps(&self.explorer), maps(&rebuilt));
    }
}

fn add(dom: &mut WeakDom, class: &str, name: &str, parent: Ref) -> Ref {
    dom.new_instance(class, name, Some(parent))
}

/// `Workspace { Map { Rocks { a, b }, Trees }, Spawn }`, `Lighting`,
/// `ReplicatedStorage { Templates { Coin } }`.
fn place() -> (WeakDom, [Ref; 6]) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("Lighting", "Lighting", None);
    let storage = dom.new_instance("ReplicatedStorage", "ReplicatedStorage", None);
    let map = add(&mut dom, "Folder", "Map", workspace);
    let rocks = add(&mut dom, "Folder", "Rocks", map);
    add(&mut dom, "Part", "a", rocks);
    add(&mut dom, "Part", "b", rocks);
    add(&mut dom, "Folder", "Trees", map);
    add(&mut dom, "SpawnLocation", "Spawn", workspace);
    let templates = add(&mut dom, "Folder", "Templates", storage);
    let coin = add(&mut dom, "Model", "Coin", templates);
    add(&mut dom, "Part", "Disc", coin);
    (dom, [workspace, storage, map, rocks, templates, coin])
}

#[test]
fn adding_removing_moving_and_renaming_all_match_a_whole_rebuild() {
    let (game, [workspace, storage, map, rocks, templates, coin]) = place();
    let mut kept = Kept::new(game, FolderColors::default());

    // Spawned under a deep folder, with children of its own.
    let enemy = add(&mut kept.game, "Model", "Enemy", rocks);
    add(&mut kept.game, "Part", "Head", enemy);
    add(&mut kept.game, "Humanoid", "Humanoid", enemy);
    kept.land();
    kept.refresh();
    kept.assert_as_rebuilt();

    // Renamed, so it sorts elsewhere; a sibling destroyed; a model moved
    // across services; a class changed in place.
    kept.game.set_name(enemy, "A enemy").unwrap();
    let doomed = kept.game.get(rocks).unwrap().children()[0];
    kept.game.remove(doomed);
    kept.game.set_parent(coin, Some(workspace));
    kept.game.set_class(templates, "Model").unwrap();
    kept.land();
    kept.refresh();
    kept.assert_as_rebuilt();

    // Several frames between two refreshes, one undoing part of another:
    // moved there and back, made and destroyed, a parent gone with what
    // was just put under it.
    kept.game.set_parent(coin, Some(templates));
    kept.land();
    let brief = add(&mut kept.game, "Part", "Brief", map);
    kept.land();
    kept.game.remove(brief);
    kept.game.set_parent(coin, Some(map));
    kept.land();
    let late = add(&mut kept.game, "Part", "Late", rocks);
    kept.land();
    kept.game.remove(rocks);
    kept.land();
    assert!(kept.dom.get(late).is_none());
    kept.refresh();
    kept.assert_as_rebuilt();

    // A new root, and one taken away.
    kept.game.new_instance("Folder", "zeta", None);
    kept.game.new_instance("Teams", "Teams", None);
    kept.game.remove(storage);
    kept.land();
    kept.refresh();
    kept.assert_as_rebuilt();
}

#[test]
fn a_refresh_keeps_the_rows_it_does_not_touch_and_what_was_open() {
    let (game, [workspace, _, map, rocks, _, coin]) = place();
    let mut kept = Kept::new(game, FolderColors::default());
    let row = |kept: &Kept, reference: Ref| kept.explorer.item(reference).unwrap();
    for open in [workspace, map, rocks, coin] {
        let _ = row(&kept, open).expanded(true);
    }
    let trees = kept.dom.get(map).unwrap().children()[1];
    let trees_before = row(&kept, trees);

    // One part spawned under Rocks, Coin renamed and Map moved.
    add(&mut kept.game, "Part", "c", rocks);
    kept.game.set_name(coin, "Gem").unwrap();
    kept.land();
    kept.refresh();
    kept.assert_as_rebuilt();

    // Open rows stay open: the ones kept (shared state), and the one built
    // again under its new name.
    for open in [workspace, map, rocks, coin] {
        assert!(row(&kept, open).is_expanded(), "{open:?}");
    }
    // A row with nothing stale under it is the very row it was, children
    // and all, not a copy.
    assert!(Rc::ptr_eq(
        &trees_before.children,
        &row(&kept, trees).children
    ));
    assert_eq!(row(&kept, coin).label.as_ref(), "Gem");
}

#[test]
fn tagged_folders_and_custom_icons_follow_a_rename_and_a_removal() {
    let (game, [_, _, map, rocks, templates, _]) = place();
    let mut colors = FolderColors::default();
    let place = PathBuf::from("/tmp/kept.rbxl");
    colors.set(&place, "Workspace.Map.Rocks", (200, 60, 60));
    colors.set(&place, "Workspace.Level.Trees", (1, 2, 3));
    let mut kept = Kept::new(game, colors);
    assert_eq!(kept.explorer.folder_tints().len(), 1);

    // Renaming Map changes the path of every folder under it: Rocks loses
    // its tag, Trees gains one.
    kept.game.set_name(map, "Level").unwrap();
    kept.game
        .set_property(
            templates,
            "ExplorerIconContent",
            Variant::String("rbxassetid://7".into()),
        )
        .unwrap();
    kept.land();
    kept.refresh();
    kept.assert_as_rebuilt();
    let trees = kept.dom.get(map).unwrap().children()[1];
    assert_eq!(
        kept.explorer.folder_tints(),
        HashMap::from([(item_id(trees), (1, 2, 3))])
    );
    assert_eq!(kept.explorer.custom_icon_uris().len(), 1);

    // Gone from the DOM, gone from every map.
    kept.game.remove(map);
    kept.game.remove(templates);
    kept.land();
    kept.refresh();
    kept.assert_as_rebuilt();
    assert!(kept.explorer.folder_tints().is_empty());
    assert!(kept.explorer.custom_icon_uris().is_empty());
    assert!(kept.explorer.item(rocks).is_none());
}

/// A long run of arbitrary edits, refreshed at arbitrary moments.
#[test]
fn a_thousand_random_edits_match_a_whole_rebuild_at_every_refresh() {
    let (game, _) = place();
    let mut kept = Kept::new(game, FolderColors::default());
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below.max(1) as u64) as usize
    };
    let classes = ["Part", "Folder", "Model", "Script", "Decal", "Sound"];
    let names = ["a", "B", "c", "10", "9", "Zed", "alpha"];
    for step in 0..1000 {
        let mut all: Vec<Ref> = Vec::new();
        let mut stack: Vec<Ref> = kept.game.root_refs().to_vec();
        while let Some(at) = stack.pop() {
            all.push(at);
            stack.extend_from_slice(kept.game.get(at).unwrap().children());
        }
        let pick = all[random(all.len())];
        let other = all[random(all.len())];
        let is_root = |dom: &WeakDom, r: Ref| dom.root_refs().contains(&r);
        match random(6) {
            0 | 1 => {
                add(
                    &mut kept.game,
                    classes[random(classes.len())],
                    names[random(names.len())],
                    pick,
                );
            }
            2 if !is_root(&kept.game, pick) => {
                kept.game.remove(pick);
            }
            3 if !is_root(&kept.game, pick) => {
                // Never under itself.
                let mut up = Some(other);
                let mut inside = false;
                while let Some(at) = up {
                    inside |= at == pick;
                    up = kept.game.parent(at);
                }
                if !inside {
                    kept.game.set_parent(pick, Some(other));
                }
            }
            4 => {
                kept.game
                    .set_name(pick, names[random(names.len())])
                    .unwrap();
            }
            5 if !is_root(&kept.game, pick) => {
                kept.game
                    .set_class(pick, classes[random(classes.len())])
                    .unwrap();
            }
            _ => {}
        }
        if random(3) == 0 {
            kept.land();
        }
        if random(7) == 0 {
            kept.land();
            kept.refresh();
            kept.assert_as_rebuilt();
        }
        assert!(step < 1000);
    }
    kept.land();
    kept.refresh();
    kept.assert_as_rebuilt();
}

#[test]
fn past_the_most_noted_everything_is_stale() {
    let mut dom = WeakDom::new();
    let root = dom.new_instance("Folder", "Root", None);
    for id in 0..=MOST_NOTED as u32 {
        dom.insert(Instance::new(Ref::new(1000 + id), "Part", "Part"));
        dom.set_parent(Ref::new(1000 + id), Some(root));
    }
    let mut stale = Stale::default();
    let changes = dom.take_changes();
    stale.note(&changes);
    assert!(stale.whole());
    assert!(!stale.is_empty());
}

#[test]
fn a_property_write_other_than_the_name_or_icon_leaves_nothing_stale() {
    let (mut dom, [workspace, ..]) = place();
    dom.take_changes();
    dom.set_property(workspace, "Gravity", Variant::Float32(10.0))
        .unwrap();
    let mut stale = Stale::default();
    let changes = dom.take_changes();
    stale.note(&changes);
    assert!(stale.is_empty());
}

/// Many rows that sort alike, where only the DOM's order tells them apart:
/// a few put back one by one land where a sort of them all would put them,
/// and so do more than are placed one by one.
#[test]
fn rows_that_sort_alike_keep_the_order_of_the_dom() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let folder = dom.new_instance("Folder", "Folder", Some(workspace));
    let parts: Vec<Ref> = (0..60)
        .map(|_| dom.new_instance("Part", "Part", Some(workspace)))
        .collect();
    let mut kept = Kept::new(dom, FolderColors::default());

    for (moved, after) in [(3, 40), (59, 0), (20, 21), (0, 59)] {
        kept.game.set_parent(parts[moved], Some(folder));
        kept.game.set_parent(parts[moved], Some(workspace));
        kept.game.place_after(parts[moved], parts[after]);
        kept.land();
        kept.refresh();
        kept.assert_as_rebuilt();
    }
    // A rename in the middle, and the way back.
    for name in ["Other", "Part"] {
        kept.game.set_name(parts[30], name).unwrap();
        kept.land();
        kept.refresh();
        kept.assert_as_rebuilt();
    }
    for &part in &parts[10..10 + FEW + 4] {
        kept.game.set_parent(part, Some(folder));
    }
    kept.land();
    kept.refresh();
    kept.assert_as_rebuilt();
}

/// A change under each of many rows of one list, and in that list.
#[test]
fn changes_under_many_rows_of_one_list_all_land() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let models: Vec<Ref> = (0..50)
        .map(|at| dom.new_instance("Model", &format!("m{}", at % 7), Some(workspace)))
        .collect();
    let mut kept = Kept::new(dom, FolderColors::default());
    for &model in &models {
        add(&mut kept.game, "Part", "Part", model);
    }
    kept.game.remove(models[4]);
    kept.game.set_name(models[5], "a").unwrap();
    kept.land();
    kept.refresh();
    kept.assert_as_rebuilt();
}

#[test]
fn a_row_is_found_by_the_way_down_to_it() {
    let (dom, [workspace, _, map, rocks, ..]) = place();
    let kept = Kept::new(dom, FolderColors::default());
    let ids: Vec<SharedString> = [workspace, map, rocks].map(item_id).to_vec();
    assert_eq!(kept.explorer.path(rocks), Some(ids));
    assert_eq!(kept.explorer.item(rocks).unwrap().label.as_ref(), "Rocks");
    assert!(kept.explorer.has(rocks));
    assert!(!kept.explorer.has(Ref::new(9_999)));
    assert!(kept.explorer.path(Ref::new(9_999)).is_none());
}
