//! Team Create without Studio: this editor joins the place's Roblox-hosted
//! session itself (`rbx_tc`), so the place on screen is the live one and
//! edits flow both ways with real Studio collaborators. No plugin is needed.
//!
//! The same shape as `coedit`: local edits are found by comparing the DOM with
//! the copy last synced whenever its change counter moved, and remote edits
//! land as an undo step of their own. Joining replaces the open copy with the
//! server's place, and clears undo (it would otherwise lead back to the old
//! copy).

use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use gpui_kit::*;
use rbx_tc::{
    builds::Builds,
    replica::Replica,
    session::{self, Close},
};

use super::Shell;

mod kicked;

const TICK: Duration = Duration::from_millis(60);
/// How often the saved place is read again for newer terrain: autosave keeps
/// catching up with the session, and the session's own edits stay on top.
const RESEED: Duration = Duration::from_secs(180);

pub(super) struct NativeTc {
    replica: Replica,
    place: u64,
    /// Live Studio's release number when the join started, if it could be read.
    live: Option<String>,
    /// The handshake values known when the join started.
    builds: Builds,
    told_loaded: bool,
    /// Whether the account was already in the session elsewhere when the
    /// join started, so the join closed that one.
    took_over: bool,
    /// The selection last announced, so only changes are sent.
    announced: Vec<rbx_dom::Ref>,
    /// Hash of the saved terrain last laid under the session's, and when it was read.
    seeded: Option<u64>,
    seeded_at: Instant,
}

/// What the Collaborators dock says about the native session.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum TcStatus {
    Joining,
    Connected,
    /// It ended: why, whether joining again can help, and the place while
    /// the "Multiple Sessions Detected" box is up for it.
    Ended {
        text: String,
        rejoin: bool,
        kicked: Option<u64>,
    },
}

/// Why a session ended, in words for the user, and whether to offer a rejoin.
/// `live` is Studio's current release number.
pub(super) fn explain_close(close: &Close, live: Option<&str>, builds: &Builds) -> (String, bool) {
    match close.code {
        Some(session::CLOSE_OTHER_STUDIO) => (t!("nativetc-close-other-studio").into(), true),
        Some(session::CLOSE_EARLIER_SESSION) => (t!("nativetc-close-earlier-session").into(), true),
        _ if close.during_handshake && live.is_some_and(|v| builds.newer_than_known(v)) => (
            t!(
                "nativetc-close-newer-handshake",
                live = live.unwrap_or_default(),
                known = builds.newest().version
            ),
            false,
        ),
        _ => (t!("nativetc-close-disconnected", reason = close), true),
    }
}

/// Whether `own` is among the session's members: the account is already in
/// it in Roblox Studio or another RbxNative, and joining closes that one.
fn already_in(own: Option<u64>, members: &[rbx_cloud::SessionMember]) -> bool {
    own.is_some_and(|own| members.iter().any(|m| m.id == own))
}

/// Whether `close` is the same account joining the place elsewhere, which
/// Studio answers with its "Multiple Sessions Detected" box.
fn kicked_out(close: &Close) -> bool {
    close.code == Some(session::CLOSE_OTHER_STUDIO)
}

/// The Team Create handshake values: the compiled ones plus the published
/// manifest's, cached for offline joins.
fn handshake_builds() -> Builds {
    let cache = rbx_assets::cache_root().map(|root| root.join("team-create"));
    Builds::load(cache.as_deref(), !rbx_net::is_offline())
}

/// Live Studio's release number, from the same reply the newer-API check
/// reads. `None` offline or when it can't be read.
fn live_studio_release() -> Option<String> {
    if rbx_net::is_offline() {
        return None;
    }
    crate::live_dump::studio_release(crate::live_dump::VERSION_URL).ok()
}

