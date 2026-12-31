//! The setters Settings needed that no menu had yet: each writes the value,
//! saves, and redraws, so every other place showing it follows.

use gpui_kit::*;

use crate::settings::argon::{Level, Setting, Value};
use crate::transform::{Action, SnapKind};

use super::super::Shell;

impl Shell {
    pub(in crate::shell) fn set_output_timestamps(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.output_show_timestamps = shown;
        self.save_settings();
        cx.notify();
    }

    pub(in crate::shell) fn set_offline(&mut self, on: bool, cx: &mut Context<Self>) {
        rbx_net::set_forced(on);
        self.save_settings();
        cx.notify();
    }

    /// Whether `what` (a feature that only works against Roblox) is
    /// refused because the app is offline, saying why once in Output
    /// instead of opening onto requests that can only fail.
    pub(in crate::shell) fn offline_refuses(&mut self, what: &str, cx: &mut Context<Self>) -> bool {
        let status = rbx_net::status();
        if !status.offline() {
            return false;
        }
        let reason = match status {
            rbx_net::Status::Online => "",
            rbx_net::Status::Detected => t!("settingswindow6-offline-detected"),
            rbx_net::Status::Forced | rbx_net::Status::Sealed => {
                t!("settingswindow6-offline-forced")
            }
        };
        self.output.push_warning(&t!(
            "settingswindow6-needs-roblox",
            what = what,
            reason = reason
        ));
        cx.notify();
        true
    }

    pub(in crate::shell) fn set_output_rich_text(&mut self, on: bool, cx: &mut Context<Self>) {
        self.output_rich_text = on;
        self.save_settings();
        cx.notify();
    }

    pub(in crate::shell) fn set_output_display(
        &mut self,
        display: crate::settings::OutputDisplay,
        cx: &mut Context<Self>,
    ) {
        self.output_display = display;
        self.save_settings();
        cx.notify();
    }

    pub(in crate::shell) fn set_optimize_graph_on_open(
        &mut self,
        on: bool,
        cx: &mut Context<Self>,
    ) {
        self.optimize_graph_on_open = on;
        self.save_settings();
        cx.notify();
    }

    pub(in crate::shell) fn set_output_collapsed(
        &mut self,
        collapsed: bool,
        cx: &mut Context<Self>,
    ) {
        self.output_collapsed = collapsed;
        self.save_settings();
        cx.notify();
    }

    pub(in crate::shell) fn set_snap_increment(
        &mut self,
        kind: SnapKind,
        increment: f32,
        cx: &mut Context<Self>,
    ) {
        self.transform_action(Action::SetIncrement(kind, increment), cx);
    }

    pub(in crate::shell) fn snap_increment(&self, kind: SnapKind) -> f32 {
        match kind {
            SnapKind::Translate => self.transform.translate.increment,
            SnapKind::Rotate => self.transform.rotate.increment,
        }
    }

    /// Writes `setting` at `level`, which need not be the level the Argon
    /// dock is editing.
    pub(in crate::shell) fn argon_set_at(
        &mut self,
        level: Level,
        setting: Setting,
        value: Value,
        cx: &mut Context<Self>,
    ) {
        let keys = self.argon_level_keys();
        if self.argon_settings.set(setting, value, level, &keys) {
            self.save_settings();
        }
        cx.notify();
    }

    /// Drops `level`'s own override of `setting`.
    pub(in crate::shell) fn argon_clear_at(
        &mut self,
        level: Level,
        setting: Setting,
        cx: &mut Context<Self>,
    ) {
        let keys = self.argon_level_keys();
        if self.argon_settings.clear(setting, level, &keys) {
            self.save_settings();
        }
        cx.notify();
    }

    /// Empties `level` (the dock's Restore defaults, at any level).
    pub(in crate::shell) fn argon_restore_at(&mut self, level: Level, cx: &mut Context<Self>) {
        let keys = self.argon_level_keys();
        if self.argon_settings.restore_defaults(level, &keys) {
            self.save_settings();
        }
        cx.notify();
    }

