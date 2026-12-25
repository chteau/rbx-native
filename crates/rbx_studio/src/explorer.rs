//! The place's instance tree, ordered and iconed the way Roblox Studio's own
//! Explorer shows it.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::tree::TreeItem;
use gpui_kit::{RenderImage, SharedString};
use rbx_dom::{Content, Instance, Ref, Variant, WeakDom};

// Studio's service order and its default-hidden services, shared with the
// browser build's Explorer (see `rbx_viewer::services`).
mod order;

#[cfg(test)]
use rbx_viewer::services::SERVICE_ORDER;
use rbx_viewer::services::{explorer_rank, rank};
pub(crate) use rbx_viewer::services::{is_default_visible, is_ever_listed, is_known_service};

/// The user's own choice of which services the default view lists, where it
/// differs from Studio's (Studio Settings › Explorer & Output › Default
/// services): `true` lists a service Studio hides, `false` hides one it
/// lists. Only differences are kept, so a service Studio later starts or
/// stops listing follows Studio unless the user has said otherwise.
pub(crate) type ServiceOverrides = std::collections::BTreeMap<String, bool>;

/// Whether a root of `class` is in the default view. Only a known service
/// takes an override: a root `Folder` stays listed whatever the file says.
pub(crate) fn is_listed(class: &str, overrides: &ServiceOverrides) -> bool {
    match overrides.get(class) {
        Some(&listed) if is_known_service(class) => listed,
        _ => is_default_visible(class),
    }
}

/// `overrides` with `class` flipped, keeping only what differs from Studio.
pub(crate) fn toggled(mut overrides: ServiceOverrides, class: &str) -> ServiceOverrides {
    let listed = !is_listed(class, &overrides);
    if listed == is_default_visible(class) {
        overrides.remove(class);
    } else {
        overrides.insert(class.to_owned(), listed);
    }
    overrides
}

use crate::class_icons::{self, IconPack};
use crate::folder_colors::{FolderColors, Rgb, FOLDER_CLASS};

pub(crate) mod insert;
pub(crate) mod reparent;
mod follow;
mod update;
pub(crate) use update::Stale;

/// The property naming a row's own icon image, see `Node::icon_uri`.
const ICON_PROPERTY: &str = "ExplorerIconContent";

/// The classes a UI tree hangs from: the `LayerCollector`s a place holds.
const UI_ROOT_CLASSES: [&str; 3] = ["ScreenGui", "BillboardGui", "SurfaceGui"];

/// One instance, as the explorer needs it: the DOM's own borrows cannot outlive
/// the load, and the tree keeps its items for the life of the window.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Node {
    id: u32,
    class: String,
    /// `explorer_order` of `class`, looked up once here rather than on
    /// every comparison of a sort: a run that adds or removes an instance
    /// rebuilds the tree, and on a big place those lookups were a quarter
    /// of it.
    order: i32,
    name: String,
    /// This instance's own `crate::folder_colors::path_of`: computed once
    /// here rather than re-walked per row, since only `items` (building the
    /// tinted icon for a tagged `Folder`) needs it and it no longer has a
    /// live `&WeakDom` to walk by the time it runs.
    path: String,
    /// `ExplorerIconContent` (on `Folder` and `Model`), when it names an
    /// image: Studio draws that image as the row's icon instead of the
    /// class's (checked 2026-11-20, Studio 0.748).
    icon_uri: Option<String>,
    children: Vec<Node>,
}

/// A row's icon: this project's own icon, rasterized from the kit (see
/// `class_icons`), when its class is covered; a Lucide stand-in otherwise.
#[derive(Clone)]
pub(crate) enum ClassIcon {
    Sprite(Arc<RenderImage>),
    Lucide(IconName),
}

/// A whole place, ready to hand to a `TreeState`.
///
/// The rows sit behind a `RefCell` so a running game's changes are patched
/// into them in place (see [`update`]): the tree's row renderer keeps a
/// handle on this for the icons, so a refresh cannot simply swap in a new
/// one, and a copy per refresh is the cost this avoids.
pub(crate) struct Explorer {
    rows: RefCell<Rows>,
}

