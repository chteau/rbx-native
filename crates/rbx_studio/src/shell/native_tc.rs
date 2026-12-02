//! Team Create without Studio: this editor joins the place's Roblox-hosted
//! session itself (`rbx_tc`), so the place on screen is the live one and
//! edits flow both ways with real Studio collaborators. No plugin is needed.
//!
//! The same shape as `coedit`: local edits are found by comparing the DOM with
//! the copy last synced whenever its change counter moved, and remote edits
//! land as an undo step of their own. Joining replaces the open copy with the
//! server's place, and clears undo (it would otherwise lead back to the old
//! copy).

use std::time::Duration;

use gpui_kit::Context;
use rbx_tc::{replica::Replica, session::BUILD_0_749};

use super::Shell;

const TICK: Duration = Duration::from_millis(60);

pub(super) struct NativeTc {
    replica: Replica,
    place: u64,
    told_loaded: bool,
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
                    selection: Vec::new(),
                    unresolved: 0,
                    script: None,
                    camera: None,
                    edits: Vec::new(),
                })
            })
            .collect();
        out.sort_by_cached_key(|c| c.name.to_lowercase());
        out
    }

    /// Place › Join Team Create: connects to the linked place's session.
    pub(crate) fn join_team_create(&mut self, cx: &mut Context<Self>) {
        if self.native_tc.is_some() {
            self.warn("Team Create: already connected to this place.".into(), cx);
            return;
        }
        let Some(place) = crate::home::link_of(&self.path).map(|link| link.place_id) else {
            self.warn(
                "Team Create: link this place to a Roblox place first (Place \u{203a} Link to Roblox Place).".into(),
                cx,
            );
            return;
        };
        let Some(cookie) = self.studio_presence.session.clone() else {
            self.warn(
                "Team Create: sign in to Roblox first (Settings \u{203a} Accounts).".into(),
                cx,
            );
            return;
        };
        self.output.push_warning("Team Create: joining\u{2026}");
        let replica = Replica::connect(cookie.expose_secret().to_string(), place, &BUILD_0_749);
        self.native_tc = Some(NativeTc {
            replica,
            place,
            told_loaded: false,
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
        if let Some(tc) = self.native_tc.take() {
            self.native_tc_watch = None;
            self.output
                .push_warning(&format!("Team Create: left place {}.", tc.place));
            self.refresh_collaborators(cx);
            cx.notify();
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
        for note in tc.replica.push(&self.dom) {
            self.output.push_warning(&format!("Team Create: {note}"));
        }
        let poll = tc.replica.poll(&mut self.dom);
        for note in &poll.notes {
            self.output.push_warning(note);
        }
        if poll.loaded {
            self.history.clear();
            self.rebuild_explorer(cx);
            self.reflect_changes(&poll.changes, cx);
            self.refresh_collaborators(cx);
            if !tc.told_loaded {
                tc.told_loaded = true;
                self.output
                    .push_warning("Team Create: connected. This place is now the live one.");
            }
            cx.notify();
        } else if poll.changed {
            if let Some(before) = poll.before {
                self.push_history_snapshot(before);
                self.record_history_change(poll.changes.clone());
            }
            self.rebuild_explorer(cx);
            self.reflect_changes(&poll.changes, cx);
            self.refresh_collaborators(cx);
            cx.notify();
        }
        if let Some(why) = poll.closed {
            self.output
                .push_warning(&format!("Team Create: disconnected ({why})."));
            self.native_tc_watch = None;
            cx.notify();
            return;
        }
        self.native_tc = Some(tc);
    }
}
