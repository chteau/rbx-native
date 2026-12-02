//! Model › Texture. Studio's tile is the AI Texture Generator (a prompt,
//! Generate, a texture baked onto the selected mesh), a Roblox service with
//! no public API, so it can't be called from here. This tile does the part
//! that needs no generator: it puts a texture on the selected meshes, from
//! an image the place already uses or an asset id on the clipboard, or
//! takes it off, as one undo step. Like Studio's, it is greyed until a mesh
//! is selected.

use gpui_kit::assets::IconName;
use gpui_kit::*;
use rbx_dom::{Content, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::asset_manager::{asset_id, place_assets};
use super::chrome::Trigger;
use super::menu::{self, MenuId};
use super::ribbon::model_tiles::target_parts;
use super::{ribbon, tooltip, Shell};

/// The selected meshes: every `MeshPart` the selection reaches.
pub(super) fn target_meshes(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    selection: &[Ref],
) -> Vec<Ref> {
    target_parts(dom, database, selection)
        .into_iter()
        .filter(|&part| {
            dom.get(part)
                .is_some_and(|i| database.is_subclass_of(i.class(), "MeshPart"))
        })
        .collect()
}

/// `meshes`' texture set to asset `id`, or cleared for `None`. A mesh that
/// holds its texture as `TextureContent` (places Studio saves now) gets it
/// there too, so the two never disagree.
pub(super) fn apply_texture(dom: &mut WeakDom, meshes: &[Ref], id: Option<u64>) {
    let uri = id.map_or_else(String::new, |id| format!("rbxassetid://{id}"));
    for &mesh in meshes {
        let has_content = dom
            .get(mesh)
            .is_some_and(|i| i.properties().contains_key("TextureContent"));
        let _ = dom.set_property(
            mesh,
            "TextureID",
            Variant::Content(Content::Uri(uri.clone())),
        );
        if has_content {
            let _ = dom.set_property(
                mesh,
                "TextureContent",
                Variant::Content(Content::Uri(uri.clone())),
            );
        }
    }
}

impl Shell {
    pub(super) fn texture_tile(&self, cx: &mut Context<Self>) -> AnyElement {
        let meshes = target_meshes(&self.dom, &self.database, self.selected_all());
        if meshes.is_empty() {
            return ribbon::unavailable_tile(
                "ribbon-texture",
                IconName::Image,
                "Texture",
                "select a MeshPart to texture it",
            )
            .into_any_element();
        }
        let trigger = ribbon::tile(
            &self.ribbon_nav,
            "ribbon-texture",
            IconName::Image,
            "Texture",
            cx,
        )
        .tooltip(|window, cx| {
            tooltip::text(
                "Texture \u{2014} apply a texture to the selected meshes",
                window,
                cx,
            )
        });
        let mut rows = vec![
            menu::item("Generate with AI")
                .icon(IconName::Sparkles)
                .hint("Roblox's AI texture generator has no public API, so it only runs in Studio")
                .disabled(),
            menu::separator(),
            menu::item("Paste asset ID")
                .icon(IconName::ClipboardPaste)
                .hint("Uses the image whose rbxassetid or number is on the clipboard")
                .on_click(|shell, cx| {
                    let text = cx.read_from_clipboard().and_then(|item| item.text());
                    let id = text.as_deref().and_then(|text| {
                        asset_id(text)
                            .or_else(|| text.trim().parse().ok().filter(|&id: &u64| id != 0))
                    });
                    match id {
                        Some(id) => shell.texture_selected(Some(id), cx),
                        None => shell.toast_texture_clipboard(cx),
                    }
                }),
            menu::item("Remove texture")
                .icon(IconName::Eraser)
                .on_click(|shell, cx| shell.texture_selected(None, cx)),
        ];
        let images: Vec<_> = place_assets(&self.dom)
            .into_iter()
            .filter(|row| row.kind == "Image")
            .take(12)
            .collect();
        if !images.is_empty() {
            rows.push(menu::separator());
            rows.extend(images.into_iter().map(|row| {
                let id = row.id;
                menu::item(format!("{} ({id})", row.name))
                    .icon(IconName::Image)
                    .hint("An image this place already uses")
                    .on_click(move |shell, cx| shell.texture_selected(Some(id), cx))
            }));
        }
        menu::dropdown_in_group(self, MenuId::RibbonTexture, Trigger::new(trigger), rows, cx)
            .into_any_element()
    }

    fn texture_selected(&mut self, id: Option<u64>, cx: &mut Context<Self>) {
        let meshes = target_meshes(&self.dom, &self.database, self.selected_all());
        if meshes.is_empty() {
            return;
        }
        self.commit_dom_edit(false, cx, |dom, _| {
            apply_texture(dom, &meshes, id);
            Vec::new()
        });
    }

    fn toast_texture_clipboard(&mut self, cx: &mut Context<Self>) {
        crate::activity::info(format_args!("texture: the clipboard holds no asset id"));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use rbx_dom::{Content, Variant, WeakDom};
    use rbx_reflection::ReflectionDatabase;

    use super::{apply_texture, target_meshes};

    #[test]
    fn only_meshes_are_textured_and_both_properties_agree() {
        let database = ReflectionDatabase::embedded();
        let mut dom = WeakDom::new();
        let ws = dom.new_instance("Workspace", "Workspace", None);
        let model = dom.new_instance("Model", "Thing", Some(ws));
        let mesh = dom.new_instance("MeshPart", "Rock", Some(model));
        let part = dom.new_instance("Part", "Block", Some(model));
        let newer = dom.new_instance("MeshPart", "Tree", Some(ws));
        let _ = dom.set_property(
            newer,
            "TextureContent",
            Variant::Content(Content::Uri(String::new())),
        );
        let meshes = target_meshes(&dom, &database, &[model, newer]);
        assert_eq!(meshes, vec![mesh, newer]);
        dom.take_changes();
        apply_texture(&mut dom, &meshes, Some(42));
        let uri = Variant::Content(Content::Uri("rbxassetid://42".into()));
        assert_eq!(
            dom.get(mesh).unwrap().properties().get("TextureID"),
            Some(&uri)
        );
        assert_eq!(
            dom.get(newer).unwrap().properties().get("TextureContent"),
            Some(&uri)
        );
        assert!(!dom
            .get(mesh)
            .unwrap()
            .properties()
            .contains_key("TextureContent"));
        assert!(!dom
            .get(part)
            .unwrap()
            .properties()
            .contains_key("TextureID"));
        assert!(!dom.take_changes().is_empty());
        apply_texture(&mut dom, &meshes, None);
        let empty = Variant::Content(Content::Uri(String::new()));
        assert_eq!(
            dom.get(mesh).unwrap().properties().get("TextureID"),
            Some(&empty)
        );
    }
}
