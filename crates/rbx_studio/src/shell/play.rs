//! The legacy Play client, kept until 1.0.0: Play starts Local Run
//! (`shell::local_run`) unless Settings › Files & recovery › Play client picks
//! the real Roblox client ([`PlayClient::Legacy`]).
//!
//! Play/Test without Roblox Studio (`docs/research/play-sandbox/README.md`,
//! live-tested 2026-10-14): publish a probed copy of the place over the
//! user's private sandbox, open it in the Roblox client (Sober on Linux, or
//! Roséline when Sober is missing or can't join games),
//! embed that window frameless in the viewport, and stream the game's
//! output back through a tunnel.
//!
//! Start (`play_start`), each step shown as `Phase::Starting(step)`:
//! 1. No sandbox → Output error "Choose a sandbox place in Settings ›
//!    Account first." and `open_settings`; stop.
//! 2. `Launcher::detect().client_running()` → set `confirm_close` and show
//!    `play_dialog` ("Roblox is already running" / "Play closes it and
//!    starts your test." / [Cancel] [Close and Play]); Close and Play calls
//!    `close_running_client` on a background task, then continues.
//! 3. The always-open link: the first Play starts a `ChannelServer`
//!    (`DEFAULT_HOLD`) and a cloudflared `Tunnel` (the bundled binary, see
//!    `play::cloudflared`; `$RBX_CLOUDFLARED` overrides it), waits `DNS_SETTLE`, then GETs
//!    `<url>/healthz` with the token until 200 (60 s budget). Kept in
//!    `Play::link` until the app quits; later Plays only `rotate_token`.
//! 4. `session::prepare` on a background task with a fresh `Token`, a
//!    session id `play-<unix ms>`, and the tunnel URL; its warnings go to
//!    Output as `Feedback::Warning`.
//! 5. Publish with `rbx_cloud::Client::publish_place(…, Published)`
//!    (signed in, as Studio's Publish to Roblox), then rename the sandbox place to
//!    `copy_name::render(template, place name)` when that differs from the
//!    name applied earlier this session, except that the sandbox Play made
//!    keeps "RbxNative Sandbox"; a failed rename only warns.
//! 6. Launch `ClientProcess::spawn_with(launcher, &join_uri(place, session),
//!    &play_client_options())`,
//!    after reading `Embedded::existing_clients()` (Linux) to ignore.
//! 7. Linux with an `embed_target`: `Embedded::attach(target.window,
//!    target.rect, &ignore, 90 s, give_up)` on a background task; on
//!    `NotFound` the client simply stays in its own window (Output warning).
//!    The client saying it can't join games (`StopReason::Unavailable`) or
//!    exiting first (`StopReason::ClosedEarly`) stops the Play there, except
//!    that Sober saying so hands the test to `Launcher::fallback` (Roséline)
//!    when it is installed, back at step 6, and later Plays start there.
//! 8. `Phase::Running`; a poll task every `POLL` drains `channel.events()`
//!    into Output via `session::feedback_for`, records `job_id` from
//!    `Hello`, applies `session::follow` (a teleport keeps the Play and
//!    resyncs the views in the next server), checks `client.unavailable()`,
//!    `client.exited()` and
//!    `embedded.alive()`, and moves the embedded window when the
//!    `embed_target` rect changed.
//!
//! Stop (`play_stop`): drops the session (kills the client when the
//! launcher tracks it, releases the embedded window), keeps the link,
//! writes `reason.message()` to Output, back to `Phase::Idle`. Any start
//! step failing stops with `StopReason::Failed`.

mod client_options;
pub(in crate::shell) mod cloudflared;
pub(crate) mod copy_name;
pub(crate) mod debug;
pub(crate) mod live;
#[cfg(target_os = "macos")]
mod mac;
pub(in crate::shell) mod network;
mod panel;
mod server_authority;
pub(crate) mod session;
#[cfg(target_os = "linux")]
mod slirp4netns;
mod veil;

use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui_kit::*;
use rbx_cloud::{Client, PlaceUpdate, PublishMode};
use rbx_play::channel::{ChannelServer, DEFAULT_HOLD};
#[cfg(any(target_os = "linux", windows))]
use rbx_play::embed::EmbedError;
use rbx_play::inject::ProbeConfig;
#[cfg(any(target_os = "linux", windows))]
use rbx_play::launch::ClientWatch;
use rbx_play::launch::{join_server_uri, join_uri, ClientProcess, Launcher};
use rbx_play::protocol::{Side, Token, Uplink, TOKEN_HEADER};
use rbx_play::tunnel::{Tunnel, TunnelProvider};

use super::{play_sandbox, Shell};
use crate::command_bar::Feedback;
use crate::launcher::ui::{self, Weight};
use crate::settings::PlaySandbox;
use session::{StopReason, PLAY_SOURCE};

/// Event/health poll interval while running.
pub(super) const POLL: Duration = Duration::from_millis(100);
/// Wait after cloudflared prints its URL before the first lookup: an
/// earlier one caches "no such host" for about a minute (live-tested).
pub(super) const DNS_SETTLE: Duration = Duration::from_secs(10);

const TUNNEL_TIMEOUT: Duration = Duration::from_secs(60);
const HEALTH_BUDGET: Duration = Duration::from_secs(60);
const HEALTH_RETRY: Duration = Duration::from_secs(1);
#[cfg(any(target_os = "linux", windows))]
const EMBED_TIMEOUT: Duration = Duration::from_secs(90);

/// Where the viewport is, for embedding: the native window it is drawn in
/// (X11 id or `HWND`) and its rect there in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EmbedTarget {
    pub(crate) window: crate::pointer_lock::WindowId,
    pub(crate) rect: session::rbx_play_rect::Rect,
    /// Corner radius to cut, in physical pixels: a simulated device's
    /// rounded screen, 0 for the whole panel.
    pub(crate) corner: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Phase {
    Idle,
    /// A start step in progress, e.g. "Opening the tunnel…",
    /// "Publishing to the sandbox…", "Starting Roblox…".
    Starting(&'static str),
    Running,
}

/// What Play, the Test tab's main tile, starts. Local Run is the default;
/// the real Roblox client through the sandbox (Sober or Roséline on Linux)
/// stays as the legacy choice until 1.0.0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PlayClient {
    #[default]
    LocalRun,
    Legacy,
}

impl PlayClient {
    /// The name settings.json stores.
    pub(crate) fn key(self) -> &'static str {
        match self {
            PlayClient::LocalRun => "local-run",
            PlayClient::Legacy => "legacy",
        }
    }

    /// Anything unknown is the default.
    pub(crate) fn from_key(key: &str) -> PlayClient {
        match key {
            "legacy" => PlayClient::Legacy,
            _ => PlayClient::LocalRun,
        }
    }
}

