//! The left column: search, the thirteen pages, the two settings that are
//! windows of their own, and the config folder.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::tokens;

use super::kit::{self, icon, mono, text};
use super::SettingsWindow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Appearance,
    Accessibility,
    Layout,
    Viewport,
    Dragger,
    ExplorerOutput,
    Files,
    Argon,
    Ai,
    Permissions,
    Account,
    Beta,
    About,
}

impl Page {
    pub(super) const ALL: [Page; 13] = [
        Page::Appearance,
        Page::Accessibility,
        Page::Layout,
        Page::Viewport,
        Page::Dragger,
        Page::ExplorerOutput,
        Page::Files,
        Page::Argon,
        Page::Ai,
        Page::Permissions,
        Page::Account,
        Page::Beta,
        Page::About,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Page::Appearance => t!("settingswindow4-page-appearance"),
            Page::Accessibility => t!("settingswindow4-page-accessibility"),
            Page::Layout => t!("settingswindow4-page-layout"),
            Page::Viewport => t!("settingswindow4-page-viewport"),
            Page::Dragger => t!("settingswindow4-page-dragger"),
            Page::ExplorerOutput => t!("settingswindow4-page-explorer-output"),
            Page::Files => t!("settingswindow4-page-files"),
            Page::Argon => "Argon",
            Page::Ai => t!("settingswindow4-page-ai"),
            Page::Permissions => t!("settingswindow4-page-permissions"),
            Page::Account => t!("settingswindow4-page-account"),
            Page::Beta => t!("settingswindow4-page-beta"),
            Page::About => t!("settingswindow4-page-about"),
        }
    }

    /// The word `from_key` knows the page by, whatever the UI language.
    fn key(self) -> &'static str {
        match self {
            Page::Appearance => "appearance",
            Page::Accessibility => "accessibility",
            Page::Layout => "layout",
            Page::Viewport => "viewport",
            Page::Dragger => "dragger",
            Page::ExplorerOutput => "explorer",
            Page::Files => "files",
            Page::Argon => "argon",
            Page::Ai => "ai",
            Page::Permissions => "permissions",
            Page::Account => "account",
            Page::Beta => "beta",
            Page::About => "about",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Page::Appearance => "palette",
            Page::Accessibility => "accessibility",
            Page::Layout => "panels-top-left",
            Page::Viewport => "box",
            Page::Dragger => "move",
            Page::ExplorerOutput => "panel-left",
            Page::Files => "save",
            Page::Argon => "refresh-cw",
            Page::Ai => "bot",
            Page::Permissions => "shield-check",
            Page::Account => "user",
            Page::Beta => "flask-conical",
            Page::About => "info",
        }
    }

    /// Whether the header offers "Reset page": on Beta only while some
    /// feature is listed to switch off.
    pub(super) fn has_reset(self) -> bool {
        match self {
            Page::Beta => !crate::beta::features().is_empty(),
            Page::Ai | Page::About => false,
            _ => true,
        }
    }

    /// The page's h1 and the line under it.
    pub(super) fn heading(self) -> (&'static str, &'static str) {
        let subtitle = match self {
            Page::Appearance => t!("settingswindow4-appearance-subtitle"),
            Page::Accessibility => t!("settingswindow4-accessibility-subtitle"),
            Page::Layout if crate::mobile::layout::enabled() => t!("mobileui-layout-subtitle"),
            Page::Layout => t!("settingswindow4-layout-subtitle"),
            Page::Viewport => t!("settingswindow4-viewport-subtitle"),
            Page::Dragger => t!("settingswindow4-dragger-subtitle"),
            Page::ExplorerOutput => t!("settingswindow4-explorer-output-subtitle"),
            Page::Files => t!("settingswindow4-files-subtitle"),
            Page::Argon => t!("settingswindow4-argon-subtitle"),
            Page::Ai => t!("settingswindow4-ai-subtitle"),
            Page::Permissions => t!("settingswindow4-permissions-subtitle"),
            Page::Account => t!("settingswindow4-account-subtitle"),
            Page::Beta => t!("settingswindow4-beta-subtitle"),
            Page::About => t!("settingswindow4-about-subtitle"),
        };
        (self.label(), subtitle)
    }

    /// A page by the key `RBX_STUDIO_SETTINGS_PAGE` names it with: its
    /// English label, lowercased, up to the first space.
    pub(super) fn from_key(key: &str) -> Option<Page> {
        let key = key.to_lowercase();
        Page::ALL.into_iter().find(|page| page.key() == key)
    }
}

