//! Scripts on touch: the editor, and above the keyboard a row of the
//! symbols a phone keyboard hides (⇥ ( ) { } [ ] : . " = ~ # and undo),
//! completion chips over it, and a ＋ for snippets. A swipe along the
//! symbol row moves the cursor. Chips come from luau-lsp where it runs, and
//! from the script itself and Luau's keywords where it doesn't (Android).

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{EditorState, Undo};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_dom::Ref;

use crate::tokens;

use super::super::Shell;
use super::sheets::Sheet;
use super::{icon, TARGET};

/// A snippet: what it inserts, and where in it the cursor lands.
pub(super) struct Snippet {
    pub(super) label: &'static str,
    text: &'static str,
    cursor: usize,
}

const fn snippet(label: &'static str, text: &'static str, cursor: usize) -> Snippet {
    Snippet {
        label,
        text,
        cursor,
    }
}

pub(super) const SNIPPETS: [Snippet; 6] = [
    snippet("local", "local  = ", 6),
    snippet("function", "function ()\n\t\nend", 9),
    snippet("if / then", "if  then\n\t\nend", 3),
    snippet("for i =", "for i = 1, 10 do\n\t\nend", 18),
    snippet(":Connect(function()", ":Connect(function()\n\t\nend)", 21),
    snippet("game:GetService(\"\")", "game:GetService(\"\")", 17),
];

/// The symbol row, in order; `None` is undo.
const SYMBOLS: [Option<&str>; 14] = [
    Some("\t"),
    Some("("),
    Some(")"),
    Some("{"),
    Some("}"),
    Some("["),
    Some("]"),
    Some(":"),
    Some("."),
    Some("\""),
    Some("="),
    Some("~"),
    Some("#"),
    None,
];

const KEYWORDS: [&str; 22] = [
    "and", "break", "continue", "do", "else", "elseif", "end", "false", "for", "function", "if",
    "in", "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

/// Pixels of swipe along the symbol row per character the cursor moves.
const SWIPE_PER_CHAR: f32 = 14.;
const CHIPS: usize = 8;

#[derive(Default)]
pub(super) struct ScriptBar {
    /// Swipe travel not yet turned into cursor moves.
    swipe: f32,
    /// What luau-lsp answered, for this text and cursor.
    lsp: Option<(u64, usize, Vec<String>)>,
    /// The text and cursor the last request was for.
    asked: Option<(u64, usize)>,
}

/// Where the identifier the cursor is in starts.
fn word_start(text: &str, offset: usize) -> usize {
    text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_alphanumeric() || *c == '_')
        .last()
        .map_or(offset, |(i, _)| i)
}

