//! Plugins: real Roblox Studio plugins (`.lua`/`.rbxm`/`.rbxmx` from
//! rbx-native's plugins folder and, when found, Studio's own) run through
//! `rbx_lua::plugin::PluginHost`, and rbx-native's own plugins
//! (`plugin.toml` with a Luau or WASM entry; WASM runs under `rbx_wasm`).
//!
//! Every input reaches the host through [`Shell::plugin_input`], which lends
//! it the edited place for the call (`self.dom`, or a Local Run's stash while
//! `self.dom` is the running copy) and applies the `Outcome`: the change log
//! (reflected like any other edit, one undo step for a user-initiated
//! input), the selection, Output lines, requests (undo/redo, prompts,
//! opening a script, debugger control) and UI changes.

mod built_in;
mod catalog;
mod docks;
pub(super) use catalog::{store_client, store_icons};
mod debugger_bridge;
mod discover;
mod float;
mod handles;
mod hit;
mod manager;
mod outcome;
mod overlays;
mod prompts;
mod render;
mod ribbon;
mod step;
mod wasm;
mod widgets;
pub(crate) use widgets::install_text_box_keys;

use std::collections::HashSet;
use std::time::{Duration, Instant};

use gpui_kit::*;
use rbx_dom::{Change, Ref};
use rbx_lua::plugin::{GuiEventKind, HistorySignal, Input, MouseInput, PluginHost, Ui};

use super::Shell;
use crate::command_bar::Feedback;

const POLL_INTERVAL: Duration = Duration::from_millis(30);

/// How long the plugin folders may take to read before the Output says
/// why: a plain read takes milliseconds, so this is the system asking.
const PROMPT_HINT_AFTER: Duration = Duration::from_secs(2);

const STILL_LOOKING: &str = key!("plugins-still-looking");

/// Everything the editor keeps about plugins.
#[derive(Default)]
pub(crate) struct Plugins {
    /// `None` until [`Shell::plugins_start`] ran.
    pub(super) host: Option<PluginHost>,
    /// rbx-native WASM plugins.
    pub(super) wasm: Vec<wasm::Entry>,
    /// Every plugin file/folder found, enabled or not, for the manager.
    pub(super) found: Vec<discover::Found>,
    /// The host's UI as of its last change.
    pub(super) ui: Ui,
    /// Its toolbars as the menu bar's Plugins menu last listed them.
    pub(super) menus: Vec<crate::menu_bar::PluginMenu>,
    /// The poll loop (`Input::Tick` while the host wants ticks).
    pub(super) poll: Option<Task<()>>,
    /// Set while an outcome is being applied, so the edits it reflects are
    /// not fed back to the plugins as `Input::DomChanged`.
    pub(super) applying: bool,
    /// The selection as the plugins last saw it.
    pub(super) last_selection: Vec<Ref>,
    pub(super) prompts: prompts::Prompts,
    pub(super) widgets: widgets::Widgets,
    pub(super) handles: handles::Handles,
    /// The part under the cursor in the viewport and the world point hit.
    pub(super) mouse: Option<(Ref, [f32; 3])>,
    /// The undo step plugin edits accumulate into (see `step`).
    pub(super) step: Option<step::Step>,
    /// Where the cursor last was over the 3D view (logical pixels), for
    /// `Mouse.X`/`Y` and `UserInputService:GetMouseLocation`.
    pub(super) mouse_position: Option<[f32; 2]>,
    /// The 3D view's bounds as last laid out, for `Camera.ViewportSize`.
    pub(super) view_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// The Manage Plugins dialog is open.
    pub(super) manager_open: bool,
    /// Its Installed tab's search field.
    pub(super) filter: manager::Filter,
    /// Its Popular tab: the verified catalog, search and installs.
    pub(super) catalog: catalog::Catalog,
    /// Origin of `Context::now`.
    pub(super) epoch: Option<Instant>,
    /// Plugin paths the user switched off (persisted in settings).
    pub(super) disabled: HashSet<String>,
    /// Plugins found but not run because RbxNative does their job itself
    /// (see `built_in`).
    pub(super) built_in: HashSet<std::path::PathBuf>,
    /// A dispatch's outcome is being applied: an undo it asked for tells
    /// the plugins once it is over (see `plugins_history`).
    dispatching: bool,
    history_signals: Vec<HistorySignal>,
}

impl Shell {
    /// Discovers the installed plugins (see `discover`), adds every enabled
    /// one to a fresh host (Luau/Roblox) or `wasm` list, dispatches
    /// `Input::Start`, starts the WASM ones, and starts the poll loop.
    /// Errors become Output warnings under the plugin's name; nothing here
    /// can fail the editor.
    pub(super) fn plugins_start(&mut self, cx: &mut Context<Self>) {
        let found = discover_all(manager::load_prefs().load_studio);
        self.plugins_start_found(found, cx);
    }