    /// The accent in force, the user's or else the theme's.
    pub(in crate::shell) fn accent(&self) -> gpui_kit::Rgba {
        crate::tokens::check_on()
    }

    /// Makes `accent` the user's own (`None` hands it back to the theme),
    /// applies it everywhere at once and remembers it.
    pub(in crate::shell) fn set_accent(
        &mut self,
        accent: Option<gpui_kit::Rgba>,
        cx: &mut Context<Self>,
    ) {
        self.appearance.accent = accent.map(crate::accent::hex);
        self.save_colors(cx);
    }

    /// One transform tool's colour, by its key (`"move"`); `None` gives it
    /// back to the theme.
    pub(in crate::shell) fn set_tool_color(
        &mut self,
        tool: &str,
        color: Option<gpui_kit::Rgba>,
        cx: &mut Context<Self>,
    ) {
        match color {
            Some(color) => {
                self.appearance
                    .tools
                    .insert(tool.to_owned(), crate::accent::hex(color));
            }
            None => {
                self.appearance.tools.remove(tool);
            }
        }
        self.save_colors(cx);
    }

    /// The UI language, everywhere at once and remembered; `None` follows
    /// the OS again.
    pub(in crate::shell) fn set_language(
        &mut self,
        language: Option<String>,
        cx: &mut Context<Self>,
    ) {
        crate::i18n::apply(language.as_deref());
        self.appearance.language = language;
        if let Err(err) = self.appearance.save_language() {
            self.output
                .push_warning(&t!("core-language-not-saved", err = err));
        }
        crate::menu_bar::refresh(
            &self.menu_bar,
            self.script_templates.extras(),
            &self.plugins.menus,
            cx,
        );
        cx.refresh_windows();
    }

    /// The ribbon's icon style, everywhere at once and remembered;
    /// `IconStyle::Theme` hands the choice back to the theme.
    pub(in crate::shell) fn set_ribbon_icons(
        &mut self,
        style: crate::ribbon_icons::IconStyle,
        cx: &mut Context<Self>,
    ) {
        self.appearance.ribbon_icons = style;
        crate::ribbon_icons::set_choice(style);
        if let Err(err) = self.appearance.save_ribbon_icons() {
            self.output
                .push_warning(&t!("settingswindow6-icon-style-not-saved", err = err));
        }
        cx.refresh_windows();
    }

    pub(in crate::shell) fn reset_tool_colors(&mut self, cx: &mut Context<Self>) {
        self.appearance.tools.clear();
        self.save_colors(cx);
    }

    fn save_colors(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = self.appearance.save_colors() {
            self.output
                .push_warning(&t!("settingswindow6-colours-not-saved", err = err));
        }
        crate::theme::apply(&self.theme, &self.appearance.overrides(), cx);
        cx.notify();
    }

    /// Switches to the installed theme `id` (`theme::DEFAULT_ID` for the
    /// built-in one). An installed theme that brings an accent of its own
    /// shows it: picking it clears the user's accent rather than copying the
    /// theme's into it, which used to leave that accent behind on every
    /// theme picked after (an accent equal to the theme being left is that
    /// leftover, and is dropped too). A preset the user picked follows the
    /// switch as the new theme's variant of it.
    pub(in crate::shell) fn pick_theme(&mut self, id: &str, cx: &mut Context<Self>) {
        let pack = match crate::theme::ThemePack::load(id) {
            Ok(pack) => pack,
            Err(err) => {
                self.output.push_warning(&t!(
                    "settingswindow6-theme-not-applied",
                    id = format!("{id:?}"),
                    err = err
                ));
                cx.notify();
                return;
            }
        };
        let builtin = crate::theme::ThemePack::builtin();
        let own = pack.palette.color("check_on");
        let leaving = crate::accent::hex(self.theme.palette.color("check_on"));
        let current = self
            .appearance
            .accent
            .as_deref()
            .and_then(crate::accent::parse_hex)
            .map(crate::accent::hex);
        let brings_own = own != builtin.palette.color("check_on") && !crate::theme::is_reserved(id);
        let leftover = current.as_deref() == Some(leaving.as_str())
            && leaving != crate::accent::hex(builtin.palette.color("check_on"));
        if brings_own || leftover {
            if self.appearance.accent.take().is_some() {
                self.warn_colors_unsaved();
            }
        } else if let Some(i) = self.appearance.accent.as_deref().and_then(|text| {
            let current = crate::accent::hex(crate::accent::parse_hex(text)?);
            let from = crate::accent::presets(&self.theme.palette);
            from.iter()
                .position(|(_, color)| crate::accent::hex(*color) == current)
        }) {
            let to = crate::accent::hex(crate::accent::presets(&pack.palette)[i].1);
            self.appearance.accent = (to != crate::accent::hex(own)).then_some(to);
            self.warn_colors_unsaved();
        }
        self.appearance.theme = (id != crate::theme::DEFAULT_ID).then(|| id.to_owned());
        if let Err(err) = self.appearance.save_theme() {
            self.output
                .push_warning(&t!("settingswindow6-theme-not-saved", err = err));
        }
        self.reload_theme(cx);
    }

