//! The Toolbox: Studio's Creator Store dock. It searches the store's
//! anonymous routes (`rbx_cloud::store_items`) by category, an empty search
//! listing the category's most popular, and inserts a pick into the place
//! the way Studio's own Toolbox does (measured in real Studio):
//!
//! - a model asset's roots go into Workspace as they are, not wrapped, so a
//!   MeshPart asset lands as the MeshPart (see `mcp::toolbox_fetch`);
//! - they land on whatever is under the centre of the view, their bounding
//!   box's bottom on the hit point; with nothing there, the box's centre
//!   sits 64 studs out along the view's centre line;
//! - an image becomes a `Decal` on the face under the centre of the view;
//! - what was inserted is selected, as one undo step;
//! - an asset holding scripts asks to have them reviewed, and Cancel takes
//!   the asset back out.
//!
//! The download needs the Open Cloud key (anonymous asset delivery refuses
//! store models); without one the card says how to add it.
//!
//! Its other source, Free kits, browses CC0 model packs (see `kits`).

mod kits;
mod kits_view;
pub(super) mod view;
pub(crate) use view::unreachable;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::Vec3;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use rbx_cloud::StoreItem;
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rbx_viewer::pick::{self, PartSurface, Ray};

use super::{clipboard, export, Shell};

/// Results asked of one search.
const SEARCH_LIMIT: u32 = 30;
/// How far out along the view's centre line an asset lands when nothing is
/// under it, as Studio places it (the same 64 studs for a 3-stud coin and a
/// 40-stud tree).
const OPEN_AIR_DISTANCE: f32 = 64.0;
const SCRIPT_CLASSES: [&str; 3] = ["Script", "LocalScript", "ModuleScript"];

/// The kinds of asset the Toolbox lists, as Studio's Creator Store
/// filters them; plugins are installed from Manage Plugins instead.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Category {
    #[default]
    Models,
    Meshes,
    Images,
    Audio,
    Videos,
}

impl Category {
    pub(super) const ALL: [Category; 5] = [
        Category::Models,
        Category::Meshes,
        Category::Images,
        Category::Audio,
        Category::Videos,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Category::Models => t!("toolbox-category-models"),
            Category::Meshes => t!("toolbox-category-meshes"),
            Category::Images => t!("toolbox-category-images"),
            Category::Audio => t!("toolbox-category-audio"),
            Category::Videos => t!("toolbox-category-videos"),
        }
    }

    /// The store's `searchCategoryType`.
    fn store(self) -> &'static str {
        match self {
            Category::Models => "Model",
            Category::Meshes => "MeshPart",
            Category::Images => "Decal",
            Category::Audio => "Audio",
            Category::Videos => "Video",
        }
    }
}

/// Where the Toolbox's results come from.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Source {
    #[default]
    Store,
    Kits,
}

impl Source {
    pub(super) const ALL: [Source; 2] = [Source::Store, Source::Kits];

    pub(super) fn label(self) -> &'static str {
        match self {
            Source::Store => t!("toolbox-source-store"),
            Source::Kits => t!("toolbox-source-kits"),
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Source::Store => t!("toolbox-search-store"),
            Source::Kits => t!("toolbox-search-kits"),
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(super) enum Load {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed(String),
}

/// An inserted asset that holds scripts, waiting on OK or Cancel.
pub(super) struct ScriptNotice {
    pub(super) name: String,
    pub(super) scripts: usize,
}

#[derive(Default)]
pub(crate) struct ToolboxDock {
    pub(super) source: Source,
    pub(super) kits: kits::KitBrowser,
    pub(super) category: Category,
    pub(super) query: Option<Entity<InputState>>,
    _query_entered: Option<Subscription>,
    /// The language the field's placeholder was set in.
    pub(super) lang: usize,
    /// What the shown results were searched for; empty lists the
    /// category's most popular.
    pub(super) text: String,
    pub(super) ids: Vec<u64>,
    pub(super) load: Load,
    generation: u64,
    /// The store's listing of every asset shown so far.
    pub(super) items: HashMap<u64, StoreItem>,
    /// `None` once a thumbnail failed, so the glyph stays.
    pub(super) icons: HashMap<u64, Option<Arc<RenderImage>>>,
    icons_asked: HashSet<u64>,
    /// The asset downloading; one at a time, as in Studio.
    pub(super) busy: Option<u64>,
    /// The last insert's failure, under the results.
    pub(super) error: Option<String>,
    pub(super) notice: Option<ScriptNotice>,
}

impl Shell {
    /// The search field, made the first time the dock shows; the first show
    /// also lists the category's most popular.
    pub(super) fn ensure_toolbox_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.toolbox.query.is_some() {
            return;
        }
        let query =
            cx.new(|cx| InputState::new(window, cx).placeholder(Source::Store.placeholder()));
        let entered = cx.subscribe(&query, |shell, _, event: &InputEvent, cx| {
            match (shell.toolbox.source, event) {
                (Source::Store, InputEvent::PressEnter { .. }) => shell.toolbox_search(cx),
                // Free kits filters what is already listed, as it is typed.
                (Source::Kits, InputEvent::Change) => cx.notify(),
                _ => {}
            }
        });
        self.toolbox.query = Some(query);
        self.toolbox.lang = crate::i18n::generation();
        self.toolbox._query_entered = Some(entered);
        self.toolbox_search(cx);
    }

    pub(super) fn focus_toolbox_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_toolbox_query(window, cx);
        if let Some(query) = &self.toolbox.query {
            query.update(cx, |state, cx| state.focus(window, cx));
        }
    }