    /// [`Shell::plugins_start`] as the editor opens: the folders are read
    /// off the UI thread. On macOS, Studio's folder is under Documents, and
    /// the first look there from a new build waits on the system's "access
    /// your Documents folder" prompt; read on the UI thread, that froze the
    /// window (and Home's "Opening" bar) until the prompt, often hidden
    /// behind it, was found and answered. A look still waiting after a
    /// moment says so in the Output.
    pub(super) fn plugins_start_soon(&mut self, cx: &mut Context<Self>) {
        let load_studio = manager::load_prefs().load_studio;
        let found = cx.background_spawn(async move { discover_all(load_studio) });
        let slow = cx.background_executor().timer(PROMPT_HINT_AFTER);
        cx.spawn(async move |this, cx| {
            let found = futures::FutureExt::fuse(found);
            let slow = futures::FutureExt::fuse(slow);
            futures::pin_mut!(found, slow);
            let found = futures::select! {
                found = found => found,
                () = slow => {
                    let _ = this.update(cx, |shell, cx| {
                        shell.output.push_plugin(
                            t!("plugins-output-source"),
                            Feedback::Info(crate::i18n::text(STILL_LOOKING).to_owned()),
                        );
                        cx.notify();
                    });
                    found.await
                }
            };
            let _ = this.update(cx, |shell, cx| shell.plugins_start_found(found, cx));
        })
        .detach();
    }

    fn plugins_start_found(&mut self, found: Vec<discover::Found>, cx: &mut Context<Self>) {
        self.plugins.epoch.get_or_insert_with(Instant::now);
        let prefs = manager::load_prefs();
        self.plugins.disabled = prefs.disabled.iter().cloned().collect();
        let settings_dir =
            crate::settings::default_config_dir().map(|dir| dir.join("plugin-settings"));
        let mut host = PluginHost::new(self.database.clone(), settings_dir);
        host.set_permissions(self.permissions.clone());
        host.set_log_history(self.output.log_history());
        let mut wasm = Vec::new();
        self.plugins.built_in.clear();
        for plugin in &found {
            if self
                .plugins
                .disabled
                .contains(&*plugin.path.to_string_lossy())
            {
                continue;
            }
            let loaded = match plugin.kind {
                discover::Kind::Roblox | discover::Kind::NativeLuau => {
                    rbx_lua::plugin::read_source(&plugin.path).map(|source| {
                        if self.plugin_built_in(&plugin.path, &source) {
                            self.plugins.built_in.insert(plugin.path.clone());
                        } else {
                            host.add(source);
                        }
                    })
                }
                discover::Kind::NativeWasm => {
                    wasm::load(&plugin.path).map(|entry| wasm.push(entry))
                }
            };
            if let Err(message) = loaded {
                self.output
                    .push_plugin(&plugin.name, Feedback::Warning(message));
            }
        }
        self.plugins.found = found;
        self.plugins.wasm = wasm;
        self.plugins.host = Some(host);
        self.plugins.last_selection = self.selected_all().to_vec();
        self.plugin_input(Input::Start, cx);
        self.wasm_start(cx);
        self.plugins_arm_poll(cx);
        cx.notify();
    }

    /// Refreshes the manager's list after a file came or went, without
    /// touching what runs.
    fn plugins_rescan(&mut self) {
        self.plugins.found = discover_all(manager::load_prefs().load_studio);
    }

    /// Unloads everything (`Input::Unload` for each plugin) and starts again.
    pub(super) fn plugins_reload(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<_> = self
            .plugins
            .host
            .as_ref()
            .map(|host| host.plugins().into_iter().map(|p| p.id).collect())
            .unwrap_or_default();
        for id in ids {
            self.plugin_input(Input::Unload(id), cx);
        }
        self.plugins.poll = None;
        self.plugins.host = None;
        self.plugins.wasm.clear();
        self.plugins.prompts.queue.clear();
        self.plugins.ui = Ui::default();
        self.plugin_widgets_changed(cx);
        self.sync_plugin_handles(cx);
        self.plugins_start(cx);
    }