/// The channel and the tunnel to it, open from the first Play until quit.
struct Link {
    channel: Rc<ChannelServer>,
    _tunnel: Tunnel,
    url: String,
}

/// One running Play.
struct Session {
    _token: Token,
    #[cfg(any(target_os = "linux", windows))]
    embedded: Option<rbx_play::embed::Embedded>,
    /// Gives the embedded client the keyboard when it is clicked.
    #[cfg(any(target_os = "linux", windows))]
    focus: Option<rbx_play::embed::FocusFollow>,
    client: ClientProcess,
    presence: session::Presence,
    last_rect: Option<session::rbx_play_rect::Rect>,
    /// The last `CommandBody::Pointer` sent.
    #[cfg(any(target_os = "linux", windows))]
    pointer_inside: Option<bool>,
    /// `EmbedTarget::corner` of `last_rect`. Only an embedded client has
    /// corners to cut.
    #[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
    corner: u32,
    /// The embedded window is hidden because another document (Scripts,
    /// UI Editor, Animation) took the room the 3D view had.
    #[cfg(any(target_os = "linux", windows))]
    hidden: bool,
}

/// The latest `Uplink::Stats` of each side, shown in the Test ribbon.
#[derive(Debug, Default)]
pub(super) struct PlayStats {
    pub(super) server: Option<rbx_play::protocol::Metrics>,
    pub(super) client: Option<rbx_play::protocol::Metrics>,
}

pub(super) struct Play {
    /// The chosen sandbox; persisted in settings.
    pub(super) sandbox: Option<PlaySandbox>,
    /// The name template for the sandbox while it runs a test (see
    /// `copy_name`); persisted in settings.
    pub(super) copy_name: String,
    /// What Play starts; persisted in settings.
    pub(super) client: PlayClient,
    /// The real client stays in a window of its own instead of being
    /// embedded in the 3D view (Linux, Windows) or going full screen
    /// (macOS); persisted in settings.
    pub(super) own_window: bool,
    /// The last test-copy name applied to the sandbox this session.
    named: Option<String>,
    pub(super) phase: Phase,
    /// The "Roblox is already running" question is showing.
    pub(super) confirm_close: bool,
    /// Play just made the sandbox experience and says so once.
    sandbox_notice: bool,
    /// Output already said which sandbox Play publishes to this session.
    origin_said: bool,
    /// The editor window Play was pressed in (X11 id or `HWND`); the client
    /// is embedded there, over the 3D view.
    main_window: Option<crate::pointer_lock::WindowId>,
    /// The same window as GPUI knows it, for `gpui_base::occlusion`.
    gpui_window: Option<gpui_kit::WindowId>,
    /// The running server's `game.JobId`, once its hello arrived.
    pub(super) job_id: Option<String>,
    /// What the bar's Play button starts (`play_bar`).
    pub(super) mode: super::play_bar::TestMode,
    /// The Client/Server views of the running game (`play::live`).
    pub(super) live: live::Live,
    /// The scripts debugged in this test (`play::debug`).
    pub(super) debug: debug::PlayDebug,
    /// The Network Simulator (`play::network`).
    pub(super) network: network::NetworkSim,
    /// The window Play was pressed in, for work that needs a `Window` from
    /// the poll (opening a script where the game paused).
    window_handle: Option<AnyWindowHandle>,
    /// Each side's performance, as last reported.
    pub(super) stats: PlayStats,
    /// The window's scale factor when Play was pressed, to turn popups'
    /// logical bounds into the embedded window's device pixels.
    scale: f32,
    /// The holes last cut out of the embedded window (`play_update_holes`).
    #[cfg(any(target_os = "linux", windows))]
    holes: Vec<rbx_play::embed::Rect>,
    link: Option<Link>,
    session: Option<Session>,
    poll: Option<Task<()>>,
    /// Bumped by every start and stop, so a start chain still in flight
    /// notices it was cancelled.
    attempt: u64,
    /// The launcher detected for the start waiting on `confirm_close`.
    pending_launcher: Option<Launcher>,
    /// Sober said it can't join games during this run of the editor and
    /// Roséline took over; later Plays go straight to Roséline.
    sober_down: bool,
    /// The window `RBX_PLAY_EMBED_TEST` embedded, once attached.
    #[cfg(windows)]
    embed_test: Option<EmbedTest>,
}

/// `Shell::play_embed_test`'s window, kept where `play_update_holes` finds
/// it like a running session's.
#[cfg(windows)]
struct EmbedTest {
    embedded: rbx_play::embed::Embedded,
    rect: session::rbx_play_rect::Rect,
    corner: u32,
}

impl Play {
    pub(super) fn new(
        sandbox: Option<PlaySandbox>,
        copy_name: String,
        client: PlayClient,
        own_window: bool,
        network_presets: Vec<crate::settings::SavedNetworkPreset>,
    ) -> Self {
        Play {
            network: network::NetworkSim::new(network_presets),
            sandbox,
            copy_name,
            client,
            own_window,
            named: None,
            phase: Phase::Idle,
            confirm_close: false,
            sandbox_notice: false,
            origin_said: false,
            main_window: None,
            gpui_window: None,
            mode: Default::default(),
            live: live::Live::new(),
            debug: debug::PlayDebug::default(),
            window_handle: None,
            stats: PlayStats::default(),
            scale: 1.0,
            #[cfg(any(target_os = "linux", windows))]
            holes: Vec::new(),
            job_id: None,
            link: None,
            session: None,
            poll: None,
            attempt: 0,
            pending_launcher: None,
            sober_down: false,
            #[cfg(windows)]
            embed_test: None,
        }
    }
}

/// Sets the shown step; false when this start was cancelled.
fn step(this: &WeakEntity<Shell>, cx: &mut AsyncApp, attempt: u64, step: &'static str) -> bool {
    this.update(cx, |shell, cx| {
        if shell.play.attempt != attempt {
            return false;
        }
        shell.play.phase = Phase::Starting(step);
        cx.notify();
        true
    })
    .unwrap_or(false)
}