impl SettingsWindow {
    /// The list of pages; `full` fills the width (a phone's Settings, where
    /// it is a screen of its own).
    pub(super) fn nav(&self, full: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let inline = self.is_inline();
        let (item_h, item_text, item_line) = if inline {
            (48., 14., 20.)
        } else {
            (32., 12.5, 17.)
        };
        let search = self.search_field(cx);
        let searching = !self.query(cx).is_empty();
        let counts = self.search_counts.clone();
        let pages = Page::ALL.into_iter().map(|page| {
            // Search results span every page, so none is highlighted while
            // they show; the page comes back when the search is cleared.
            let current = page == self.page && !searching;
            let count = counts.iter().find(|(p, _)| *p == page).map(|(_, n)| *n);
            nav_item(
                ("page", page as usize),
                page.glyph(),
                15.,
                page.label(),
                item_h,
                item_text,
                item_line,
            )
            .map(|this| {
                if current {
                    this.bg(tokens::accent_soft())
                        .text_color(tokens::check_on())
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    this
                }
            })
            // While searching, a page with no match is dimmed and one with
            // matches says how many.
            .when(searching && count.is_none() && !current, |this| {
                this.text_color(tokens::text3())
            })
            .children(count.map(|n| {
                mono(10.5, 14.)
                    .text_color(tokens::text3())
                    .child(n.to_string())
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.page = page;
                this.drill_in();
                cx.notify();
            }))
        });
        let shell = self.shell.clone();
        let own_windows = [
            nav_item(
                ("own", 0usize),
                "keyboard",
                14.,
                t!("settingswindow4-keyboard-shortcuts"),
                30.,
                12.,
                16.,
            )
            .on_click({
                let shell = shell.clone();
                move |_, _, cx| shell.update(cx, |shell, cx| shell.open_shortcuts(cx))
            }),
            nav_item(
                ("own", 1usize),
                "sliders-horizontal",
                14.,
                t!("settingswindow4-game-settings"),
                30.,
                12.,
                16.,
            )
            .on_click(move |_, _, cx| shell.update(cx, |shell, cx| shell.open_game_settings(cx))),
        ];
        let folder = crate::settings::default_config_dir();
        let shown = folder.as_ref().map(|path| tilde(path)).unwrap_or_default();
        v_flex()
            .map(|this| {
                if full {
                    this.flex_1().min_w_0()
                } else {
                    this.w(px(232.)).flex_none()
                }
            })
            .id("settings-nav")
            .overflow_y_scroll()
            .bg(tokens::black())
            .border_r_1()
            .border_color(tokens::border())
            .pt(px(14.))
            .px(px(12.))
            .pb(px(12.))
            .child(search)
            .child(v_flex().gap(px(2.)).mt(px(14.)).children(pages))
            // Shortcuts and Game Settings are windows of their own, which a
            // touch build (one window) can't open.
            .when(!inline, |this| {
                this.child(
                    div()
                        .h(px(1.))
                        .bg(tokens::border())
                        .mt(px(14.))
                        .mb(px(10.))
                        .mx(px(4.)),
                )
                .child(
                    text(10.5, 14.)
                        .px(px(10.))
                        .pb(px(6.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(tokens::text3())
                        .child(t!("settingswindow4-own-windows")),
                )
                .child(v_flex().gap(px(2.)).children(own_windows))
            })
            .child(div().flex_1())
            .child(
                nav_item(
                    "open-config",
                    "folder",
                    14.,
                    t!("settingswindow4-open-config"),
                    30.,
                    12.,
                    16.,
                )
                .child(icon("external-link", 11.))
                .on_click(move |_, _, cx| {
                    if let Some(folder) = &folder {
                        let _ = std::fs::create_dir_all(folder);
                        cx.open_with_system(folder);
                    }
                }),
            )
            .child(
                mono(10.5, 14.)
                    .pt(px(4.))
                    .px(px(10.))
                    .text_color(tokens::text3())
                    .truncate()
                    .child(shown),
            )
    }
}

fn nav_item(
    id: impl Into<ElementId>,
    glyph: &'static str,
    glyph_size: f32,
    label: &'static str,
    h: f32,
    size: f32,
    line: f32,
) -> Stateful<Div> {
    h_flex()
        .id(id.into())
        .h(px(h))
        .flex_none()
        .gap(px(10.))
        .px(px(10.))
        .items_center()
        .rounded(px(6.))
        .text_size(px(size))
        .line_height(px(line))
        .text_color(tokens::text2())
        .cursor_pointer()
        .hover(|this| this.bg(tokens::hover_subtle()).text_color(tokens::text()))
        .child(kit::icon(glyph, glyph_size))
        .child(div().flex_1().child(label))
}

/// `path` with the home directory spelt `~`.
pub(in crate::shell) fn tilde(path: &std::path::Path) -> String {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    match home
        .as_deref()
        .and_then(|home| path.strip_prefix(home).ok())
    {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::Page;

    #[test]
    fn every_page_is_reachable_by_its_first_word() {
        for page in Page::ALL {
            let key = page.label().split_whitespace().next().unwrap();
            assert_eq!(Page::from_key(key), Some(page), "{key}");
        }
        assert_eq!(Page::from_key("dragger"), Some(Page::Dragger));
        assert_eq!(Page::from_key("nowhere"), None);
    }
}