    /// Runs one input through the host. Its place edits join the open
    /// undo step (see `step`); a user input (button, action, prompt answer,
    /// widget GUI press, handle, widget closed) commits the step before and
    /// after it, so it is one step of its own, and a left press in the 3D
    /// view commits before it, its release after it. Does nothing during
    /// Play (`live_shown`) or before start.
    pub(super) fn plugin_input(&mut self, input: Input, cx: &mut Context<Self>) {
        if self.live_shown() || self.plugins.host.is_none() {
            return;
        }
        let (commit_before, commit_after) = match &input {
            Input::Gui(event) => {
                let user = !matches!(
                    event.kind,
                    GuiEventKind::Enter { .. }
                        | GuiEventKind::Leave { .. }
                        | GuiEventKind::Move { .. }
                        | GuiEventKind::Scroll { .. }
                );
                (user, user)
            }
            Input::ButtonClicked(_)
            | Input::ActionTriggered(_)
            | Input::PromptAnswered(..)
            | Input::Handle(_)
            | Input::WidgetClosed(_)
            | Input::WidgetOpened(_) => (true, true),
            Input::Mouse(MouseInput::Down(1)) => (true, false),
            Input::Mouse(MouseInput::Up(1)) => (false, true),
            _ => (false, false),
        };
        self.plugins.dispatching = true;
        if commit_before {
            self.commit_plugin_step();
            // A plugin reading a `ScriptDocument` reads the text as typed.
            self.flush_script_edits(cx);
        }
        // What the rows are still owed is read before the log below is
        // dropped; in a run, that is not the DOM they show.
        let on_show = self.play.live.local.stash().is_none();
        if on_show {
            self.sync_explorer(&[], cx);
        }
        let context = self.plugin_context();
        // Everything logged so far was already reflected; the host reports
        // its own edits in the outcome.
        let Some(host) = self.plugins.host.as_mut() else {
            return;
        };
        let mut stash = self.play.live.local.stash_mut();
        let mut outcome = {
            let dom = stash.as_mut().map_or(&mut self.dom, |s| &mut s.dom);
            dom.take_changes();
            let outcome = host.dispatch(dom, context, input);
            dom.take_changes();
            outcome
        };
        step::extend(
            &mut self.plugins.step,
            outcome.before.take(),
            &outcome.changes,
        );
        if let Some(stash) = stash {
            // The panels show the run, so there is nothing to reflect: the
            // edits and the selection are there when it stops.
            outcome.changes.clear();
            if let Some(selection) = outcome.selection.take() {
                stash.selection = selection;
            }
        }
        if on_show {
            self.trust_explorer_log(&outcome.changes);
        }
        self.apply_plugin_outcome(outcome, cx);
        self.reflect_editables(cx);
        if commit_after {
            self.commit_plugin_step();
        }
        self.plugins_arm_poll(cx);
        let owned = self
            .plugins
            .host
            .as_ref()
            .is_some_and(|host| host.active_plugin().is_some());
        self.viewport
            .update(cx, |view, _| view.set_plugin_mouse(owned));
        self.plugins.dispatching = false;
        for signal in std::mem::take(&mut self.plugins.history_signals) {
            self.plugin_input(Input::History(signal), cx);
        }
    }

    /// Pushes the open plugin undo step, if any (see `step`). Called before
    /// every other history push, undo and redo too, so the step lands below
    /// whatever comes after it.
    pub(super) fn commit_plugin_step(&mut self) {
        self.commit_plugin_step_named(None);
    }

    /// [`Shell::commit_plugin_step`] under `name`, a plugin's waypoint.
    pub(super) fn commit_plugin_step_named(&mut self, name: Option<String>) {
        let history = match self.play.live.local.stash_mut() {
            Some(stash) => &mut stash.history,
            None => &mut self.history,
        };
        if step::commit(&mut self.plugins.step, history) {
            if let Some(name) = name {
                history.name_last(name);
            }
            self.recovery.changed();
        }
    }

    /// `FinishRecording(_, Cancel)`: puts back the plugin edits that are
    /// not a step yet.
    pub(super) fn cancel_plugin_step(&mut self, cx: &mut Context<Self>) {
        let Some((before, changes)) = self.plugins.step.take().map(step::Step::into_parts) else {
            return;
        };
        match self.play.live.local.stash_mut() {
            Some(stash) => stash.dom = before,
            None => self.install(before, &changes, cx),
        }
    }

    /// Tells every plugin's `ChangeHistoryService` that the editor undid,
    /// redid or recorded something. While an outcome is being applied (a
    /// plugin's own `:Undo()`), once it is, as Studio defers these too.
    pub(super) fn plugins_history(&mut self, signal: HistorySignal, cx: &mut Context<Self>) {
        if self.plugins.dispatching {
            self.plugins.history_signals.push(signal);
        } else {
            self.plugin_input(Input::History(signal), cx);
        }
    }

    /// The 3D view's mouse for the activated plugin; a left press through
    /// its release is one undo step when the plugin edited the place.
    pub(super) fn plugin_mouse(&mut self, input: MouseInput, at: [f32; 2], cx: &mut Context<Self>) {
        self.plugins.mouse_position = Some(at);
        self.plugin_input(Input::Mouse(input), cx);
    }

