//! Dragging assets out of the browser: onto the 3D view, a row of the
//! Explorer, or a property that takes that kind.

use std::rc::Rc;

use gpui_kit::*;
use rbx_assets::AssetRef;

use super::collect::Kind;
use super::Shell;
use crate::properties::{EditKind, PropertyRow};
use crate::shell::reparent::DragPreview;
use crate::tokens;

/// What a tile or a row of the list carries: itself, or the whole selection
/// when it is part of it.
#[derive(Clone)]
pub(in crate::shell) struct DraggedAssets {
    pub(in crate::shell) assets: Rc<[(AssetRef, Kind)]>,
    pub(super) label: SharedString,
}

impl DraggedAssets {
    /// The one asset it carries, if a property for `kind` can hold it.
    fn only(&self, kind: Kind) -> Option<&AssetRef> {
        let [(key, dragged)] = &*self.assets else {
            return None;
        };
        let fits = *dragged == kind || (dragged.is_picture() && kind.is_picture());
        fits.then_some(key)
    }

    pub(super) fn preview(&self, cx: &mut App) -> Entity<DragPreview> {
        let label = self.label.clone();
        cx.new(|_| DragPreview::new(label))
    }
}

impl Shell {
    /// The 3D view, taking assets where the pointer lets them go.
    pub(in crate::shell) fn takes_assets(&self, view: Div, cx: &mut Context<Self>) -> Div {
        view.on_drop(cx.listener(|shell, dragged: &DraggedAssets, window, cx| {
            let ray = shell
                .viewport
                .read(cx)
                .cursor_ray(window.mouse_position(), window.scale_factor());
            shell.insert_assets(dragged.assets.to_vec(), None, ray, cx);
        }))
    }

    /// A Properties row that names an asset, taking one of its kind.
    pub(in crate::shell) fn property_takes_asset(
        &self,
        row: &PropertyRow,
        element: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = matches!(row.edit, Some(EditKind::Text(_) | EditKind::Content { .. }));
        let class = self
            .selected()
            .and_then(|selected| self.dom.get(selected))
            .map_or("", |instance| instance.class());
        let kind = Kind::of_property(class, &row.name).filter(|_| text);
        let Some(kind) = kind else {
            return element;
        };
        let name = row.name.clone();
        div()
            .w_full()
            .rounded(tokens::radius_tiny())
            .can_drop(move |payload, _, _| {
                payload
                    .downcast_ref::<DraggedAssets>()
                    .is_some_and(|dragged| dragged.only(kind).is_some())
            })
            .drag_over::<DraggedAssets>(|style, _, _, _| style.bg(tokens::accent_soft()))
            .on_drop(cx.listener(move |shell, dragged: &DraggedAssets, _, cx| {
                if let Some(key) = dragged.only(kind) {
                    shell.commit_row(&name, &key.uri(), cx);
                }
            }))
            .child(element)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dragged(assets: &[(u64, Kind)]) -> DraggedAssets {
        DraggedAssets {
            assets: assets
                .iter()
                .map(|&(id, kind)| (AssetRef::Id(id), kind))
                .collect(),
            label: "x".into(),
        }
    }

    #[::core::prelude::v1::test]
    fn a_property_takes_one_asset_of_its_kind() {
        let sound = dragged(&[(5, Kind::Sound)]);
        assert_eq!(sound.only(Kind::Sound), Some(&AssetRef::Id(5)));
        assert_eq!(sound.only(Kind::Image), None);
        // A material's map is a picture like any other.
        let map = dragged(&[(5, Kind::Material)]);
        assert!(map.only(Kind::Image).is_some());
        let two = dragged(&[(5, Kind::Sound), (6, Kind::Sound)]);
        assert_eq!(two.only(Kind::Sound), None);
    }
}
