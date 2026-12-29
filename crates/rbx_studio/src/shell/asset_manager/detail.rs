//! What is known about the selected asset, and what can be done with it: a
//! pane beside the assets, or a strip under them in a narrow dock.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_assets::{beside, AssetRef};
use rbx_dom::Ref;

use super::collect::{id_of, Asset, Kind};
use super::facts::{bytes_label, Account, Rights};
use super::tiles::line;
use super::wave::BARS;
use super::Shell;
use crate::launcher::ui::{self, Weight};
use crate::shell::image_size::size_label;
use crate::shell::{chrome, rows, tooltip};
use crate::tokens;

const PANE: f32 = 248.;
/// How many users are listed one by one; the button selects them all.
const LISTED: usize = 40;

/// `3.4` seconds as `0:03`.
fn clock(seconds: f32) -> String {
    let seconds = seconds.max(0.) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(tokens::text_xs())
        .line_height(tokens::line_xs())
        .font_weight(tokens::WEIGHT_SEMIBOLD)
        .text_color(tokens::text3())
        .child(text.into())
}

/// A name and its value, across the pane.
fn fact(name: &'static str, value: String) -> Div {
    h_flex()
        .w_full()
        .gap(px(10.))
        .justify_between()
        .text_size(tokens::text_sm())
        .line_height(tokens::line_sm())
        .child(div().flex_none().text_color(tokens::text3()).child(name))
        .child(line(value).text_color(tokens::text()))
}

impl Shell {
    /// The asset the pane is about: the one selected, when it is only one.
    fn asset_in_detail(&self) -> Option<Asset> {
        let manager = &self.asset_manager;
        let cursor = manager.selection.cursor()?;
        (manager.selection.len() == 1 && manager.selection.has(cursor))
            .then(|| manager.asset(cursor).cloned())
            .flatten()
    }

    pub(super) fn asset_pane(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let content = match self.asset_in_detail() {
            Some(asset) => self.asset_facts(&asset, cx),
            None => self.asset_many(cx),
        };
        v_flex()
            .id("assets-pane")
            .w(px(PANE))
            .flex_none()
            .h_full()
            .ml(px(10.))
            .pl(px(10.))
            .border_l_1()
            .border_color(tokens::border())
            .overflow_y_scroll()
            .child(content)
            .into_any_element()
    }

    /// What the pane says when it isn't about one asset.
    fn asset_many(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.asset_manager.selection.len();
        if count < 2 {
            return div()
                .pt(px(4.))
                .whitespace_normal()
                .text_size(tokens::text_sm())
                .line_height(tokens::line_sm())
                .text_color(tokens::text3())
                .child(t!("assetmanager-pick-one"))
                .into_any_element();
        }
        v_flex()
            .gap(px(10.))
            .child(
                div()
                    .text_size(tokens::text_md())
                    .line_height(tokens::line_md())
                    .font_weight(tokens::WEIGHT_SEMIBOLD)
                    .child(tn!(count, "assetmanager-assets")),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(self.asset_insert_button(cx))
                    .child(self.asset_users_button(cx))
                    .child(self.asset_copy_button(cx)),
            )
            .into_any_element()
    }

    fn asset_facts(&mut self, asset: &Asset, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.asset_manager.facts.kind(asset);
        let side = PANE - 22.;
        let preview = match kind {
            Kind::Sound => self.asset_sound(&asset.key, cx),
            _ => div()
                .w_full()
                .h(px(side * 0.72))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded(tokens::radius_tile())
                .border_1()
                .border_color(tokens::border())
                .bg(tokens::tile())
                .child(self.asset_picture(asset, kind, side * 0.72 - 2.))
                .into_any_element(),
        };
        v_flex()
            .w_full()
            .gap(px(12.))
            .pb(px(6.))
            .child(preview)
            .child(self.asset_heading(asset, cx))
            .child(self.asset_buttons(asset, kind, cx))
            .child(self.asset_numbers(asset, kind))
            .child(self.asset_rights(&asset.key))
            .child(self.asset_used_by(asset, cx))
            .into_any_element()
    }

    /// The name, and the id with its copy button.
    fn asset_heading(&self, asset: &Asset, cx: &mut Context<Self>) -> Div {
        let id = match id_of(&asset.key) {
            Some(id) => id.to_string(),
            None => asset.key.uri(),
        };
        v_flex()
            .w_full()
            .min_w_0()
            .child(
                div()
                    .whitespace_normal()
                    .text_size(tokens::text_md())
                    .line_height(tokens::line_md())
                    .font_weight(tokens::WEIGHT_SEMIBOLD)
                    .text_color(tokens::text())
                    .child(self.asset_manager.facts.name(asset)),
            )
            .child(
                h_flex()
                    .gap(px(4.))
                    .items_center()
                    .child(
                        line(id)
                            .font_family(tokens::font_mono())
                            .text_size(tokens::text_xs())
                            .text_color(tokens::text2()),
                    )
                    .child(self.asset_copy_button(cx)),
            )
    }

