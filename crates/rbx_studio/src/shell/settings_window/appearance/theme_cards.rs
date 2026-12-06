//! Appearance › Theme's cards, one per listed theme. The built-in themes,
//! Default, High contrast and Light, are small windows drawn in
//! their own palette; an installed theme shows its preview image, or, with
//! none it can show, a window drawn in its own palette too.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme;
use crate::tokens;

use super::super::kit::{icon, text};
use super::super::SettingsWindow;

/// A card's small window, read from its theme's palette: `dock`,
/// `black`, `border`, `text2`, `text` and `field_select`.
struct Mini {
    body: Rgba,
    chrome: Rgba,
    /// The window's lines, with their alpha.
    line: Rgba,
    muted: Rgba,
    title: Rgba,
    field: Rgba,
}

fn mini(id: &str) -> Mini {
    let palette = theme::ThemePack::embedded(id)
        .expect("built-in themes always load")
        .palette;
    mini_of(&palette)
}

fn mini_of(palette: &theme::Palette) -> Mini {
    Mini {
        body: palette.color("dock"),
        chrome: palette.color("black"),
        line: palette.color("border"),
        muted: palette.color("text2"),
        title: palette.color("text"),
        field: palette.color("field_select"),
    }
}

/// Default, High contrast, Light and the two Studio themes; parsed once
/// rather than every frame.
static CARDS: std::sync::LazyLock<[Mini; 5]> = std::sync::LazyLock::new(|| {
    [
        mini(theme::DEFAULT_ID),
        mini(theme::HIGH_CONTRAST_ID),
        mini(theme::LIGHT_ID),
        mini(theme::ROBLOX_STUDIO_DARK_ID),
        mini(theme::ROBLOX_STUDIO_LIGHT_ID),
    ]
});

/// The installed themes the cards can't show a preview image for, and the
/// theme folders left out of the list, each with what to tell the author.
/// Read when the list is: each drawn face loads its theme.
#[derive(Default)]
pub(in crate::shell::settings_window) struct Faces {
    /// By theme id: the window drawn from the theme's palette (Default's
    /// when the theme doesn't load) and why its preview couldn't be used,
    /// when it names one.
    drawn: Vec<(String, Mini, Option<String>)>,
    /// By folder name, with what is wrong with its manifest.
    pub(in crate::shell::settings_window) unlisted: Vec<(String, String)>,
}

impl Faces {
    pub(in crate::shell::settings_window) fn read(listed: &[(String, theme::Manifest)]) -> Self {
        let Some(themes) = theme::themes_dir() else {
            return Faces::default();
        };
        let drawn = listed
            .iter()
            .filter(|(id, manifest)| {
                builtin_name(id).is_none() && theme::preview(&themes, id, manifest).is_none()
            })
            .map(
                |(id, manifest)| match theme::ThemePack::load_from(&themes, id) {
                    Ok(pack) => (
                        id.clone(),
                        mini_of(&pack.palette),
                        manifest.preview_problem(&themes.join(id)),
                    ),
                    Err(err) => (id.clone(), mini(theme::DEFAULT_ID), Some(err)),
                },
            )
            .collect();
        Faces {
            drawn,
            unlisted: theme::unlisted(&themes),
        }
    }

    /// What the cards say under them: a theme drawn for a broken preview,
    /// a folder left out, one line each.
    fn notes(&self, listed: &[(String, theme::Manifest)]) -> Vec<SharedString> {
        let drawn = self.drawn.iter().filter_map(|(id, _, problem)| {
            let problem = problem.as_ref()?;
            let name = listed.iter().find(|(listed, _)| listed == id)?;
            Some(
                t!(
                    "settingswindow2-theme-preview-drawn",
                    theme = name.1.name,
                    problem = problem
                )
                .into(),
            )
        });
        let unlisted = self.unlisted.iter().map(|(folder, problem)| {
            t!(
                "settingswindow2-theme-unlisted",
                folder = folder,
                problem = problem
            )
            .into()
        });
        drawn.chain(unlisted).collect()
    }
}

