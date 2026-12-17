//! The place's instance tree, ordered and iconed the way Roblox Studio's own
//! Explorer shows it.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::tree::TreeItem;
use gpui_kit::{RenderImage, SharedString};
use rbx_dom::{Content, Ref, Variant, WeakDom};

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
pub(crate) struct Explorer {
    /// Every root the file has, for the "show all services" toggle.
    all_items: Vec<TreeItem>,
    icons: HashMap<SharedString, ClassIcon>,
    /// Every row's class, kept alongside `icons` so [`Explorer::set_icon_pack`]
    /// can re-resolve icons for the other pack without re-walking `dom`, the
    /// tree's own `TreeItem`s (and their expansion state) never need to
    /// change for that, only which sprite each row's icon points at.
    classes: HashMap<SharedString, String>,
    /// Every row's own `crate::folder_colors::path_of`, kept alongside
    /// `classes` so [`Explorer::set_icon_pack`] can re-tint a tagged
    /// `Folder`'s icon for the other pack without re-walking `dom` either.
    paths: HashMap<SharedString, String>,
    /// Every tagged `Folder` row's colour, by row id, see
    /// [`Explorer::folder_tints`].
    tints: HashMap<SharedString, Rgb>,
    /// Every row whose `ExplorerIconContent` names an image, by row id.
    custom_uris: HashMap<SharedString, String>,
    /// Those rows' images, once loaded (see [`Explorer::with_custom_icons`]),
    /// ahead of `icons`. Studio's `IconTint` doesn't recolour one, so
    /// neither does a folder colour tag.
    custom_icons: HashMap<SharedString, ClassIcon>,
}

impl Explorer {
    /// `folder_colors`/`place` are only consulted for a `Folder` node, to
    /// bake a tagged one's tinted icon (see `class_icons::tint`) into
    /// `icons` right here, computed once per rebuild rather than once per
    /// render, and shared (via `tinted`) across every folder that happens to
    /// carry the same tag colour.
    pub(crate) fn from_dom(
        dom: &WeakDom,
        pack: IconPack,
        folder_colors: &FolderColors,
        place: &Path,
    ) -> Self {
        let mut icons = HashMap::new();
        let mut classes = HashMap::new();
        let mut paths = HashMap::new();
        let mut custom_uris = HashMap::new();
        // Every instance of a class shares one icon; resolving it once per
        // class rather than once per instance keeps a place with thousands of
        // parts from repeating the same lookup thousands of times.
        let mut per_class = HashMap::new();
        let mut tinted = HashMap::new();
        let roots = roots(dom);
        let all_items = items(
            &roots,
            &mut per_class,
            &mut icons,
            &mut classes,
            &mut paths,
            &mut custom_uris,
            pack,
            folder_colors,
            place,
            &mut tinted,
        );
        Explorer {
            all_items,
            icons,
            tints: tints_of(&classes, &paths, folder_colors, place),
            classes,
            paths,
            custom_uris,
            custom_icons: HashMap::new(),
        }
    }

    /// Re-resolves every row's icon for `pack`, keeping the same `TreeItem`s
    /// (so expansion/selection state, which lives on them, survives) and the
    /// same `classes`/`paths` maps this was built from. Re-applies a tagged
    /// `Folder`'s tint on top of the freshly resolved pack icon, `tint`
    /// overwrites every non-transparent pixel with the tag colour regardless
    /// of which pack it started from, but the untinted base icon still has
    /// to come from the pack just switched to.
    pub(crate) fn set_icon_pack(
        &self,
        pack: IconPack,
        folder_colors: &FolderColors,
        place: &Path,
    ) -> Explorer {
        let mut per_class = HashMap::new();
        let mut tinted = HashMap::new();
        let icons = self
            .classes
            .iter()
            .map(|(id, class)| {
                let icon = per_class
                    .entry(class.clone())
                    .or_insert_with(|| resolve_icon(class, pack))
                    .clone();
                let icon = if class == FOLDER_CLASS {
                    self.paths
                        .get(id)
                        .and_then(|path| folder_colors.get(place, path))
                        .map(|color| {
                            tinted
                                .entry(color)
                                .or_insert_with(|| tint_icon(&icon, color))
                                .clone()
                        })
                        .unwrap_or(icon)
                } else {
                    icon
                };
                (id.clone(), icon)
            })
            .collect();

        Explorer {
            all_items: self.all_items.clone(),
            icons,
            tints: tints_of(&self.classes, &self.paths, folder_colors, place),
            classes: self.classes.clone(),
            paths: self.paths.clone(),
            custom_uris: self.custom_uris.clone(),
            custom_icons: self.custom_icons.clone(),
        }
    }