    pub(super) fn toolbox_set_source(
        &mut self,
        source: Source,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.toolbox.source == source {
            return;
        }
        self.toolbox.source = source;
        if let Some(query) = &self.toolbox.query {
            query.update(cx, |state, cx| {
                state.set_value("", window, cx);
                state.set_placeholder(source.placeholder(), window, cx);
            });
        }
        match source {
            Source::Kits if self.toolbox.kits.load == Load::Idle => self.kits_load(cx),
            Source::Store => self.toolbox_search(cx),
            Source::Kits => {}
        }
        cx.notify();
    }

    pub(super) fn toolbox_set_category(&mut self, category: Category, cx: &mut Context<Self>) {
        if self.toolbox.category != category {
            self.toolbox.category = category;
            self.toolbox_search(cx);
        }
    }

    /// Searches the current category for the field's text.
    /// The network is back: a search or Poly Haven's list that failed
    /// while offline runs again, rather than keep saying it can't be
    /// reached until the next search.
    pub(super) fn toolbox_back_online(&mut self, cx: &mut Context<Self>) {
        if matches!(self.toolbox.load, Load::Failed(_)) {
            self.toolbox_search(cx);
        }
        let kits = &self.toolbox.kits;
        if matches!(kits.load, Load::Failed(_)) || kits.offline.is_some() {
            self.kits_load(cx);
        }
    }