    /// From `selection_changed`: `Input::SelectionChanged` when the
    /// selection differs from `last_selection`.
    pub(super) fn plugins_selection_changed(&mut self, cx: &mut Context<Self>) {
        // During a Local Run the panels select in the running copy.
        if self.play.live.local.edited().is_some()
            || self.selected_all() == self.plugins.last_selection.as_slice()
        {
            return;
        }
        self.plugins.last_selection = self.selected_all().to_vec();
        self.plugin_input(Input::SelectionChanged, cx);
    }

    /// From `reflect_changes`: `Input::DomChanged` when not `applying` and
    /// `PluginHost::watches(changes)`.
    pub(super) fn plugins_dom_changed(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        if self.plugins.applying || self.play.live.local.edited().is_some() {
            return;
        }
        let watched = self
            .plugins
            .host
            .as_ref()
            .is_some_and(|host| host.watches(changes));
        if watched {
            self.plugin_input(Input::DomChanged(changes.to_vec()), cx);
        }
    }

    /// Painted at the window root: the open prompt and the Manage Plugins
    /// dialog.
    pub(super) fn plugin_dialogs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if crate::i18n::changed(&mut self.plugins.catalog.lang) {
            if let Some(query) = &self.plugins.catalog.query {
                query.update(cx, |state, cx| {
                    state.set_placeholder(t!("plugins-search-placeholder"), window, cx)
                });
            }
        }
        let mut dialogs = Vec::new();
        dialogs.extend(self.plugin_prompt_overlay(window, cx));
        dialogs.extend(self.plugin_manager_overlay(window, cx));
        dialogs
    }

    fn plugin_context(&self) -> rbx_lua::plugin::Context {
        let stash = self.play.live.local.stash();
        // What the cursor is on in a run is the running copy's.
        let mouse = self.plugins.mouse.filter(|_| stash.is_none());
        let (undo, redo) = stash.map_or(&self.history, |stash| &stash.history).names();
        rbx_lua::plugin::Context {
            now: self.plugins_now(),
            selection: stash
                .map_or(self.selected_all(), |stash| &stash.selection)
                .to_vec(),
            debugger: self.plugin_debugger_view(),
            mouse_target: mouse.map(|(part, _)| part),
            mouse_hit: mouse.map(|(_, hit)| hit),
            user_id: self.presence_user_id(),
            mouse_position: self.plugins.mouse_position,
            viewport_size: self
                .plugins
                .view_bounds
                .get()
                .map(|b| [f32::from(b.size.width), f32::from(b.size.height)]),
            theme: match crate::theme::active().mode {
                gpui_kit::component::ThemeMode::Light => "Light",
                _ => "Dark",
            }
            .to_owned(),
            scripts: self.scripts.tabs.all().to_vec(),
            undo,
            redo,
            step_open: self.plugins.step.is_some(),
        }
    }

    fn plugins_now(&self) -> f64 {
        self.plugins
            .epoch
            .map_or(0.0, |epoch| epoch.elapsed().as_secs_f64())
    }

    /// Starts the tick loop when the host has something to tick and no loop
    /// runs; the loop ends itself once the host goes idle.
    fn plugins_arm_poll(&mut self, cx: &mut Context<Self>) {
        if self.plugins.poll.is_some() {
            return;
        }
        let now = self.plugins_now();
        if !self
            .plugins
            .host
            .as_ref()
            .is_some_and(|host| host.wants_tick(now))
        {
            return;
        }
        self.plugins.poll = Some(cx.spawn(async move |shell, cx| {
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                match shell.update(cx, |shell, cx| shell.plugins_tick(cx)) {
                    Ok(true) => {}
                    _ => break,
                }
            }
            let _ = shell.update(cx, |shell, _| shell.plugins.poll = None);
        }));
    }

    fn plugins_tick(&mut self, cx: &mut Context<Self>) -> bool {
        if self.plugins.host.is_none() {
            return false;
        }
        self.plugin_input(Input::Tick, cx);
        let now = self.plugins_now();
        self.plugins
            .host
            .as_ref()
            .is_some_and(|host| host.wants_tick(now))
    }
}

/// Every plugin in rbx-native's folder, then Studio's when `load_studio`.
fn discover_all(load_studio: bool) -> Vec<discover::Found> {
    let mut found = Vec::new();
    if let Some(dir) = discover::own_dir() {
        found.extend(discover::scan(&dir, false));
    }
    if load_studio {
        if let Some(dir) = discover::studio_dir() {
            found.extend(discover::scan(&dir, true));
        }
    }
    found
}