/// What an [`Explorer`] holds. A row costs its `TreeItem` and one small
/// entry in `classes`; everything else is per class, per `Folder` or per
/// tag colour.
#[derive(Clone)]
struct Rows {
    /// Every root the file has, for the "show all services" toggle.
    all_items: Vec<TreeItem>,
    pack: IconPack,
    /// Every class met so far with its icon. Every instance of a class
    /// shares one icon; resolving it once per class rather than once per
    /// instance keeps a place with thousands of parts from repeating the
    /// same lookup thousands of times.
    kinds: Vec<(String, ClassIcon)>,
    kind_of: HashMap<String, u32>,
    /// What each row is and which row it sits under: what its icon is drawn
    /// from, and how a row is found without looking through the whole tree.
    known: HashMap<Ref, Known>,
    /// The DOM as these rows show it, see [`follow`].
    seen: follow::Seen,
    /// Every `Folder` row's own `crate::folder_colors::path_of`, kept so
    /// [`Explorer::set_icon_pack`] can re-tint a tagged one for the other
    /// pack without re-walking `dom` either.
    folder_paths: HashMap<SharedString, String>,
    /// Every tagged `Folder` row's colour, by row id, see
    /// [`Explorer::folder_tints`].
    tints: HashMap<SharedString, Rgb>,
    /// The `Folder` icon in each tag colour in use (see
    /// `class_icons::tint`), shared by every folder carrying that colour.
    tinted: HashMap<Rgb, ClassIcon>,
    /// Every row whose `ExplorerIconContent` names an image, by row id.
    custom_uris: HashMap<SharedString, String>,
    /// Those rows' images, once loaded (see [`Explorer::with_custom_icons`]),
    /// ahead of the class's. Studio's `IconTint` doesn't recolour one, so
    /// neither does a folder colour tag.
    custom_icons: HashMap<SharedString, ClassIcon>,
}

/// What an [`Explorer`] remembers of one row beside its `TreeItem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Known {
    /// Its class, as an index into `Rows::kinds`.
    kind: u32,
    /// The row it is listed under, `None` for a root. A change log does not
    /// say what a removed instance hung under; this does.
    parent: Option<Ref>,
}

impl Rows {
    fn new(pack: IconPack) -> Self {
        Rows {
            all_items: Vec::new(),
            pack,
            kinds: Vec::new(),
            kind_of: HashMap::new(),
            known: HashMap::new(),
            seen: follow::Seen::default(),
            folder_paths: HashMap::new(),
            tints: HashMap::new(),
            tinted: HashMap::new(),
            custom_uris: HashMap::new(),
            custom_icons: HashMap::new(),
        }
    }

    /// `class`'s place in `kinds`, its icon resolved the first time.
    fn kind(&mut self, class: &str) -> u32 {
        if let Some(&kind) = self.kind_of.get(class) {
            return kind;
        }
        let kind = self.kinds.len() as u32;
        self.kinds
            .push((class.to_owned(), resolve_icon(class, self.pack)));
        self.kind_of.insert(class.to_owned(), kind);
        kind
    }

    fn class_of(&self, id: &SharedString) -> Option<&str> {
        self.class_at(item_ref(id)?)
    }

    fn class_at(&self, reference: Ref) -> Option<&str> {
        let kind = self.known.get(&reference)?.kind;
        Some(self.kinds.get(kind as usize)?.0.as_str())
    }

    /// Makes sure the `Folder` icon exists in `color`.
    fn tint(&mut self, color: Rgb) {
        if !self.tinted.contains_key(&color) {
            let folder = self.kind(FOLDER_CLASS) as usize;
            let icon = tint_icon(&self.kinds[folder].1, color);
            self.tinted.insert(color, icon);
        }
    }