    /// Every image an `ExplorerIconContent` in this tree names, once each.
    pub(crate) fn custom_icon_uris(&self) -> HashSet<&str> {
        self.custom_uris.values().map(String::as_str).collect()
    }

    /// This tree with every custom icon `loaded` has an image for, the same
    /// rows and expansion state.
    pub(crate) fn with_custom_icons(&self, loaded: &HashMap<String, Arc<RenderImage>>) -> Self {
        Explorer {
            all_items: self.all_items.clone(),
            icons: self.icons.clone(),
            tints: self.tints.clone(),
            classes: self.classes.clone(),
            paths: self.paths.clone(),
            custom_icons: self
                .custom_uris
                .iter()
                .filter_map(|(id, uri)| {
                    Some((id.clone(), ClassIcon::Sprite(loaded.get(uri)?.clone())))
                })
                .collect(),
            custom_uris: self.custom_uris.clone(),
        }
    }

    /// Every tagged `Folder` row's colour, by row id, what the tree paints a
    /// tagged row's hover and selected state with. Worked out when the rows
    /// were, from the same classes and paths their tinted icons came from,
    /// so the two always agree, and never per render: walking the DOM for it
    /// on every frame cost a big place a fifth of the UI thread.
    pub(crate) fn folder_tints(&self) -> &HashMap<SharedString, Rgb> {
        &self.tints
    }

