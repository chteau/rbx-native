//! Replace everywhere: one asset's place taken by another across the whole
//! place, as one undo step. Only properties and attributes are rewritten.
//! Scripts that write the id are listed, so nothing in them changes behind
//! anybody's back.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use rbx_assets::{refs, AssetRef};
use rbx_dom::{Ref, WeakDom};

use super::collect::{everything, typed_asset};
use super::Shell;
use crate::launcher::ui::{self, Weight};
use crate::tokens;

/// How many scripts the dialog names before it only counts them.
const NAMED: usize = 6;

#[derive(Default)]
pub(super) struct Replacing {
    /// The asset the next draw opens the dialog for: opening needs the
    /// window, which a menu row doesn't have.
    asked: Option<AssetRef>,
    open: Option<Dialog>,
}

struct Dialog {
    from: AssetRef,
    /// How many instances use it, as counted when the dialog opened.
    instances: usize,
    texts: Vec<Ref>,
    field: Entity<InputState>,
    _typed: Subscription,
    /// Whether what is typed was refused, until it changes.
    refused: bool,
}

/// How many instances of `dom` have a property or an attribute set to `from`.
fn count(dom: &WeakDom, from: &AssetRef) -> usize {
    everything(dom)
        .into_iter()
        .filter(|&at| {
            dom.get(at)
                .is_some_and(|instance| !refs::replaced(instance, from, from).is_empty())
        })
        .count()
}

/// Puts `to` wherever a property or an attribute is set to `from`; how many
/// instances that changed.
pub(super) fn replace(dom: &mut WeakDom, from: &AssetRef, to: &AssetRef) -> usize {
    let mut changed = 0;
    for at in everything(dom) {
        let Some(instance) = dom.get(at) else {
            continue;
        };
        let writes = refs::replaced(instance, from, to);
        changed += usize::from(!writes.is_empty());
        for (property, value) in writes {
            // It was just read off this instance, so it is there.
            let _ = dom.set_property(at, &property, value);
        }
    }
    changed
}

impl Shell {
    pub(super) fn ask_replace_asset(&mut self, from: AssetRef, cx: &mut Context<Self>) {
        self.asset_manager.replace.asked = Some(from);
        cx.notify();
    }

