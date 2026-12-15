//! Team presence through the rbx-native presence plugin: collaborators who
//! run the plugin in real Roblox Studio send where they are (selection,
//! camera, open script, recent edits) to a relay, and so does this editor.
//! Official APIs only, nothing here speaks Roblox's Team Create protocol,
//! which is also the catch: someone shows up only while they have Studio
//! open with the plugin running, and the dock says so in plain words.
//!
//! The room is the place's: its secret lives in the place itself (see
//! `rbx_presence::secret`), so only people who can open the place can
//! join. A place without one can get one here, which needs a save or
//! publish to reach Studio.
//!
//! `RBX_STUDIO_PRESENCE_MOCK=fixture` (or a path to a file of the same
//! shape) shows a canned room without any network, for screenshots.

mod hooks;
mod key;
pub(super) mod model;
mod panel;
mod viewport;

pub(super) use hooks::PresenceMark;

use std::time::Instant;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use rbx_presence::client::{Client, Event};
use rbx_presence::relay::RelayKind;
use rbx_presence::schema::{Snapshot, UserState, HEARTBEAT_MS};

use super::Shell;
use crate::command_bar::Feedback;
use crate::settings::TeamPresenceSettings;
use model::{Collaborator, Departed, EditLog, Member};

/// The environment variable for the canned room (see the module doc).
pub(super) const MOCK_VARIABLE: &str = "RBX_STUDIO_PRESENCE_MOCK";
/// `RBX_STUDIO_PRESENCE_DIFF=1`: alongside the mock room, seed a last-seen
/// snapshot and open the catch-up "View changes" window on a canned diff,
/// so the presence-mode diff can be captured without a live session (the
/// same reason every other `RBX_STUDIO_*` capture variable exists).
const DIFF_VARIABLE: &str = "RBX_STUDIO_PRESENCE_DIFF";
/// How often the worker's events are drained and our own state re-sent if
/// it changed.
const TICK: std::time::Duration = std::time::Duration::from_millis(250);
/// How often, while connected, the last-seen timestamp is persisted, so a
/// crash does not reset catch-up to the whole retention window next time.
const SAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

/// Where the connection stands, as the dock's status line says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Connection {
    /// Turned off in the dock.
    Off,
    /// On, but the open file is not linked to a Roblox place.
    NoPlace,
    /// On, but the place has no presence secret yet.
    NoSecret,
    /// On, but not signed in to Roblox, so there is no user id to send.
    NoUser,
    Connecting,
    Connected,
    /// The relay refused the key or the signature.
    Rejected(String),
    /// Lost; the worker is retrying.
    Retrying(String),
    /// `RBX_STUDIO_PRESENCE_MOCK`: a canned room, no network.
    Mock,
}

pub(super) struct TeamPresence {
    /// Persisted; `enabled` is the opt-in.
    pub(super) settings: TeamPresenceSettings,
    pub(super) connection: Connection,
    /// In a hosted room: whether this editor hosts it or joined another's.
    pub(super) route: Option<rbx_presence::client::Route>,
    /// Hosting, but the tunnel is off until its next try.
    pub(super) remote_paused: Option<rbx_presence::client::Paused>,
    /// Collaborators' round Roblox headshots, fetched once per user.
    pub(super) avatars: std::collections::HashMap<u64, std::sync::Arc<gpui_kit::RenderImage>>,
    /// Users whose headshot was asked for (fetched, in flight or failed).
    avatar_asked: std::collections::HashSet<u64>,
    /// The relay URL field in the dock's hidden Advanced section.
    pub(super) relay_input: Entity<InputState>,
    /// Whether the Advanced section (the owner's relay setup) is revealed.
    /// Off by default: end users never see or type a URL.
    pub(super) show_advanced: bool,
    /// The transport the owner-setup field will write to the place.
    pub(super) owner_kind: RelayKind,
    client: Option<Client>,
    /// Drains `client`'s events every `TICK`; dropped with it.
    watch: Option<Task<()>>,
    snapshot: Option<Snapshot>,
    /// Roblox's Team Create member list, when something supplies one (the
    /// mock does); without it nobody is "in session without the plugin".
    members: Option<Vec<Member>>,
    departed: Vec<Departed>,
    /// Recomputed whenever the snapshot or the place's tree changes.
    pub(super) collaborators: Vec<Collaborator>,
    edits: EditLog,
    /// Our own camera, from the last `PoseSynced`.
    pub(super) camera: Option<[f64; 12]>,
    /// "While you were away": the value-less edit summary fetched once on
    /// connect, until dismissed. `None` when there is nothing to catch up on.
    pub(super) catchup: Option<rbx_presence::catchup::Summary>,
    /// Set when the user dismisses the catch-up block, so a later refresh
    /// does not bring it back.
    pub(super) catchup_dismissed: bool,
    /// Our Roblox display name, once looked up; sent instead of the id.
    own_name: Option<String>,
    /// Who owns the Open Cloud key, for when nobody signed in to Roblox: the
    /// key already says who this is, so presence needs no second sign-in.
    key_user: Option<u64>,
    /// The key lookup is under way (or failed); not started twice.
    key_user_asked: bool,
    /// What was last handed to the worker, and when.
    last_sent: Option<(UserState, Instant)>,
    /// The place we are connected to, for persisting last-seen state.
    place_id: Option<u64>,
    /// The place as this client last saw it, loaded from the last-seen store
    /// on connect, the "before" that a catch-up diff ("View changes")
    /// compares the freshly loaded place against. `None` when nothing was
    /// stored or it could not be decoded.
    pub(super) before: Option<rbx_dom::WeakDom>,
    /// How many changes the place has against `before`, worked out on
    /// connect: offered as "View changes" even when the relay's journal has
    /// nothing (edits by someone without the plugin, or made while nobody
    /// was connected, only show up here).
    pub(super) away_changes: usize,
    /// When the last-seen timestamp was last persisted, to throttle it.
    last_saved: Option<Instant>,
    /// The open "View changes" window (the catch-up diff), if any.
    pub(super) presence_diff: Option<WindowHandle<gpui_kit::component::Root>>,
    pub(super) scroll: ScrollHandle,
    /// Live co-editing, while connected with the beta switched on.
    pub(super) coedit: Option<super::coedit::Coedit>,
    /// This editor gave the place its presence key, which collaborators only
    /// get once the place is saved to Roblox.
    pub(super) minted: bool,
    /// The key in the place as saved on Roblox, joined with while the open
    /// copy has none: opening a place never writes into it.
    pub(super) room_key: Option<String>,
    /// The user shared this place (turned presence on here, pressed Share
    /// this place, or published with presence on): only then does the
    /// place get a key and the relay written into it.
    pub(super) sharing: bool,
    /// The client ("studio" or "rbx-native") of an editor that has the place
    /// open with a different presence key (see `rbx_presence::beacon`).
    pub(super) key_conflict: Option<String>,
    /// Reading the key saved on Roblox, to end up on the same one.
    pub(super) key_check: key::KeyCheck,
    /// Saves the owner setup when the relay URL field is committed.
    _relay_saved: Subscription,
    /// The language the relay field's placeholder is in.
    lang: usize,
    /// Refreshes that placeholder after a language switch.
    _relay_language: Subscription,
}

