//! The Remote inspector dock (Local Run beta): every `RemoteEvent`,
//! `UnreliableRemoteEvent` and `RemoteFunction` call crossing the
//! simulated link, per player and direction, with its arguments as they
//! travel, its bytes and the script line that made it; rates per remote
//! and per player; what went over Roblox's limits or got lost on a netsim
//! link. The session only logs while one of these docks shows
//! (`Store::watched`), in the running window or one of its
//! Server & Clients tabs.

mod model;

use std::collections::HashSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_lua::server::Caller;
use rbx_sim::remote_log::{Arg, Direction};

use super::chrome;
use super::layout::Panel;
use super::menu::{self, MenuId};
use super::Shell;
use crate::launcher::ui;
use crate::tokens;
use model::{Filter, Row, SPARK, UNRELIABLE_PER_SECOND};
pub(crate) use model::{Shared, Store};

/// Calls listed, the newest first.
const ROWS: usize = 300;
const SPARK_H: f32 = 14.0;
/// The picked call's argument tree, scrolled past this.
const DETAILS_H: f32 = 160.0;
/// About one call row, for the list's least height.
const ROW_H: f32 = 19.0;

#[derive(Default)]
pub(crate) struct RemoteInspectorDock {
    filter: Filter,
    /// The remote name field, made once a window can make it.
    input: Option<(Entity<InputState>, Subscription)>,
    /// The language the field's placeholder was written in.
    lang: usize,
    picked: Option<u64>,
    /// Argument tree nodes folded shut, by their path of keys.
    folded: HashSet<String>,
    /// A Server & Clients tab asked this window to open a caller's script.
    reveal: Option<Caller>,
}

fn small(text: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .text_size(tokens::text_xs())
        .text_color(tokens::text2())
        .child(text.into())
}

fn heading(text: &'static str) -> Div {
    div()
        .px(px(8.))
        .pt(px(6.))
        .text_size(tokens::text_xs())
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tokens::text3())
        .child(text)
}

fn toggle(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    ui::button(
        id,
        label,
        if on {
            ui::Weight::Primary
        } else {
            ui::Weight::Ghost
        },
        true,
    )
}

fn cell(width: f32, text: impl Into<SharedString>) -> Div {
    div()
        .w(px(width))
        .flex_none()
        .truncate()
        .text_size(tokens::text_xs())
        .child(text.into())
}

fn bytes_text(bytes: usize) -> String {
    if bytes >= 10_000 {
        t!(
            "remoteinspector-kilobytes",
            n = format!("{:.1}", bytes as f64 / 1000.0)
        )
    } else {
        t!("remoteinspector-bytes", n = bytes)
    }
}

fn short_direction(direction: Direction) -> &'static str {
    match direction {
        Direction::ToServer => "C → S",
        Direction::ToClient => "S → C",
        Direction::ToAll => t!("remoteinspector-way-all-short"),
    }
}

fn sparkline(bars: [u32; SPARK]) -> Div {
    let peak = bars.iter().copied().max().unwrap_or(0).max(1) as f32;
    h_flex()
        .h(px(SPARK_H))
        .items_end()
        .gap(px(1.))
        .children(bars.into_iter().map(move |n| {
            div()
                .w(px(2.))
                .h(px((n as f32 / peak * SPARK_H).max(if n > 0 {
                    1.0
                } else {
                    0.0
                })))
                .bg(ui::accent())
        }))
}