/// `color` over `under`, both straight.
fn over(color: Rgba, under: Rgba) -> Rgba {
    let mix = |c: f32, u: f32| c * color.a + u * (1. - color.a);
    Rgba {
        r: mix(color.r, under.r),
        g: mix(color.g, under.g),
        b: mix(color.b, under.b),
        a: 1.,
    }
}

impl SettingsWindow {
    pub(super) fn theme_cards(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.shell.read(cx).appearance.theme.clone();
        let current = current.as_deref().unwrap_or(theme::DEFAULT_ID);
        let themes = theme::themes_dir();
        let faces = &self.appearance.faces;
        let notes = faces.notes(&self.appearance.listed);
        let grid = div()
            .grid()
            .grid_cols(3)
            .gap(px(10.))
            .py(px(14.))
            .px(px(16.))
            .children(self.appearance.listed.iter().map(|(id, manifest)| {
                let builtin = builtin_name(id).map(|name| match id.as_str() {
                    theme::HIGH_CONTRAST_ID => {
                        (name, t!("settingswindow2-card-contrast"), &CARDS[1])
                    }
                    theme::LIGHT_ID => (name, t!("settingswindow2-card-builtin"), &CARDS[2]),
                    theme::ROBLOX_STUDIO_DARK_ID => {
                        (name, t!("settingswindow2-card-studio"), &CARDS[3])
                    }
                    theme::ROBLOX_STUDIO_LIGHT_ID => {
                        (name, t!("settingswindow2-card-studio"), &CARDS[4])
                    }
                    _ => (name, t!("settingswindow2-card-builtin"), &CARDS[0]),
                });
                let (name, sub, face) = match builtin {
                    Some((name, sub, mini)) => (
                        SharedString::from(name),
                        SharedString::from(sub),
                        Face::Drawn(mini),
                    ),
                    None => (
                        SharedString::from(manifest.name.clone()),
                        SharedString::from(format!(
                            "{} \u{b7} {}",
                            manifest.author, manifest.version
                        )),
                        match faces.drawn.iter().find(|(drawn, ..)| drawn == id) {
                            Some((_, mini, _)) => Face::Drawn(mini),
                            None => Face::Image(
                                themes
                                    .as_deref()
                                    .and_then(|dir| theme::preview(dir, id, manifest)),
                            ),
                        },
                    ),
                };
                let pick = id.clone();
                card(name, sub, face, *id == current)
                    .id(SharedString::from(format!("theme-{id}")))
                    .cursor_pointer()
                    .on_click(self.set(move |shell, cx| shell.pick_theme(&pick, cx)))
            }));
        v_flex()
            .child(grid)
            .children(notes.into_iter().map(|note| {
                text(11.5, 16.)
                    .px(px(16.))
                    .pb(px(12.))
                    .text_color(tokens::text_error())
                    .child(note)
            }))
            .into_any_element()
    }
}

/// What fills a card's window frame.
enum Face<'a> {
    Drawn(&'a Mini),
    Image(Option<std::path::PathBuf>),
}

/// A theme's card.
fn card(name: SharedString, sub: SharedString, face: Face, selected: bool) -> Div {
    let frame = v_flex()
        .h(px(84.))
        .rounded(px(6.))
        .overflow_hidden()
        .bg(tokens::dock())
        .border_1()
        .border_color(over(tokens::border(), tokens::dock()));
    let window = match face {
        Face::Drawn(mini) => drawn_window(mini),
        Face::Image(Some(path)) => frame.child(img(path).size_full().object_fit(ObjectFit::Cover)),
        Face::Image(None) => frame,
    };
    let footer = h_flex()
        .gap(px(6.))
        .px(px(2.))
        .items_center()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    text(12., 16.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tokens::text())
                        .truncate()
                        .child(name),
                )
                .child(
                    text(10.5, 14.)
                        .text_color(tokens::text2())
                        .truncate()
                        .child(sub),
                ),
        )
        .when(selected, |this| {
            this.child(
                div()
                    .text_color(tokens::check_on())
                    .child(icon("check", 14.)),
            )
        });
    v_flex()
        .min_w_0()
        .gap(px(8.))
        .p(px(8.))
        .rounded(px(8.))
        .border_1()
        .map(|this| {
            if selected {
                this.border_color(tokens::accent_line())
                    .bg(tokens::accent_soft())
            } else {
                this.border_color(over(tokens::border(), tokens::dock()))
                    .bg(tokens::dock())
            }
        })
        .child(window)
        .child(footer)
}