impl TeamPresence {
    pub(super) fn new(
        settings: TeamPresenceSettings,
        window: &mut Window,
        cx: &mut Context<Shell>,
    ) -> Self {
        let relay_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("teampresence-relay-placeholder"))
                .default_value(settings.relay_url.clone())
        });
        let _relay_language = cx.observe_window_activation(window, |shell, window, cx| {
            if crate::i18n::changed(&mut shell.team_presence.lang) {
                shell.team_presence.relay_input.update(cx, |input, cx| {
                    input.set_placeholder(t!("teampresence-relay-placeholder"), window, cx)
                });
            }
        });
        // Enter saves; leaving the field saves only what was changed.
        let _relay_saved = cx.subscribe(&relay_input, |shell, input, event: &InputEvent, cx| {
            let changed =
                || *input.read(cx).value().trim() != shell.team_presence.settings.relay_url;
            match event {
                InputEvent::PressEnter { .. } => shell.save_presence_relay(cx),
                InputEvent::Blur if changed() => shell.save_presence_relay(cx),
                _ => {}
            }
        });
        TeamPresence {
            settings,
            connection: Connection::Off,
            route: None,
            remote_paused: None,
            avatars: std::collections::HashMap::new(),
            avatar_asked: std::collections::HashSet::new(),
            relay_input,
            show_advanced: false,
            owner_kind: RelayKind::Hosted,
            client: None,
            watch: None,
            snapshot: None,
            members: None,
            departed: Vec::new(),
            collaborators: Vec::new(),
            edits: EditLog::default(),
            camera: None,
            catchup: None,
            catchup_dismissed: false,
            own_name: None,
            key_user: None,
            key_user_asked: false,
            last_sent: None,
            place_id: None,
            before: None,
            away_changes: 0,
            last_saved: None,
            presence_diff: None,
            scroll: ScrollHandle::new(),
            coedit: None,
            minted: false,
            room_key: None,
            sharing: false,
            key_conflict: None,
            key_check: key::KeyCheck::default(),
            _relay_saved,
            lang: crate::i18n::generation(),
            _relay_language,
        }
    }
}

/// Two small DOMs whose diff is a representative catch-up: a changed
/// property, a changed script source, and an added part. Used only by the
/// `DIFF_VARIABLE` capture path.
fn synthetic_diff_doms() -> (rbx_dom::WeakDom, rbx_dom::WeakDom) {
    use rbx_dom::{Variant, WeakDom};
    let build = |transparency: f32, source: &str, extra: bool| {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let part = dom.new_instance("Part", "Platform", Some(workspace));
        dom.get_mut(part)
            .unwrap()
            .properties_mut()
            .insert("Transparency".into(), Variant::Float32(transparency));
        let script = dom.new_instance("Script", "Main", Some(workspace));
        dom.get_mut(script)
            .unwrap()
            .properties_mut()
            .insert("Source".into(), Variant::String(source.into()));
        if extra {
            dom.new_instance("Part", "Ramp", Some(workspace));
        }
        dom
    };
    let before = build(0.0, "print(\"hello\")\n", false);
    let after = build(0.5, "print(\"hello\")\nprint(\"world\")\n", true);
    (before, after)
}