impl Shell {
    pub(in crate::shell) fn remote_inspector_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, Option<AnyElement>) {
        let overflow = menu::dropdown(
            self,
            MenuId::RemoteInspectorOverflow,
            chrome::dock_options_trigger(
                "remote-inspector-overflow",
                IconName::Ellipsis,
                16.,
                t!("remoteinspector-options"),
            ),
            self.move_items(Panel::RemoteInspector),
            cx,
        );
        self.ensure_remote_input(window, cx);
        let Some(shared) = self.remote_store() else {
            let empty = div()
                .p(px(12.))
                .text_size(tokens::text_sm())
                .text_color(tokens::text2())
                .child(t!("remoteinspector-empty"));
            return (
                Some(overflow.into_any_element()),
                Some(empty.into_any_element()),
            );
        };
        shared.borrow_mut().watch();
        let store = shared.borrow();
        let body = v_flex()
            .id("remote-inspector-dock")
            .size_full()
            .child(self.remote_toolbar(&store, cx))
            .child(remote_rates(&store))
            .child(self.remote_calls(&store, cx));
        (
            Some(overflow.into_any_element()),
            Some(body.into_any_element()),
        )
    }

    fn ensure_remote_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((input, _)) = &self.remote_inspector.input {
            if crate::i18n::changed(&mut self.remote_inspector.lang) {
                input.update(cx, |input, cx| {
                    input.set_placeholder(t!("remoteinspector-name-placeholder"), window, cx)
                });
            }
            return;
        }
        self.remote_inspector.lang = crate::i18n::generation();
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("remoteinspector-name-placeholder"))
        });
        let subscription = cx.subscribe(&input, |shell, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                shell.remote_inspector.filter.name = input.read(cx).value().to_string();
                cx.notify();
            }
        });
        self.remote_inspector.input = Some((input, subscription));
    }

    /// Changes the captures [`Shell::remote_store`] lends.
    fn remote_store_update(&self, change: impl FnOnce(&mut Store), cx: &mut Context<Self>) {
        if let Some(shared) = self.remote_store() {
            change(&mut shared.borrow_mut());
        }
        cx.notify();
    }

    fn remote_toolbar(&self, store: &Store, cx: &Context<Self>) -> impl IntoElement {
        let (paused, players) = (store.paused, store.players());
        let filter = &self.remote_inspector.filter;
        let player_toggle = |label: String, player: Option<String>| {
            let on = filter.player == player;
            let id = player.as_deref().unwrap_or("All players");
            toggle(SharedString::from(format!("remote-player-{id}")), label, on).on_click(
                cx.listener(move |shell, _, _, cx| {
                    shell.remote_inspector.filter.player = player.clone();
                    cx.notify();
                }),
            )
        };
        let direction_toggle = |label: &'static str, direction: Option<Direction>| {
            toggle(
                SharedString::from(format!("remote-direction-{direction:?}")),
                label,
                filter.direction == direction,
            )
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.remote_inspector.filter.direction = direction;
                cx.notify();
            }))
        };
        let separator = || div().w(px(1.)).h(px(16.)).bg(tokens::border());
        h_flex()
            .px(px(8.))
            .py(px(4.))
            .gap(px(6.))
            .items_center()
            .flex_wrap()
            .when_some(self.remote_inspector.input.as_ref(), |this, (input, _)| {
                this.child(div().w(px(180.)).child(Input::new(input).xsmall()))
            })
            .child(separator())
            .child(player_toggle(
                t!("remoteinspector-all-players").into(),
                None,
            ))
            .children(
                players
                    .into_iter()
                    .map(|p| player_toggle(p.clone(), Some(p))),
            )
            .child(separator())
            .child(direction_toggle(t!("remoteinspector-both-ways"), None))
            .child(direction_toggle("C → S", Some(Direction::ToServer)))
            .child(direction_toggle("S → C", Some(Direction::ToClient)))
            .child(direction_toggle(
                short_direction(Direction::ToAll),
                Some(Direction::ToAll),
            ))
            .child(div().flex_1())
            .child(
                toggle(
                    "remote-pause",
                    if paused {
                        t!("remoteinspector-resume")
                    } else {
                        t!("remoteinspector-pause")
                    },
                    paused,
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.remote_store_update(|store| store.paused = !store.paused, cx);
                })),
            )
            .child(
                ui::button(
                    "remote-clear",
                    t!("remoteinspector-clear"),
                    ui::Weight::Ghost,
                    true,
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.remote_inspector.picked = None;
                    shell.remote_store_update(Store::clear, cx);
                })),
            )
            .child(
                ui::button("remote-csv", "CSV", ui::Weight::Ghost, true)
                    .on_click(cx.listener(|shell, _, _, cx| shell.remote_export(false, cx))),
            )
            .child(
                ui::button("remote-json", "JSON", ui::Weight::Ghost, true)
                    .on_click(cx.listener(|shell, _, _, cx| shell.remote_export(true, cx))),
            )
    }

    fn remote_calls(&self, store: &Store, cx: &Context<Self>) -> impl IntoElement {
        let filter = &self.remote_inspector.filter;
        let picked = self.remote_inspector.picked;
        let now = store.now;
        let rows: Vec<(u64, AnyElement)> = store
            .rows()
            .rev()
            .filter(|r| filter.keeps(&r.call))
            .take(ROWS)
            .map(|row| (row.call.id, call_row(row, now, picked == Some(row.call.id))))
            .collect();
        let details = picked.and_then(|id| store.row(id)).map(|row| {
            v_flex()
                .id("remote-details")
                .flex_none()
                .max_h(px(DETAILS_H))
                .overflow_y_scroll()
                .px(px(8.))
                .pb(px(6.))
                .gap(px(1.))
                .border_t_1()
                .border_color(tokens::border())
                .child(heading(t!("remoteinspector-arguments-heading")))
                .child(small(format!(
                    "{}  ·  {}  ·  {}  ·  {}",
                    row.call.path,
                    match row.call.direction {
                        Direction::ToServer => t!("remoteinspector-way-to-server"),
                        Direction::ToClient => t!("remoteinspector-way-to-client"),
                        Direction::ToAll => t!("remoteinspector-way-to-all"),
                    },
                    bytes_text(row.call.bytes),
                    row.call
                        .caller
                        .as_ref()
                        .map(|c| format!("{}:{}", c.script, c.line))
                        .unwrap_or_else(|| t!("remoteinspector-no-script-line").into()),
                )))
                .children(arg_tree(
                    &row.call.args,
                    "",
                    0,
                    &self.remote_inspector.folded,
                    cx,
                ))
        });
        let empty = rows.is_empty();
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                h_flex()
                    .px(px(8.))
                    .gap(px(8.))
                    .text_color(tokens::text3())
                    .child(cell(54., t!("remoteinspector-column-time")))
                    .child(cell(48., t!("remoteinspector-column-way")))
                    .child(cell(130., t!("remoteinspector-column-remote")))
                    .child(cell(64., t!("remoteinspector-column-player")))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(tokens::text_xs())
                            .child(t!("remoteinspector-column-arguments")),
                    )
                    .child(cell(52., t!("remoteinspector-column-bytes")))
                    .child(cell(96., t!("remoteinspector-column-script")))
                    .child(cell(120., t!("remoteinspector-column-flag"))),
            )
            .child(
                v_flex()
                    .id("remote-calls")
                    .flex_1()
                    .min_h(px(ROW_H * 3.))
                    .overflow_y_scroll()
                    .when(empty, |this| {
                        this.child(
                            div()
                                .px(px(8.))
                                .child(small(t!("remoteinspector-no-calls"))),
                        )
                    })
                    .children(rows.into_iter().map(|(id, row)| {
                        div()
                            .id(SharedString::from(format!("remote-row-{id}")))
                            .child(row)
                            .on_click(cx.listener(move |shell, _, window, cx| {
                                shell.remote_pick(id, window, cx);
                            }))
                    })),
            )
            .children(details)
    }

    fn remote_pick(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.remote_inspector.picked = Some(id);
        let caller = self
            .remote_store()
            .and_then(|s| s.borrow().row(id).and_then(|r| r.call.caller.clone()));
        if let Some(caller) = caller {
            self.remote_reveal(caller, window, cx);
        }
        cx.notify();
    }

    /// Opens the edited place's copy of `caller`'s script at its line, in
    /// the window running the session.
    fn remote_reveal(&mut self, caller: Caller, window: &mut Window, cx: &mut Context<Self>) {
        if self.local_run_session().is_none() {
            if let Some(host) = self.play.live.local.peer.as_ref().and_then(|p| p.host()) {
                host.update(cx, |host, cx| {
                    host.remote_inspector.reveal = Some(caller);
                    cx.notify();
                });
            }
            return;
        }
        let Some(script) = self.remote_caller_script(&caller.script) else {
            self.output.push(
                "Play",
                crate::command_bar::Feedback::Warning(t!(
                    "remoteinspector-script-only-running",
                    script = caller.script
                )),
            );
            cx.notify();
            return;
        };
        let at = lsp_types::Position::new((caller.line as u32).saturating_sub(1), 0);
        self.reveal(script, lsp_types::Range::new(at, at), window, cx);
    }

    /// A tab's pick, opened here where the edited place is.
    pub(in crate::shell) fn realize_remote_reveal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(caller) = self.remote_inspector.reveal.take() {
            window.activate_window();
            self.remote_reveal(caller, window, cx);
        }
    }

    /// Saves the calls the filters keep as CSV or JSON.
    fn remote_export(&mut self, json: bool, cx: &mut Context<Self>) {
        let filter = self.remote_inspector.filter.clone();
        let Some(shared) = self.remote_store() else {
            return;
        };
        let store = shared.borrow();
        let rows: Vec<&Row> = store.rows().filter(|r| filter.keeps(&r.call)).collect();
        let text = if json {
            model::json(rows.into_iter())
        } else {
            model::csv(rows.into_iter())
        };
        let name = format!("remotes.{}", if json { "json" } else { "csv" });
        let directory = self
            .path
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| ".".into());
        let picked = cx.prompt_for_new_path(&directory, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(picked) = picked.await else {
                return;
            };
            let _ = this.update(cx, |shell, cx| {
                let feedback = match picked {
                    Ok(Some(path)) => match std::fs::write(&path, text) {
                        Ok(()) => crate::command_bar::Feedback::Info(t!(
                            "remoteinspector-exported",
                            path = path.display()
                        )),
                        Err(err) => crate::command_bar::Feedback::Error(t!(
                            "remoteinspector-write-failed",
                            path = path.display(),
                            error = err
                        )),
                    },
                    Ok(None) => return,
                    Err(err) => crate::command_bar::Feedback::Error(t!(
                        "remoteinspector-no-save-dialog",
                        error = format!("{err:#}")
                    )),
                };
                shell
                    .output
                    .push(t!("remoteinspector-output-source"), feedback);
                cx.notify();
            });
        })
        .detach();
    }
}

