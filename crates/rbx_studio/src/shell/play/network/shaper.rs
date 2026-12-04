//! Starting the platform's shaper at Play and pushing applied conditions
//! to it (`rbx_play::netsim`): Linux runs the client inside its namespace,
//! macOS and Windows shape the client's UDP ports machine-wide.

use gpui_kit::*;
use rbx_play::launch::ClientOptions;
use rbx_play::netsim::NetConditions;

use super::Choice;
use crate::command_bar::Feedback;
use crate::shell::play::session::PLAY_SOURCE;
use crate::shell::Shell;

impl Shell {
    /// Sends `conditions` to the shaper the running client is in; the
    /// reason when that failed.
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    pub(super) fn network_push(&mut self, conditions: &NetConditions) -> Option<String> {
        let shaper = self.play.network.shaper.as_mut()?;
        let error = shaper.apply(conditions).err()?;
        let text = t!("play2-shaper-change-failed", error = error);
        self.output
            .push(PLAY_SOURCE, Feedback::Warning(text.clone()));
        Some(text)
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    pub(super) fn network_push(&mut self, _conditions: &NetConditions) -> Option<String> {
        None
    }

    /// The Play start's network part: with a preset applied and Sober as the
    /// launcher, the client runs inside the shaper. Anything missing leaves
    /// the launch unshaped, with the reason in Output.
    pub(in crate::shell) fn network_client_options(&mut self, options: &mut ClientOptions) {
        self.play.network.shaped_client = false;
        if self.play.network.applied.choice == Choice::Off {
            return;
        }
        match self.network_wrapper() {
            Ok(wrapper) => {
                options.wrapper = wrapper;
                self.play.network.shaped_client = true;
            }
            Err(reason) => self.output.push(
                PLAY_SOURCE,
                Feedback::Warning(t!("play2-shaper-off", reason = reason)),
            ),
        }
    }

    #[cfg(target_os = "linux")]
    fn network_wrapper(&mut self) -> Result<Vec<String>, String> {
        use rbx_play::launch::Launcher;
        use rbx_play::netsim::Shaper;
        if rbx_play::sandbox::is_flatpak() {
            return Err(t!("play2-shaper-flatpak").to_owned());
        }
        if !matches!(Launcher::detect(), Launcher::Sober | Launcher::Roseline) {
            return Err(t!("play2-shaper-no-client").to_owned());
        }
        let network = &mut self.play.network;
        if !network.shaper.as_mut().is_some_and(Shaper::alive) {
            // Dropped first, so its namespace is gone before the next starts.
            network.shaper = None;
            let program = crate::shell::play::slirp4netns::program()
                .map_err(|err| t!("play2-shaper-unpack-failed", err = err))?;
            // On the UI thread on purpose: its helpers end with the thread
            // that started them (`PR_SET_PDEATHSIG`).
            network.shaper = Some(Shaper::start(&program, false).map_err(|err| err.to_string())?);
        }
        let shaper = network.shaper.as_mut().expect("started above");
        shaper
            .apply(&network.applied.conditions)
            .map_err(|err| err.to_string())?;
        Ok(shaper.wrapper())
    }

    /// macOS and Windows shape by the client's UDP ports, machine-wide, so
    /// there is no wrapper: the shaper only has to be running (and watching
    /// for the client's ports) before the client starts.
    #[cfg(any(target_os = "macos", windows))]
    fn network_wrapper(&mut self) -> Result<Vec<String>, String> {
        use rbx_play::netsim::Shaper;
        let network = &mut self.play.network;
        if !network.shaper.as_mut().is_some_and(Shaper::alive) {
            network.shaper = None;
            let shaper = Shaper::start().map_err(|err| err.to_string())?;
            if let Some(notice) = shaper.notice() {
                self.output.push(
                    PLAY_SOURCE,
                    Feedback::Warning(t!("play2-shaper-notice", notice = notice)),
                );
            }
            self.play.network.shaper = Some(shaper);
        }
        let network = &mut self.play.network;
        let shaper = network.shaper.as_mut().expect("started above");
        shaper
            .apply(&network.applied.conditions)
            .map_err(|err| err.to_string())?;
        Ok(Vec::new())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    fn network_wrapper(&mut self) -> Result<Vec<String>, String> {
        Err(unsupported()
            .unwrap_or(t!("play2-shaper-not-supported"))
            .to_owned())
    }
}

/// Why this platform has no Network Simulator, for the tile's tooltip.
pub(in crate::shell) fn unsupported() -> Option<&'static str> {
    if cfg!(any(target_os = "linux", target_os = "macos", windows)) {
        None
    } else {
        Some(t!("play2-shaper-unsupported"))
    }
}

/// What the next shaped Play still asks for, as the footnote's sentence and
/// the tooltip's clause, or `None` once it won't ask. Windows starts its
/// elevated helper once per editor window and keeps it until the window goes;
/// macOS installs its helper once (and again after it changes).
pub(in crate::shell) fn elevation(helper_running: bool) -> Option<(&'static str, &'static str)> {
    if helper_running {
        None
    } else if cfg!(windows) {
        Some((
            t!("play2-net-footnote-first-windows"),
            t!("play2-net-needs-first-windows"),
        ))
    } else if cfg!(target_os = "macos") && !helper_current() {
        Some((
            t!("play2-net-footnote-first-macos"),
            t!("play2-net-needs-first-macos"),
        ))
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
fn helper_current() -> bool {
    rbx_play::netsim::dummynet::helper_current()
}

#[cfg(not(target_os = "macos"))]
fn helper_current() -> bool {
    false
}

/// What shaping needs on this platform, for the tile's tooltip.
pub(in crate::shell) fn prerequisite(helper_running: bool) -> Option<String> {
    let elevation = elevation(helper_running).map(|(_, clause)| clause);
    if cfg!(windows) {
        let shipped = t!("play2-net-needs-shipped");
        Some(match elevation {
            Some(e) => t!("play2-net-needs-both", shipped = shipped, first = e),
            None => shipped.to_owned(),
        })
    } else {
        elevation.map(str::to_owned)
    }
}