/// Chips without a language server: keywords and the script's own names
/// that start with what's typed, nearest the cursor first.
pub(super) fn local_chips(text: &str, offset: usize) -> Vec<String> {
    let offset = offset.min(text.len());
    let start = word_start(text, offset);
    let prefix = &text[start..offset];
    if prefix.is_empty() {
        return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    let mut words: Vec<(usize, &str)> = Vec::new();
    for (at, word) in text
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .scan(0, |position, word| {
            let at = *position;
            *position += word.len() + 1;
            Some((at, word))
        })
    {
        if word.len() > prefix.len() && word.starts_with(prefix) && at != start && seen.insert(word)
        {
            words.push((at.abs_diff(offset), word));
        }
    }
    words.sort_by_key(|(distance, _)| *distance);
    let mut chips: Vec<String> = words.into_iter().map(|(_, w)| w.to_owned()).collect();
    for keyword in KEYWORDS {
        if keyword.len() > prefix.len()
            && keyword.starts_with(prefix)
            && !chips.iter().any(|c| c == keyword)
        {
            chips.push(keyword.to_owned());
        }
    }
    chips.truncate(CHIPS);
    chips
}

impl Shell {
    fn m_active_script(&self) -> Option<(Ref, Entity<EditorState>)> {
        let reference = self.scripts.tabs.active()?;
        let open = self.scripts.open.get(&reference)?;
        Some((reference, open.state.clone()))
    }

    pub(super) fn mobile_scripts(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.m_active_script().is_none() {
            return self.m_script_list(cx);
        }
        let chips = self.m_chips(window, cx);
        v_flex()
            .size_full()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.script_editor(window, cx)),
            )
            .child(self.m_accessory(chips, cx))
            .into_any_element()
    }

    /// Every script in the place, to open one.
    fn m_script_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut scripts = Vec::new();
        let mut stack = self.dom.root_refs().to_vec();
        while let Some(reference) = stack.pop() {
            let Some(instance) = self.dom.get(reference) else {
                continue;
            };
            if matches!(instance.class(), "Script" | "LocalScript" | "ModuleScript") {
                scripts.push((
                    reference,
                    instance.name().to_owned(),
                    instance.class().to_owned(),
                ));
            }
            stack.extend(instance.children().iter().rev());
        }
        if scripts.is_empty() {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .child(icon(IconName::FileCode, 32., tokens::text3()))
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(tokens::text3())
                        .child(t!("mobileui-no-scripts")),
                )
                .into_any_element();
        }
        v_flex()
            .id("m-script-list")
            .size_full()
            .overflow_y_scroll()
            .children(
                scripts
                    .into_iter()
                    .enumerate()
                    .map(|(index, (reference, name, class))| {
                        h_flex()
                            .id(("m-script", index))
                            .h(px(56.))
                            .px(px(16.))
                            .gap(px(12.))
                            .items_center()
                            .border_b_1()
                            .border_color(tokens::border())
                            .active(|this| this.bg(tokens::hover()))
                            .child(super::super::rows::class_icon(
                                crate::explorer::resolve_icon(&class, self.icon_pack()),
                            ))
                            .child(
                                v_flex().child(div().text_size(px(15.)).child(name)).child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(tokens::text3())
                                        .child(class),
                                ),
                            )
                            .on_click(cx.listener(move |shell, _, window, cx| {
                                shell.open_script(reference, window, cx)
                            }))
                    }),
            )
            .into_any_element()
    }

    /// The chips for the cursor: luau-lsp's when it answered for this very
    /// text and cursor, else the script's own words.
    fn m_chips(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<String> {
        let Some((reference, state)) = self.m_active_script() else {
            return Vec::new();
        };
        let (text, offset) = {
            let state = state.read(cx);
            (state.value().to_string(), state.cursor())
        };
        let generation = self
            .scripts
            .open
            .get(&reference)
            .map_or(0, |open| open.generation);
        if let Some((g, o, chips)) = &self.mobile.script.lsp {
            if *g == generation && *o == offset && !chips.is_empty() {
                return chips.clone();
            }
        }
        let lsp = self
            .scripts
            .open
            .get(&reference)
            .and_then(|open| open.lsp.clone());
        if let Some(document) =
            lsp.filter(|_| self.mobile.script.asked != Some((generation, offset)))
        {
            self.mobile.script.asked = Some((generation, offset));
            let rope = state.read(cx).text().clone();
            let task = gpui_kit::component::input::CompletionProvider::completions(
                &crate::script_editor::lsp::Completions(document),
                &rope,
                offset,
                lsp_types::CompletionContext {
                    trigger_kind: lsp_types::CompletionTriggerKind::INVOKED,
                    trigger_character: None,
                },
                window,
                cx,
            );
            cx.spawn(async move |shell, cx| {
                let Ok(reply) = task.await else {
                    return;
                };
                let items = match reply {
                    lsp_types::CompletionResponse::Array(items) => items,
                    lsp_types::CompletionResponse::List(list) => list.items,
                };
                let chips: Vec<String> = items
                    .into_iter()
                    .take(CHIPS)
                    .map(|item| item.label)
                    .collect();
                let _ = shell.update(cx, |shell, cx| {
                    shell.mobile.script.lsp = Some((generation, offset, chips));
                    cx.notify();
                });
            })
            .detach();
        }
        local_chips(&text, offset)
    }

    fn m_accessory(&mut self, chips: Vec<String>, cx: &mut Context<Self>) -> impl IntoElement {
        let key = |id: usize, label: &'static str| {
            div()
                .id(("m-sym", id))
                .min_w(px(40.))
                .h(px(TARGET))
                .px(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(tokens::radius_container())
                .bg(tokens::field_select())
                .active(|this| this.bg(tokens::hover()))
                .font_family(tokens::font_mono())
                .text_size(px(17.))
                .child(label)
        };
        v_flex()
            .flex_none()
            .bg(tokens::chrome())
            .border_t_1()
            .border_color(tokens::border())
            .when(!chips.is_empty(), |this| {
                this.child(
                    h_flex()
                        .id("m-chips")
                        .h(px(44.))
                        .px(px(6.))
                        .gap(px(6.))
                        .items_center()
                        .overflow_x_scroll()
                        .children(chips.into_iter().enumerate().map(|(index, chip)| {
                            div()
                                .id(("m-chip", index))
                                .h(px(36.))
                                .px(px(12.))
                                .flex()
                                .items_center()
                                .flex_none()
                                .rounded_full()
                                .bg(tokens::accent_soft())
                                .text_color(tokens::check_on())
                                .font_family(tokens::font_mono())
                                .text_size(px(14.))
                                .active(|this| this.opacity(0.8))
                                .child(chip.clone())
                                .on_click(cx.listener(move |shell, _, window, cx| {
                                    shell.m_apply_chip(&chip, window, cx)
                                }))
                        })),
                )
            })
            .child(
                h_flex()
                    .id("m-symbols")
                    .h(px(TARGET + 8.))
                    .px(px(4.))
                    .gap(px(4.))
                    .items_center()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .id("m-snippets")
                            .size(px(TARGET))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(tokens::radius_container())
                            .bg(tokens::check_on())
                            .child(icon(IconName::Plus, 20., rgb(0xffffff)))
                            .on_click(cx.listener(|shell, _, _, cx| {
                                shell.m_open_sheet(Sheet::Snippets, cx)
                            })),
                    )
                    .children(
                        SYMBOLS
                            .into_iter()
                            .enumerate()
                            .map(|(index, symbol)| match symbol {
                                Some(text) => key(index, if text == "\t" { "⇥" } else { text })
                                    .on_click(cx.listener(move |shell, _, window, cx| {
                                        shell.m_type_in_script(text, window, cx)
                                    })),
                                None => {
                                    key(index, "↶").on_click(cx.listener(|shell, _, window, cx| {
                                        if let Some((_, state)) = shell.m_active_script() {
                                            state.update(cx, |state, cx| state.focus(window, cx));
                                            window.dispatch_action(Box::new(Undo), cx);
                                        }
                                    }))
                                }
                            }),
                    )
                    .on_scroll_wheel(cx.listener(|shell, event: &ScrollWheelEvent, window, cx| {
                        let dx = f32::from(event.delta.pixel_delta(px(1.)).x);
                        shell.mobile.script.swipe += dx;
                        let chars = (shell.mobile.script.swipe / SWIPE_PER_CHAR).trunc();
                        if chars != 0. {
                            shell.mobile.script.swipe -= chars * SWIPE_PER_CHAR;
                            // The finger moving right takes the cursor right.
                            shell.m_move_script_cursor(-(chars as i64), window, cx);
                        }
                        cx.stop_propagation();
                    })),
            )
    }

    fn m_type_in_script(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, state)) = self.m_active_script() else {
            return;
        };
        let text = text.to_owned();
        state.update(cx, |state, cx| {
            state.insert(text, window, cx);
            state.focus(window, cx);
        });
    }

    fn m_move_script_cursor(&mut self, chars: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, state)) = self.m_active_script() else {
            return;
        };
        state.update(cx, |state, cx| {
            let text = state.value();
            let mut offset = state.cursor();
            for _ in 0..chars.unsigned_abs() {
                let next = if chars < 0 {
                    text[..offset]
                        .chars()
                        .next_back()
                        .map(|c| offset - c.len_utf8())
                } else {
                    text[offset..].chars().next().map(|c| offset + c.len_utf8())
                };
                match next {
                    Some(next) => offset = next,
                    None => break,
                }
            }
            state.set_selected_range(offset..offset, cx);
            state.focus(window, cx);
        });
    }

    fn m_apply_chip(&mut self, chip: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, state)) = self.m_active_script() else {
            return;
        };
        let chip = chip.to_owned();
        state.update(cx, |state, cx| {
            let offset = state.cursor();
            let start = word_start(&state.value(), offset);
            state.set_selected_range(start..offset, cx);
            state.replace(chip, window, cx);
            state.focus(window, cx);
        });
    }

    pub(super) fn insert_snippet(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some((_, state)), Some(snippet)) = (self.m_active_script(), SNIPPETS.get(index))
        else {
            return;
        };
        state.update(cx, |state, cx| {
            let start = state.cursor();
            state.insert(snippet.text, window, cx);
            let at = start + snippet.cursor;
            state.set_selected_range(at..at, cx);
            state.focus(window, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{local_chips, SNIPPETS};

    #[test]
    fn chips_come_from_the_script_and_the_keywords() {
        let text = "local playerCount = 0\nlocal playerName\nplay";
        let chips = local_chips(text, text.len());
        assert_eq!(chips, ["playerName", "playerCount"]);
        let text = "loc";
        assert_eq!(local_chips(text, 3), ["local"]);
        assert!(local_chips("x = ", 4).is_empty());
    }

    #[test]
    fn every_snippet_puts_the_cursor_where_typing_goes_next() {
        for snippet in &SNIPPETS {
            assert!(snippet.cursor <= snippet.text.len(), "{}", snippet.label);
        }
        let at = |label: &str| {
            let s = SNIPPETS.iter().find(|s| s.label == label).unwrap();
            (&s.text[..s.cursor], &s.text[s.cursor..])
        };
        assert_eq!(at("local"), ("local ", " = "));
        assert_eq!(at("function"), ("function ", "()\n\t\nend"));
        assert_eq!(at("if / then").0, "if ");
        assert_eq!(at("for i =").1, "\nend");
        assert_eq!(at(":Connect(function()").1, "\nend)");
        assert_eq!(at("game:GetService(\"\")").1, "\")");
    }
}