    /// The rows for `nodes`, listed under `parent`, each noted in the maps beside the tree.
    /// `folder_colors`/`place` are only consulted for a `Folder` node, to
    /// note a tagged one's colour right here, once per build rather than
    /// once per render.
    fn add(
        &mut self,
        nodes: &[Node],
        parent: Option<Ref>,
        folder_colors: &FolderColors,
        place: &Path,
    ) -> Vec<TreeItem> {
        nodes
            .iter()
            .map(|node| {
                let reference = Ref::new(node.id);
                let id = item_id(reference);
                let kind = self.kind(&node.class);
                self.known.insert(reference, Known { kind, parent });
                if node.class == FOLDER_CLASS {
                    match folder_colors.get(place, &node.path) {
                        Some(color) => {
                            self.tint(color);
                            self.tints.insert(id.clone(), color);
                        }
                        None => {
                            self.tints.remove(&id);
                        }
                    }
                    self.folder_paths.insert(id.clone(), node.path.clone());
                } else {
                    // No longer a `Folder`, after a class change mid-game.
                    self.folder_paths.remove(&id);
                    self.tints.remove(&id);
                }
                match &node.icon_uri {
                    Some(uri) => {
                        self.custom_uris.insert(id.clone(), uri.clone());
                    }
                    None => {
                        self.custom_uris.remove(&id);
                        self.custom_icons.remove(&id);
                    }
                }
                TreeItem::new(id, node.name.clone()).children(self.add(
                    &node.children,
                    Some(reference),
                    folder_colors,
                    place,
                ))
            })
            .collect()
    }

    /// Lets go of what the maps hold for every row under `items` whose
    /// instance `dom` no longer lists: gone, or parented to nil.
    fn forget(&mut self, dom: &WeakDom, items: &[TreeItem]) {
        for item in items {
            if let Some(reference) = item_ref(&item.id).filter(|r| !dom.in_tree(*r)) {
                self.known.remove(&reference);
                self.folder_paths.remove(&item.id);
                self.tints.remove(&item.id);
                self.custom_uris.remove(&item.id);
                self.custom_icons.remove(&item.id);
            }
            self.forget(dom, &item.children);
        }
    }
}

impl Explorer {
    pub(crate) fn from_dom(
        dom: &WeakDom,
        pack: IconPack,
        folder_colors: &FolderColors,
        place: &Path,
    ) -> Self {
        let mut rows = Rows::new(pack);
        rows.all_items = rows.add(&roots(dom), None, folder_colors, place);
        rows.seen = follow::Seen::of(dom);
        Explorer {
            rows: RefCell::new(rows),
        }
    }

    /// Re-resolves every class's icon for `pack`, keeping the same
    /// `TreeItem`s (so expansion/selection state, which lives on them,
    /// survives) and the same class and path maps this was built from.
    /// Re-applies a tagged `Folder`'s tint on top of the freshly resolved
    /// pack icon, `tint` overwrites every non-transparent pixel with the tag
    /// colour regardless of which pack it started from, but the untinted
    /// base icon still has to come from the pack just switched to.
    pub(crate) fn set_icon_pack(
        &self,
        pack: IconPack,
        folder_colors: &FolderColors,
        place: &Path,
    ) -> Explorer {
        let mut rows = self.rows.borrow().clone();
        rows.pack = pack;
        for (class, icon) in &mut rows.kinds {
            *icon = resolve_icon(class, pack);
        }
        rows.tints = rows
            .folder_paths
            .iter()
            .filter_map(|(id, path)| Some((id.clone(), folder_colors.get(place, path)?)))
            .collect();
        rows.tinted.clear();
        let colors: HashSet<Rgb> = rows.tints.values().copied().collect();
        for color in colors {
            rows.tint(color);
        }
        Explorer {
            rows: RefCell::new(rows),
        }
    }

    /// Every image an `ExplorerIconContent` in this tree names, once each.
    pub(crate) fn custom_icon_uris(&self) -> HashSet<String> {
        self.rows.borrow().custom_uris.values().cloned().collect()
    }

    /// Whether any row names an image of its own.
    pub(crate) fn has_custom_icons(&self) -> bool {
        !self.rows.borrow().custom_uris.is_empty()
    }

    /// Puts every custom icon `loaded` has an image for on its row. In
    /// place: a copy of the rows for a handful of icons cost the place.
    pub(crate) fn set_custom_icons(&self, loaded: &HashMap<String, Arc<RenderImage>>) {
        let mut rows = self.rows.borrow_mut();
        rows.custom_icons = rows
            .custom_uris
            .iter()
            .filter_map(|(id, uri)| Some((id.clone(), ClassIcon::Sprite(loaded.get(uri)?.clone()))))
            .collect();
    }