    fn warn_colors_unsaved(&mut self) {
        if let Err(err) = self.appearance.save_colors() {
            self.output
                .push_warning(&t!("settingswindow6-accent-not-saved", err = err));
        }
    }

    /// Installs the theme `link` names off the UI thread, then applies it.
    /// The task is the shell's, not Settings', so closing Settings
    /// mid-download still applies the theme; a failure shows inline while
    /// Settings is open, and in Output once it has been closed. A link
    /// that isn't a GitHub repository fails at once. The download's
    /// progress shows on the Install button.
    pub(in crate::shell) fn install_theme(&mut self, link: String, cx: &mut Context<Self>) {
        use super::ThemeInstall;
        if matches!(self.theme_install, ThemeInstall::Running(_)) {
            return;
        }
        if let Err(err) = crate::theme::Source::parse(&link) {
            self.theme_install = ThemeInstall::Failed(err.into());
            cx.notify();
            return;
        }
        let progress = std::sync::Arc::new(crate::theme::Progress::default());
        self.theme_install = ThemeInstall::Running(progress.clone());
        cx.notify();
        cx.spawn(async move |shell, cx| {
            use std::sync::atomic::{AtomicBool, Ordering};
            let from = link.clone();
            let done = std::sync::Arc::new(AtomicBool::new(false));
            let finished = done.clone();
            let task = cx.background_spawn(async move {
                let result = crate::theme::install(&from, &progress);
                finished.store(true, Ordering::Release);
                result
            });
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(150))
                    .await;
                if done.load(Ordering::Acquire) {
                    break;
                }
                if shell.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
            let installed = task.await;
            let _ = shell.update(cx, |shell, cx| {
                let settings_open = shell
                    .settings_window
                    .is_some_and(|window| window.is_active(cx).is_some());
                shell.theme_install = match installed {
                    Ok((id, _)) => {
                        shell.pick_theme(&id, cx);
                        ThemeInstall::Idle
                    }
                    Err(err) if settings_open => ThemeInstall::Failed(err.into()),
                    Err(err) => {
                        shell.output.push_warning(&t!(
                            "settingswindow6-theme-not-installed",
                            link = format!("{link:?}"),
                            err = err
                        ));
                        ThemeInstall::Idle
                    }
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Deletes the installed theme `id`, switching to Default first when
    /// it is the one in use.
    pub(in crate::shell) fn uninstall_theme(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.appearance.theme.as_deref() == Some(id) {
            self.pick_theme(crate::theme::DEFAULT_ID, cx);
        }
        let removed = crate::theme::themes_dir()
            .ok_or_else(|| t!("settingswindow6-no-config-dir").to_owned())
            .and_then(|dir| crate::theme::uninstall(&dir, id));
        if let Err(err) = removed {
            self.output.push_warning(&t!(
                "settingswindow6-theme-not-uninstalled",
                id = format!("{id:?}"),
                err = err
            ));
        }
        cx.notify();
    }
}