    /// The root items to show: all of them, or the ones the default view
    /// lists (see [`is_listed`]), never one Studio keeps out of every view
    /// (see [`is_ever_listed`]). Cloning a `TreeItem` shares its expansion
    /// state, so the tree widget and this list stay in agreement.
    pub(crate) fn items(&self, show_all: bool, overrides: &ServiceOverrides) -> Vec<TreeItem> {
        self.all_items
            .iter()
            .filter(|item| {
                self.classes.get(&item.id).is_none_or(|class| {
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
        fn collect(
            items: &[TreeItem],
            classes: &HashMap<SharedString, String>,
            into: &mut Vec<TreeItem>,
        ) {
            for item in items {
                match classes.get(&item.id) {
                    Some(class) if UI_ROOT_CLASSES.contains(&class.as_str()) => {
                        into.push(item.clone());
                    }
                    _ => collect(&item.children, classes, into),
                }
            }
        }
        let mut roots = Vec::new();
        collect(&self.all_items, &self.classes, &mut roots);
        roots
    }

    pub(crate) fn icon(&self, id: &SharedString) -> ClassIcon {
        self.custom_icons
            .get(id)
            .or_else(|| self.icons.get(id))
            .cloned()
            .unwrap_or(ClassIcon::Lucide(IconName::CircleDot))
    }

    /// The tree row standing for `reference`, whatever depth it sits at.
    /// Searched among every root, not just the visible set, so a selection can
    /// be revealed even under a service the default filter hides.
    pub(crate) fn item(&self, reference: Ref) -> Option<TreeItem> {
        let id = item_id(reference);
        fn find(items: &[TreeItem], id: &SharedString) -> Option<TreeItem> {
            items.iter().find_map(|item| {
                (item.id == *id)
                    .then(|| item.clone())
                    .or_else(|| find(&item.children, id))
            })
        }
        find(&self.all_items, &id)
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
    let icon_uri = match instance.properties().get("ExplorerIconContent") {
        Some(Variant::Content(Content::Uri(uri)) | Variant::String(uri)) if !uri.is_empty() => {
            Some(uri.clone())
        }
        _ => None,
    };
    Some(Node {
        id: reference.value(),
        order: explorer_order(instance.class()),
        class: instance.class().to_string(),
        name,
        children,
        path,
        icon_uri,
    })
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
    children.sort_by(|left, right| {
        left.order
            .cmp(&right.order)
            .then_with(|| left.name.as_bytes().cmp(right.name.as_bytes()))
    });
}

/// Services first, in Studio's fixed order (shown by default or ticked to
/// show alike, see `services::explorer_rank`); everything else
/// alphabetically after.
fn sort_roots(roots: &mut [Node]) {
    roots.sort_by(
        |left, right| match (explorer_rank(&left.class), explorer_rank(&right.class)) {
            (Some(left), Some(right)) => left.cmp(&right),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            // Case-insensitive, like Studio's own listing: a lowercase name
            // must not sort after every uppercase one.
            (None, None) => left
                .name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.name.cmp(&right.name)),
        },
    );
}

/// Every `Folder` row in `classes` whose path `folder_colors` has a colour for.
fn tints_of(
    classes: &HashMap<SharedString, String>,
    paths: &HashMap<SharedString, String>,
    folder_colors: &FolderColors,
    place: &Path,
) -> HashMap<SharedString, Rgb> {
    classes
        .iter()
        .filter(|(_, class)| *class == FOLDER_CLASS)
        .filter_map(|(id, _)| {
            let color = folder_colors.get(place, paths.get(id)?)?;
            Some((id.clone(), color))
        })
        .collect()
}

/// `tinted` caches one recolored icon per tag colour actually in use this
/// rebuild, so two folders sharing a tag share one rasterized bitmap instead
/// of each paying `class_icons::tint`'s own byte-buffer pass.
#[allow(clippy::too_many_arguments)]
fn items(
    nodes: &[Node],
    per_class: &mut HashMap<String, ClassIcon>,
    icons: &mut HashMap<SharedString, ClassIcon>,
    classes: &mut HashMap<SharedString, String>,
    paths: &mut HashMap<SharedString, String>,
    custom_uris: &mut HashMap<SharedString, String>,
    pack: IconPack,
    folder_colors: &FolderColors,
    place: &Path,
    tinted: &mut HashMap<(u8, u8, u8), ClassIcon>,
) -> Vec<TreeItem> {
    nodes
        .iter()
        .map(|node| {
            let id = item_id(Ref::new(node.id));
            let class_icon = per_class
                .entry(node.class.clone())
                .or_insert_with(|| resolve_icon(&node.class, pack))
                .clone();
            let class_icon = if node.class == FOLDER_CLASS {
                folder_colors
                    .get(place, &node.path)
                    .map(|color| {
                        tinted
                            .entry(color)
                            .or_insert_with(|| tint_icon(&class_icon, color))
                            .clone()
                    })
                    .unwrap_or(class_icon)
            } else {
                class_icon
            };
            icons.insert(id.clone(), class_icon);
            classes.insert(id.clone(), node.class.clone());
            paths.insert(id.clone(), node.path.clone());
            if let Some(uri) = &node.icon_uri {
                custom_uris.insert(id.clone(), uri.clone());
            }

            TreeItem::new(id, node.name.clone()).children(items(
                &node.children,
                per_class,
                icons,
                classes,
                paths,
                custom_uris,
                pack,
                folder_colors,
                place,
                tinted,
            ))
        })
        .collect()
}

/// A tagged `Folder`'s own icon, recolored to its tag, see
/// `class_icons::tint`. Falls back to `icon` itself (untinted) for the
/// Lucide stand-in, which is not something this project rasterizes and so
/// has no bitmap to recolor; unreached in practice today, since the icon kit
/// always covers `Folder` (`class_icons::CLASS_ICON_SLUGS`), but a class
/// whose only icon is a glyph should degrade to that glyph rather than panic
/// if the kit ever stops covering it.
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
