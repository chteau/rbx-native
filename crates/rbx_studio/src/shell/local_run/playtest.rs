//! A Local Run as a recorded playtest, for the Playtests dock: what the
//! legacy Play's probe sends (`probe/record.luau`), read straight off the
//! running session instead. Every player's character is sampled at the
//! recording rate; joins, leaves, respawns, damage, deaths, chat and the
//! scripts' warnings and errors become events. The uplinks it makes go to
//! the same `playtests::recorder::Recorder` the legacy path feeds, so both
//! save the same `.rbxrec` and play back the same way.

use std::collections::HashMap;

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_play::protocol::{LogLevel, RecEvent, RecEventKind, RecSample, Side, Uplink};
use rbx_sim::{Peer, Session};

use crate::playtests::recorder::Recorder;

/// What was last seen of one player, to tell what changed.
#[derive(Debug, Default)]
struct Seen {
    character: Option<Ref>,
    health: Option<f32>,
    /// Died, until a new character comes.
    dead: bool,
}

/// One run's sampling in progress.
#[derive(Debug)]
pub(super) struct Sampler {
    /// Seconds between samples.
    every: f64,
    /// Session time of the next sample.
    next: f64,
    seen: HashMap<u64, Seen>,
}

/// A player as a recording names them: their `UserId` (test players' are
/// negative, kept apart as their two's complement).
fn user_of(dom: &WeakDom, player: Ref) -> Option<u64> {
    match dom.get(player)?.properties().get("UserId") {
        Some(Variant::Int64(id)) => Some(*id as u64),
        _ => None,
    }
}

fn child_named(dom: &WeakDom, parent: Ref, name: &str) -> Option<Ref> {
    dom.get(parent)?
        .children()
        .iter()
        .copied()
        .find(|c| dom.get(*c).is_some_and(|i| i.name() == name))
}

fn child_of_class(dom: &WeakDom, parent: Ref, class: &str) -> Option<Ref> {
    dom.get(parent)?
        .children()
        .iter()
        .copied()
        .find(|c| dom.get(*c).is_some_and(|i| i.class() == class))
}

/// The root part's position and facing (radians about +Y, as
/// [`RecSample::yaw`]).
fn root_of(dom: &WeakDom, character: Ref) -> Option<([f32; 3], f32)> {
    let root = child_named(dom, character, "HumanoidRootPart")?;
    match dom.get(root)?.properties().get("CFrame") {
        Some(Variant::CFrame(c)) => {
            let (p, r) = (c.position, c.rotation);
            // atan2(-look.x, -look.z), the look vector being -Z.
            Some(([p.x, p.y, p.z], r[2].atan2(r[8])))
        }
        _ => None,
    }
}

/// The character's `Humanoid.Health`; a humanoid that never had it set
/// is at its `MaxHealth` (100 by default).
fn health_of(dom: &WeakDom, character: Ref) -> Option<f32> {
    let humanoid = dom.get(child_of_class(dom, character, "Humanoid")?)?;
    let number = |name| match humanoid.properties().get(name) {
        Some(Variant::Float32(h)) => Some(*h),
        Some(Variant::Float64(h)) => Some(*h as f32),
        _ => None,
    };
    Some(
        number("Health")
            .or_else(|| number("MaxHealth"))
            .unwrap_or(100.0),
    )
}

fn character_of(dom: &WeakDom, player: Ref) -> Option<Ref> {
    match dom.get(player)?.properties().get("Character") {
        Some(Variant::Ref(r)) if dom.get(*r).is_some() => Some(*r),
        _ => None,
    }
}

impl Sampler {
    /// `None` when the rate is 0 (recording is off).
    pub(super) fn new(rate_hz: f32) -> Option<Sampler> {
        (rate_hz > 0.0).then(|| Sampler {
            every: 1.0 / f64::from(rate_hz),
            next: 0.0,
            seen: HashMap::new(),
        })
    }