/// A card per remote and per player: calls and bytes a second, a
/// sparkline, and what went over a limit or got lost.
fn remote_rates(store: &Store) -> impl IntoElement {
    let now = store.now;
    let card = |name: String, rate: &model::Rate, warn: Option<String>| {
        let (calls, bytes) = rate.per_second(now);
        let over = warn.is_some();
        v_flex()
            .w(px(176.))
            .px(px(6.))
            .py(px(3.))
            .rounded(px(4.))
            .border_1()
            .border_color(if over {
                tokens::text_error()
            } else {
                tokens::border()
            })
            .child(
                h_flex()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(tokens::text_xs())
                            .child(name),
                    )
                    .child(sparkline(rate.spark(now))),
            )
            .child(small(format!("{calls}/s  ·  {}/s", bytes_text(bytes))))
            .when_some(warn, |this, warn| {
                this.child(
                    div()
                        .text_size(tokens::text_xs())
                        .text_color(tokens::text_error())
                        .child(warn),
                )
            })
    };
    let failed = store
        .rows()
        .filter(|r| r.flag(now).is_some_and(|(_, error)| error))
        .count();
    let remotes = store.by_remote.iter().map(|(path, rate)| {
        let name = path.rsplit('.').next().unwrap_or(path).to_owned();
        card(name, rate, None)
    });
    let players = store.by_player.iter().map(|(name, rate)| {
        let peak = rate.unreliable_peak();
        let warn = (peak > UNRELIABLE_PER_SECOND).then(|| {
            t!(
                "remoteinspector-unreliable-over",
                peak = peak,
                limit = UNRELIABLE_PER_SECOND
            )
        });
        card(name.clone(), rate, warn)
    });
    h_flex()
        .id("remote-rates")
        .px(px(8.))
        .pb(px(4.))
        .gap(px(6.))
        .flex_wrap()
        .max_h(px(104.))
        .overflow_y_scroll()
        .children(remotes)
        .children(players)
        .child(
            div()
                .text_size(tokens::text_xs())
                .text_color(if failed > 0 {
                    tokens::text_error()
                } else {
                    tokens::text3()
                })
                .child(tn!(failed, "remoteinspector-failed")),
        )
}