/// An added instance carries every property it was saved with; like an
/// Argon addition, show only what someone set: properties the Properties
/// panel lists (not hidden, not deprecated: no `HistoryId`, and no
/// `UniqueId`, the engine's own per-instance id, which the dump does not tag
/// hidden) whose value differs from the class default (a new Part lists its
/// size and position, not fifty untouched surfaces).
pub(in crate::shell) fn drop_defaults(
    nodes: &mut [rbx_dom::diff::DiffNode],
    db: &rbx_reflection::ReflectionDatabase,
) {
    for node in nodes {
        if node.kind == rbx_dom::diff::ChangeKind::Added {
            let class = node.class.clone();
            node.properties.retain(|p| {
                if p.name == "UniqueId" {
                    return false;
                }
                let listed = db
                    .resolve_property(&class, db.canonical_name(&class, &p.name))
                    .is_some_and(|d| !d.is_hidden() && !d.is_deprecated());
                let default = db.stored_default(&class, &p.name);
                listed && !matches!((&p.after, default), (Some(after), Some(default)) if after == default)
            });
        }
        drop_defaults(&mut node.children, db);
    }
}

/// Opens a Cloudflare quick tunnel (no account) to the presence host's
/// port, with the cloudflared built into this editor. Called on the
/// presence worker thread, which outlives the tunnel (see
/// `rbx_play::tunnel`'s note on `PR_SET_PDEATHSIG`).
fn quick_tunnel() -> rbx_presence::client::Hosting {
    struct Quick(rbx_play::tunnel::Tunnel);

    impl rbx_presence::client::Tunnel for Quick {
        fn alive(&mut self) -> bool {
            matches!(self.0.child.try_wait(), Ok(None))
        }
    }

    use crate::shell::play::cloudflared;
    use rbx_play::tunnel::TunnelError;
    use rbx_presence::client::TunnelRefused;

    rbx_presence::client::Hosting(std::sync::Arc::new(|port: u16| {
        let failed = |e: &dyn std::fmt::Display| {
            TunnelRefused::from(t!("teampresence-tunnel-failed", why = e))
        };
        let binary = cloudflared::program().map_err(|e| failed(&e))?;
        let tunnel = rbx_play::tunnel::TunnelProvider::Cloudflared { binary }
            .start_gated(
                port,
                std::time::Duration::from_secs(30),
                &cloudflared::cooldown(),
            )
            .map_err(|e| match e {
                TunnelError::RateLimited { retry_in } => TunnelRefused {
                    why: t!("teampresence-tunnel-rate-limited").into(),
                    retry_in: Some(retry_in),
                },
                e => failed(&e),
            })?;
        let url = tunnel.public_url.clone();
        Ok((
            url,
            Box::new(Quick(tunnel)) as Box<dyn rbx_presence::client::Tunnel>,
        ))
    }))
}

/// A sign-in or a key arrived after editors opened (a Keychain prompt
/// answered after startup stopped waiting, or a sign-in from Home): every
/// editor follows the sign-in, so Settings › Account says who it is, and
/// retries the presence it could not start without it.
pub(crate) fn key_arrived(cx: &mut App) {
    for window in cx.windows() {
        let Some(root) = window.downcast::<gpui_kit::component::Root>() else {
            continue;
        };
        let _ = root.update(cx, |root, _, cx| {
            let view = crate::window_blur::content(root.view(), cx);
            if let Ok(shell) = view.downcast::<Shell>() {
                shell.update(cx, |shell, cx| {
                    // A test window's tabs start nothing of their own.
                    if shell.play.live.local.peer.is_none() {
                        shell.restore_roblox_session(cx);
                    }
                    shell.retry_presence_after_key(cx);
                });
            }
        });
    }
}

/// Whether presence is on yet never started a client, so it may have
/// stopped at a step the API key answers.
fn stalled_without_key(enabled: bool, connection: &Connection, has_client: bool) -> bool {
    enabled && !has_client && !matches!(connection, Connection::Off | Connection::Mock)
}

/// What connecting does about the presence key.
#[derive(Debug, PartialEq)]
enum KeyPlan {
    /// Join the room this key names, writing nothing into the place.
    Join(String),
    /// Write the key (this one from Roblox, else a new one) and the relay
    /// into the place, then join: the user shares it.
    Write(Option<String>),
    /// Not shared yet: no key is written and no room is joined or hosted.
    Wait,
}

/// A place the user shares gets the key written into it; one only opened
/// joins with the key it holds or the one saved on Roblox (`saved`), and
/// waits to be shared when there is neither.
fn key_plan(sharing: bool, in_place: Option<String>, saved: Option<String>) -> KeyPlan {
    match (sharing, in_place.or(saved.clone())) {
        (true, _) => KeyPlan::Write(saved),
        (false, Some(key)) => KeyPlan::Join(key),
        (false, None) => KeyPlan::Wait,
    }
}