impl Shell {
    /// Everyone the server lists as in the session: its `Collaborator`
    /// instances, which every Studio client keeps current, plugin or not.
    pub(super) fn native_collaborators(&self) -> Vec<super::team_presence::model::Collaborator> {
        use super::team_presence::model::{Collaborator, Status};
        use rbx_dom::Variant;
        let own = self.presence_user_id().unwrap_or(0);
        let Some(service) = self.dom.root_refs().iter().copied().find(|r| {
            self.dom
                .get(*r)
                .is_some_and(|i| i.class() == "CollaboratorsService")
        }) else {
            return Vec::new();
        };
        let mut out: Vec<Collaborator> = self
            .dom
            .get(service)
            .map(|s| s.children().to_vec())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|r| {
                let i = self.dom.get(r).filter(|i| i.class() == "Collaborator")?;
                let user_id = match i.properties().get("UserId") {
                    Some(Variant::Int32(n)) => u64::try_from(*n).ok()?,
                    Some(Variant::Int64(n)) => u64::try_from(*n).ok()?,
                    _ => return None,
                };
                if user_id == own {
                    return None;
                }
                let name = match i.properties().get("Username") {
                    Some(Variant::String(n)) => n.clone(),
                    _ => i.name().to_string(),
                };
                let to_byte = |f: f32| (f.clamp(0.0, 1.0) * 255.0).round() as u8;
                let color = match i.properties().get("CollaboratorColor3") {
                    Some(Variant::Color3(c)) => (to_byte(c.r), to_byte(c.g), to_byte(c.b)),
                    _ => (128, 128, 128),
                };
                Some(Collaborator {
                    user_id,
                    name,
                    color,
                    client: None,
                    status: Status::Sending,
                    selection: self
                        .native_tc
                        .as_ref()
                        .map(|tc| tc.replica.selection_of(user_id).to_vec())
                        .unwrap_or_default(),
                    unresolved: 0,
                    script: match i.properties().get("CurDocGUID") {
                        Some(Variant::String(guid)) if !guid.is_empty() => {
                            self.script_with_guid(guid).and_then(|r| {
                                Some((rbx_presence::paths::path_of(&self.dom, r)?, Some(r)))
                            })
                        }
                        _ => None,
                    },
                    camera: match i.properties().get("CFrame") {
                        Some(Variant::CFrame(c)) => {
                            let mut m = [0.0; 12];
                            m[0] = f64::from(c.position.x);
                            m[1] = f64::from(c.position.y);
                            m[2] = f64::from(c.position.z);
                            for (k, v) in c.rotation.iter().enumerate() {
                                m[3 + k] = f64::from(*v);
                            }
                            Some(m)
                        }
                        _ => None,
                    },
                    edits: Vec::new(),
                })
            })
            .collect();
        out.sort_by_cached_key(|c| c.name.to_lowercase());
        out
    }

    /// The `Player` instance of user `own`.
    fn own_player(&self, own: u64) -> Option<rbx_dom::Ref> {
        let players = self
            .dom
            .root_refs()
            .iter()
            .copied()
            .find(|r| self.dom.get(*r).is_some_and(|i| i.class() == "Players"))?;
        self.dom.get(players)?.children().iter().copied().find(|p| {
            self.dom
                .get(*p)
                .is_some_and(|i| match i.properties().get("UserId") {
                    Some(rbx_dom::Variant::Int32(n)) => u64::try_from(*n).ok() == Some(own),
                    Some(rbx_dom::Variant::Int64(n)) => u64::try_from(*n).ok() == Some(own),
                    _ => false,
                })
        })
    }

    /// The script whose `ScriptGuid` is `guid`: what a collaborator's
    /// `CurDocGUID` names.
    fn script_with_guid(&self, guid: &str) -> Option<rbx_dom::Ref> {
        let mut stack: Vec<_> = self.dom.root_refs().to_vec();
        while let Some(r) = stack.pop() {
            let i = self.dom.get(r)?;
            if matches!(i.properties().get("ScriptGuid"), Some(rbx_dom::Variant::String(g)) if g == guid)
            {
                return Some(r);
            }
            stack.extend_from_slice(i.children());
        }
        None
    }

    /// Tells the user, once per place, that it has Team Create on and can be
    /// joined natively.
    pub(super) fn offer_team_create(&mut self, cx: &mut Context<Self>) {
        let Some(link) = crate::home::link_of(&self.path) else {
            return;
        };
        if self.native_tc.is_some() || self.native_tc_offered == Some(link.place_id) {
            return;
        }
        let Some(cookie) = self.studio_presence.session.clone() else {
            return;
        };
        self.native_tc_offered = Some(link.place_id);
        cx.spawn(async move |this, cx| {
            let on = cx
                .background_spawn(async move {
                    rbx_cloud::team_create_enabled(&cookie, link.universe_id)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if on.unwrap_or(false) && shell.native_tc.is_none() {
                    shell.output.push_warning(t!("nativetc-offer"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Writes this editor's camera and activity into its own `Collaborator`
    /// instance, which is how the other clients draw it.
    fn publish_own_presence(&mut self) -> Option<(rbx_dom::Ref, u64, u32)> {
        use rbx_dom::{CFrameData, Variant, Vector3Data};
        let c = self.team_presence.camera?;
        let own = self.presence_user_id().unwrap_or(0);
        let service = self.dom.root_refs().iter().copied().find(|r| {
            self.dom
                .get(*r)
                .is_some_and(|i| i.class() == "CollaboratorsService")
        })?;
        let me = self
            .dom
            .get(service)
            .map(|s| s.children().to_vec())
            .unwrap_or_default()
            .into_iter()
            .find(|r| {
                self.dom.get(*r).is_some_and(|i| {
                    matches!(i.properties().get("UserId"), Some(Variant::Int32(n)) if u64::try_from(*n).ok() == Some(own))
                })
            })?;
        let mut told = None;
        let guid = self
            .scripts
            .tabs
            .active()
            .and_then(|r| self.dom.get(r))
            .and_then(|i| match i.properties().get("ScriptGuid") {
                Some(Variant::String(g)) => Some(g.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let shown = self
            .dom
            .get(me)
            .and_then(|i| match i.properties().get("CurDocGUID") {
                Some(Variant::String(g)) => Some(g.clone()),
                _ => None,
            });
        let status = if guid.is_empty() { 1 } else { 2 };
        if shown.as_deref() != Some(guid.as_str()) {
            // Studio's own writes: status 2 with a script open, 1 without.
            let _ = self
                .dom
                .set_property(me, "CurDocGUID", Variant::String(guid));
            let _ = self.dom.set_property(me, "Status", Variant::Enum(status));
            let written = self.dom.take_changes();
            self.note_explorer(&written);
            told = Some((service, own, status));
        }
        let next = Variant::CFrame(CFrameData {
            position: Vector3Data {
                x: c[0] as f32,
                y: c[1] as f32,
                z: c[2] as f32,
            },
            rotation: std::array::from_fn(|k| c[3 + k] as f32),
        });
        if self.dom.get(me).and_then(|i| i.properties().get("CFrame")) != Some(&next) {
            // Studio keeps the same pose on the user's Player, where the
            // other clients' cameras are drawn from.
            if let Some(player) = self.own_player(own) {
                let _ =
                    self.dom
                        .set_property(player, "CloudEditCameraCoordinateFrame", next.clone());
            }
            let _ = self.dom.set_property(me, "CFrame", next);
            let _ = self.dom.set_property(me, "IsIdle", Variant::Bool(false));
            // Not an edit of the place: nothing to undo or save.
            let written = self.dom.take_changes();
            self.note_explorer(&written);
        }
        told
    }

    /// Place › Join Team Create: connects to the linked place's session.
    pub(crate) fn join_team_create(&mut self, cx: &mut Context<Self>) {
        if self.native_tc.is_some() || self.native_tc_status == Some(TcStatus::Joining) {
            self.warn(t!("nativetc-already-connected").into(), cx);
            return;
        }
        let Some(place) = crate::home::link_of(&self.path).map(|link| link.place_id) else {
            self.warn(t!("nativetc-link-first").into(), cx);
            return;
        };
        let Some(cookie) = self.studio_presence.session.clone() else {
            self.warn(t!("nativetc-sign-in-first").into(), cx);
            return;
        };
        self.output.push_warning(t!("nativetc-joining"));
        self.native_tc_status = Some(TcStatus::Joining);
        cx.spawn(async move |this, cx| {
            let asked = cookie.clone();
            let (live, members, builds) = cx
                .background_spawn(async move {
                    // Unreadable members only cost the note, never the join.
                    let members = rbx_cloud::team_create_members(&asked, place).unwrap_or_default();
                    (live_studio_release(), members, handshake_builds())
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                // Left (or failed) while the release was asked for.
                if shell.native_tc_status == Some(TcStatus::Joining) {
                    let took_over = already_in(shell.presence_user_id(), &members);
                    shell.connect_native_tc(place, cookie, live, builds, took_over, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn connect_native_tc(
        &mut self,
        place: u64,
        cookie: rbx_cloud::heartbeats::SessionCookie,
        live: Option<String>,
        builds: Builds,
        took_over: bool,
        cx: &mut Context<Self>,
    ) {
        let attempts = builds.attempts(live.as_deref());
        let replica = Replica::connect(cookie.clone(), place, attempts);
        self.native_tc = Some(NativeTc {
            replica,
            place,
            live,
            builds,
            told_loaded: false,
            took_over,
            announced: Vec::new(),
            seeded: None,
            seeded_at: Instant::now(),
        });
        self.native_tc_watch = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(TICK).await;
            if this
                .update(cx, |shell, cx| shell.native_tc_tick(cx))
                .is_err()
            {
                return;
            }
        }));
        cx.notify();
    }

    pub(crate) fn leave_team_create(&mut self, cx: &mut Context<Self>) {
        self.native_tc_status = None;
        if let Some(tc) = self.native_tc.take() {
            self.native_tc_watch = None;
            self.output
                .push_warning(&t!("nativetc-left", place = tc.place));
            self.refresh_collaborators(cx);
            cx.notify();
        }
    }

    /// The join delivers no terrain, only later edits, so the terrain the
    /// place already had comes from its saved file and goes under them.
    fn seed_native_terrain(&mut self, place: u64, cx: &mut Context<Self>) {
        let Some(cookie) = self.studio_presence.session.clone() else {
            return;
        };
        if let Some(tc) = &mut self.native_tc {
            tc.seeded_at = Instant::now();
        }
        cx.spawn(async move |this, cx| {
            let raw = cx
                .background_spawn(async move { saved_terrain(cookie, place) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                let Some(mut tc) = shell.native_tc.take() else {
                    return;
                };
                match raw {
                    Ok(Some(raw)) => {
                        let mut hasher = std::collections::hash_map::DefaultHasher::new();
                        raw.hash(&mut hasher);
                        let hash = hasher.finish();
                        if tc.seeded != Some(hash) {
                            tc.seeded = Some(hash);
                            let changes = tc.replica.seed_terrain(&mut shell.dom, &raw);
                            shell.reflect_changes(&changes, cx);
                        }
                    }
                    Ok(None) => {}
                    Err(why) if tc.seeded.is_none() => shell
                        .output
                        .push_warning(&t!("nativetc-terrain-unreadable", why = why)),
                    Err(_) => {}
                }
                shell.native_tc = Some(tc);
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks the server to stream the terrain: it sends some once this
    /// client's replication focus is the Terrain.
    fn focus_native_terrain(&self, tc: &mut NativeTc) {
        let mut stack = self.dom.root_refs().to_vec();
        let mut terrain = None;
        while let Some(r) = stack.pop() {
            let Some(i) = self.dom.get(r) else { continue };
            if i.class() == "Terrain" {
                terrain = Some(r);
                break;
            }
            stack.extend_from_slice(i.children());
        }
        let player = self.presence_user_id().and_then(|own| self.own_player(own));
        if let (Some(terrain), Some(player)) = (terrain, player) {
            tc.replica.set_focus(player, terrain);
        }
    }

    fn native_tc_tick(&mut self, cx: &mut Context<Self>) {
        // During Play the DOM is the live game's, which is never synced.
        if self.live_shown() || self.local_run_shown() {
            return;
        }
        let Some(mut tc) = self.native_tc.take() else {
            return;
        };
        // Typing still on its debounce is a local edit too.
        self.flush_script_edits(cx);
        // The viewport only reports its pose when it moves; the others need
        // it from the start.
        if self.team_presence.camera.is_none() {
            if let Some(pose) = self.viewport.read(cx).pose() {
                self.presence_pose(pose);
            }
        }
        if let Some((service, user, status)) = self.publish_own_presence() {
            tc.replica.announce_status(service, user, status);
        }
        let now = self.selection.all().to_vec();
        if now != tc.announced {
            // Kept for the next tick when our `Player` has not arrived yet.
            if let Some(player) = self.presence_user_id().and_then(|own| self.own_player(own)) {
                tc.replica.announce_selection(player, &now);
                tc.announced = now;
            }
        }
        if tc.told_loaded && tc.seeded_at.elapsed() >= RESEED {
            tc.seeded_at = Instant::now();
            self.seed_native_terrain(tc.place, cx);
        }
        for note in tc.replica.push(&self.dom) {
            self.output
                .push_warning(&t!("nativetc-message", message = note));
        }
        let poll = tc.replica.poll(&mut self.dom);
        for note in &poll.notes {
            self.output.push_warning(note);
        }
        if poll.loaded {
            self.history.clear();
            self.sync_explorer(&poll.changes, cx);
            self.reflect_changes(&poll.changes, cx);
            self.refresh_collaborators(cx);
            if !tc.told_loaded {
                tc.told_loaded = true;
                self.native_tc_status = Some(TcStatus::Connected);
                self.output.push_warning(t!("nativetc-connected"));
                if tc.took_over {
                    self.output.push_warning(t!("nativetc-took-over"));
                }
                self.seed_native_terrain(tc.place, cx);
                self.focus_native_terrain(&mut tc);
            }
            cx.notify();
        } else if poll.changed {
            if let Some(before) = poll.before {
                self.push_history_snapshot(before);
                self.record_history_change(poll.changes.clone());
            }
            self.sync_explorer(&poll.changes, cx);
            self.reflect_changes(&poll.changes, cx);
            self.refresh_collaborators(cx);
            cx.notify();
        }
        if let Some(close) = poll.closed {
            let (text, rejoin) = explain_close(&close, tc.live.as_deref(), &tc.builds);
            self.output
                .push_warning(&t!("nativetc-message", message = text));
            self.native_tc_status = Some(TcStatus::Ended {
                text,
                rejoin,
                kicked: kicked_out(&close).then_some(tc.place),
            });
            self.native_tc_watch = None;
            self.set_panel_open(super::Panel::Collaborators, true, cx);
            self.refresh_collaborators(cx);
            cx.notify();
            return;
        }
        self.native_tc = Some(tc);
    }
}

/// The `SmoothGrid` of the place's last saved version, if it has terrain.
fn saved_terrain(
    cookie: rbx_cloud::heartbeats::SessionCookie,
    place: u64,
) -> Result<Option<Vec<u8>>, String> {
    let bytes = rbx_cloud::Client::with_session(cookie)
        .download_place_signed(place)
        .map_err(|e| e.to_string())?;
    let dom = rbx_viewer::parse_place(&bytes, std::path::Path::new(t!("nativetc-saved-place")))?;
    let mut stack = dom.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        let Some(i) = dom.get(r) else { continue };
        if i.class() == "Terrain" {
            return Ok(match i.properties().get("SmoothGrid") {
                Some(rbx_dom::Variant::Unknown { raw, .. }) => Some(raw.to_vec()),
                _ => None,
            });
        }
        stack.extend_from_slice(i.children());
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::{already_in, explain_close, kicked_out};
    use rbx_cloud::SessionMember;
    use rbx_tc::builds::Builds;
    use rbx_tc::session::{Close, CLOSE_EARLIER_SESSION, CLOSE_HANDSHAKE, CLOSE_OTHER_STUDIO};

    fn close(code: Option<u64>, during_handshake: bool) -> Close {
        Close {
            code,
            during_handshake,
            why: "raw reason".into(),
        }
    }

    #[test]
    fn a_failed_handshake_on_a_newer_studio_asks_for_an_update() {
        let (text, rejoin) = explain_close(
            &close(Some(CLOSE_HANDSHAKE), true),
            Some("0.752.0.7521234"),
            &Builds::compiled(),
        );
        assert!(
            text.starts_with(
                "Roblox updated Team Create's handshake, this RbxNative needs an update."
            ),
            "{text}"
        );
        assert!(
            text.contains("0.752.0.7521234") && text.contains("0.751"),
            "{text}"
        );
        assert!(!rejoin);
        // Any failure before the schema counts, not only the handshake code.
        let (text, _) = explain_close(&close(None, true), Some("0.752.0.1"), &Builds::compiled());
        assert!(text.contains("needs an update"), "{text}");
    }

    #[test]
    fn known_builds_and_late_failures_keep_the_plain_reason() {
        for (live, during) in [
            (Some("0.749.0.7491426"), true),
            (Some("0.750.0.7502041"), true),
            (Some("0.751.0.7511587"), true),
            (None, true),
            (Some("0.751.0.1"), false),
        ] {
            let (text, rejoin) = explain_close(
                &close(Some(CLOSE_HANDSHAKE), during),
                live,
                &Builds::compiled(),
            );
            assert_eq!(text, "disconnected: raw reason.");
            assert!(rejoin);
        }
    }

    #[test]
    fn the_same_account_elsewhere_is_explained_and_offers_a_rejoin() {
        for code in [CLOSE_OTHER_STUDIO, CLOSE_EARLIER_SESSION] {
            // Even on a newer Studio: this is not the handshake.
            let (text, rejoin) = explain_close(
                &close(Some(code), true),
                Some("0.751.0.1"),
                &Builds::compiled(),
            );
            assert!(text.contains("one session per place"), "{text}");
            assert!(rejoin);
        }
    }

    #[test]
    fn only_a_newer_session_elsewhere_raises_the_multiple_sessions_box() {
        assert!(kicked_out(&close(Some(CLOSE_OTHER_STUDIO), false)));
        for code in [Some(CLOSE_EARLIER_SESSION), Some(CLOSE_HANDSHAKE), None] {
            assert!(!kicked_out(&close(code, false)), "{code:?}");
        }
    }

    #[test]
    fn joining_while_the_account_is_in_the_session_is_noticed() {
        let member = |id| SessionMember {
            id,
            name: format!("user{id}"),
            display_name: String::new(),
        };
        let members = [member(7), member(42)];
        assert!(already_in(Some(42), &members));
        assert!(!already_in(Some(5), &members));
        // Signed out or no session: nothing to say.
        assert!(!already_in(None, &members));
        assert!(!already_in(Some(42), &[]));
    }
}