    /// Every tagged `Folder` row's colour, by row id, what the tree paints a
    /// tagged row's hover and selected state with. Worked out when the rows
    /// were, from the same classes and paths their tinted icons came from,
    /// so the two always agree, and never per render: walking the DOM for it
    /// on every frame cost a big place a fifth of the UI thread.
    pub(crate) fn folder_tints(&self) -> HashMap<SharedString, Rgb> {
        self.rows.borrow().tints.clone()
    }

    /// The root items to show: all of them, or the ones the default view
    /// lists (see [`is_listed`]), never one Studio keeps out of every view
    /// (see [`is_ever_listed`]). Cloning a `TreeItem` shares its children
    /// and its expansion state, so the tree widget and this list stay in
    /// agreement.
    pub(crate) fn items(&self, show_all: bool, overrides: &ServiceOverrides) -> Vec<TreeItem> {
        let rows = self.rows.borrow();
        rows.all_items
            .iter()
            .filter(|item| {
                rows.class_of(&item.id).is_none_or(|class| {
                    is_ever_listed(class) && (show_all || is_listed(class, overrides))
                })
            })
            .cloned()
            .collect()
    }

    /// The UI editor's view of the place: every `ScreenGui`, `BillboardGui`
    /// and `SurfaceGui` as a root of its own, wherever it sits, with
    /// everything beneath it, and nothing that is not beneath one. The rows
    /// are the full tree's own, so expanding one here expands it there.
    pub(crate) fn ui_items(&self) -> Vec<TreeItem> {
        fn collect(items: &[TreeItem], rows: &Rows, into: &mut Vec<TreeItem>) {
            for item in items {
                match rows.class_of(&item.id) {
                    Some(class) if UI_ROOT_CLASSES.contains(&class) => {
                        into.push(item.clone());
                    }
                    _ => collect(&item.children, rows, into),
                }
            }
        }
        let rows = self.rows.borrow();
        let mut roots = Vec::new();
        collect(&rows.all_items, &rows, &mut roots);
        roots
    }

    pub(crate) fn icon(&self, id: &SharedString) -> ClassIcon {
        let rows = self.rows.borrow();
        if let Some(icon) = rows.custom_icons.get(id) {
            return icon.clone();
        }
        if let Some(icon) = rows.tints.get(id).and_then(|color| rows.tinted.get(color)) {
            return icon.clone();
        }
        item_ref(id)
            .and_then(|reference| rows.known.get(&reference))
            .and_then(|known| rows.kinds.get(known.kind as usize))
            .map_or(ClassIcon::Lucide(IconName::CircleDot), |(_, icon)| {
                icon.clone()
            })
    }

    /// The tree row standing for `reference`, whatever depth it sits at.
    /// Searched among every root, not just the visible set, so a selection can
    /// be revealed even under a service the default filter hides.
    ///
    /// Follows the rows down to it, so it costs the lists on the way and not
    /// the tree.
    pub(crate) fn item(&self, reference: Ref) -> Option<TreeItem> {
        let rows = self.rows.borrow();
        let path = rows.path(reference)?;
        let (root, below) = path.split_first()?;
        let mut item = rows.all_items.iter().find(|item| item.id == *root)?;
        for id in below {
            item = item.children.iter().find(|child| child.id == *id)?;
        }
        Some(item.clone())
    }

    /// Whether `reference` has a row at all, open to view or not.
    pub(crate) fn has(&self, reference: Ref) -> bool {
        self.rows.borrow().known.contains_key(&reference)
    }

    /// The ids of the rows from the root down to `reference`'s own, it
    /// included, for the tree to open its way there.
    pub(crate) fn path(&self, reference: Ref) -> Option<Vec<SharedString>> {
        self.rows.borrow().path(reference)
    }
}

impl Rows {
    fn path(&self, reference: Ref) -> Option<Vec<SharedString>> {
        let mut path = Vec::new();
        let mut at = Some(reference);
        while let Some(reference) = at {
            at = self.known.get(&reference)?.parent;
            path.push(item_id(reference));
        }
        path.reverse();
        Some(path)
    }
}

/// Every row under `items` that is open, by id.
pub(crate) fn expanded_ids(items: &[TreeItem], into: &mut HashSet<SharedString>) {
    for item in items {
        if item.is_expanded() {
            into.insert(item.id.clone());
        }
        expanded_ids(&item.children, into);
    }
}