/// Installs a newer build of the client if there is one. A failed update
/// doesn't stop Play: the installed build may run fine. False when this
/// attempt was cancelled.
async fn keep_client_current(
    this: &WeakEntity<Shell>,
    cx: &mut AsyncApp,
    attempt: u64,
    launcher: Launcher,
) -> bool {
    if !cx
        .background_spawn(async move { launcher.update_available() })
        .await
    {
        return true;
    }
    if !step(this, cx, attempt, launcher.updating_step()) {
        return false;
    }
    let updated = cx.background_spawn(async move { launcher.update() }).await;
    let name = launcher.name();
    this.update(cx, |shell, cx| {
        if shell.play.attempt != attempt {
            return false;
        }
        shell.output.push(
            PLAY_SOURCE,
            match updated {
                Ok(()) => Feedback::Output(t!("play-client-updated", name = name)),
                Err(why) => {
                    Feedback::Warning(t!("play-client-update-failed", name = name, why = why))
                }
            },
        );
        cx.notify();
        true
    })
    .unwrap_or(false)
}

fn fail(this: &WeakEntity<Shell>, cx: &mut AsyncApp, attempt: u64, text: String) {
    stop_starting(this, cx, attempt, StopReason::Failed(text));
}

fn stop_starting(this: &WeakEntity<Shell>, cx: &mut AsyncApp, attempt: u64, reason: StopReason) {
    let _ = this.update(cx, |shell, cx| {
        if shell.play.attempt == attempt {
            shell.play_stop(reason, cx);
        }
    });
}

/// Why waiting for the client's window is pointless: it said it can't join
/// games (Sober), or it is already gone (on Windows: no Roblox process left,
/// e.g. its launcher failed with its own error dialog).
#[cfg(any(target_os = "linux", windows))]
fn embed_give_up(watch: &ClientWatch) -> Option<EmbedError> {
    if let Some(why) = watch.unavailable() {
        return Some(EmbedError::Unavailable(why));
    }
    watch.exited().then_some(EmbedError::ClientExited)
}

/// Blocking: GETs `/healthz` until it answers 200 or the budget runs out.
fn wait_healthy(url: &str, token: &str) -> bool {
    let deadline = Instant::now() + HEALTH_BUDGET;
    loop {
        if rbx_net::agent()
            .get(url)
            .header(TOKEN_HEADER, token)
            .call()
            .is_ok()
        {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(HEALTH_RETRY);
    }
}

fn session_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("play-{millis}")
}