fn call_row(row: &Row, now: f64, picked: bool) -> AnyElement {
    let call = &row.call;
    let flag = row.flag(now);
    h_flex()
        .px(px(8.))
        .py(px(1.))
        .gap(px(8.))
        .when(picked, |this| this.bg(tokens::selection()))
        .hover(|this| this.bg(tokens::hover()))
        .child(cell(54., format!("{:.2}", call.time)).text_color(tokens::text2()))
        .child(cell(48., short_direction(call.direction)))
        .child(cell(
            130.,
            call.path
                .rsplit('.')
                .next()
                .unwrap_or(&call.path)
                .to_owned(),
        ))
        .child(cell(64., call.player.clone()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(tokens::text_xs())
                .text_color(tokens::text2())
                .child(row.summary()),
        )
        .child(cell(52., bytes_text(call.bytes)))
        .child(cell(96., row.caller()).text_color(ui::accent()))
        .child(match flag {
            Some((text, error)) => cell(120., text).text_color(if error {
                tokens::text_error()
            } else {
                tokens::warning()
            }),
            None => cell(120., ""),
        })
        .into_any_element()
}

/// `args` as an indented tree under `path`; a table folds open and shut.
fn arg_tree(
    args: &[Arg],
    path: &str,
    depth: usize,
    folded: &HashSet<String>,
    cx: &Context<Shell>,
) -> Vec<AnyElement> {
    let mut out = Vec::new();
    for (index, arg) in args.iter().enumerate() {
        let key = arg.key.clone().unwrap_or_else(|| format!("#{}", index + 1));
        let here = format!("{path}/{key}");
        let table = !arg.children.is_empty();
        let shut = folded.contains(&here);
        let marker = match (table, shut) {
            (false, _) => "  ",
            (true, true) => "▸ ",
            (true, false) => "▾ ",
        };
        let id = here.clone();
        out.push(
            h_flex()
                .id(SharedString::from(format!("remote-arg-{here}")))
                .pl(px(depth as f32 * 14.))
                .gap(px(6.))
                .text_size(tokens::text_xs())
                .child(format!("{marker}{key}"))
                .child(div().text_color(tokens::text3()).child(arg.kind.clone()))
                .child(div().text_color(tokens::text2()).child(arg.text.clone()))
                .when(table, |this| {
                    this.cursor_pointer()
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            let folded = &mut shell.remote_inspector.folded;
                            if !folded.remove(&id) {
                                folded.insert(id.clone());
                            }
                            cx.notify();
                        }))
                })
                .into_any_element(),
        );
        if table && !shut {
            out.extend(arg_tree(&arg.children, &here, depth + 1, folded, cx));
        }
    }
    out
}