pub(super) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Shell {
    /// Startup: the mock room when `MOCK_VARIABLE` is set (opening the
    /// Collaborators dock), else connects when the setting is on.
    pub(super) fn init_team_presence(&mut self, cx: &mut Context<Self>) {
        if let Ok(spec) = std::env::var(MOCK_VARIABLE) {
            match model::load_mock(&spec, now_ms()) {
                Ok(mock) => {
                    // The canned room's edits double as a catch-up summary, so
                    // the "While you were away" block screenshots from the mock.
                    let entries: Vec<rbx_presence::catchup::JournalEntry> = mock
                        .snapshot
                        .users
                        .iter()
                        .flat_map(|u| {
                            u.edits
                                .iter()
                                .map(move |e| rbx_presence::catchup::JournalEntry {
                                    user_id: u.user_id,
                                    name: u.name.clone(),
                                    path: e.path.clone(),
                                    property: e.property.clone(),
                                    value: e.value.clone(),
                                    at: e.at,
                                })
                        })
                        .collect();
                    let summary = rbx_presence::catchup::summarize(&entries);
                    let presence = &mut self.team_presence;
                    if !summary.authors.is_empty() {
                        presence.catchup = Some(summary);
                        // A canned last-seen snapshot so the dock shows the
                        // "View changes" link for the catch-up screenshot.
                        let (before, after) = synthetic_diff_doms();
                        presence.away_changes = rbx_dom::diff::diff(&before, &after).len();
                        presence.before = Some(before);
                    }
                    presence.snapshot = Some(mock.snapshot);
                    presence.members = Some(mock.members);
                    presence.departed = mock.departed;
                    presence.connection = Connection::Mock;
                    self.set_panel_open(super::layout::Panel::Collaborators, true, cx);
                    self.refresh_collaborators(cx);
                    self.keep_mock_alive(cx);
                    self.apply_debug_presence_diff(cx);
                    cx.notify();
                    return;
                }
                Err(why) => self.output.push(
                    t!("teampresence-output-source"),
                    Feedback::Error(format!("{MOCK_VARIABLE}: {why}")),
                ),
            }
        }
        if let Some(config) = rbx_presence::secret::read_relay(&self.dom) {
            self.team_presence.owner_kind = config.kind;
        }
        if self.team_presence.settings.enabled {
            self.connect_presence(cx);
        }
    }

    /// Team presence was turned on before the user id was known (startup
    /// reads the session from the keyring after the shell opens, or the user
    /// signs in from the dock's hint): connect now.
    pub(super) fn retry_presence_after_sign_in(&mut self, cx: &mut Context<Self>) {
        if self.team_presence.settings.enabled
            && self.team_presence.connection == Connection::NoUser
            && self.presence_user_id().is_some()
        {
            self.connect_presence(cx);
        }
    }

    /// The saved API key loaded after this editor opened: presence that
    /// stopped for want of it (who owns the key, the place's saved presence
    /// key) tries again.
    fn retry_presence_after_key(&mut self, cx: &mut Context<Self>) {
        let presence = &mut self.team_presence;
        if !stalled_without_key(
            presence.settings.enabled,
            &presence.connection,
            presence.client.is_some(),
        ) {
            return;
        }
        presence.key_user_asked = false;
        presence.key_check.asked_on_connect = false;
        self.connect_presence(cx);
    }

    /// The dock's on/off switch; saves settings, connects or disconnects.
    pub(super) fn set_team_presence_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.team_presence.settings.enabled = enabled;
        self.team_presence.sharing = enabled;
        self.team_presence.key_check.asked_on_connect = false;
        self.save_settings();
        if self.team_presence.connection != Connection::Mock {
            if enabled {
                self.connect_presence(cx);
            } else {
                // Persist the snapshot before tearing down, so the next
                // connect can diff against where the place was left.
                self.save_last_seen(true);
                self.disconnect_presence(cx);
                self.team_presence.connection = Connection::Off;
            }
        }
        cx.notify();
    }

    /// The canned users never send, so their `seen` is moved along here;
    /// otherwise they would expire like anyone who stopped sending.
    fn keep_mock_alive(&mut self, cx: &mut Context<Self>) {
        self.team_presence.watch = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(TICK).await;
            let alive = this.update(cx, |shell, cx| {
                let now = now_ms();
                if let Some(snapshot) = &mut shell.team_presence.snapshot {
                    snapshot.users.iter_mut().for_each(|user| user.seen = now);
                }
                if shell.refresh_collaborators(cx) {
                    cx.notify();
                }
            });
            if alive.is_err() {
                return;
            }
        }));
    }

    fn disconnect_presence(&mut self, cx: &mut Context<Self>) {
        let presence = &mut self.team_presence;
        presence.coedit = None;
        presence.client = None;
        presence.route = None;
        presence.remote_paused = None;
        presence.key_conflict = None;
        presence.watch = None;
        presence.snapshot = None;
        presence.departed.clear();
        presence.collaborators.clear();
        presence.last_sent = None;
        presence.catchup = None;
        presence.place_id = None;
        presence.before = None;
        presence.away_changes = 0;
        presence.last_saved = None;
        self.remote_play_tick(cx);
        self.viewport
            .update(cx, |view, _| view.set_presence(Vec::new()));
    }

    fn connect_presence(&mut self, cx: &mut Context<Self>) {
        self.offer_team_create(cx);
        self.disconnect_presence(cx);
        let place = crate::home::link_of(&self.path).map(|link| link.place_id);
        let user = self.presence_user_id();
        if user.is_none() && !self.team_presence.key_user_asked {
            self.team_presence.key_user_asked = true;
            self.team_presence.connection = Connection::Connecting;
            cx.notify();
            self.look_up_key_user(cx);
            return;
        }
        let blocked = place
            .is_none()
            .then_some(Connection::NoPlace)
            .or_else(|| user.is_none().then_some(Connection::NoUser));
        if let Some(state) = blocked {
            self.team_presence.connection = state;
            cx.notify();
            return;
        }
        let (Some(place), Some(user_id)) = (place, user) else {
            return;
        };
        // A place with no key takes the one saved on Roblox first (another
        // editor may have saved one since this copy was opened). Only a
        // place the user shares gets a key (a new one when there is none)
        // and the relay written into it; just opening one joins the room
        // its saved key names, or waits to be shared.
        if self.room_key().is_none() && !self.team_presence.key_check.asked_on_connect {
            self.team_presence.key_check.asked_on_connect = true;
            self.team_presence.connection = Connection::Connecting;
            self.check_saved_key(place, true, cx);
            cx.notify();
            return;
        }
        let in_place = rbx_presence::secret::read(&self.dom);
        let secret = match key_plan(
            self.team_presence.sharing,
            in_place,
            self.team_presence.room_key.clone(),
        ) {
            KeyPlan::Join(key) => Some(key),
            KeyPlan::Write(saved) => {
                self.team_presence.room_key = None;
                self.presence_setup(saved, cx)
            }
            KeyPlan::Wait => None,
        };
        let Some(secret) = secret else {
            self.team_presence.connection = Connection::NoSecret;
            cx.notify();
            return;
        };
        // The place names the relay; collaborators read it and connect with
        // nothing to type. A place that names none falls back to the
        // best-effort community instance.
        let config = rbx_presence::secret::read_relay(&self.dom)
            .unwrap_or_else(rbx_presence::relay::RelayConfig::community);
        let key = rbx_presence::auth::derive_key(&secret, place);
        let room = rbx_presence::auth::room_id(&key);
        let client_config = rbx_presence::client::Config {
            kind: config.kind,
            relay_url: config.trimmed_url().to_owned(),
            room,
            key,
            enc_key: rbx_presence::crypt::enc_key(&secret, place),
            user_id,
            place_id: place,
            beacon_from: Self::beacon_id(),
            // A hosted room: this editor may host it, through the bundled
            // cloudflared, when nobody else does.
            hosting: (config.kind == RelayKind::Hosted).then(quick_tunnel),
        };
        // Catch up only on what happened since this client last left this
        // place, and keep the snapshot it left behind for "View changes".
        let record =
            Self::presence_cache_dir().and_then(|dir| rbx_presence::lastseen::load(&dir, place));
        let since = record.as_ref().map_or(0, |r| r.journal_ms);
        self.team_presence.before = record
            .and_then(|r| r.snapshot)
            .and_then(|bytes| rbx_binary::deserialize(&bytes).ok());
        self.team_presence.away_changes = self
            .team_presence
            .before
            .as_ref()
            .map_or(0, |before| rbx_dom::diff::diff(before, &self.dom).len());
        self.team_presence.place_id = Some(place);
        self.team_presence.last_saved = None;
        self.fetch_catchup(client_config.clone(), since, cx);
        let seed = super::coedit::Seed {
            kind: config.kind,
            url: config.url.clone(),
            room: client_config.room.clone(),
            key: client_config.key.clone(),
            enc_key: client_config.enc_key,
            user_id,
        };
        let (client, events) = Client::start(client_config);
        self.coedit_start(seed);
        self.team_presence.client = Some(client);
        self.team_presence.connection = Connection::Connecting;
        if self.team_presence.own_name.is_none() {
            self.look_up_own_name(user_id, cx);
        }
        self.team_presence.watch = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(TICK).await;
            if this
                .update(cx, |shell, cx| shell.presence_tick(&events, user_id, cx))
                .is_err()
            {
                return;
            }
        }));
        cx.notify();
    }

    /// The presence key this editor joins with: the open copy's, else the
    /// one saved on Roblox.
    pub(super) fn room_key(&self) -> Option<String> {
        rbx_presence::secret::read(&self.dom).or_else(|| self.team_presence.room_key.clone())
    }

    /// The dock's Share this place: writes the key and the relay into the
    /// place and connects (hosting the room when nobody else does).
    pub(super) fn share_place(&mut self, cx: &mut Context<Self>) {
        self.team_presence.sharing = true;
        self.connect_presence(cx);
    }

    /// Publishing with presence on shares the place: the key and the relay
    /// go into what is uploaded, so collaborators get them with it.
    pub(in crate::shell) fn share_on_publish(&mut self, cx: &mut Context<Self>) {
        let presence = &self.team_presence;
        if !presence.settings.enabled
            || presence.connection == Connection::Mock
            || rbx_presence::secret::read(&self.dom).is_some()
        {
            return;
        }
        self.team_presence.sharing = true;
        let saved = self.team_presence.room_key.take();
        if self.presence_setup(saved, cx).is_some() {
            self.connect_presence(cx);
        }
    }

    /// Fetches the "while you were away" summary once, off the UI thread, and
    /// shows it if it has anything and the user has not dismissed one.
    /// `since_ms` is the timestamp this client last caught up to for this
    /// place (0 the first time, so everything the transport still retains).
    fn fetch_catchup(
        &mut self,
        config: rbx_presence::client::Config,
        since_ms: u64,
        cx: &mut Context<Self>,
    ) {
        self.team_presence.catchup = None;
        self.team_presence.catchup_dismissed = false;
        cx.spawn(async move |this, cx| {
            let summary = cx
                .background_spawn(async move { rbx_presence::catchup::fetch(&config, since_ms) })
                .await;
            if let Ok(summary) = summary {
                if !summary.authors.is_empty() {
                    let _ = this.update(cx, |shell, cx| {
                        if !shell.team_presence.catchup_dismissed {
                            shell.team_presence.catchup = Some(summary);
                            cx.notify();
                        }
                    });
                }
            }
        })
        .detach();
    }

    /// Capture aid: with `DIFF_VARIABLE` set, seeds a last-seen snapshot
    /// and opens the "View changes" window on a canned, self-contained diff.
    fn apply_debug_presence_diff(&mut self, cx: &mut Context<Self>) {
        if std::env::var(DIFF_VARIABLE).as_deref() != Ok("1") {
            return;
        }
        let (before, after) = synthetic_diff_doms();
        let nodes = rbx_dom::diff::diff(&before, &after);
        let shell = cx.entity();
        cx.defer(move |cx| {
            let opened = crate::shell::argon_diff_window::ArgonDiffWindow::open_presence(
                shell.clone(),
                nodes,
                cx,
            );
            shell.update(cx, |shell, _| shell.team_presence.presence_diff = opened);
        });
    }

    /// Opens the catch-up diff ("View changes"): the place as this client
    /// last saw it against the place as it is now. Raises the window if one
    /// is already open; says so when nothing changed.
    pub(super) fn open_presence_diff(&mut self, cx: &mut Context<Self>) {
        if let Some(existing) = &self.team_presence.presence_diff {
            let _ = existing.update(cx, |_, window, _| window.activate_window());
            return;
        }
        let Some(before) = self.team_presence.before.clone() else {
            return;
        };
        let mut nodes = rbx_dom::diff::diff(&before, &self.dom);
        drop_defaults(&mut nodes, self.properties.db());
        if nodes.is_empty() {
            self.output.push(
                t!("teampresence-output-source"),
                Feedback::Info(t!("teampresence-no-changes").into()),
            );
            return;
        }
        let shell = cx.entity();
        // Deferred like `open_argon_diff`: opening a window renders it at
        // once, and this runs inside the click handler's own `Shell` update.
        cx.defer(move |cx| {
            let opened = crate::shell::argon_diff_window::ArgonDiffWindow::open_presence(
                shell.clone(),
                nodes,
                cx,
            );
            shell.update(cx, |shell, _| shell.team_presence.presence_diff = opened);
        });
    }

    /// Dismisses the catch-up block; it does not come back this session.
    pub(super) fn dismiss_catchup(&mut self, cx: &mut Context<Self>) {
        self.team_presence.catchup = None;
        self.team_presence.away_changes = 0;
        self.team_presence.catchup_dismissed = true;
        cx.notify();
    }

    /// Who this is to collaborators: the signed-in Roblox user, else the
    /// owner of the Open Cloud key.
    pub(super) fn presence_user_id(&self) -> Option<u64> {
        self.studio_presence.user_id.or(self.team_presence.key_user)
    }

    /// The name this editor goes by in the room.
    pub(super) fn presence_name(&self) -> String {
        let id = self.presence_user_id().unwrap_or(0);
        self.team_presence
            .own_name
            .clone()
            .unwrap_or_else(|| format!("User {id}"))
    }

    /// Asks Roblox who is signed in, then connects (or, signed out or
    /// offline, lands on "sign in").
    fn look_up_key_user(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let owner = cx
                .background_executor()
                .spawn(async move {
                    rbx_cloud::Client::signed_in()
                        .whoami()
                        .map(|account| account.id)
                })
                .await
                .ok()
                .filter(|&id| id != 0);
            let _ = this.update(cx, |shell, cx| {
                let presence = &mut shell.team_presence;
                presence.key_user = owner.or(presence.key_user);
                if presence.settings.enabled
                    && matches!(
                        presence.connection,
                        Connection::Connecting | Connection::NoUser
                    )
                    && presence.client.is_none()
                {
                    shell.connect_presence(cx);
                }
            });
        })
        .detach();
    }

    fn look_up_own_name(&mut self, user_id: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let name = cx
                .background_spawn(async move {
                    rbx_cloud::Client::signed_in().user_display_name(user_id)
                })
                .await;
            if let Ok(name) = name {
                let _ = this.update(cx, |shell, _| shell.team_presence.own_name = Some(name));
            }
        })
        .detach();
    }

    fn presence_tick(
        &mut self,
        events: &std::sync::mpsc::Receiver<Event>,
        user_id: u64,
        cx: &mut Context<Self>,
    ) {
        let now = now_ms();
        let mut changed = false;
        while let Ok(event) = events.try_recv() {
            let presence = &mut self.team_presence;
            match event {
                Event::Connected => presence.connection = Connection::Connected,
                Event::Snapshot(next) => {
                    if let Some(previous) = &presence.snapshot {
                        presence
                            .departed
                            .extend(model::departures(previous, &next, user_id, now));
                    }
                    presence.snapshot = Some(next);
                }
                Event::Disconnected(why) => presence.connection = Connection::Retrying(why),
                Event::Route(route) => {
                    presence.remote_paused = None;
                    presence.route = Some(route.clone());
                    self.coedit_route(&route);
                }
                Event::Rejected(why) => presence.connection = Connection::Rejected(why),
                Event::KeyConflict(found) => presence.key_conflict = found,
                Event::RemotePaused(paused) => presence.remote_paused = Some(paused),
            }
            changed = true;
        }

        // Seeing someone means our key works: a conflict then is theirs.
        if let (Some(_), Some(place), true) = (
            &self.team_presence.key_conflict,
            self.team_presence.place_id,
            self.team_presence.collaborators.is_empty(),
        ) {
            self.check_saved_key(place, false, cx);
        }
        self.team_presence
            .departed
            .retain(|gone| now.saturating_sub(gone.left_at) < model::DEPARTED_KEEP_MS);
        let state = self.own_state(user_id, now);
        let presence = &mut self.team_presence;
        let due = match &presence.last_sent {
            Some((last, at)) => *last != state || at.elapsed().as_millis() as u64 >= HEARTBEAT_MS,
            None => true,
        };
        if due {
            if let Some(client) = &presence.client {
                client.publish(state.clone());
            }
            presence.last_sent = Some((state, Instant::now()));
        }

        self.coedit_tick(cx);
        self.remote_play_tick(cx);
        changed |= self.refresh_collaborators(cx);
        if changed {
            cx.notify();
        }

        // Keep the last-seen timestamp fresh while connected, so catch-up
        // after a crash still starts from roughly where we are now.
        let due_save = self
            .team_presence
            .last_saved
            .is_none_or(|at| at.elapsed() >= SAVE_EVERY);
        if self.team_presence.connection == Connection::Connected && due_save {
            self.save_last_seen(false);
        }
    }

    /// Where per-place last-seen state is kept (under the editor's config
    /// dir). `None` when no config directory can be determined.
    fn presence_cache_dir() -> Option<std::path::PathBuf> {
        crate::settings::default_config_dir().map(|dir| dir.join("presence"))
    }

    /// This install's `rbx_presence::beacon` sender id, kept on disk so a
    /// reopened editor replaces its own earlier beacon rather than reading
    /// as a second editor on another key. A fresh one when it can't be kept.
    fn beacon_id() -> String {
        let path = Self::presence_cache_dir().map(|dir| dir.join("beacon-id"));
        if let Some(id) = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
            if id.len() == 16 {
                return id;
            }
        }
        let id = rbx_presence::secret::generate()[..16].to_owned();
        if let Some(path) = path {
            let _ = path.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(path, &id);
        }
        id
    }

    /// Persists the connected place's last-seen timestamp, and its snapshot
    /// when `snapshot` is set. Best effort: a store that cannot be written
    /// (no config dir, encode failure) is skipped, it only costs a wider
    /// catch-up next time.
    fn save_last_seen(&mut self, snapshot: bool) {
        let Some(place) = self.team_presence.place_id else {
            return;
        };
        let Some(dir) = Self::presence_cache_dir() else {
            return;
        };
        let bytes = snapshot
            .then(|| rbx_binary::serialize(&self.dom).ok())
            .flatten();
        if rbx_presence::lastseen::save(&dir, place, now_ms(), bytes.as_deref()).is_ok() {
            self.team_presence.last_saved = Some(Instant::now());
        }
    }

    fn own_state(&self, user_id: u64, now: u64) -> UserState {
        let dom = &self.dom;
        let path = |r| rbx_presence::paths::path_of(dom, r);
        let name = match &self.team_presence.own_name {
            Some(name) => name.clone(),
            None => format!("User {user_id}"),
        };
        model::own_state(
            user_id,
            &name,
            self.selected_all()
                .iter()
                .filter_map(|&r| path(r))
                .collect(),
            self.team_presence.camera,
            self.scripts.tabs.active().and_then(path),
            self.team_presence.edits.recent(now),
        )
    }

    /// Recomputes the collaborators; when they differ, updates the viewport
    /// layer too. Returns whether anything changed.
    pub(super) fn refresh_collaborators(&mut self, cx: &mut Context<Self>) -> bool {
        let presence = &self.team_presence;
        let own = self.presence_user_id().unwrap_or(0);
        let next = if self.native_tc.is_some() {
            self.native_collaborators()
        } else {
            model::collaborators(
                presence.snapshot.as_ref(),
                presence.members.as_deref(),
                &presence.departed,
                own,
                &self.dom,
                now_ms(),
            )
        };
        if next == presence.collaborators {
            return false;
        }
        let segments = viewport::segments(&self.dom, &self.database, &next);
        self.team_presence.collaborators = next;
        self.viewport
            .update(cx, |view, _| view.set_presence(segments));
        self.fetch_avatars(cx);
        true
    }

    /// Fetches the headshots of collaborators not asked for yet (none for
    /// the canned mock room, which stays offline); a failure leaves the
    /// coloured initial in its place.
    fn fetch_avatars(&mut self, cx: &mut Context<Self>) {
        if self.team_presence.connection == Connection::Mock {
            return;
        }
        let presence = &mut self.team_presence;
        let missing: Vec<u64> = presence
            .collaborators
            .iter()
            .map(|c| c.user_id)
            .filter(|id| *id != 0 && presence.avatar_asked.insert(*id))
            .collect();
        if missing.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move {
                    let client = rbx_cloud::Client::anonymous();
                    let Ok(urls) = client.user_headshot_urls(&missing) else {
                        return Vec::new();
                    };
                    urls.into_iter()
                        .filter_map(|(id, url)| {
                            let png = client.download_image(&url).ok()?;
                            let rgba = image::load_from_memory(&png).ok()?.to_rgba8();
                            let (w, h) = rgba.dimensions();
                            Some((
                                id,
                                crate::render_image::to_render_image(rgba.into_raw(), w, h)?,
                            ))
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.team_presence.avatars.extend(fetched);
                cx.notify();
            });
        })
        .detach();
    }

    /// The dock's Advanced section reveal.
    pub(super) fn toggle_presence_advanced(&mut self, cx: &mut Context<Self>) {
        self.team_presence.show_advanced = !self.team_presence.show_advanced;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{drop_defaults, key_plan, stalled_without_key, Connection, KeyPlan};
    use rbx_dom::{Variant, Vector3Data, WeakDom};

    /// Opening a place writes nothing into it: it joins the room of a key
    /// it already has (or Roblox's copy has), else waits to be shared.
    #[test]
    fn only_a_shared_place_gets_a_key_written() {
        let key = || Some("k".to_owned());
        assert_eq!(key_plan(false, None, None), KeyPlan::Wait);
        assert_eq!(key_plan(false, None, key()), KeyPlan::Join("k".into()));
        assert_eq!(key_plan(false, key(), None), KeyPlan::Join("k".into()));
        assert_eq!(key_plan(true, None, None), KeyPlan::Write(None));
        assert_eq!(key_plan(true, None, key()), KeyPlan::Write(key()));
    }

    #[test]
    fn only_presence_that_never_started_retries_when_the_key_lands() {
        assert!(stalled_without_key(true, &Connection::NoUser, false));
        assert!(stalled_without_key(true, &Connection::NoSecret, false));
        assert!(stalled_without_key(true, &Connection::Connecting, false));
        assert!(!stalled_without_key(true, &Connection::Connecting, true));
        assert!(!stalled_without_key(true, &Connection::Connected, true));
        assert!(!stalled_without_key(false, &Connection::Off, false));
        assert!(!stalled_without_key(true, &Connection::Mock, false));
    }

    #[test]
    fn an_added_part_shows_only_what_was_set() {
        let db = rbx_reflection::ReflectionDatabase::embedded();
        let before = {
            let mut dom = WeakDom::new();
            dom.new_instance("Workspace", "Workspace", None);
            dom
        };
        let mut after = WeakDom::new();
        let workspace = after.new_instance("Workspace", "Workspace", None);
        let ramp = after.new_instance("Part", "Ramp", Some(workspace));
        let props = after.get_mut(ramp).unwrap().properties_mut();
        props.insert("Anchored".into(), Variant::Bool(true));
        props.insert("CastShadow".into(), Variant::Bool(true));
        props.insert(
            "size".into(),
            Variant::Vector3(Vector3Data {
                x: 8.0,
                y: 1.0,
                z: 16.0,
            }),
        );
        props.insert("UniqueId".into(), Variant::String("00001b74".into()));
        props.insert("HistoryId".into(), Variant::String("0000".into()));

        let mut nodes = rbx_dom::diff::diff(&before, &after);
        drop_defaults(&mut nodes, &db);
        let names: Vec<&str> = nodes[0]
            .properties
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        // CastShadow is at its default; UniqueId and HistoryId are the
        // engine's own.
        assert_eq!(names, ["Anchored", "size"]);
    }
}