/// Opens every row under `items` whose id `open` holds. A `TreeItem`'s
/// expansion is shared by its clones, so opening a clone opens the row.
pub(crate) fn reopen(items: &[TreeItem], open: &HashSet<SharedString>) {
    for item in items {
        if open.contains(&item.id) {
            let _ = item.clone().expanded(true);
        }
        reopen(&item.children, open);
    }
}

/// A row's id is its referent, so a selected row leads straight back to the
/// DOM without a lookup table.
pub(crate) fn item_id(reference: Ref) -> SharedString {
    SharedString::from(reference.value().to_string())
}

/// The referent a row's id was minted from (see [`item_id`]).
pub(crate) fn item_ref(id: &SharedString) -> Option<Ref> {
    id.parse().ok().map(Ref::new)
}

/// The instance a scripted launch's `--select` target names: the one at that
/// Explorer path when the path resolves, otherwise the first instance simply
/// called that.
///
/// Trying the path first and falling back, rather than branching on whether
/// `target` contains a `.`, keeps an instance whose own name has a dot in it
/// (`Config.v2`) reachable: inside a path the longest matching name wins,
/// and a bare dotted name falls back to matching as a name.
pub(crate) fn resolve(dom: &WeakDom, target: &str) -> Option<Ref> {
    find_by_path(dom, target).or_else(|| find_by_name(dom, target))
}

/// The instance at `path`, each segment naming a child of the one before it
/// and the first naming a root, the spelling [`crate::folder_colors::path_of`]
/// produces (`Workspace.Nested.MyFolder`). `None` unless every segment
/// matches: this is an exact lookup, not [`find_by_name`]'s search.
///
/// A name with a dot in it (`Smoke.spec`) is read by taking the longest run
/// of dotted pieces that names a child at each step, backing off to a shorter
/// run when the rest of the path then fails, so `Workspace.Smoke.spec` finds
/// the child called `Smoke.spec` and needs no quoting.
fn find_by_path(dom: &WeakDom, path: &str) -> Option<Ref> {
    let pieces: Vec<&str> = path.split('.').collect();
    descend(dom, dom.root_refs(), &pieces)
}

fn descend(dom: &WeakDom, siblings: &[Ref], pieces: &[&str]) -> Option<Ref> {
    (1..=pieces.len()).rev().find_map(|take| {
        let name = pieces[..take].join(".");
        siblings.iter().copied().find_map(|reference| {
            let child = dom.get(reference).filter(|child| child.name() == name)?;
            if take == pieces.len() {
                Some(reference)
            } else {
                descend(dom, child.children(), &pieces[take..])
            }
        })
    })
}

/// The first instance called `name`, depth-first in file order. A debugging
/// aid for scripted launches, not a search: names are not unique.
pub(crate) fn find_by_name(dom: &WeakDom, name: &str) -> Option<Ref> {
    fn visit(dom: &WeakDom, references: &[Ref], name: &str) -> Option<Ref> {
        references.iter().find_map(|&reference| {
            let instance = dom.get(reference)?;
            (instance.name() == name)
                .then_some(reference)
                .or_else(|| visit(dom, instance.children(), name))
        })
    }
    visit(dom, dom.root_refs(), name)
}

fn roots(dom: &WeakDom) -> Vec<Node> {
    let mut roots: Vec<Node> = dom
        .root_refs()
        .iter()
        .filter_map(|reference| node(dom, *reference, ""))
        .collect();
    sort_roots(&mut roots);
    roots
}

/// `parent_path` is the already-built `crate::folder_colors::path_of` of
/// `reference`'s parent (empty at a root), so the whole tree's paths cost one
/// walk down rather than one walk up per node.
fn node(dom: &WeakDom, reference: Ref, parent_path: &str) -> Option<Node> {
    let instance = dom.get(reference)?;
    let name = instance.name().to_string();
    let path = if parent_path.is_empty() {
        name.clone()
    } else {
        format!("{parent_path}.{name}")
    };

    let mut children: Vec<Node> = instance
        .children()
        .iter()
        .filter_map(|child| node(dom, *child, &path))
        .collect();
    sort_children(&mut children);
    Some(Node {
        id: reference.value(),
        order: explorer_order(instance.class()),
        class: instance.class().to_string(),
        name,
        children,
        path,
        icon_uri: icon_uri(instance).map(str::to_owned),
    })
}