impl Shell {
    /// Play: Local Run, or the legacy client when Settings picks it.
    pub(in crate::shell) fn play_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.play.client {
            PlayClient::LocalRun => self.play_local(cx),
            PlayClient::Legacy => self.legacy_play_start(window, cx),
        }
    }

    /// The legacy client's Play (Sober / Roséline through the sandbox).
    fn legacy_play_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.play.phase != Phase::Idle || self.offline_refuses(t!("play-real-client"), cx) {
            return;
        }
        self.play.main_window = crate::pointer_lock::window_id(window);
        self.play.window_handle = Some(window.window_handle());
        self.play.gpui_window = Some(window.window_handle().window_id());
        self.play.scale = window.scale_factor();
        if self.play.sandbox.is_none() {
            self.play_make_sandbox(cx);
            return;
        }
        self.play_begin(cx);
    }

    /// No sandbox chosen: finds or makes "RbxNative Sandbox", then carries on.
    fn play_make_sandbox(&mut self, cx: &mut Context<Self>) {
        self.play.attempt += 1;
        let attempt = self.play.attempt;
        self.play.phase = Phase::Starting(t!("play-step-sandbox"));
        cx.notify();
        let session = self.roblox_session();
        cx.spawn(async move |this, cx| {
            let made = cx
                .background_spawn(async move { play_sandbox::provision(session) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if shell.play.attempt != attempt {
                    return;
                }
                match made {
                    Ok(made) => {
                        shell.set_play_sandbox(Some(made.sandbox), cx);
                        if let Some(warning) = made.warning {
                            shell.output.push(PLAY_SOURCE, Feedback::Warning(warning));
                        }
                        // Logged too: the dialog can be hidden behind a
                        // Roblox window and missed.
                        if made.created {
                            shell.play.origin_said = true;
                            shell.output.push(
                                PLAY_SOURCE,
                                Feedback::Output(t!(
                                    "play-sandbox-made",
                                    name = play_sandbox::NAME,
                                    setting = play_sandbox::SETTING
                                )),
                            );
                        }
                        shell.play.sandbox_notice = made.created;
                        shell.play.phase = Phase::Idle;
                        shell.play_begin(cx);
                    }
                    Err(text) => {
                        shell.play_stop(StopReason::Failed(text), cx);
                        shell.open_settings_on("account", cx);
                    }
                }
            });
        })
        .detach();
    }

    fn play_begin(&mut self, cx: &mut Context<Self>) {
        if let Some(sandbox) = self.play.sandbox.filter(|_| !self.play.origin_said) {
            self.play.origin_said = true;
            self.output
                .push(PLAY_SOURCE, Feedback::Output(play_sandbox::origin(sandbox)));
        }
        self.play.attempt += 1;
        let attempt = self.play.attempt;
        self.play.phase = Phase::Starting(t!("play-step-checking"));
        cx.notify();
        let sober_down = self.play.sober_down;
        cx.spawn(async move |this, cx| {
            let launcher = cx
                .background_spawn(async move {
                    let launcher = Launcher::detect();
                    match sober_down {
                        true => launcher.fallback().unwrap_or(launcher),
                        false => launcher,
                    }
                })
                .await;
            if !keep_client_current(&this, cx, attempt, launcher).await {
                return;
            }
            let running = cx
                .background_spawn(async move { launcher.client_running() })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if shell.play.attempt != attempt {
                    return;
                }
                if running {
                    shell.play.pending_launcher = Some(launcher);
                    shell.play.confirm_close = true;
                    crate::activity::info("dialog opened: Roblox is already running");
                    cx.notify();
                } else {
                    shell.play_continue(launcher, false, cx);
                }
            });
        })
        .detach();
    }

    fn play_cancel_close(&mut self, cx: &mut Context<Self>) {
        if self.play.confirm_close {
            crate::activity::info("dialog closed: Roblox is already running (Cancel)");
        }
        self.play.confirm_close = false;
        self.play.pending_launcher = None;
        self.play.attempt += 1;
        self.play.phase = Phase::Idle;
        self.device_play_changed(cx);
        cx.notify();
    }

    fn play_close_and_continue(&mut self, cx: &mut Context<Self>) {
        if self.play.confirm_close {
            crate::activity::info("dialog closed: Roblox is already running (Close and Play)");
        }
        self.play.confirm_close = false;
        match self.play.pending_launcher.take() {
            Some(launcher) => self.play_continue(launcher, true, cx),
            None => cx.notify(),
        }
    }

    /// Steps 3 to 8 of the module doc.
    fn play_continue(&mut self, launcher: Launcher, close_first: bool, cx: &mut Context<Self>) {
        // Here rather than at the click: a start the user cancels at
        // "Roblox is already running" never started.
        crate::activity::info("Play starting (real client)");
        let attempt = self.play.attempt;
        let Some(sandbox) = self.play.sandbox else {
            return self.play_stop(
                StopReason::Failed(t!("play-fail-no-sandbox").to_owned()),
                cx,
            );
        };
        let token = Token::random();
        let (fresh, known_url) = match &self.play.link {
            Some(link) => {
                link.channel.rotate_token(token.clone());
                // Whatever an earlier session left unread is not this one's.
                while link.channel.events().try_recv().is_ok() {}
                (None, link.url.clone())
            }
            None => match ChannelServer::start(token.clone(), DEFAULT_HOLD) {
                Ok(channel) => (Some(Rc::new(channel)), String::new()),
                Err(err) => {
                    return self
                        .play_stop(StopReason::Failed(t!("play-fail-channel", err = err)), cx);
                }
            },
        };
        let template = self.play.copy_name.clone();
        let named = self.play.named.clone().unwrap_or_default();
        let title = self.title.to_string();
        let place_name = [".rbxlx", ".rbxl", ".rbxm"]
            .iter()
            .find_map(|ext| title.strip_suffix(ext))
            .unwrap_or(&title)
            .to_owned();
        let dom = self.dom.clone();
        let debug_requests = self.play_debug_requests();
        let record_hz = self.playtests.rate_hz;
        let device = self.device_probe(cx);
        self.playtests_session_start();
        cx.spawn(async move |this, cx| {
            if close_first {
                if !step(&this, cx, attempt, t!("play-step-closing")) {
                    return;
                }
                let closed = cx
                    .background_spawn(async move { launcher.close_running_client() })
                    .await;
                if let Err(err) = closed {
                    return fail(&this, cx, attempt, t!("play-fail-close", err = err));
                }
            }

            let base_url = match fresh {
                Some(channel) => {
                    if !step(&this, cx, attempt, t!("play-step-tunnel-open")) {
                        return;
                    }
                    let port = channel.port();
                    let started = cx
                        .background_spawn(async move {
                            let binary = cloudflared::program()
                                .map_err(|err| t!("play-fail-cloudflared", err = err))?;
                            TunnelProvider::Cloudflared { binary }
                                .start_gated(port, TUNNEL_TIMEOUT, &cloudflared::cooldown())
                                .map_err(|err| err.to_string())
                        })
                        .await;
                    let tunnel = match started {
                        Ok(tunnel) => tunnel,
                        Err(err) => return fail(&this, cx, attempt, format!("{err}.")),
                    };
                    let url = tunnel.public_url.trim_end_matches('/').to_owned();
                    if !step(&this, cx, attempt, t!("play-step-tunnel-wait")) {
                        return;
                    }
                    cx.background_executor().timer(DNS_SETTLE).await;
                    let health = format!("{url}/healthz");
                    let presented = token.as_str().to_owned();
                    let healthy = cx
                        .background_spawn(async move { wait_healthy(&health, &presented) })
                        .await;
                    if !healthy {
                        return fail(
                            &this,
                            cx,
                            attempt,
                            t!("play-fail-tunnel-timeout").to_owned(),
                        );
                    }
                    let link = Link {
                        channel,
                        _tunnel: tunnel,
                        url: url.clone(),
                    };
                    let stored = this.update(cx, |shell, _| {
                        if shell.play.link.is_none() {
                            shell.play.link = Some(link);
                        }
                    });
                    if stored.is_err() {
                        return;
                    }
                    url
                }
                None => known_url,
            };

            if !step(&this, cx, attempt, t!("play-step-preparing")) {
                return;
            }
            let session = session_id();
            let probe = ProbeConfig {
                base_url,
                token: token.as_str().to_owned(),
                session: session.clone(),
                device,
                panel_theme: panel::ENABLED.then(panel::theme),
            };
            let prepared = match cx
                .background_spawn(async move {
                    session::prepare(&dom, &probe, &debug_requests, record_hz)
                })
                .await
            {
                Ok(prepared) => prepared,
                Err(text) => return fail(&this, cx, attempt, text),
            };
            let warnings = prepared.warnings.clone();
            let debugged = prepared.debug.clone();
            let _ = this.update(cx, |shell, cx| {
                shell.play.debug.pending = debugged;
                for warning in warnings {
                    shell.output.push(PLAY_SOURCE, Feedback::Warning(warning));
                }
                cx.notify();
            });

            if !step(&this, cx, attempt, t!("play-step-publishing")) {
                return;
            }
            let (universe_id, place_id) = (sandbox.universe_id, sandbox.place_id);
            let wanted = copy_name::render(&template, &place_name).filter(|name| *name != named);
            let published = cx
                .background_spawn(async move {
                    let client = Client::signed_in();
                    client
                        .publish_place(place_id, &prepared.bytes, PublishMode::Published)
                        .map_err(|err| t!("play-fail-publish", err = err))?;
                    // A server from an earlier Play still runs the old probe,
                    // whose token no longer opens the channel; joining it
                    // would be a session that never reports.
                    let restart = client
                        .restart_servers(universe_id, true)
                        .err()
                        .map(|err| t!("play-restart-failed", err = err));
                    // The sandbox Play made for the user keeps its own name
                    // (and gets it back if an older build renamed it).
                    let wanted = wanted.and_then(|name| match client.universe(universe_id) {
                        Ok(universe) if play_sandbox::is_made(&universe.description) => {
                            (universe.display_name != play_sandbox::NAME)
                                .then(|| play_sandbox::NAME.to_owned())
                        }
                        _ => Some(name),
                    });
                    let rename = wanted.map(|name| {
                        let update = PlaceUpdate {
                            display_name: Some(name.clone()),
                            ..Default::default()
                        };
                        match client.update_place_settings(universe_id, place_id, &update) {
                            Ok(_) => Ok(name),
                            Err(err) => {
                                let why = t!("play-rename-scope");
                                Err(t!("play-rename-failed", name = name, err = err, why = why))
                            }
                        }
                    });
                    Ok((restart, rename))
                })
                .await;
            let (restart, rename) = match published {
                Err(text) => return fail(&this, cx, attempt, text),
                Ok(done) => done,
            };
            let _ = this.update(cx, |shell, cx| {
                shell.note_server_authority(cx);
                if let Some(warning) = restart {
                    shell.output.push(PLAY_SOURCE, Feedback::Warning(warning));
                }
                match rename {
                    Some(Ok(name)) => shell.play.named = Some(name),
                    Some(Err(warning)) => {
                        shell.output.push(PLAY_SOURCE, Feedback::Warning(warning));
                    }
                    None => {}
                }
                cx.notify();
            });

            let Ok(options) = this.update(cx, |shell, cx| shell.play_client_options(launcher, cx))
            else {
                return;
            };
            // Only Linux has a client to fall back on, so only there does
            // this go round more than once.
            #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
            let mut launcher = launcher;
            #[cfg_attr(not(target_os = "linux"), allow(clippy::never_loop))]
            loop {
                if !step(&this, cx, attempt, t!("play-step-starting")) {
                    return;
                }
                let uri = join_uri(place_id, &session);
                let client_options = options.clone();
                let launched = cx
                    .background_spawn(async move {
                        #[cfg(any(target_os = "linux", windows))]
                        let ignore =
                            rbx_play::embed::Embedded::existing_clients().unwrap_or_default();
                        #[cfg(not(any(target_os = "linux", windows)))]
                        let ignore: Vec<crate::pointer_lock::WindowId> = Vec::new();
                        ClientProcess::spawn_with(launcher, &uri, &client_options)
                            .map(|client| (client, ignore))
                    })
                    .await;
                let (client, ignore) = match launched {
                    Ok(launched) => launched,
                    Err(err) => {
                        return fail(&this, cx, attempt, t!("play-fail-start", err = err));
                    }
                };
                #[cfg(any(target_os = "linux", windows))]
                let watch = client.watch();
                let target = this.update(cx, |shell, cx| {
                    if shell.play.attempt != attempt {
                        return Err(());
                    }
                    shell.play.session = Some(Session {
                        _token: token.clone(),
                        #[cfg(any(target_os = "linux", windows))]
                        embedded: None,
                        #[cfg(any(target_os = "linux", windows))]
                        focus: None,
                        client,
                        presence: session::Presence::default(),
                        last_rect: None,
                        corner: 0,
                        #[cfg(any(target_os = "linux", windows))]
                        pointer_inside: None,
                        #[cfg(any(target_os = "linux", windows))]
                        hidden: false,
                    });
                    Ok((shell.play_embed_target(cx), shell.play.own_window))
                });
                let Ok(Ok((target, own_window))) = target else {
                    return;
                };

                // macOS can't embed the game: it goes full screen instead.
                #[cfg(target_os = "macos")]
                if !own_window {
                    let _ = this.update(cx, |shell, cx| shell.play_mac_full_screen(cx));
                }

                #[cfg(any(target_os = "linux", windows))]
                if let Some(target) = target {
                    if !own_window && !step(&this, cx, attempt, t!("play-step-embedding")) {
                        return;
                    }
                    let attached = cx
                        .background_spawn(async move {
                            use rbx_play::embed::Embedded;
                            let give_up = || embed_give_up(&watch);
                            if own_window {
                                return Embedded::wait_in_own_window(
                                    &ignore,
                                    EMBED_TIMEOUT,
                                    &give_up,
                                )
                                .map(|()| None);
                            }
                            Embedded::attach(
                                target.window,
                                target.rect,
                                &ignore,
                                EMBED_TIMEOUT,
                                &give_up,
                            )
                            .map(Some)
                        })
                        .await;
                    let reason = match &attached {
                        Err(EmbedError::Unavailable(why)) => {
                            Some(StopReason::Unavailable(why.clone()))
                        }
                        Err(EmbedError::ClientExited) => Some(StopReason::ClosedEarly),
                        _ => None,
                    };
                    #[cfg(target_os = "linux")]
                    if let Some(reason) = reason {
                        if let StopReason::Unavailable(why) = &reason {
                            let why = why.clone();
                            let next = cx
                                .background_spawn(async move { launcher.fallback() })
                                .await;
                            if let Some(next) = next {
                                let switched = this
                                    .update(cx, |shell, cx| {
                                        shell.play_switch_client(
                                            attempt, launcher, next, &why, &options, cx,
                                        )
                                    })
                                    .unwrap_or(false);
                                if !switched {
                                    return;
                                }
                                launcher = next;
                                continue;
                            }
                        }
                        return stop_starting(&this, cx, attempt, reason);
                    }
                    #[cfg(windows)]
                    if let Some(reason) = reason {
                        return stop_starting(&this, cx, attempt, reason);
                    }
                    let _ = this.update(cx, |shell, cx| {
                        if shell.play.attempt != attempt {
                            return;
                        }
                        match attached {
                            Ok(Some(embedded)) => {
                                let focus = rbx_play::embed::FocusFollow::start(
                                    target.window,
                                    embedded.window(),
                                );
                                if let Err(err) = &focus {
                                    shell.output.push(
                                        PLAY_SOURCE,
                                        Feedback::Warning(t!("play-embed-no-keyboard", err = err)),
                                    );
                                }
                                if let Some(running) = shell.play.session.as_mut() {
                                    running.embedded = Some(embedded);
                                    running.focus = focus.ok();
                                    running.last_rect = Some(target.rect);
                                    running.corner = target.corner;
                                }
                            }
                            // Its own window is what was asked for.
                            Ok(None) => {}
                            Err(_) if own_window => {}
                            Err(err) => shell.output.push(
                                PLAY_SOURCE,
                                Feedback::Warning(t!("play-embed-own-window", err = err)),
                            ),
                        }
                        cx.notify();
                    });
                }
                #[cfg(not(any(target_os = "linux", windows)))]
                let _ = (target, ignore);
                break;
            }

            let _ = this.update(cx, |shell, cx| {
                if shell.play.attempt != attempt {
                    return;
                }
                shell.play.phase = Phase::Running;
                shell.device_play_changed(cx);
                shell.live_begin(cx);
                shell.play_debug_begin(cx);
                shell.play.poll = Some(shell.play_poll(cx));
                cx.notify();
            });
        })
        .detach();
    }

    /// `RBX_PLAY_EMBED_TEST=<exe>` (see `rbx_play::embed::win32`): embeds
    /// that program's window over the 3D view the way Play embeds Roblox,
    /// and keeps it on the view as it moves, so the z-order against the
    /// editor's own swap chain can be checked where Roblox can't run.
    #[cfg(windows)]
    pub(in crate::shell) fn play_embed_test(&mut self, window: &Window, cx: &mut Context<Self>) {
        if std::env::var_os(rbx_play::embed::EMBED_TEST_VARIABLE).is_none() {
            return;
        }
        self.play.main_window = crate::pointer_lock::window_id(window);
        self.play.gpui_window = Some(window.window_handle().window_id());
        self.play.scale = window.scale_factor();
        cx.spawn(async move |this, cx| {
            let target = loop {
                cx.background_executor().timer(POLL).await;
                match this.update(cx, |shell, cx| shell.play_embed_target(cx)) {
                    Ok(Some(target)) => break target,
                    Ok(None) => continue,
                    Err(_) => return,
                }
            };
            let attached = cx
                .background_spawn(async move {
                    rbx_play::embed::Embedded::attach(
                        target.window,
                        target.rect,
                        &[],
                        EMBED_TIMEOUT,
                        &|| None,
                    )
                })
                .await;
            let embedded = match attached {
                Ok(embedded) => embedded,
                Err(err) => return eprintln!("rbxstudio: embed test: {err}"),
            };
            eprintln!("rbxstudio: embed test: attached at {:?}", target.rect);
            let _ = this.update(cx, |shell, cx| {
                shell.play.embed_test = Some(EmbedTest {
                    embedded,
                    rect: target.rect,
                    corner: target.corner,
                });
                cx.notify();
            });
            loop {
                cx.background_executor().timer(POLL).await;
                let alive = this.update(cx, |shell, cx| {
                    let target = shell.play_embed_target(cx);
                    let test = shell.play.embed_test.as_mut()?;
                    let target = target.filter(|_| test.embedded.alive())?;
                    if target.rect != test.rect {
                        let _ = test.embedded.set_rect(target.rect);
                        test.rect = target.rect;
                    }
                    test.corner = target.corner;
                    shell.play_update_holes();
                    Some(())
                });
                if !matches!(alive, Ok(Some(()))) {
                    let _ = this.update(cx, |shell, _| shell.play.embed_test = None);
                    return;
                }
            }
        })
        .detach();
    }

    /// Sober said it can't join games while starting: drop it and say the
    /// test moves to `next` (Roséline). False when this start was cancelled.
    #[cfg(target_os = "linux")]
    fn play_switch_client(
        &mut self,
        attempt: u64,
        from: Launcher,
        next: Launcher,
        why: &str,
        options: &rbx_play::launch::ClientOptions,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.play.attempt != attempt {
            return false;
        }
        self.play.session = None;
        self.play.sober_down = true;
        let why = match why.contains("update_pending") {
            true => t!("play-sober-update-pending").to_owned(),
            false => why.to_owned(),
        };
        self.output.push(
            PLAY_SOURCE,
            Feedback::Warning(t!(
                "play-client-switch",
                from = from.name(),
                why = why,
                next = next.name()
            )),
        );
        self.quiet_client_notice(next);
        self.sober_only_notice(next, options);
        cx.notify();
        true
    }

    fn play_poll(&mut self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(POLL).await;
            let keep = this
                .update(cx, |shell, cx| shell.play_tick(cx))
                .unwrap_or(false);
            if !keep {
                break;
            }
        })
    }

    /// One poll of a running session; false once it is over.
    /// Where the client goes: the 3D view's panel in the window Play was
    /// pressed in, once that panel has been laid out.
    fn play_embed_target(&self, cx: &App) -> Option<EmbedTarget> {
        let window = self.play.main_window?;
        let view = self.viewport.read(cx);
        let (x, y, width, height) = view.panel_rect();
        if width == 0 || height == 0 {
            return None;
        }
        // A simulated device's screen at 1:1 rather than the whole panel.
        let panel = crate::device_sim::Rect {
            x: i32::try_from(x).ok()?,
            y: i32::try_from(y).ok()?,
            width,
            height,
        };
        let rect = view.play_rect(panel);
        let corner = match rect == panel {
            true => 0,
            false => (crate::device_sim::SCREEN_RADIUS * self.play.scale).round() as u32,
        };
        Some(EmbedTarget {
            window,
            rect: session::rbx_play_rect::Rect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            },
            corner,
        })
    }

    fn play_tick(&mut self, cx: &mut Context<Self>) -> bool {
        #[cfg(any(target_os = "linux", windows))]
        let target = self.play_embed_target(cx);
        let Some(channel) = self.play.link.as_ref().map(|link| Rc::clone(&link.channel)) else {
            return false;
        };
        let mut stop = None;
        let mut changed = false;
        while let Ok(event) = channel.events().try_recv() {
            changed = true;
            if self.playtests_uplink(&event)
                || self.mcp_uplink(&event)
                || self.live_apply(&event, cx)
                || self.play_debug_event(&event, cx)
            {
                continue;
            }
            if let Uplink::Device(report) = event {
                self.device_client_report(report, cx);
                continue;
            }
            if let Uplink::Stats { side, metrics } = event {
                let slot = match side {
                    Side::Server => &mut self.play.stats.server,
                    Side::Client => &mut self.play.stats.client,
                };
                *slot = Some(metrics);
                continue;
            }
            if let Some((source, row)) = session::feedback_for(&event) {
                match &event {
                    Uplink::Log {
                        side,
                        parts,
                        origin,
                        ..
                    } => {
                        let context = match side {
                            Side::Server => super::output::game::Context::Server,
                            Side::Client => super::output::game::Context::Client,
                        };
                        self.output.push_game(
                            context,
                            row,
                            super::output::game::print_parts(parts),
                            origin.as_ref().map(|o| super::output::game::Location {
                                path: o.script.clone(),
                                line: o.line,
                            }),
                        );
                    }
                    _ => self.output.push(source, row),
                }
            }
            if let Uplink::Hello { job_id, .. } = &event {
                if !job_id.is_empty() {
                    self.play.job_id = Some(job_id.clone());
                }
            }
            let follow = self
                .play
                .session
                .as_mut()
                .and_then(|running| session::follow(&event, &mut running.presence));
            match follow {
                Some(session::Follow::Stop(reason)) => {
                    stop.get_or_insert(reason);
                }
                Some(session::Follow::Leaving) => self.output.push(
                    PLAY_SOURCE,
                    Feedback::Output(t!("play-teleporting").to_owned()),
                ),
                Some(session::Follow::Arrived) => self.play_arrived(),
                None => {}
            }
        }
        // The game replaces the 3D view only: another document hides it.
        #[cfg(any(target_os = "linux", windows))]
        let on_viewport = self.document == super::chrome::Document::Viewport;
        let Some(running) = self.play.session.as_mut() else {
            return false;
        };
        if stop.is_none() {
            if let Some(why) = running.client.unavailable() {
                stop = Some(StopReason::Unavailable(why));
            } else if running.client.exited() {
                // Gone without ever showing the game: it never started.
                #[cfg(any(target_os = "linux", windows))]
                let never_started = running.embedded.is_none() && self.play.job_id.is_none();
                #[cfg(not(any(target_os = "linux", windows)))]
                let never_started = false;
                stop = Some(match never_started {
                    true => StopReason::ClosedEarly,
                    false => StopReason::ClientExited,
                });
            }
        }
        #[cfg(any(target_os = "linux", windows))]
        if stop.is_none() {
            if let Some(embedded) = &running.embedded {
                if !embedded.alive() {
                    stop = Some(StopReason::WindowClosed);
                } else if !on_viewport {
                    if !running.hidden {
                        embedded.hide();
                        running.hidden = true;
                    }
                } else if let Some(target) = target {
                    if running.last_rect != Some(target.rect) || running.hidden {
                        let _ = embedded.set_rect(target.rect);
                        running.last_rect = Some(target.rect);
                    }
                    running.corner = target.corner;
                    if running.hidden {
                        embedded.show();
                        running.hidden = false;
                    }
                }
            }
        }
        // Sober reads the wheel wherever the pointer is; the client ignores
        // it while the pointer is elsewhere in the editor.
        #[cfg(any(target_os = "linux", windows))]
        if let Some(inside) = running.focus.as_ref().and_then(|f| f.pointer_inside()) {
            if running.pointer_inside != Some(inside) {
                running.pointer_inside = Some(inside);
                channel.send(rbx_play::protocol::CommandBody::Pointer { inside });
            }
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        let _ = &running.last_rect;
        if let Some(reason) = stop {
            self.play_stop(reason, cx);
            return false;
        }
        self.live_tick(cx);
        #[cfg(any(target_os = "linux", windows))]
        self.play_update_holes();
        if changed {
            cx.notify();
        }
        true
    }

    /// The player is in a new server whose probe took over the link: its
    /// views start over and the shown instances are watched again.
    fn play_arrived(&mut self) {
        self.output.push(
            PLAY_SOURCE,
            Feedback::Output(t!("play-followed").to_owned()),
        );
        self.play.live.forget_watch();
        for side in [Side::Server, Side::Client] {
            self.play_send(rbx_play::protocol::CommandBody::Resync { side });
        }
    }

    /// Sends `body` down the open link; its command id, or `None` with no
    /// link.
    pub(in crate::shell) fn play_send(&self, body: rbx_play::protocol::CommandBody) -> Option<u64> {
        self.play.link.as_ref().map(|link| link.channel.send(body))
    }

    /// Presses on the keyboard cover (`cover`, client pixels: x, y, width,
    /// height; zero height while it is down) leave the keyboard with the
    /// client, see `FocusFollow::keep_client_focus_in`.
    pub(in crate::shell) fn play_keep_focus_for_cover(&self, cover: [u32; 4]) {
        #[cfg(any(target_os = "linux", windows))]
        if let Some(running) = &self.play.session {
            if let (Some(focus), Some(client)) = (&running.focus, running.last_rect) {
                let [x, y, width, height] = cover;
                let keep = (height > 0).then(|| rbx_play::embed::Rect {
                    x: client.x + x as i32,
                    y: client.y + y as i32,
                    width,
                    height,
                });
                focus.keep_client_focus_in(keep);
            }
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        let _ = cover;
    }

    /// The embedded client while it is shown over the 3D view.
    #[cfg(any(target_os = "linux", windows))]
    pub(in crate::shell) fn play_embedded(&self) -> Option<&rbx_play::embed::Embedded> {
        let running = self.play.session.as_ref()?;
        running.embedded.as_ref().filter(|_| !running.hidden)
    }

    /// What the MCP input tools reach a running playtest through: its
    /// probe, and the embedded client's window while the 3D view shows it.
    pub(in crate::shell) fn play_input(&self) -> Option<crate::mcp::PlayInput> {
        if !matches!(self.play.phase, Phase::Running) {
            return None;
        }
        // Without an embedded window (macOS) the session only gates the probe.
        #[cfg_attr(not(any(target_os = "linux", windows)), allow(unused_variables))]
        let running = self.play.session.as_ref()?;
        Some(crate::mcp::PlayInput::Client(crate::mcp::ClientInput {
            probe: self.play.link.as_ref()?.channel.requester(),
            #[cfg(any(target_os = "linux", windows))]
            window: running
                .embedded
                .as_ref()
                .filter(|_| !running.hidden)
                .map(|embedded| embedded.window()),
        }))
    }

    /// A window is embedded over the 3D view (a running Play, or
    /// `RBX_PLAY_EMBED_TEST`), so popups need cutting out of it each frame.
    #[cfg(any(target_os = "linux", windows))]
    pub(in crate::shell) fn play_embedding(&self) -> bool {
        #[cfg(windows)]
        if self.play.embed_test.is_some() {
            return true;
        }
        self.play.phase == Phase::Running
    }

    /// Nothing is ever embedded on macOS: Play runs in its own window.
    #[cfg(not(any(target_os = "linux", windows)))]
    pub(in crate::shell) fn play_embedding(&self) -> bool {
        false
    }

    /// Cuts the editor's popups out of the embedded game window, so they
    /// show above it (`gpui_base::occlusion` records where they were
    /// painted). Called after every frame while embedded and on each poll.
    #[cfg(any(target_os = "linux", windows))]
    pub(in crate::shell) fn play_update_holes(&mut self) {
        let embedded = self.play.session.as_ref().and_then(|running| {
            let embedded = running.embedded.as_ref().filter(|_| !running.hidden)?;
            Some((embedded, running.last_rect?, running.corner))
        });
        #[cfg(windows)]
        let embedded = embedded.or_else(|| {
            let test = self.play.embed_test.as_ref()?;
            Some((&test.embedded, test.rect, test.corner))
        });
        let (Some(window), Some((embedded, rect, corner))) = (self.play.gpui_window, embedded)
        else {
            return;
        };
        let scale = self.play.scale;
        let mut holes: Vec<rbx_play::embed::Rect> = gpui_base::occlusion::rects(window)
            .into_iter()
            .filter_map(|bounds| {
                let left = (f32::from(bounds.origin.x) * scale).floor() as i32 - rect.x;
                let top = (f32::from(bounds.origin.y) * scale).floor() as i32 - rect.y;
                let width = (f32::from(bounds.size.width) * scale).ceil() as i32;
                let height = (f32::from(bounds.size.height) * scale).ceil() as i32;
                let right = (left + width).min(rect.width as i32);
                let bottom = (top + height).min(rect.height as i32);
                let (left, top) = (left.max(0), top.max(0));
                (right > left && bottom > top).then(|| rbx_play::embed::Rect {
                    x: left,
                    y: top,
                    width: (right - left) as u32,
                    height: (bottom - top) as u32,
                })
            })
            .collect();
        holes.extend(
            crate::device_sim::corner_holes(rect.width, rect.height, corner)
                .into_iter()
                .map(|hole| rbx_play::embed::Rect {
                    x: hole.x,
                    y: hole.y,
                    width: hole.width,
                    height: hole.height,
                }),
        );
        if holes != self.play.holes && embedded.set_holes(&holes).is_ok() {
            self.play.holes = holes;
        }
    }

    /// The ribbon's Stop tile and every automatic stop.
    pub(in crate::shell) fn play_stop(&mut self, reason: StopReason, cx: &mut Context<Self>) {
        self.play.attempt += 1;
        self.play.poll = None;
        self.live_end(cx);
        self.play_debug_end(cx);
        self.playtests_session_end(cx);
        #[cfg(any(target_os = "linux", windows))]
        self.play.holes.clear();
        if let Some(running) = self.play.session.take() {
            // Tell that session's server to close, so the next Play can't be
            // matched into it; its probe still holds the current token.
            if let Some(link) = &self.play.link {
                link.channel.send(rbx_play::protocol::CommandBody::Shutdown);
                link.channel.end_requests();
            }
            // Hidden before the client is killed and the window handed back
            // to the root, so nothing flashes on the desktop.
            #[cfg(any(target_os = "linux", windows))]
            #[cfg_attr(windows, allow(clippy::drop_non_drop))]
            drop(running.focus);
            #[cfg(any(target_os = "linux", windows))]
            if let Some(embedded) = &running.embedded {
                embedded.hide();
            }
            drop(running.client);
            #[cfg(any(target_os = "linux", windows))]
            drop(running.embedded);
            // The player on macOS is often Roblox's own tray process rather
            // than one Play started, and left alone it sits on a "kicked"
            // dialog once the server shuts down.
            #[cfg(target_os = "macos")]
            rbx_play::mac_client::quit();
        }
        // macOS: one helper connection per Play, closed here so its rules go
        // with the test. The installed helper means reconnecting costs no
        // prompt (Linux keeps its namespace). Windows keeps its elevated
        // helper for the same reason, a second UAC prompt per Play, but has
        // it let go of the WinDivert driver until the next shaped Play.
        #[cfg(target_os = "macos")]
        {
            self.play.network.shaper = None;
        }
        #[cfg(windows)]
        {
            let idled = self
                .play
                .network
                .shaper
                .as_mut()
                .map(|shaper| shaper.idle());
            if matches!(idled, Some(Err(_))) {
                self.play.network.shaper = None;
            }
        }
        self.play.job_id = None;
        self.play.stats = PlayStats::default();
        self.play.confirm_close = false;
        self.play.pending_launcher = None;
        let message = reason.message();
        crate::activity::info(format_args!("Play ended: {message}"));
        let feedback = if reason.is_failure() {
            Feedback::Error(message)
        } else {
            Feedback::Output(message)
        };
        self.output.push(PLAY_SOURCE, feedback);
        self.play.phase = Phase::Idle;
        self.device_play_changed(cx);
        cx.notify();
    }

    /// The ribbon's "Invite" tile: copies `join_server_uri(sandbox place,
    /// job_id)` to the clipboard and says so in Output.
    pub(in crate::shell) fn play_copy_join_link(&mut self, cx: &mut Context<Self>) {
        match (&self.play.sandbox, &self.play.job_id) {
            (Some(sandbox), Some(job_id)) => {
                let uri = join_server_uri(sandbox.place_id, job_id);
                cx.write_to_clipboard(ClipboardItem::new_string(uri.clone()));
                self.output.push(
                    PLAY_SOURCE,
                    Feedback::Output(t!("play-join-copied", uri = uri)),
                );
            }
            _ => self.output.push(
                PLAY_SOURCE,
                Feedback::Warning(t!("play-join-none").to_owned()),
            ),
        }
        cx.notify();
    }

    /// Settings › Account › Play sandbox: stores it and saves settings.
    pub(in crate::shell) fn set_play_sandbox(
        &mut self,
        sandbox: Option<PlaySandbox>,
        cx: &mut Context<Self>,
    ) {
        self.play.sandbox = sandbox;
        self.save_settings();
        cx.notify();
    }

    /// Settings › Files › Play › Play client: stores it and saves settings.
    pub(in crate::shell) fn set_play_client(&mut self, client: PlayClient, cx: &mut Context<Self>) {
        self.play.client = client;
        self.save_settings();
        cx.notify();
    }

    /// Settings › Files › Play › Keep Roblox in its own window: stores it and
    /// saves settings. A running test keeps the window it has.
    pub(in crate::shell) fn set_play_own_window(&mut self, own: bool, cx: &mut Context<Self>) {
        self.play.own_window = own;
        self.save_settings();
        cx.notify();
    }

    /// Settings › Files › Play › Name for test copies: stores it and saves settings.
    pub(in crate::shell) fn set_play_copy_name(
        &mut self,
        template: String,
        cx: &mut Context<Self>,
    ) {
        self.play.copy_name = template;
        self.save_settings();
        cx.notify();
    }

    /// The "Roblox is already running" dialog, while `confirm_close`.
    pub(in crate::shell) fn play_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.play.sandbox_notice && !self.play.confirm_close {
            return Some(
                ui::dialog(
                    440.,
                    ui::dialog_glyph("info", ui::accent(), ui::wash()),
                    t!("play-sandbox-dialog-title"),
                    t!("play-sandbox-dialog-body", name = play_sandbox::NAME),
                    None,
                    vec![
                        ui::button(
                            "sandbox-settings",
                            t!("play-sandbox-dialog-open"),
                            Weight::Secondary,
                            false,
                        )
                        .on_click(cx.listener(|shell, _, _, cx| {
                            shell.play.sandbox_notice = false;
                            shell.open_settings_on("account", cx);
                            cx.notify();
                        }))
                        .into_any_element(),
                        ui::button("sandbox-ok", t!("play-ok"), Weight::Primary, false)
                            .on_click(cx.listener(|shell, _, _, cx| {
                                shell.play.sandbox_notice = false;
                                cx.notify();
                            }))
                            .into_any_element(),
                    ],
                )
                .into_any_element(),
            );
        }
        if !self.play.confirm_close {
            return None;
        }
        Some(
            ui::dialog(
                440.,
                ui::dialog_glyph("triangle-alert", ui::accent(), ui::wash()),
                t!("play-running-title"),
                t!("play-running-body").to_owned(),
                None,
                vec![
                    ui::button("play-cancel", t!("play-cancel"), Weight::Secondary, false)
                        .on_click(cx.listener(|shell, _, _, cx| shell.play_cancel_close(cx)))
                        .into_any_element(),
                    ui::button(
                        "play-close",
                        t!("play-close-and-play"),
                        Weight::Primary,
                        false,
                    )
                    .on_click(cx.listener(|shell, _, _, cx| shell.play_close_and_continue(cx)))
                    .into_any_element(),
                ],
            )
            .into_any_element(),
        )
    }
}
