//! Which client Play starts: the setting ([`PlayClient`]), and what it comes
//! to right now ([`PlayClient::starts`]). The bar, the ribbon, the network
//! popover and the Play key all ask [`Shell::play_starts`], so what the
//! button says is what a click does.

use gpui_kit::{AppContext as _, Context, Window};
use rbx_play::launch::Launcher;

use super::session::{StopReason, PLAY_SOURCE};
use super::Phase;
use crate::command_bar::Feedback;
use crate::shell::Shell;

/// Settings › Files & recovery › Play client.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PlayClient {
    /// The real Roblox client when signed in, online and with one installed,
    /// Local Run otherwise.
    #[default]
    Automatic,
    LocalRun,
    /// The real Roblox client through the sandbox (Sober or Roséline on
    /// Linux), always.
    Legacy,
}

impl PlayClient {
    /// The name settings.json stores. Not "local-run": every file saved
    /// before Automatic holds that one, picked or not.
    pub(crate) fn key(self) -> &'static str {
        match self {
            PlayClient::Automatic => "automatic",
            PlayClient::LocalRun => "local",
            PlayClient::Legacy => "legacy",
        }
    }

    /// Anything unknown is the default.
    pub(crate) fn from_key(key: &str) -> PlayClient {
        match key {
            "local" => PlayClient::LocalRun,
            "legacy" => PlayClient::Legacy,
            _ => PlayClient::Automatic,
        }
    }

    pub(super) fn starts(self, asker: Asker, now: Conditions) -> Starts {
        match (self, asker) {
            (PlayClient::LocalRun, _) => Starts::Local(None),
            (PlayClient::Legacy, _) => Starts::Real,
            // An agent drives and captures a Local Run, and publishes
            // nothing nobody pressed Play for.
            (PlayClient::Automatic, Asker::Agent) => Starts::Local(None),
            (PlayClient::Automatic, Asker::Person) => {
                let why = if now.offline {
                    WhyLocal::Offline
                } else if !now.signed_in {
                    WhyLocal::SignedOut
                } else if now.installed == Some(false) {
                    WhyLocal::NoClient
                } else {
                    return Starts::Real;
                };
                Starts::Local(Some(why))
            }
        }
    }
}

/// Who pressed Play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asker {
    Person,
    /// An MCP client.
    Agent,
}

/// What Automatic goes by.
#[derive(Debug, Clone, Copy)]
pub(super) struct Conditions {
    pub(super) offline: bool,
    pub(super) signed_in: bool,
    /// `None` until the first look, which counts as installed: the start
    /// itself looks again.
    pub(super) installed: Option<bool>,
}

/// What Play starts now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::shell) enum Starts {
    Real,
    /// Local Run, and why when Automatic would rather have had the real
    /// client.
    Local(Option<WhyLocal>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::shell) enum WhyLocal {
    Offline,
    SignedOut,
    NoClient,
}

impl WhyLocal {
    /// For the Play button's tooltip and Output alike.
    fn text(self) -> &'static str {
        match self {
            WhyLocal::Offline => t!("play-local-offline"),
            WhyLocal::SignedOut => t!("play-local-signed-out"),
            WhyLocal::NoClient => t!("play-local-no-client"),
        }
    }
}

impl Starts {
    pub(in crate::shell) fn tooltip(self) -> &'static str {
        match self {
            Starts::Real => t!("ribbon-play-real-tooltip"),
            Starts::Local(None) => t!("ribbon-play-tooltip"),
            Starts::Local(Some(why)) => why.text(),
        }
    }
}

/// Whether a start that failed before the game opened goes on in Local Run:
/// only when Automatic picked the client and the network is gone since.
/// Anything Roblox itself refused stays an error.
fn goes_local(automatic: bool, offline: bool) -> bool {
    automatic && offline
}

impl Shell {
    fn play_starts_for(&self, asker: Asker) -> Starts {
        self.play.client.starts(
            asker,
            Conditions {
                offline: rbx_net::is_offline(),
                signed_in: rbx_cloud::session::current().is_some(),
                installed: self.play.client_installed,
            },
        )
    }

    /// What the Play button would start.
    pub(in crate::shell) fn play_starts(&self) -> Starts {
        self.play_starts_for(Asker::Person)
    }

    /// Whether an agent's Play is the real client, by the user's setting.
    pub(in crate::shell) fn agent_play_needs_roblox(&self) -> bool {
        self.play_starts_for(Asker::Agent) == Starts::Real
    }