    pub(super) fn toolbox_search(&mut self, cx: &mut Context<Self>) {
        let text = self
            .toolbox
            .query
            .as_ref()
            .map(|query| query.read(cx).value().trim().to_owned())
            .unwrap_or_default();
        let category = self.toolbox.category;
        let toolbox = &mut self.toolbox;
        toolbox.generation += 1;
        toolbox.text = text.clone();
        toolbox.ids.clear();
        toolbox.error = None;
        toolbox.load = Load::Loading;
        let generation = toolbox.generation;
        cx.spawn(async move |this, cx| {
            let reply = cx
                .background_spawn(async move {
                    let client = crate::shell::plugins::store_client();
                    let ids = client.search_store(category.store(), &text, SEARCH_LIMIT)?;
                    let items = client.store_items(&ids)?;
                    Ok::<_, rbx_cloud::CloudError>((ids, items))
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if shell.toolbox.generation != generation {
                    return;
                }
                match reply {
                    Ok((ids, items)) => {
                        // Paid assets can't be inserted with a key: delivery
                        // only serves what is free or owned.
                        let free: HashSet<u64> = items
                            .iter()
                            .filter(|item| item.free)
                            .map(|item| item.id)
                            .collect();
                        let ids: Vec<u64> =
                            ids.into_iter().filter(|id| free.contains(id)).collect();
                        let toolbox = &mut shell.toolbox;
                        toolbox
                            .items
                            .extend(items.into_iter().map(|item| (item.id, item)));
                        toolbox.ids = ids.clone();
                        toolbox.load = Load::Ready;
                        shell.toolbox_icons(&ids, cx);
                    }
                    Err(err) => shell.toolbox.load = Load::Failed(err.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn toolbox_icons(&mut self, ids: &[u64], cx: &mut Context<Self>) {
        let toolbox = &mut self.toolbox;
        let wanted: Vec<u64> = ids
            .iter()
            .copied()
            .filter(|id| toolbox.icons_asked.insert(*id))
            .collect();
        if wanted.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let icons = cx
                .background_spawn(async move { crate::shell::plugins::store_icons(&wanted) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.toolbox.icons.extend(icons);
                cx.notify();
            });
        })
        .detach();
    }

    /// Downloads `id` off the UI thread, then inserts it.
    pub(super) fn toolbox_insert(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.toolbox.busy.is_some() || self.toolbox.notice.is_some() {
            return;
        }
        self.toolbox.busy = Some(id);
        self.toolbox.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_spawn(async move { crate::mcp::toolbox_fetch(id) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.toolbox.busy = None;
                // The card's own name beats the fetch's fallback when the
                // details route answers nothing.
                let placed = fetched.and_then(|(content, name)| {
                    let name = shell
                        .toolbox
                        .items
                        .get(&id)
                        .map_or(name, |item| item.name.clone());
                    shell.toolbox_place(&[&content], name, cx)
                });
                if let Err(err) = placed {
                    shell.toolbox.error = Some(err);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Grafts `content`'s roots in as one undo step, placed and selected,
    /// and asks about any scripts they bring.
    fn toolbox_place(
        &mut self,
        contents: &[&WeakDom],
        name: String,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let roots = self.insert_contents(contents, &name, None, false, cx)?;
        self.review_scripts(name, &roots, cx);
        Ok(())
    }

    /// Asks about the scripts under `roots`, just inserted, if there are any.
    pub(super) fn review_scripts(&mut self, name: String, roots: &[Ref], cx: &mut Context<Self>) {
        let scripts = count_scripts(&self.dom, roots);
        if scripts > 0 {
            self.toolbox.notice = Some(ScriptNotice { name, scripts });
            cx.notify();
        }
    }

    /// Grafts `content`'s roots under `parent` as one undo step, placed
    /// where the view looks (see [`graft_placed`]) and selected. With no
    /// `parent`, a decal goes on the part the view looks at and anything
    /// else into Workspace, as a Toolbox insert does.
    pub(super) fn insert_contents(
        &mut self,
        contents: &[&WeakDom],
        name: &str,
        parent: Option<Ref>,
        apart: bool,
        cx: &mut Context<Self>,
    ) -> Result<Vec<Ref>, String> {
        self.insert_along(None, contents, name, parent, apart, cx)
    }

    /// [`Shell::insert_contents`] where `ray` meets the place, for a drop
    /// on the view, instead of where the view looks.
    pub(super) fn insert_along(
        &mut self,
        ray: Option<Ray>,
        contents: &[&WeakDom],
        name: &str,
        parent: Option<Ref>,
        apart: bool,
        cx: &mut Context<Self>,
    ) -> Result<Vec<Ref>, String> {
        if self.live_shown() {
            return Err(t!("toolbox-insert-live").to_owned());
        }
        let workspace = export::workspace(&self.dom).ok_or(t!("toolbox-insert-no-workspace"))?;
        // Aimed before grafting, so the ray can't find the asset itself.
        let aim = self.aim_along(ray, &[], cx);
        let parent = match (parent, all_decals(contents), aim.part) {
            (Some(parent), _, _) => parent,
            (None, true, Some(part)) => part,
            _ => workspace,
        };
        // Out of the world (ReplicatedStorage, a service) a model keeps the
        // place it was saved at, which is where a script cloning it back in
        // expects it.
        let aim = match within(&self.dom, parent, workspace) {
            true => aim,
            false => Aim::default(),
        };
        self.dom.take_changes();
        let before = self.dom.clone();
        let anchored = self.insert_anchored;
        let roots = graft_placed(
            &mut self.dom,
            &self.database,
            contents,
            parent,
            &aim,
            anchored,
            apart,
        );
        if roots.is_empty() {
            return Err(t!("toolbox-insert-empty", name = name));
        }
        self.push_history_snapshot(before);
        let changes = self.dom.take_changes();
        self.sync_explorer(&changes, cx);
        self.reselect(roots.clone(), cx);
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        cx.notify();
        Ok(roots)
    }

    /// The view's centre line and what it meets first, looking through
    /// `skipped`.
    pub(super) fn aim_past(&self, skipped: &[Ref], cx: &App) -> Aim {
        self.aim_along(None, skipped, cx)
    }

    /// `ray`, else the view's centre line, and what it meets first.
    fn aim_along(&self, ray: Option<Ray>, skipped: &[Ref], cx: &App) -> Aim {
        let view = self.viewport.read(cx);
        let Some(pose) = view.pose() else {
            return Aim::default();
        };
        let ray = ray.unwrap_or_else(|| Ray::new(pose.position, pose.basis().0));
        let meshes = view.meshes().clone();
        let hit = pick::parts_along(&self.dom, &self.database, &meshes, ray)
            .into_iter()
            .filter(|part| !skipped.contains(part))
            .find_map(|part| {
                let (distance, normal) =
                    PartSurface::read(&self.dom, &self.database, &meshes, part)?.raycast(ray)?;
                Some((part, distance, normal))
            });
        Aim {
            ray: Some(ray),
            within: export::workspace(&self.dom),
            part: hit.map(|(part, _, _)| part),
            distance: hit.map(|(_, distance, _)| distance),
            normal: hit.map(|(_, _, normal)| normal),
        }
    }

    /// OK on the scripts notice: the asset stays.
    pub(super) fn toolbox_keep(&mut self, cx: &mut Context<Self>) {
        self.toolbox.notice = None;
        cx.notify();
    }

    /// Cancel on the scripts notice: the insert is undone.
    pub(super) fn toolbox_take_back(&mut self, cx: &mut Context<Self>) {
        self.toolbox.notice = None;
        self.undo(cx);
    }
}

/// Grafts `contents`' roots under `parent`, then puts decals on the face
/// `aim` looks at when `parent` is the part it hits and moves everything
/// else onto `aim`: as one block, which keeps a kit row's layout, or each
/// content on its own when `apart`. With `anchored`, a lone part starts
/// anchored.
pub(super) fn graft_placed(
    dom: &mut WeakDom,
    database: &ReflectionDatabase,
    contents: &[&WeakDom],
    parent: Ref,
    aim: &Aim,
    anchored: bool,
    apart: bool,
) -> Vec<Ref> {
    let blocks: Vec<Vec<Ref>> = contents
        .iter()
        .map(|content| {
            content
                .root_refs()
                .iter()
                .filter_map(|&root| clipboard::graft(dom, content, root, parent))
                .collect()
        })
        .collect();
    let roots: Vec<Ref> = blocks.concat();
    // A lone part or mesh starts anchored like any other insert; a model's
    // parts keep what its author gave them.
    if anchored {
        for &root in &roots {
            let part = dom
                .get(root)
                .is_some_and(|instance| database.is_subclass_of(instance.class(), "BasePart"));
            if part {
                let _ = dom.set_property(root, "Anchored", Variant::Bool(true));
            }
        }
    }
    if all_decals(contents) {
        // On the face the view looks at, as Studio does.
        if let Some(face) = aim
            .part
            .filter(|&part| part == parent)
            .zip(aim.normal)
            .and_then(|(part, normal)| face_of(dom, part, normal))
        {
            for &root in &roots {
                let _ = dom.set_property(root, "Face", Variant::Enum(face));
            }
        }
    } else {
        // On top of what the view looks at, like Insert Part: landed on the
        // hit point, then lifted out of the wall or the part it sank into.
        let settle = |dom: &mut WeakDom, block: &[Ref]| {
            land(dom, block, aim);
            if let Some(within) = aim.within {
                clear_overlaps(dom, within, block);
            }
        };
        match apart {
            true => blocks.iter().for_each(|block| settle(dom, block)),
            false => settle(dom, &roots),
        }
    }
    roots
}

/// Whether `instance` is `ancestor` or sits somewhere under it.
fn within(dom: &WeakDom, instance: Ref, ancestor: Ref) -> bool {
    std::iter::successors(Some(instance), |&at| dom.parent(at)).any(|at| at == ancestor)
}

fn all_decals(contents: &[&WeakDom]) -> bool {
    contents.iter().all(|content| {
        content
            .root_refs()
            .iter()
            .all(|&root| content.get(root).is_some_and(|i| i.class() == "Decal"))
    })
}

/// Where the view's centre line runs and what part it hits, if any.
#[derive(Default)]
pub(super) struct Aim {
    ray: Option<Ray>,
    /// Workspace, whose parts a landed insert is lifted clear of.
    within: Option<Ref>,
    part: Option<Ref>,
    distance: Option<f32>,
    /// The hit surface's world normal.
    normal: Option<Vec3>,
}

/// Moves the parts under `roots` as one block onto `aim`: the block's
/// bottom centre on the hit point, or its centre out in the open.
pub(super) fn land(dom: &mut WeakDom, roots: &[Ref], aim: &Aim) {
    let Some(ray) = aim.ray else {
        return;
    };
    // Every part, a part's own child parts included.
    let parts: Vec<Ref> = roots
        .iter()
        .flat_map(|&root| subtree(dom, root))
        .filter(|&r| pick::model_of(dom, r).is_some())
        .collect();
    let Some((min, max)) = parts
        .iter()
        .filter_map(|&part| pick::model_of(dom, part).map(bounds))
        .reduce(|(a_min, a_max), (b_min, b_max)| (a_min.min(b_min), a_max.max(b_max)))
    else {
        return;
    };
    let centre = (min + max) * 0.5;
    let offset = match aim.distance {
        Some(distance) => {
            let point = ray.origin + ray.direction * distance;
            point - Vec3::new(centre.x, min.y, centre.z)
        }
        None => ray.origin + ray.direction * OPEN_AIR_DISTANCE - centre,
    };
    // A model's stored pivot moves with its parts, or it would be left
    // behind where the asset was published.
    crate::kits::translate(dom, roots, offset);
}

/// Lifts the parts under `roots`, as one block, until the block's box
/// overlaps no other part's under `within`, onto the top of each one it
/// would sink into, as Studio stacks a part inserted where the last one
/// sits.
pub(super) fn clear_overlaps(dom: &mut WeakDom, within: Ref, roots: &[Ref]) {
    let own: Vec<Ref> = roots.iter().flat_map(|&root| subtree(dom, root)).collect();
    let others: Vec<(Vec3, Vec3)> = subtree(dom, within)
        .into_iter()
        .filter(|other| !own.contains(other))
        // Terrain's `Size` is a box around the whole map, not something a
        // part can sit on: lifting out of it put every insert 126 studs up.
        .filter(|&other| dom.get(other).is_some_and(|i| i.class() != "Terrain"))
        .filter_map(|other| pick::model_of(dom, other).map(bounds))
        .collect();
    // Each lift clears one more part at most, so this many always settle.
    for _ in 0..=others.len() {
        let Some((min, max)) = own
            .iter()
            .filter_map(|&part| pick::model_of(dom, part).map(bounds))
            .reduce(|(a_min, a_max), (b_min, b_max)| (a_min.min(b_min), a_max.max(b_max)))
        else {
            return;
        };
        const EPSILON: f32 = 1e-3;
        let into = |(o_min, o_max): &(Vec3, Vec3)| {
            (min + EPSILON).cmplt(*o_max).all() && (max - EPSILON).cmpgt(*o_min).all()
        };
        let Some(top) = others
            .iter()
            .filter(|o| into(o))
            .map(|(_, o_max)| o_max.y)
            .reduce(f32::max)
        else {
            return;
        };
        crate::kits::translate(dom, roots, Vec3::new(0., top - min.y, 0.));
    }
}

/// The `NormalId` of `part`'s face whose outward axis is closest to the
/// world `normal`: Right, Top, Back, Left, Bottom, Front.
fn face_of(dom: &WeakDom, part: Ref, normal: Vec3) -> Option<u32> {
    let model = pick::model_of(dom, part)?;
    let axes =
        [model.x_axis, model.y_axis, model.z_axis].map(|axis| axis.truncate().normalize_or_zero());
    let (index, dot) = axes
        .iter()
        .map(|axis| axis.dot(normal))
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
    Some(if dot >= 0. {
        index as u32
    } else {
        index as u32 + 3
    })
}

/// A part's world-aligned box from its scaled model matrix.
fn bounds(model: glam::Mat4) -> (Vec3, Vec3) {
    let half = (model.x_axis.truncate().abs()
        + model.y_axis.truncate().abs()
        + model.z_axis.truncate().abs())
        * 0.5;
    let centre = model.w_axis.truncate();
    (centre - half, centre + half)
}

/// `root` and everything under it.
fn subtree(dom: &WeakDom, root: Ref) -> Vec<Ref> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(r) = stack.pop() {
        if let Some(instance) = dom.get(r) {
            out.push(r);
            stack.extend(instance.children().iter().copied());
        }
    }
    out
}

fn count_scripts(dom: &WeakDom, roots: &[Ref]) -> usize {
    roots
        .iter()
        .flat_map(|&root| subtree(dom, root))
        .filter(|&r| {
            dom.get(r)
                .is_some_and(|i| SCRIPT_CLASSES.contains(&i.class()))
        })
        .count()
}

#[cfg(test)]
mod tests;