/// The image `instance` names as its row's icon.
fn icon_uri(instance: &Instance) -> Option<&str> {
    match instance.properties().get(ICON_PROPERTY) {
        Some(Variant::Content(Content::Uri(uri)) | Variant::String(uri)) if !uri.is_empty() => {
            Some(uri)
        }
        _ => None,
    }
}

/// `uri`'s image fitted into a class icon's square, centred on
/// transparency the way Studio letterboxes a non-square one. Blocking: it
/// may download.
pub(crate) fn custom_icon(uri: &str) -> Result<Arc<RenderImage>, String> {
    let decoded = rbx_viewer::decode_image_uri(uri)?;
    let full = image::RgbaImage::from_raw(decoded.width, decoded.height, decoded.pixels)
        .ok_or("the image decoded short of pixels")?;
    let size = class_icons::RENDER_SIZE;
    let tile = icon_tile(&full, size);
    crate::render_image::to_render_image(tile.into_raw(), size, size)
        .ok_or_else(|| "the icon came out short of pixels".to_owned())
}

/// `full` scaled to fit a `size` square, centred on transparency.
fn icon_tile(full: &image::RgbaImage, size: u32) -> image::RgbaImage {
    let (width, height) = full.dimensions();
    let scale = size as f32 / width.max(height).max(1) as f32;
    let fitted = image::imageops::resize(
        full,
        ((width as f32 * scale).round() as u32).clamp(1, size),
        ((height as f32 * scale).round() as u32).clamp(1, size),
        image::imageops::FilterType::Triangle,
    );
    let mut tile = image::RgbaImage::new(size, size);
    image::imageops::overlay(
        &mut tile,
        &fitted,
        i64::from((size - fitted.width()) / 2),
        i64::from((size - fitted.height()) / 2),
    );
    tile
}

/// Where a class sits among its siblings when Studio's metadata names no
/// `ExplorerOrder` for it: after every class that does (measured: a
/// `KeyframeSequence`, a `Path3D` or a `Glue` lists below a
/// `Configuration`, Studio's 220, and no class inherits its parent's).
const UNLISTED_ORDER: i32 = 1000;

fn explorer_order(class: &str) -> i32 {
    order::EXPLORER_ORDER
        .binary_search_by(|(name, _)| name.cmp(&class))
        .map_or(UNLISTED_ORDER, |index| order::EXPLORER_ORDER[index].1)
}

/// Studio's sibling order: by the class's `ExplorerOrder` (Camera and
/// Terrain, then folders and sounds, ... models, parts, wedges), then by
/// name, byte by byte, so `Zed` lists before `_under` before `alpha`.
/// Stable, so same-named siblings keep the file's order. Measured against
/// real Studio's Explorer on one place holding each of these.
fn sort_children(children: &mut [Node]) {
    children
        .sort_by(|left, right| child_order((left.order, &left.name), (right.order, &right.name)));
}

/// How two rows under one parent sort: by their class's `explorer_order`,
/// then by name.
fn child_order(left: (i32, &str), right: (i32, &str)) -> Ordering {
    left.0
        .cmp(&right.0)
        .then_with(|| left.1.as_bytes().cmp(right.1.as_bytes()))
}

/// Services first, in Studio's fixed order (shown by default or ticked to
/// show alike, see `services::explorer_rank`); everything else
/// alphabetically after.
fn sort_roots(roots: &mut [Node]) {
    roots.sort_by(|left, right| root_order((&left.class, &left.name), (&right.class, &right.name)));
}

/// How two roots sort, each a `(class, name)`: the services in Studio's
/// order, then everything else by name.
fn root_order(left: (&str, &str), right: (&str, &str)) -> Ordering {
    match (explorer_rank(left.0), explorer_rank(right.0)) {
        (Some(left), Some(right)) => left.cmp(&right),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        // Case-insensitive, like Studio's own listing: a lowercase name
        // must not sort after every uppercase one.
        (None, None) => left
            .1
            .to_lowercase()
            .cmp(&right.1.to_lowercase())
            .then_with(|| left.1.cmp(right.1)),
    }
}