    /// Play: the real client or Local Run, see [`PlayClient::starts`].
    pub(in crate::shell) fn play_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.play_start_for(Asker::Person, window, cx);
    }

    /// Play as the MCP tools start it.
    pub(in crate::shell) fn play_start_for_agent(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.play_start_for(Asker::Agent, window, cx);
    }

    fn play_start_for(&mut self, asker: Asker, window: &mut Window, cx: &mut Context<Self>) {
        if !self.local_run_can_start() {
            return;
        }
        match self.play_starts_for(asker) {
            Starts::Local(why) => self.play_local_because(why, cx),
            Starts::Real => self.play_real(window, cx),
        }
    }

    /// Local Run, saying why once when it stands in for the real client.
    fn play_local_because(&mut self, why: Option<WhyLocal>, cx: &mut Context<Self>) {
        if let Some(why) = why.filter(|why| self.play.local_said != Some(*why)) {
            self.output
                .push(PLAY_SOURCE, Feedback::Output(why.text().to_owned()));
        }
        self.play.local_said = why;
        self.play_local(cx);
    }

    /// The real client through the sandbox. Automatic looks for one first,
    /// so it never makes a sandbox or publishes with nothing to open it in.
    fn play_real(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.play.automatic = self.play.client == PlayClient::Automatic;
        if !self.play.automatic && self.offline_refuses(t!("play-real-client"), cx) {
            return;
        }
        self.play.main_window = crate::pointer_lock::window_id(window);
        self.play.window_handle = Some(window.window_handle());
        self.play.gpui_window = Some(window.window_handle().window_id());
        self.play.scale = window.scale_factor();
        if !self.play.automatic {
            return self.play_in_sandbox(cx);
        }
        self.play.attempt += 1;
        let attempt = self.play.attempt;
        self.play.phase = Phase::Starting(t!("play-step-checking"));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let installed = cx
                .background_spawn(async { Launcher::detect().installed() })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.play.client_installed = Some(installed);
                if shell.play.attempt != attempt {
                    return;
                }
                shell.play.phase = Phase::Idle;
                match installed {
                    true => {
                        shell.play.local_said = None;
                        shell.play_in_sandbox(cx);
                    }
                    false => shell.play_local_because(Some(WhyLocal::NoClient), cx),
                }
            });
        })
        .detach();
    }

    fn play_in_sandbox(&mut self, cx: &mut Context<Self>) {
        match self.play.sandbox {
            Some(_) => self.play_begin(cx),
            None => self.play_make_sandbox(cx),
        }
    }

    /// Looks for an installed client in the background, for the button's
    /// tooltip; each Automatic start looks again.
    pub(in crate::shell) fn play_look_for_client(&mut self, cx: &mut Context<Self>) {
        if self.play.client != PlayClient::Automatic || self.play.client_installed.is_some() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let installed = cx
                .background_spawn(async { Launcher::detect().installed() })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.play.client_installed.get_or_insert(installed);
                cx.notify();
            });
        })
        .detach();
    }

    /// A start that failed before the game opened: an error, or a Local Run
    /// when Automatic picked the client and the network went away under it
    /// (`goes_local`). `account` opens the sandbox's setting with an error.
    pub(super) fn play_start_failed(
        &mut self,
        reason: StopReason,
        account: bool,
        cx: &mut Context<Self>,
    ) {
        let (attempt, automatic) = (self.play.attempt, self.play.automatic);
        cx.spawn(async move |this, cx| {
            // Asked now: the last answer may be two minutes old.
            let offline = automatic
                && cx
                    .background_spawn(async { rbx_net::probe().offline() })
                    .await;
            let _ = this.update(cx, |shell, cx| {
                if shell.play.attempt != attempt {
                    return;
                }
                if goes_local(automatic, offline) {
                    shell.play_stop(StopReason::LocalInstead, cx);
                    shell.play_local(cx);
                    return;
                }
                shell.play_stop(reason, cx);
                if account {
                    shell.open_settings_on("account", cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const READY: Conditions = Conditions {
        offline: false,
        signed_in: true,
        installed: Some(true),
    };

    #[test]
    fn automatic_plays_in_roblox_when_everything_is_there() {
        let person = |now| PlayClient::Automatic.starts(Asker::Person, now);
        assert_eq!(person(READY), Starts::Real);
        // Not looked for yet: the start looks before it publishes.
        let installed = None;
        assert_eq!(person(Conditions { installed, ..READY }), Starts::Real);
        for (now, why) in [
            (
                Conditions {
                    offline: true,
                    ..READY
                },
                WhyLocal::Offline,
            ),
            (
                Conditions {
                    signed_in: false,
                    ..READY
                },
                WhyLocal::SignedOut,
            ),
            (
                Conditions {
                    installed: Some(false),
                    ..READY
                },
                WhyLocal::NoClient,
            ),
        ] {
            assert_eq!(person(now), Starts::Local(Some(why)));
        }
    }

    /// Being offline explains the most, so it is the reason given.
    #[test]
    fn with_nothing_there_offline_is_the_reason() {
        let nothing = Conditions {
            offline: true,
            signed_in: false,
            installed: Some(false),
        };
        assert_eq!(
            PlayClient::Automatic.starts(Asker::Person, nothing),
            Starts::Local(Some(WhyLocal::Offline))
        );
    }

    #[test]
    fn an_agent_plays_in_roblox_only_when_the_setting_says_so() {
        let agent = |client: PlayClient| client.starts(Asker::Agent, READY);
        assert_eq!(agent(PlayClient::Automatic), Starts::Local(None));
        assert_eq!(agent(PlayClient::LocalRun), Starts::Local(None));
        assert_eq!(agent(PlayClient::Legacy), Starts::Real);
    }

    #[test]
    fn a_chosen_client_is_kept_whatever_the_conditions() {
        let nothing = Conditions {
            offline: true,
            signed_in: false,
            installed: Some(false),
        };
        for now in [READY, nothing] {
            let person = |client: PlayClient| client.starts(Asker::Person, now);
            assert_eq!(person(PlayClient::LocalRun), Starts::Local(None));
            assert_eq!(person(PlayClient::Legacy), Starts::Real);
        }
    }

    #[test]
    fn only_automatic_without_a_network_goes_on_in_local_run() {
        assert!(goes_local(true, true));
        assert!(!goes_local(true, false), "a refused publish is an error");
        assert!(!goes_local(false, true), "Real Roblox was asked for");
    }

    #[test]
    fn keys_round_trip_and_the_old_one_is_automatic() {
        for client in [
            PlayClient::Automatic,
            PlayClient::LocalRun,
            PlayClient::Legacy,
        ] {
            assert_eq!(PlayClient::from_key(client.key()), client);
        }
        assert_eq!(PlayClient::from_key("local-run"), PlayClient::Automatic);
    }
}
