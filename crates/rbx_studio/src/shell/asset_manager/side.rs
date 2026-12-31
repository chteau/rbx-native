//! The tree on the left: this place's folders, what needs a look, the
//! inventory with each group's uploads, and the experience's places.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::collect::Kind;
use super::filter::Folder;
use super::{Load, Shell};
use crate::tokens;

/// One folder, as the tree and the narrow dock's menu both show it.
pub(super) struct FolderRow {
    pub(super) folder: Folder,
    pub(super) label: SharedString,
    pub(super) icon: IconName,
    pub(super) count: Option<usize>,
}

/// What the splitter carries while it is dragged; nothing follows the
/// pointer.
pub(super) struct SideDrag;

impl Render for SideDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

fn folder_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Image => t!("assetmanager-folder-images"),
        Kind::Mesh => t!("assetmanager-folder-meshes"),
        Kind::Sound => t!("assetmanager-folder-sounds"),
        Kind::Animation => t!("assetmanager-folder-animations"),
        Kind::Video => t!("assetmanager-folder-videos"),
        Kind::Font => t!("assetmanager-folder-fonts"),
        Kind::Model => t!("assetmanager-folder-models"),
        Kind::Material => t!("assetmanager-folder-materials"),
        Kind::Other => t!("assetmanager-kind-other"),
    }
}

impl Shell {
    /// Every folder, in groups. The kinds this place has none of are left
    /// out, unless one is open.
    pub(super) fn asset_folders(&mut self) -> Vec<Vec<FolderRow>> {
        let counts = self.asset_counts();
        let manager = &self.asset_manager;
        let count = |folder: Folder| counts.get(&folder).copied().unwrap_or(0);
        let row = |folder: Folder, label: &'static str, icon: IconName| FolderRow {
            folder,
            label: label.into(),
            icon,
            count: Some(count(folder)),
        };
        let mut place = vec![row(
            Folder::All,
            t!("assetmanager-source-place"),
            IconName::Images,
        )];
        place.extend(
            Kind::FOLDERS
                .into_iter()
                .map(|kind| row(Folder::Kind(kind), folder_label(kind), kind.icon())),
        );
        place.push(row(
            Folder::Scripts,
            t!("assetmanager-folder-scripts"),
            IconName::FileCode,
        ));
        place.push(row(
            Folder::Local,
            t!("assetmanager-folder-local"),
            IconName::HardDrive,
        ));
        // The local one stays, or nobody finds out about it.
        let always = [Folder::All, Folder::Local, manager.folder];
        place.retain(|row| row.count != Some(0) || always.contains(&row.folder));
        let look = vec![
            row(
                Folder::NotYours,
                t!("assetmanager-folder-not-yours"),
                IconName::UserX,
            ),
            row(
                Folder::Idle,
                t!("assetmanager-folder-idle"),
                IconName::Unlink,
            ),
            row(
                Folder::Missing,
                t!("assetmanager-folder-missing"),
                IconName::TriangleAlert,
            ),
            row(
                Folder::Large,
                t!("assetmanager-folder-large"),
                IconName::Weight,
            ),
        ];
        // How many there are is known once a shelf was read.
        let shelf = |folder: Folder, label: SharedString, icon: IconName| FolderRow {
            folder,
            label,
            icon,
            count: manager
                .shelves
                .get(&folder)
                .filter(|shelf| shelf.load == Load::Ready || !shelf.assets.is_empty())
                .map(|shelf| shelf.assets.len()),
        };
        let mut elsewhere = vec![shelf(
            Folder::Inventory,
            t!("assetmanager-source-inventory").into(),
            IconName::User,
        )];
        elsewhere.extend(manager.makers.groups.iter().map(|group| {
            shelf(
                Folder::Group(group.id),
                group.name.clone().into(),
                IconName::Users,
            )
        }));
        elsewhere.push(FolderRow {
            folder: Folder::Places,
            label: t!("assetmanager-source-places").into(),
            icon: IconName::Map,
            count: manager.places.as_ref().map(|listing| listing.rows.len()),
        });
        vec![place, look, elsewhere]
    }

    /// The tree itself, as wide as it was left.
    pub(super) fn asset_side(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let width = self.asset_manager.prefs.side();
        let groups = self.asset_folders();
        let mut groups_out = Vec::new();
        for (index, group) in groups.into_iter().enumerate() {
            let rows: Vec<AnyElement> = group
                .into_iter()
                .map(|row| self.asset_folder_row(row, cx))
                .collect();
            groups_out.push(
                v_flex()
                    .gap(px(1.))
                    .when(index > 0, |this| {
                        this.pt(px(8.))
                            .mt(px(8.))
                            .border_t_1()
                            .border_color(tokens::border())
                    })
                    .children(rows),
            );
        }
        v_flex()
            .id("assets-side")
            .w(px(width))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .pr(px(6.))
            .children(groups_out)
            .into_any_element()
    }

    fn asset_folder_row(&self, row: FolderRow, cx: &mut Context<Self>) -> AnyElement {
        let folder = row.folder;
        let open = folder == self.asset_manager.folder;
        // Missing and the like are quiet until they hold something.
        let alarming = folder == Folder::Missing && row.count.is_some_and(|count| count > 0);
        h_flex()
            .id(SharedString::from(format!("assets-folder-{folder:?}")))
            .flex_none()
            .h(tokens::scaled(26.))
            .px(px(8.))
            .gap(px(8.))
            .items_center()
            .rounded(tokens::radius())
            .text_size(tokens::text_sm())
            .line_height(tokens::line_sm())
            .tab_index(self.tab_order.next())
            .focus_visible(|this| this.shadow(tokens::focus_ring_inset()))
            .cursor_pointer()
            .on_click(cx.listener(move |shell, _, _, cx| shell.set_asset_folder(folder, cx)))
            .map(|this| match open {
                true => this
                    .bg(tokens::accent_soft())
                    .text_color(tokens::check_on())
                    .font_weight(tokens::WEIGHT_SEMIBOLD),
                false => this.text_color(tokens::text2()).hover(|this| {
                    tokens::hover_fx(this)
                        .bg(tokens::hover_subtle())
                        .text_color(tokens::text())
                }),
            })
            .child(
                Icon::new(row.icon)
                    .size(px(14.))
                    .flex_none()
                    .when(alarming && !open, |this| this.text_color(tokens::warning())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(row.label),
            )
            .children(row.count.map(|count| {
                div()
                    .flex_none()
                    .font_family(tokens::font_mono())
                    .font_weight(FontWeight::NORMAL)
                    .text_size(tokens::text_xs())
                    .when(!open, |this| this.text_color(tokens::text3()))
                    .child(count.to_string())
            }))
            .into_any_element()
    }

    /// The line between the tree and the tiles, dragged to resize the tree.
    pub(super) fn asset_splitter(&self) -> AnyElement {
        div()
            .id("assets-splitter")
            .group("assets-splitter")
            .flex_none()
            .w(px(9.))
            .h_full()
            .flex()
            .justify_center()
            .cursor_col_resize()
            .on_drag(SideDrag, |_, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| SideDrag)
            })
            .child(
                div()
                    .w(px(1.))
                    .h_full()
                    .bg(tokens::border())
                    .group_hover("assets-splitter", |this| this.bg(tokens::accent_line())),
            )
            .into_any_element()
    }

    /// The splitter was dragged to `x`, from the left edge of the dock's
    /// middle row.
    pub(super) fn drag_asset_side(&mut self, x: Pixels, cx: &mut Context<Self>) {
        self.asset_manager.prefs.set_side(f32::from(x));
        cx.notify();
    }
}