    /// What changed since the last call, and a sample of every character
    /// when one is due. The server's DataModel says who is in the game and
    /// how they fare; each player's own client says where its character
    /// is (it owns it) and where its camera looks.
    pub(super) fn take(&mut self, session: &Session) -> Vec<Uplink> {
        let t = session.time();
        let server = session.server.dom();
        let mut out = Vec::new();
        let mut event = |user, kind, pos, amount, label: &str| {
            out.push(Uplink::RecEvent(RecEvent {
                t,
                user,
                kind,
                pos,
                amount,
                label: label.to_owned(),
                data: String::new(),
            }))
        };
        let mut present = Vec::new();
        let mut samples = Vec::new();
        let due = t + 1e-9 >= self.next;
        for client in &session.clients {
            let Some(user) = user_of(&server, client.player) else {
                continue;
            };
            present.push(user);
            let character = character_of(&server, client.player);
            let own = client.sim.dom();
            let root = character
                .and_then(|c| root_of(&own, c))
                .or_else(|| character.and_then(|c| root_of(&server, c)));
            let pos = root.map(|(pos, _)| pos);
            let seen = match self.seen.get_mut(&user) {
                Some(seen) => seen,
                None => {
                    event(user, RecEventKind::Join, pos, None, &client.name);
                    self.seen.entry(user).or_default()
                }
            };
            if character.is_some() && character != seen.character {
                if seen.character.is_some() {
                    event(user, RecEventKind::Respawn, pos, None, "");
                }
                seen.character = character;
                seen.health = None;
                seen.dead = false;
            }
            let health = character.and_then(|c| health_of(&server, c));
            if let (Some(before), Some(now)) = (seen.health, health) {
                if now < before {
                    let lost = f64::from(before - now);
                    event(user, RecEventKind::Damage, pos, Some(lost), "");
                }
            }
            if health.is_some_and(|h| h <= 0.0) && !seen.dead {
                seen.dead = true;
                event(user, RecEventKind::Death, pos, None, "");
            }
            if health.is_some() {
                seen.health = health;
            }
            if due {
                if let Some((pos, yaw)) = root {
                    let cam = client.sim.camera().map(|(c, _)| {
                        let (p, r) = (c.position, c.rotation);
                        [p.x, p.y, p.z, -r[2], -r[5], -r[8]]
                    });
                    samples.push(RecSample {
                        t,
                        user,
                        pos,
                        yaw,
                        cam,
                    });
                }
            }
        }
        let left: Vec<u64> = (self.seen.keys())
            .filter(|user| !present.contains(user))
            .copied()
            .collect();
        for user in left {
            self.seen.remove(&user);
            event(user, RecEventKind::Leave, None, None, "");
        }
        if due {
            // Whole steps from the first sample, so a slow tick doesn't
            // drift the rate.
            while self.next <= t + 1e-9 {
                self.next += self.every;
            }
            if !samples.is_empty() {
                out.push(Uplink::RecSamples { samples });
            }
        }
        out
    }

    /// The chat lines client `index` showed: the ones its own player sent
    /// become Chat events (every client shows every message; only the
    /// sender's own copy counts).
    pub(super) fn chat(
        &self,
        session: &Session,
        index: usize,
        lines: &[rbx_lua::server::ChatLine],
    ) -> Vec<Uplink> {
        let Some(client) = session.clients.get(index) else {
            return Vec::new();
        };
        let Some(user) = user_of(&session.server.dom(), client.player) else {
            return Vec::new();
        };
        lines
            .iter()
            .filter(|line| line.user_id as u64 == user && line.channel != "RBXSystem")
            .map(|line| {
                Uplink::RecEvent(RecEvent {
                    t: session.time(),
                    user,
                    kind: RecEventKind::Chat,
                    pos: None,
                    amount: None,
                    label: line.text.clone(),
                    data: String::new(),
                })
            })
            .collect()
    }
}

/// Hands `uplinks` to the Playtests recorder, while one records.
pub(super) fn feed(recorder: &mut Option<Recorder>, uplinks: Vec<Uplink>) {
    if let Some(recorder) = recorder {
        for uplink in &uplinks {
            recorder.uplink(uplink);
        }
    }
}

/// The warnings and errors scripts printed, as the legacy probe's `Log`
/// uplinks: the recorder keeps those as Warning and Error events.
pub(super) fn output_logs(time: f64, output: &[(Peer, rbx_lua::Output)]) -> Vec<Uplink> {
    output
        .iter()
        .flat_map(|(peer, out)| {
            let side = match peer {
                Peer::Server => Side::Server,
                Peer::Client(_) => Side::Client,
            };
            out.lines()
                .iter()
                .zip(out.kinds())
                .filter_map(move |(line, kind)| {
                    let level = match kind {
                        rbx_lua::LineKind::Warn => LogLevel::Warning,
                        rbx_lua::LineKind::Error => LogLevel::Error,
                        rbx_lua::LineKind::Print => return None,
                    };
                    Some(Uplink::Log {
                        side,
                        level,
                        message: line.clone(),
                        time,
                        parts: Vec::new(),
                        origin: None,
                        user_id: None,
                    })
                })
        })
        .collect()
}

#[cfg(test)]
#[path = "playtest_tests.rs"]
mod tests;