    /// Opens the dialog that was asked for.
    pub(super) fn open_replace_asset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self.asset_manager.replace.asked.take() else {
            return;
        };
        let texts = self
            .asset_manager
            .in_place(&from)
            .map(|asset| asset.texts.clone())
            .unwrap_or_default();
        let field =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("assetmanager-replace-hint")));
        let typed = cx.subscribe(&field, |shell, _, event: &InputEvent, cx| match event {
            InputEvent::PressEnter { .. } => shell.confirm_replace_asset(cx),
            InputEvent::Change => {
                if let Some(dialog) = &mut shell.asset_manager.replace.open {
                    dialog.refused = false;
                }
                cx.notify();
            }
            _ => {}
        });
        field.update(cx, |field, cx| field.focus(window, cx));
        self.asset_manager.replace.open = Some(Dialog {
            instances: count(&self.dom, &from),
            from,
            texts,
            field,
            _typed: typed,
            refused: false,
        });
        cx.notify();
    }

    /// Escape and Cancel; whether it was open.
    pub(in crate::shell) fn close_replace_asset(&mut self) -> bool {
        self.asset_manager.replace.open.take().is_some()
    }

    fn confirm_replace_asset(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.asset_manager.replace.open else {
            return;
        };
        let from = dialog.from.clone();
        let to = typed_asset(&dialog.field.read(cx).value()).filter(|to| *to != from);
        let Some(to) = to else {
            dialog.refused = true;
            cx.notify();
            return;
        };
        self.close_replace_asset();
        let mut changed = 0;
        self.commit_dom_edit(false, cx, |dom, _| {
            changed = replace(dom, &from, &to);
            Vec::new()
        });
        self.asset_manager.selection.only(to.clone());
        self.say_asset(
            tn!(
                changed,
                "assetmanager-replaced",
                from = from.uri(),
                to = to.uri()
            ),
            cx,
        );
    }

    pub(in crate::shell) fn replace_asset_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.asset_manager.replace.open.as_ref()?;
        let border = match dialog.refused {
            true => ui::red_line(),
            false => tokens::border(),
        };
        let field = ui::field_frame(Some(400.), ui::panel2(), border, "replace").child(
            div().flex_1().min_w_0().h_full().child(
                Input::new(&dialog.field)
                    .appearance(false)
                    .h_full()
                    .px(px(0.))
                    .text_size(px(12.))
                    .text_color(tokens::text()),
            ),
        );
        let refused = dialog.refused.then(|| {
            ui::text(11., 16.)
                .text_color(ui::red())
                .child(t!("assetmanager-replace-refused"))
        });
        let body = v_flex()
            .mt(px(14.))
            .ml(px(78.))
            .mr(px(20.))
            .gap(px(6.))
            .child(field)
            .children(refused)
            .children(self.replace_scripts(dialog, cx))
            .into_any_element();
        let name = match self.asset_manager.asset(&dialog.from) {
            Some(asset) => self.asset_manager.facts.name(asset),
            None => dialog.from.uri(),
        };
        let cancel = ui::button(
            "replace-asset-cancel",
            t!("assetmanager-cancel"),
            Weight::Ghost,
            false,
        )
        .on_click(cx.listener(|shell, _, _, cx| {
            shell.close_replace_asset();
            cx.notify();
        }));
        let confirm = match dialog.instances {
            0 => ui::disabled_button("replace-asset-confirm", t!("assetmanager-replace-confirm"))
                .into_any_element(),
            _ => ui::button(
                "replace-asset-confirm",
                t!("assetmanager-replace-confirm"),
                Weight::Primary,
                false,
            )
            .on_click(cx.listener(|shell, _, _, cx| shell.confirm_replace_asset(cx)))
            .into_any_element(),
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .child(ui::dialog(
                    520.,
                    ui::dialog_glyph("replace", ui::accent(), tokens::accent_soft()),
                    t!("assetmanager-replace-title", name = name),
                    tn!(dialog.instances, "assetmanager-replace-count"),
                    Some(body),
                    vec![cancel.into_any_element(), confirm],
                ))
                .into_any_element(),
        )
    }

    /// The scripts that write the id, which stay as they are.
    fn replace_scripts(&self, dialog: &Dialog, cx: &mut Context<Self>) -> Option<AnyElement> {
        let texts: Vec<Ref> = dialog
            .texts
            .iter()
            .copied()
            .filter(|&at| self.dom.get(at).is_some())
            .collect();
        if texts.is_empty() {
            return None;
        }
        let rows = texts.iter().take(NAMED).enumerate().map(|(index, &at)| {
            let name = self.dom.get(at).map(|script| script.name().to_owned());
            h_flex()
                .id(("replace-asset-script", index))
                .gap(px(6.))
                .px(px(6.))
                .h(px(22.))
                .items_center()
                .rounded(tokens::radius_tiny())
                .cursor_pointer()
                .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                .on_click(cx.listener(move |shell, _, window, cx| {
                    shell.close_replace_asset();
                    shell.open_script(at, window, cx);
                    cx.notify();
                }))
                .child(ui::icon("file-code", 12.).text_color(tokens::text3()))
                .child(ui::text(12., 16.).child(name.unwrap_or_default()))
        });
        let more = texts.len().saturating_sub(NAMED);
        Some(
            v_flex()
                .mt(px(6.))
                .gap(px(2.))
                .child(
                    ui::text(12., 18.)
                        .text_color(tokens::text2())
                        .child(tn!(texts.len(), "assetmanager-replace-scripts")),
                )
                .children(rows)
                .children((more > 0).then(|| {
                    ui::text(11., 16.)
                        .px(px(6.))
                        .text_color(tokens::text3())
                        .child(tn!(more, "assetmanager-more"))
                }))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use rbx_dom::{Content, Variant};

    use super::*;

    fn uri(id: u64) -> Variant {
        Variant::Content(Content::Uri(format!("rbxassetid://{id}")))
    }

    #[::core::prelude::v1::test]
    fn every_use_is_replaced_scripts_aside() {
        let mut dom = WeakDom::new();
        let folder = dom.new_instance("Folder", "Map", None);
        let decal = dom.new_instance("Decal", "Logo", Some(folder));
        dom.set_property(decal, "Texture", uri(5)).unwrap();
        let mesh = dom.new_instance("MeshPart", "Rock", Some(decal));
        dom.set_property(mesh, "TextureID", uri(5)).unwrap();
        dom.set_property(mesh, "MeshId", uri(6)).unwrap();
        let script = dom.new_instance("Script", "Main", None);
        let source = Variant::String("id = \"rbxassetid://5\"".into());
        dom.set_property(script, "Source", source.clone()).unwrap();

        let (from, to) = (AssetRef::Id(5), AssetRef::Id(9));
        assert_eq!(count(&dom, &from), 2);
        // Counting changes nothing.
        assert_eq!(count(&dom, &from), 2);
        assert_eq!(replace(&mut dom, &from, &to), 2);
        assert_eq!(count(&dom, &from), 0);
        assert_eq!(count(&dom, &to), 2);
        let read = |at: Ref, name: &str| dom.get(at).unwrap().properties().get(name).cloned();
        assert_eq!(read(decal, "Texture"), Some(uri(9)));
        assert_eq!(read(mesh, "MeshId"), Some(uri(6)));
        assert_eq!(read(script, "Source"), Some(source));
    }
}
