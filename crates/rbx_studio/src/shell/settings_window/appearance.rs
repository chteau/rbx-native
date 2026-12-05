//! The Appearance page: the accent (presets, a custom colour and its
//! guard), the theme, the interface's icon pack and scale, and the
//! transform tools' colours.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{h_flex, v_flex, Icon, IndexPath, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::class_icons::IconPack;
use crate::ribbon_icons::IconStyle;
use crate::settings::{SCRIPT_FONT_SIZE, VIEWPORT_FONT_SIZE};
use crate::theme;
use crate::tokens;

use super::super::toolbar::snap::NumberField;
use super::dragger::{committed, number};
use super::kit::{
    self, destructive_icon, icon, readout, secondary_button, ticked_slider, toggle, Reset, Row,
    Section,
};
use super::SettingsWindow;

mod accent_card;
mod picker;
mod preview;
mod theme_cards;

pub(super) use picker::{Picker, Target};

type Choices = SearchableVec<SharedString>;

/// Every listed theme's id and manifest.
type Listed = Vec<(String, theme::Manifest)>;

/// The transform tools, by the key their colour is stored under and the
/// name their chip shows, in ribbon order.
const TOOLS: [(&str, &str); 7] = [
    ("select", key!("settingswindow2-tool-select")),
    ("move", key!("settingswindow2-tool-move")),
    ("scale", key!("settingswindow2-tool-scale")),
    ("rotate", key!("settingswindow2-tool-rotate")),
    ("align", key!("settingswindow2-tool-align")),
    ("local", key!("settingswindow2-tool-local")),
    ("sun", key!("settingswindow2-tool-sun")),
];

/// Where Install from GitHub is. The shell keeps it, since the install
/// outlives this window.
pub(in crate::shell) enum Install {
    Idle,
    Running(std::sync::Arc<crate::theme::Progress>),
    Failed(SharedString),
}

/// The Appearance page's controls that keep state: the two dropdowns, the
/// UI scale slider and Install from GitHub.
pub(super) struct AppearanceControls {
    icon_pack: Entity<SelectState<Choices>>,
    /// What each row of the icon pack dropdown picks.
    icon_packs: Vec<(Option<String>, IconPack)>,
    theme: Entity<SelectState<Choices>>,
    themes: Vec<String>,
    /// The ribbon's icon style, in [`IconStyle::ALL`]'s order.
    icon_style: Entity<SelectState<Choices>>,
    /// The UI language, with what each row picks (`None` follows the OS).
    language: Entity<SelectState<Choices>>,
    languages: Vec<Option<&'static str>>,
    /// Every theme the dropdown lists, with its manifest: what the theme
    /// cards draw, in the same order.
    pub(super) listed: Listed,
    /// What the theme cards draw for themes without a preview image, and
    /// the theme folders left out of the list.
    pub(super) faces: theme_cards::Faces,
    ui_scale: Entity<SliderState>,
    /// The Script font size field, in px at 1x.
    pub(super) script_font: NumberField,
    /// The Viewport font size field, in px at 1x.
    pub(super) viewport_font: NumberField,
    /// The repository link Install from GitHub takes.
    link: Entity<InputState>,
    /// Whether the shell's install was running when last seen, to clear
    /// the link and relist the themes once it ends.
    installing: bool,
    /// The language the dropdowns' rows were last written in.
    lang: usize,
}

/// The installed themes' ids, their dropdown labels, the row of `current`
/// and the themes themselves: what the theme dropdown and cards list, read
/// afresh from the folder.
fn theme_choices(current: &str) -> (Vec<String>, Vec<SharedString>, Option<IndexPath>, Listed) {
    let installed = theme::themes_dir()
        .map(|dir| theme::installed(&dir))
        .unwrap_or_default();
    let labels = installed
        .iter()
        .map(|(id, manifest)| match theme_cards::builtin_name(id) {
            Some(name) => name.into(),
            None => manifest.name.clone().into(),
        })
        .collect();
    let ids: Vec<String> = installed.iter().map(|(id, _)| id.clone()).collect();
    let row = ids.iter().position(|id| id == current).map(IndexPath::new);
    (ids, labels, row, installed)
}