/// A built-in theme's mini window, drawn in its own palette.
fn drawn_window(mini: &Mini) -> Div {
    let accent = tokens::check_on();
    let body = mini.body;
    let chrome = mini.chrome;
    let bar = |color: Rgba| div().h(px(4.)).rounded(px(2.)).bg(color);
    let muted = over(
        Rgba {
            a: 0.6,
            ..mini.muted
        },
        chrome,
    );
    v_flex()
        .h(px(84.))
        .rounded(px(6.))
        .overflow_hidden()
        .bg(body)
        .border_1()
        .border_color(over(mini.line, body))
        .child(
            div()
                .h(px(12.))
                .flex_none()
                .bg(chrome)
                .border_b_1()
                .border_color(over(mini.line, chrome)),
        )
        .child(
            h_flex()
                .flex_1()
                .items_stretch()
                .child(
                    v_flex()
                        .w(px(36.))
                        .flex_none()
                        .gap(px(4.))
                        .py(px(6.))
                        .px(px(5.))
                        .bg(chrome)
                        .border_r_1()
                        .border_color(over(mini.line, chrome))
                        .child(bar(muted))
                        .child(bar(accent))
                        .child(bar(muted)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .p(px(7.))
                        .gap(px(5.))
                        .child(
                            div()
                                .w(relative(0.6))
                                .h(px(5.))
                                .rounded(px(2.))
                                .bg(mini.title),
                        )
                        .child(
                            div()
                                .h(px(24.))
                                .rounded(px(4.))
                                .bg(mini.field)
                                .border_1()
                                .border_color(over(mini.line, mini.field)),
                        )
                        .child(div().w(px(34.)).h(px(9.)).rounded(px(3.)).bg(accent)),
                ),
        )
}

/// What a built-in theme is called on its card and in the dropdown, so the
/// two never disagree; `None` for an installed theme (its manifest names it).
pub(in crate::shell::settings_window) fn builtin_name(id: &str) -> Option<&'static str> {
    match id {
        theme::DEFAULT_ID => Some(t!("settingswindow2-theme-default")),
        theme::HIGH_CONTRAST_ID => Some(t!("settingswindow2-theme-contrast")),
        theme::LIGHT_ID => Some(t!("settingswindow2-theme-light")),
        theme::ROBLOX_STUDIO_DARK_ID => Some("Roblox Studio Dark"),
        theme::ROBLOX_STUDIO_LIGHT_ID => Some("Roblox Studio Light"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::CARDS;
    use crate::theme;

    #[test]
    fn theme_cards_paint_each_built_in_themes_own_palette() {
        let ids = [
            theme::DEFAULT_ID,
            theme::HIGH_CONTRAST_ID,
            theme::LIGHT_ID,
            theme::ROBLOX_STUDIO_DARK_ID,
            theme::ROBLOX_STUDIO_LIGHT_ID,
        ];
        for (index, id) in ids.into_iter().enumerate() {
            let palette = theme::ThemePack::embedded(id).unwrap().palette;
            assert_eq!(CARDS[index].body, palette.color("dock"), "{id} body");
            assert_eq!(
                CARDS[index].field,
                palette.color("field_select"),
                "{id} field"
            );
            assert_eq!(CARDS[index].title, palette.color("text"), "{id} title");
        }
        assert_ne!(CARDS[2].body, CARDS[0].body);
    }
}