    fn asset_copy_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        chrome::icon_button("asset-copy", IconName::Copy, t!("assetmanager-copy-id"))
            .on_click(cx.listener(|shell, _, _, cx| shell.copy_asset_ids(cx)))
    }

    fn asset_insert_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = t!("assetmanager-insert");
        if self.toolbox.busy.is_some() || !self.assets_editable() {
            return ui::disabled_button("asset-insert", label).into_any_element();
        }
        ui::button("asset-insert", label, Weight::Primary, true)
            .on_click(cx.listener(|shell, _, _, cx| shell.insert_picked_assets(cx)))
            .into_any_element()
    }

    fn asset_users_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        chrome::icon_button(
            "asset-users",
            IconName::MousePointerClick,
            t!("assetmanager-select-users"),
        )
        .on_click(cx.listener(|shell, _, _, cx| shell.select_asset_users(cx)))
    }

    /// Insert as a button, the rest as icons that say what they do.
    fn asset_buttons(&self, asset: &Asset, kind: Kind, cx: &mut Context<Self>) -> Div {
        let used = !asset.users.is_empty();
        let key = asset.key.clone();
        let animation = (kind == Kind::Animation)
            .then(|| self.playable_animation(&key))
            .flatten();
        let play = animation.map(|at| {
            chrome::icon_button(
                "asset-animation",
                IconName::Play,
                t!("assetmanager-play-animation"),
            )
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.play_published_animation(at, cx);
            }))
        });
        let replace = (used && self.assets_editable()).then(|| {
            let from = key.clone();
            chrome::icon_button(
                "asset-replace",
                IconName::Replace,
                t!("assetmanager-replace"),
            )
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.ask_replace_asset(from.clone(), cx);
            }))
        });
        let page = id_of(&key).map(|_| {
            let page = key.clone();
            chrome::icon_button(
                "asset-page",
                IconName::ExternalLink,
                t!("assetmanager-open-web"),
            )
            .on_click(cx.listener(move |shell, _, _, cx| shell.open_asset_page(&page, cx)))
        });
        // Beside the place or on Roblox: the button takes it to the other.
        let goes = self.asset_manager.facts.rights(&key) == Rights::Goes;
        let free = self.assets_editable() && !self.asset_manager.local.busy;
        let home = (goes && free).then(|| {
            let key = key.clone();
            match beside::name_of(&key).is_some() {
                true => chrome::icon_button(
                    "asset-upload",
                    IconName::CloudUpload,
                    t!("assetmanager-local-upload"),
                )
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.ask_upload_local(vec![(key.clone(), kind)], cx);
                })),
                false => chrome::icon_button(
                    "asset-keep-local",
                    IconName::HardDrive,
                    t!("assetmanager-local-keep"),
                )
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.keep_assets_local(vec![key.clone()], cx);
                })),
            }
        });
        let save = goes.then(|| {
            chrome::icon_button(
                "asset-save",
                IconName::Download,
                t!("assetmanager-save-copy"),
            )
            .on_click(cx.listener(move |shell, _, _, cx| shell.save_asset_copy(key.clone(), cx)))
        });
        h_flex()
            .flex_wrap()
            .gap(px(4.))
            .items_center()
            .child(self.asset_insert_button(cx))
            .children(play)
            .children((used || !asset.texts.is_empty()).then(|| self.asset_users_button(cx)))
            .children(replace)
            .children(page)
            .children(home)
            .children(save)
    }

    fn asset_numbers(&self, asset: &Asset, kind: Kind) -> Div {
        let facts = &self.asset_manager.facts;
        let size = facts.size(&asset.key);
        let unknown = || t!("assetmanager-unknown").to_owned();
        let length = self
            .sound_preview
            .shape_of(&asset.key.uri())
            .map(|(_, _, seconds)| clock(seconds));
        v_flex()
            .w_full()
            .gap(px(3.))
            .child(fact(
                t!("assetmanager-column-kind"),
                kind.label().to_owned(),
            ))
            .child(fact(
                t!("assetmanager-column-maker"),
                facts
                    .maker(&asset.key)
                    .map_or_else(unknown, |maker| maker.to_owned()),
            ))
            .children(size.and_then(|size| size.pixels).map(|(width, height)| {
                fact(t!("assetmanager-dimensions"), size_label(width, height))
            }))
            .children(length.map(|length| fact(t!("assetmanager-length"), length)))
            .children(
                size.filter(|size| size.bytes > 0)
                    .map(|size| fact(t!("assetmanager-column-size"), bytes_label(size.bytes))),
            )
            .children(
                (!asset.added.is_empty())
                    .then(|| fact(t!("assetmanager-added"), asset.added.clone())),
            )
    }

    /// Whether the asset goes in an exported app, why, and what to do.
    fn asset_rights(&self, key: &AssetRef) -> Div {
        let facts = &self.asset_manager.facts;
        let rights = facts.rights(key);
        let theirs = facts.account == Account::NotTheirs;
        let local = beside::name_of(key).is_some();
        let (icon, color, verdict) = match rights {
            Rights::Goes => (
                IconName::CircleCheck,
                tokens::diff_add(),
                t!("assetmanager-rights-goes"),
            ),
            Rights::Somebody => (
                IconName::CircleX,
                tokens::warning(),
                t!("assetmanager-rights-somebody"),
            ),
            Rights::Roblox => (
                IconName::CircleX,
                tokens::warning(),
                t!("assetmanager-rights-roblox"),
            ),
            Rights::Unknown => (
                IconName::CircleQuestionMark,
                tokens::text3(),
                t!("assetmanager-unknown"),
            ),
        };
        let fix = match (rights, &facts.account) {
            _ if facts.is_missing(key) && local => t!("assetmanager-local-gone"),
            _ if local => t!("assetmanager-local-fix"),
            _ if facts.is_missing(key) => t!("assetmanager-gone"),
            _ if facts.is_refused(key) => t!("assetmanager-refused"),
            (Rights::Goes, _) => t!("assetmanager-fix-goes"),
            (Rights::Roblox, _) => t!("assetmanager-fix-roblox"),
            (Rights::Somebody, _) if theirs => t!("assetmanager-not-your-game"),
            (Rights::Somebody, _) => t!("assetmanager-fix-somebody"),
            (Rights::Unknown, Account::SignedOut) => t!("assetmanager-makers-signed-out"),
            (Rights::Unknown, _) => t!("assetmanager-fix-unknown"),
        };
        v_flex()
            .w_full()
            .gap(px(4.))
            .child(heading(t!("assetmanager-in-app")))
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .text_size(tokens::text_sm())
                    .line_height(tokens::line_sm())
                    .child(Icon::new(icon).size(px(14.)).flex_none().text_color(color))
                    .child(line(verdict).text_color(tokens::text())),
            )
            .child(
                div()
                    .whitespace_normal()
                    .text_size(tokens::text_xs())
                    .line_height(tokens::line_xs())
                    .text_color(tokens::text2())
                    .child(fix),
            )
    }

    /// What uses it: a click selects the instance in the Explorer, and a
    /// double-click opens a script.
    fn asset_used_by(&self, asset: &Asset, cx: &mut Context<Self>) -> Div {
        let all = asset.users.len() + asset.texts.len();
        let rows: Vec<AnyElement> = asset
            .users
            .iter()
            .chain(&asset.texts)
            .take(LISTED)
            .enumerate()
            .filter_map(|(index, &at)| self.asset_user(index, at, cx))
            .collect();
        let none = rows.is_empty().then(|| t!("assetmanager-used-by-none"));
        let idle = (asset.idle && all > 0).then(|| t!("assetmanager-idle"));
        let note = none.or(idle).map(str::to_owned);
        let more = (all > LISTED).then(|| tn!(all - LISTED, "assetmanager-more"));
        let small = |text: String| {
            div()
                .whitespace_normal()
                .text_size(tokens::text_xs())
                .line_height(tokens::line_xs())
                .text_color(tokens::text3())
                .child(text)
        };
        v_flex()
            .w_full()
            .gap(px(3.))
            .child(heading(match all {
                0 => t!("assetmanager-used-by").to_owned(),
                all => format!("{} \u{00b7} {all}", t!("assetmanager-used-by")),
            }))
            .children(note.map(small))
            .children(rows)
            .children(more.map(small))
    }

    fn asset_user(&self, index: usize, at: Ref, cx: &mut Context<Self>) -> Option<AnyElement> {
        let instance = self.dom.get(at)?;
        let icon = crate::explorer::resolve_icon(instance.class(), self.icon_pack());
        let parent = self
            .dom
            .parent(at)
            .and_then(|parent| self.dom.get(parent))
            .map(|parent| parent.name().to_owned());
        Some(
            h_flex()
                .id(("asset-user", index))
                .w_full()
                .flex_none()
                .h(tokens::scaled(24.))
                .px(px(4.))
                .gap(px(6.))
                .items_center()
                .rounded(tokens::radius_tiny())
                .cursor_pointer()
                .text_size(tokens::text_sm())
                .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                .tooltip(|window, cx| tooltip::text(t!("assetmanager-show"), window, cx))
                .on_click(cx.listener(move |shell, event: &ClickEvent, window, cx| {
                    if shell.dom.get(at).is_none() {
                        return;
                    }
                    shell.reselect(vec![at], cx);
                    if event.click_count() == 2 {
                        shell.open_script(at, window, cx);
                    }
                }))
                .child(rows::class_icon(icon))
                .child(line(instance.name().to_owned()).text_color(tokens::text()))
                .children(parent.map(|parent| {
                    line(parent)
                        .flex_1()
                        .text_size(tokens::text_xs())
                        .text_color(tokens::text3())
                }))
                .into_any_element(),
        )
    }

    /// A sound: its play button and its shape, which a click seeks in.
    fn asset_sound(&self, key: &AssetRef, cx: &mut Context<Self>) -> AnyElement {
        let shape = self.sound_preview.shape_of(&key.uri());
        let (bars, at, seconds) = match shape {
            Some((bars, at, seconds)) => (bars.to_vec(), at, Some(seconds)),
            // Drawn flat until it is loaded, which the first play does.
            None => (vec![0.; BARS], 0., None),
        };
        let area: Rc<Cell<Bounds<Pixels>>> = Rc::default();
        let measure = area.clone();
        let wave = h_flex()
            .id("asset-wave")
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(44.))
            .gap(px(1.))
            .items_center()
            .child(
                canvas(move |bounds, _, _| measure.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .when(seconds.is_some(), |this| {
                this.cursor_pointer().on_click(cx.listener(
                    move |shell, event: &ClickEvent, _, cx| {
                        let area = area.get();
                        let x = f32::from(event.position().x - area.left());
                        let fraction = x / f32::from(area.size.width).max(1.);
                        shell.seek_sound_preview(fraction, cx);
                    },
                ))
            })
            .children(bars.iter().enumerate().map(|(index, &loudness)| {
                let heard = seconds.is_some() && (index as f32) < at * BARS as f32;
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(2. + loudness * 40.))
                    .rounded_full()
                    .bg(match heard {
                        true => tokens::accent_line(),
                        false => tokens::border2(),
                    })
            }));
        let time = seconds.map(|seconds| {
            div()
                .flex_none()
                .font_family(tokens::font_mono())
                .text_size(tokens::text_xs())
                .text_color(tokens::text3())
                .child(format!("{} / {}", clock(at * seconds), clock(seconds)))
        });
        let play = div()
            .relative()
            .flex_none()
            .size(px(34.))
            .child(self.asset_play_button(key, 34., cx));
        v_flex()
            .w_full()
            .flex_none()
            .p(px(10.))
            .gap(px(4.))
            .rounded(tokens::radius_tile())
            .border_1()
            .border_color(tokens::border())
            .bg(tokens::tile())
            .child(h_flex().gap(px(10.)).items_center().child(play).child(wave))
            .children(time.map(|time| h_flex().justify_end().child(time)))
            .into_any_element()
    }

    /// The pane's essentials in a strip along the bottom.
    pub(super) fn asset_strip(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let strip = |content: AnyElement| {
            div()
                .flex_none()
                .w_full()
                .pt(px(8.))
                .border_t_1()
                .border_color(tokens::border())
                .child(content)
                .into_any_element()
        };
        let Some(asset) = self.asset_in_detail() else {
            return (self.asset_manager.selection.len() > 1).then(|| strip(self.asset_many(cx)));
        };
        let kind = self.asset_manager.facts.kind(&asset);
        let picture = match kind {
            Kind::Sound => div()
                .relative()
                .flex_none()
                .size(px(40.))
                .flex()
                .items_center()
                .justify_center()
                .child(self.asset_play_button(&asset.key, 34., cx)),
            _ => div()
                .flex_none()
                .size(px(40.))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded(tokens::radius_tile())
                .bg(tokens::tile())
                .child(self.asset_picture(&asset, kind, 40.)),
        };
        let head = h_flex()
            .w_full()
            .gap(px(10.))
            .items_center()
            .child(picture)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.asset_heading(&asset, cx)),
            );
        let content = v_flex()
            .id("assets-strip")
            .w_full()
            .max_h(px(210.))
            .overflow_y_scroll()
            .gap(px(8.))
            .child(head)
            .child(self.asset_buttons(&asset, kind, cx))
            .child(self.asset_rights(&asset.key))
            .child(self.asset_used_by(&asset, cx));
        Some(strip(content.into_any_element()))
    }
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn a_length_reads_as_a_clock() {
        assert_eq!(clock(0.4), "0:00");
        assert_eq!(clock(9.9), "0:09");
        assert_eq!(clock(125.), "2:05");
        assert_eq!(clock(-1.), "0:00");
    }
}