/// The language dropdown's rows: the OS's first, then each language under
/// its own name, so anyone can find theirs whatever the UI is in.
fn language_choices() -> (Vec<Option<&'static str>>, Vec<SharedString>) {
    let system = t!(
        "core-language-system",
        language = crate::i18n::system_name()
    );
    let (codes, names): (Vec<_>, Vec<_>) = crate::i18n::languages()
        .map(|(code, name)| (Some(code), SharedString::from(name)))
        .unzip();
    (
        std::iter::once(None).chain(codes).collect(),
        std::iter::once(system.into()).chain(names).collect(),
    )
}

/// The icon pack dropdown's labels, in `icon_packs`' order.
fn icon_pack_labels(icon_packs: &[(Option<String>, IconPack)]) -> Vec<SharedString> {
    icon_packs
        .iter()
        .map(|(name, pack)| match (name, pack) {
            (Some(name), _) => name.clone().into(),
            (None, IconPack::Dark) => t!("settingswindow2-icon-pack-dark").into(),
            (None, IconPack::Light) => t!("settingswindow2-icon-pack-light").into(),
        })
        .collect()
}

/// The icon style dropdown's labels.
fn icon_style_labels() -> Vec<SharedString> {
    IconStyle::ALL
        .iter()
        .map(|style| style.label().into())
        .collect()
}

/// Rewrites a dropdown's rows, keeping its selection.
fn relabel(
    state: &Entity<SelectState<Choices>>,
    labels: Vec<SharedString>,
    window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) {
    state.update(cx, |state, cx| {
        let row = state.selected_index(cx);
        state.set_items(SearchableVec::new(labels), window, cx);
        state.set_selected_index(row, window, cx);
    });
}

/// The icon pack dropdown's row for the shell's pack: an installed one by
/// name, else the kit's dark or light variant.
fn icon_pack_row(
    icon_packs: &[(Option<String>, IconPack)],
    pack: &(Option<String>, IconPack),
) -> Option<usize> {
    icon_packs
        .iter()
        .position(|(name, kind)| match (&pack.0, name) {
            (Some(chosen), Some(name)) => chosen == name,
            (None, None) => *kind == pack.1,
            _ => false,
        })
}