fn tint_icon(icon: &ClassIcon, color: (u8, u8, u8)) -> ClassIcon {
    match icon {
        ClassIcon::Sprite(image) => class_icons::tint(image, color)
            .map(ClassIcon::Sprite)
            .unwrap_or_else(|| icon.clone()),
        ClassIcon::Lucide(_) => icon.clone(),
    }
}

/// This project's own icon for `class` from `pack` (see `class_icons`) when
/// the kit covers it, the Lucide stand-in otherwise.
///
/// `pub(crate)`: also the insert picker's entry point
/// (`shell::explorer_edit::picker`), so a class listed there and an instance
/// of it in the tree cannot end up drawn from two different lookups.
/// `class_icons::icon_tile` memoizes, so calling this per visible row per
/// frame costs a hash lookup rather than a rasterization.
pub(crate) fn resolve_icon(class: &str, pack: IconPack) -> ClassIcon {
    match class_icons::icon_tile(class, pack) {
        Some(image) => ClassIcon::Sprite(image),
        None => ClassIcon::Lucide(icon(class)),
    }
}

/// A Lucide stand-in per class family, for a class the mirrored
/// `ExplorerImageIndex` metadata does not cover.
fn icon(class: &str) -> IconName {
    match class {
        "Workspace" => IconName::Globe,
        "Lighting" => IconName::Lightbulb,
        "Camera" => IconName::Camera,
        "Terrain" => IconName::Mountain,
        "Model" => IconName::Package,
        "Folder" => IconName::Folder,
        _ if class.ends_with("Script") => IconName::FileCode,
        _ if class.ends_with("Part") || class == "UnionOperation" => IconName::Box,
        _ if class.ends_with("Service") || class.ends_with("Storage") => IconName::Server,
        _ if rank(class).is_some() => IconName::Server,
        _ => IconName::CircleDot,
    }
}

#[cfg(test)]
#[path = "explorer/tests.rs"]
mod tests;

/// The Explorer's search: every row whose name contains `query` (ignoring
/// case), under the rows that lead to it, which are opened so the match is
/// in view. A match keeps all of its own children, so it can be expanded and
/// browsed in place without clearing the search, real Studio's Explorer
/// makes you clear it first (`view-descendants-of-matching-instances-in-
/// explorer-search` on the devforum).
///
/// A match is a clone of its row, which shares the row's expansion state:
/// opening a match here opens it in the unfiltered tree too, so clearing the
/// search leaves it as browsed. The rows leading to a match are new rows,
/// opened here only: sharing their state would open, for good, every row on
/// the way to anything each keystroke matched, and a first letter matches
/// most of a place. Clearing the search still reveals the selected row (see
/// `Shell::push_root_rows`). A blank query filters nothing.
pub(crate) fn search(items: &[TreeItem], query: &str) -> Vec<TreeItem> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return items.to_vec();
    }
    keep_matching(items, &|item| item.label.to_lowercase().contains(&query))
}

/// [`search`] for the rows of `matches` rather than for a name: what a query
/// in the search field's query mode selected (see `crate::query`), laid out
/// the same way.
pub(crate) fn search_refs(items: &[TreeItem], matches: &[Ref]) -> Vec<TreeItem> {
    let ids: HashSet<SharedString> = matches
        .iter()
        .map(|&reference| item_id(reference))
        .collect();
    keep_matching(items, &|item| ids.contains(&item.id))
}

fn keep_matching(items: &[TreeItem], is_match: &dyn Fn(&TreeItem) -> bool) -> Vec<TreeItem> {
    items
        .iter()
        .filter_map(|item| matching(item, is_match))
        .collect()
}

fn matching(item: &TreeItem, is_match: &dyn Fn(&TreeItem) -> bool) -> Option<TreeItem> {
    if is_match(item) {
        return Some(item.clone());
    }
    let children = keep_matching(&item.children, is_match);
    if children.is_empty() {
        return None;
    }
    Some(
        TreeItem::new(item.id.clone(), item.label.clone())
            .expanded(true)
            .children(children),
    )
}