impl AppearanceControls {
    pub(super) fn new(
        shell: &Entity<super::super::Shell>,
        window: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) -> (Self, Vec<Subscription>) {
        let (installed, pack) = {
            let shell = shell.read(cx);
            let (installed, chosen) = shell.installed_icon_packs();
            (
                installed.to_vec(),
                (chosen.map(str::to_owned), shell.icon_pack()),
            )
        };
        let mut icon_packs = vec![(None, IconPack::Dark), (None, IconPack::Light)];
        icon_packs.extend(
            installed
                .into_iter()
                .map(|name| (Some(name), IconPack::Dark)),
        );
        let pack_labels = icon_pack_labels(&icon_packs);
        let pack_row = icon_pack_row(&icon_packs, &pack);
        let icon_pack = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(pack_labels),
                pack_row.map(IndexPath::new),
                window,
                cx,
            )
        });

        let current = shell.read(cx).appearance.theme.clone();
        let installing = matches!(shell.read(cx).theme_install, Install::Running(_));
        let (themes, theme_labels, theme_row, listed) =
            theme_choices(current.as_deref().unwrap_or(theme::DEFAULT_ID));
        let theme =
            cx.new(|cx| SelectState::new(SearchableVec::new(theme_labels), theme_row, window, cx));

        let style_labels = icon_style_labels();
        let style_row = IconStyle::ALL
            .iter()
            .position(|style| *style == crate::ribbon_icons::choice())
            .map(IndexPath::new);
        let icon_style =
            cx.new(|cx| SelectState::new(SearchableVec::new(style_labels), style_row, window, cx));

        let (languages, language_labels) = language_choices();
        let chosen_language = shell.read(cx).appearance.language.clone();
        let language_row = languages
            .iter()
            .position(|code| code.map(str::to_owned) == chosen_language)
            .map(IndexPath::new);
        let language = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(language_labels),
                language_row,
                window,
                cx,
            )
        });

        let (low, high) = tokens::FONT_SCALE_RANGE;
        let ui_scale = cx.new(|_| {
            SliderState::new()
                .min(low)
                .max(high)
                .step(0.05)
                .default_value(tokens::font_scale())
        });
        let size = shell.read(cx).script_font_size();
        // On Enter or leaving the field, clamped like a hand-edited
        // settings.json: `80` is the largest size, not the `8` typed on the way.
        let (script_font, typed) = NumberField::new(size, window, cx, |this, text, cx| {
            let range = crate::settings::SCRIPT_FONT_SIZE_RANGE;
            if let Some(size) = committed(text, range, true) {
                this.shell
                    .update(cx, |shell, cx| shell.set_script_font_size(size, cx));
            }
            this.shell.read(cx).script_font_size()
        });
        let (viewport_font, viewport_typed) = NumberField::new(
            tokens::viewport_font_size(),
            window,
            cx,
            |this, text, cx| {
                let range = crate::settings::VIEWPORT_FONT_SIZE_RANGE;
                if let Some(size) = committed(text, range, true) {
                    this.shell
                        .update(cx, |shell, cx| shell.set_viewport_font_size(size, cx));
                }
                tokens::viewport_font_size()
            },
        );
        let link = cx.new(|cx| InputState::new(window, cx).placeholder("github.com/owner/repo"));

        let subscriptions = vec![
            cx.subscribe(
                &icon_pack,
                |this, state, event: &SelectEvent<Choices>, cx| {
                    let SelectEvent::Confirm(Some(_)) = event else {
                        return;
                    };
                    let Some(row) = state.read(cx).selected_index(cx).map(|index| index.row) else {
                        return;
                    };
                    let Some((name, kind)) = this.appearance.icon_packs.get(row).cloned() else {
                        return;
                    };
                    this.shell.update(cx, |shell, cx| {
                        shell.set_user_icon_pack(name.clone(), cx);
                        if name.is_none() {
                            shell.set_icon_pack(kind, cx);
                        }
                    });
                },
            ),
            cx.subscribe(&theme, |this, state, event: &SelectEvent<Choices>, cx| {
                let SelectEvent::Confirm(Some(_)) = event else {
                    return;
                };
                let row = state.read(cx).selected_index(cx).map(|index| index.row);
                if let Some(id) = row.and_then(|row| this.appearance.themes.get(row).cloned()) {
                    this.shell.update(cx, |shell, cx| shell.pick_theme(&id, cx));
                }
            }),
            cx.subscribe(
                &icon_style,
                |this, state, event: &SelectEvent<Choices>, cx| {
                    let SelectEvent::Confirm(Some(_)) = event else {
                        return;
                    };
                    let row = state.read(cx).selected_index(cx).map(|index| index.row);
                    if let Some(style) = row.and_then(|row| IconStyle::ALL.get(row).copied()) {
                        this.shell
                            .update(cx, |shell, cx| shell.set_ribbon_icons(style, cx));
                    }
                },
            ),
            cx.subscribe(
                &language,
                |this, state, event: &SelectEvent<Choices>, cx| {
                    let SelectEvent::Confirm(Some(_)) = event else {
                        return;
                    };
                    let row = state.read(cx).selected_index(cx).map(|index| index.row);
                    if let Some(code) =
                        row.and_then(|row| this.appearance.languages.get(row).copied())
                    {
                        this.shell.update(cx, |shell, cx| {
                            shell.set_language(code.map(str::to_owned), cx)
                        });
                    }
                },
            ),
            cx.subscribe(&ui_scale, |this, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(SliderValue::Single(value)) = event {
                    let scale = (value * 20.).round() / 20.;
                    this.shell
                        .update(cx, |shell, cx| shell.set_font_scale(scale, cx));
                }
            }),
            typed,
            viewport_typed,
            cx.subscribe_in(&link, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.install_theme(cx);
                }
            }),
            cx.observe_in(shell, window, |this, shell, window, cx| {
                let install = &shell.read(cx).theme_install;
                let running = matches!(install, Install::Running(_));
                let done = this.appearance.installing && !running;
                let succeeded = matches!(install, Install::Idle);
                this.appearance.installing = running;
                if done {
                    if succeeded {
                        this.appearance
                            .link
                            .update(cx, |state, cx| state.set_value("", window, cx));
                    }
                    this.refresh_themes(window, cx);
                }
            }),
            // A theme copied into the folder by hand (Finder, a file
            // manager) shows up when Settings comes back to the front,
            // without closing and reopening it.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() && this.themes_changed_on_disk() {
                    this.refresh_themes(window, cx);
                }
            }),
        ];
        (
            AppearanceControls {
                icon_pack,
                icon_packs,
                theme,
                themes,
                icon_style,
                language,
                languages,
                faces: theme_cards::Faces::read(&listed),
                listed,
                ui_scale,
                script_font,
                viewport_font,
                link,
                installing,
                lang: crate::i18n::generation(),
            },
            subscriptions,
        )
    }
}

/// A 30-tall dropdown in the page's own box, `width` wide.
fn select(state: &Entity<SelectState<Choices>>, width: f32) -> impl IntoElement {
    h_flex()
        .w(px(width))
        .h(px(30.))
        .px(px(10.))
        .items_center()
        .border_1()
        .border_color(tokens::border2())
        .rounded(px(6.))
        .bg(tokens::dock())
        .text_size(px(12.))
        .line_height(px(16.))
        .child(
            Select::new(state)
                .appearance(false)
                .with_size(tokens::field_size())
                .w_full()
                .py_0()
                .px_0()
                .icon(
                    Icon::new(IconName::ChevronDown)
                        .size(px(12.))
                        .text_color(tokens::text()),
                )
                .menu_width(px(width)),
        )
}

/// A ghost "Open folder" that opens `folder` (made if missing) in the file
/// manager.
fn open_folder(id: &'static str, folder: Option<std::path::PathBuf>) -> Stateful<Div> {
    h_flex()
        .id(id)
        .flex_none()
        .h(px(28.))
        .px(px(8.))
        .gap(px(6.))
        .items_center()
        .rounded(px(5.))
        .text_size(px(12.))
        .line_height(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tokens::text2())
        .cursor_pointer()
        .hover(|this| this.bg(tokens::hover()).text_color(tokens::text()))
        .child(icon("folder", 12.))
        .child(t!("settingswindow2-open-folder"))
        .on_click(move |_, _, cx| {
            if let Some(folder) = &folder {
                let _ = std::fs::create_dir_all(folder);
                cx.open_with_system(folder);
            }
        })
}

impl SettingsWindow {
    /// Re-reads the themes folder into the dropdown, after an install or
    /// an uninstall.
    fn refresh_themes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.shell.read(cx).appearance.theme.clone();
        let (themes, labels, row, listed) =
            theme_choices(current.as_deref().unwrap_or(theme::DEFAULT_ID));
        self.appearance.themes = themes;
        self.appearance.faces = theme_cards::Faces::read(&listed);
        self.appearance.listed = listed;
        self.appearance.theme.update(cx, |state, cx| {
            state.set_items(SearchableVec::new(labels), window, cx);
            state.set_selected_index(row, window, cx);
        });
    }

    /// Puts every dropdown on what the shell holds: a reset arrow, a card
    /// click, a dark/light switch (which swaps the kit's icon variant) or an
    /// edited appearance.json all change it without the dropdown.
    fn follow_shell(&self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = self.shell.read(cx);
        let theme = shell
            .appearance
            .theme
            .as_deref()
            .unwrap_or(theme::DEFAULT_ID);
        let theme = self.appearance.themes.iter().position(|id| id == theme);
        let language = shell.appearance.language.as_deref();
        let language = self
            .appearance
            .languages
            .iter()
            .position(|code| *code == language);
        let style = shell.appearance.ribbon_icons;
        let style = IconStyle::ALL.iter().position(|s| *s == style);
        let pack = {
            let (_, chosen) = shell.installed_icon_packs();
            (chosen.map(str::to_owned), shell.icon_pack())
        };
        let pack = icon_pack_row(&self.appearance.icon_packs, &pack);
        let a = &self.appearance;
        for (state, row) in [
            (&a.theme, theme),
            (&a.language, language),
            (&a.icon_style, style),
            (&a.icon_pack, pack),
        ] {
            kit::follow(state, row, window, cx);
        }
    }

    /// Whether the themes folder lists other themes, or other manifests,
    /// than the dropdown shows, or leaves out other folders.
    fn themes_changed_on_disk(&self) -> bool {
        let Some(dir) = theme::themes_dir() else {
            return false;
        };
        theme::installed(&dir) != self.appearance.listed
            || theme::unlisted(&dir) != self.appearance.faces.unlisted
    }

    /// Hands the link to the shell's Install from GitHub.
    fn install_theme(&mut self, cx: &mut Context<Self>) {
        let link = self.appearance.link.read(cx).value().to_string();
        self.shell
            .update(cx, |shell, cx| shell.install_theme(link, cx));
    }

    pub(super) fn appearance_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        if crate::i18n::changed(&mut self.appearance.lang) {
            let packs = icon_pack_labels(&self.appearance.icon_packs);
            relabel(&self.appearance.icon_pack, packs, window, cx);
            relabel(&self.appearance.icon_style, icon_style_labels(), window, cx);
            relabel(&self.appearance.language, language_choices().1, window, cx);
            self.refresh_themes(window, cx);
        }
        let (scale, script_font, optimize_graph, accent_changed, tools_changed, language_chosen) = {
            let shell = self.shell.read(cx);
            (
                tokens::font_scale(),
                shell.script_font_size(),
                shell.optimize_graph_on_open,
                shell.appearance.accent.is_some(),
                !shell.appearance.tools.is_empty(),
                shell.appearance.language.is_some(),
            )
        };
        if (self.appearance.ui_scale.read(cx).value().end() - scale).abs() > 1e-3 {
            self.appearance
                .ui_scale
                .update(cx, |state, cx| state.set_value(scale, window, cx));
        }
        let script_font_focused = (self.appearance.script_font.input.read(cx))
            .focus_handle(cx)
            .is_focused(window);
        let viewport_font = tokens::viewport_font_size();
        let viewport_font_focused = (self.appearance.viewport_font.input.read(cx))
            .focus_handle(cx)
            .is_focused(window);
        self.follow_shell(window, cx);
        let (low, high) = tokens::FONT_SCALE_RANGE;

        let mut accent = Section::new(t!("settingswindow2-accent-section"), Vec::new());
        accent.head = Some(self.accent_card(window, cx));
        accent.keywords = &["accent", "colour", "color", "primary"];
        if accent_changed {
            let reset: Reset = std::rc::Rc::new(|shell, cx| shell.set_accent(None, cx));
            accent.resets.push(reset);
        }

        let active =
            (self.shell.read(cx).appearance.theme.clone()).filter(|id| !theme::is_reserved(id));
        let running = match &self.shell.read(cx).theme_install {
            Install::Running(progress) => {
                use std::sync::atomic::Ordering::Relaxed;
                Some(theme::install_label(
                    progress.received.load(Relaxed),
                    progress.total.load(Relaxed),
                ))
            }
            _ => None,
        };
        let install_button = match running {
            Some(label) => secondary_button("install-theme", "loader", label)
                .text_color(tokens::text3())
                .cursor_default(),
            None => secondary_button("install-theme", "download", t!("settingswindow2-install"))
                .on_click(cx.listener(|this, _, _, cx| this.install_theme(cx))),
        };
        let mut install_row = Row::new(
            t!("settingswindow2-install-github"),
            h_flex()
                .gap(px(8.))
                .items_center()
                .child(
                    h_flex()
                        .w(px(220.))
                        .h(px(30.))
                        .px(px(10.))
                        .items_center()
                        .border_1()
                        .border_color(tokens::border2())
                        .rounded(px(6.))
                        .bg(tokens::dock())
                        .child(
                            Input::new(&self.appearance.link)
                                .appearance(false)
                                .w_full()
                                .px_0()
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .text_color(tokens::text()),
                        ),
                )
                .child(install_button),
        )
        .describe(t!("settingswindow2-install-github-describe"));
        if let Install::Failed(err) = &self.shell.read(cx).theme_install {
            install_row = install_row.below(
                kit::text(11.5, 16.)
                    .text_color(tokens::text_error())
                    .child(err.clone()),
            );
        }
        let mut theme_section = Section::new(
            t!("settingswindow2-theme-section"),
            vec![
                Row::new(
                    t!("core-setting-installed-themes"),
                    h_flex()
                        .gap(px(8.))
                        .items_center()
                        .child(select(&self.appearance.theme, 200.))
                        .when_some(active, |this, id| {
                            this.child(
                                destructive_icon(
                                    "uninstall-theme",
                                    "trash",
                                    t!("settingswindow2-uninstall"),
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.shell
                                            .update(cx, |shell, cx| shell.uninstall_theme(&id, cx));
                                        this.refresh_themes(window, cx);
                                    },
                                )),
                            )
                        })
                        .child(open_folder("open-themes", theme::themes_dir())),
                )
                .describe(t!("settingswindow2-installed-themes-describe")),
                install_row,
            ],
        );
        theme_section.head = Some(match crate::window_blur::blur_missing() {
            true => v_flex()
                .child(self.theme_cards(cx))
                .child(
                    kit::text(11.5, 16.)
                        .px(px(16.))
                        .pb(px(12.))
                        .text_color(tokens::text3())
                        .child(t!("settingswindow2-blur-missing")),
                )
                .into_any_element(),
            false => self.theme_cards(cx),
        });

        let config = crate::settings::default_config_dir();
        let interface = Section::new(
            t!("settingswindow2-interface-section"),
            vec![
                Row::new(t!("core-language"), select(&self.appearance.language, 180.))
                    .describe(t!("core-language-describe"))
                    .changed(language_chosen, |shell, cx| shell.set_language(None, cx)),
                Row::new(
                    t!("core-setting-icon-pack"),
                    h_flex()
                        .gap(px(8.))
                        .items_center()
                        .child(select(&self.appearance.icon_pack, 180.))
                        .child(open_folder(
                            "open-icon-packs",
                            config.as_ref().map(|dir| dir.join("icon_packs")),
                        )),
                )
                .describe(t!("settingswindow2-icon-pack-describe")),
                Row::new(
                    t!("settingswindow2-icon-style"),
                    select(&self.appearance.icon_style, 180.),
                )
                .describe(t!("settingswindow2-icon-style-describe")),
                Row::new(
                    t!("core-setting-ui-scale"),
                    h_flex()
                        .gap(px(10.))
                        .items_center()
                        .child(ticked_slider(
                            &self.appearance.ui_scale,
                            200.,
                            &[(1. - low) / (high - low)],
                            cx,
                        ))
                        .child(readout(format!("{scale:.2}\u{d7}"))),
                )
                .describe(t!("settingswindow2-ui-scale-describe"))
                .keys(if cfg!(target_os = "macos") {
                    &["\u{2318}=", "\u{2318}\u{2212}", "\u{2318}0"]
                } else {
                    &["Ctrl =", "Ctrl \u{2212}", "Ctrl 0"]
                })
                .changed((scale - 1.).abs() > 1e-3, |shell, cx| {
                    shell.set_font_scale(1., cx)
                }),
                Row::new(
                    t!("settingswindow2-script-font"),
                    number(
                        &self.appearance.script_font.input,
                        "px",
                        script_font_focused,
                    ),
                )
                .describe(t!("settingswindow2-script-font-describe"))
                .changed(script_font != SCRIPT_FONT_SIZE, |shell, cx| {
                    shell.set_script_font_size(SCRIPT_FONT_SIZE, cx)
                }),
                Row::new(
                    t!("core-setting-optimize-graph"),
                    toggle(
                        "optimize-graph",
                        optimize_graph,
                        self.set(move |shell, cx| {
                            shell.set_optimize_graph_on_open(!optimize_graph, cx)
                        }),
                    ),
                )
                .describe(t!("settingswindow2-optimize-graph-describe"))
                .changed(optimize_graph, |shell, cx| {
                    shell.set_optimize_graph_on_open(false, cx)
                }),
                Row::new(
                    t!("settingswindow2-viewport-font"),
                    number(
                        &self.appearance.viewport_font.input,
                        "px",
                        viewport_font_focused,
                    ),
                )
                .describe(t!("settingswindow2-viewport-font-describe"))
                .changed(viewport_font != VIEWPORT_FONT_SIZE, |shell, cx| {
                    shell.set_viewport_font_size(VIEWPORT_FONT_SIZE, cx)
                }),
            ],
        );

        let tools = TOOLS.map(|(key, name)| {
            let color = theme::color(&format!("tool_{key}"));
            h_flex()
                .id(SharedString::from(format!("tool-{key}")))
                .h(px(34.))
                .gap(px(8.))
                .pl(px(6.))
                .pr(px(10.))
                .items_center()
                .border_1()
                .border_color(tokens::border())
                .rounded(px(6.))
                .bg(tokens::dock())
                .cursor_pointer()
                .hover(|this| this.bg(tokens::hover()))
                .child(
                    div()
                        .flex_none()
                        .size(px(22.))
                        .rounded(px(5.))
                        .bg(Rgba { a: 0.12, ..color })
                        .border(px(1.5))
                        .border_color(color),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .child(crate::i18n::text(name)),
                )
                .child(
                    kit::mono(10.5, 14.)
                        .text_color(tokens::text3())
                        .child(crate::accent::hex(color)),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    let mouse = window.mouse_position();
                    let right = window.viewport_size().width - px(40.);
                    let anchor = point(
                        (mouse.x - px(140.)).min(right - px(280.)),
                        mouse.y + px(14.),
                    );
                    this.open_picker(Target::Tool(key), color, anchor, window, cx);
                }))
        });
        let mut tool_row = Row::new(
            t!("core-setting-tool-colours"),
            kit::destructive_header(
                "reset-tools",
                t!("settingswindow2-reset-all"),
                tools_changed.then_some(self.set(|shell, cx| shell.reset_tool_colors(cx))),
            ),
        )
        .describe(t!("settingswindow2-tool-colours-describe"))
        .below(div().grid().grid_cols(4).gap(px(8.)).children(tools));
        if tools_changed {
            tool_row = tool_row.changed(true, |shell, cx| shell.reset_tool_colors(cx));
        }
        let transform = Section::new(t!("settingswindow2-transform-section"), vec![tool_row]);

        vec![accent, theme_section, interface, transform]
    }
}
