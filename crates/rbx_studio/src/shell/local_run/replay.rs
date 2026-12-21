//! Test › Replay: every Local Run is recorded (`rbx_sim::replay`); Replay
//! plays the last one back frame for frame, with a transport under the
//! ribbon (play/pause, speed, step a frame, a rail to scrub), and says
//! where the replay first left the recording. Scrubbing back re-simulates
//! from the start: a Luau VM can't be snapshotted, so there are no
//! keyframes to jump to. Save recording keeps one in the user's data
//! directory for `examples/replay.rs` or a later session.

use std::path::Path;

use gpui_kit::assets::IconName;
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{h_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_sim::replay::{Divergence, Playback, Recording};

use super::worker::{Side, Slot, Worker};
use super::{changes_between, push_row, stash_edited, Running, Started, Stash};
use crate::command_bar::Feedback;
use crate::history::{History, DEFAULT_CAP};
use crate::properties::Properties;
use crate::shell::{chrome, Shell};
use crate::tokens;

/// Frames a scrub runs per tick on its way to where it was dropped.
pub(super) const SEEK_FRAMES_PER_TICK: u64 = 120;

const SPEEDS: [f64; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];

/// A replay in progress.
pub(super) struct ReplayState {
    /// What plays back (the session thread has its playback).
    pub(super) recording: Recording,
    pub(super) frames: u64,
    pub(super) speed: f64,
    /// Where it first left the recording.
    pub(super) divergence: Option<Divergence>,
    /// A scrub on its way to this frame.
    pub(super) seek: Option<u64>,
}

/// A recording's seed, different every run.
pub(super) fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

/// The session `recording` plays into and its playback, past its first
/// frame (the start and the joins), with the peer to show.
fn begin(recording: Recording) -> Result<(rbx_sim::Session, Playback, Option<Divergence>), String> {
    let (mut session, mut playback) = Playback::start(recording)?;
    let first = playback.step(&mut session).err();
    session.server.watch_view_changes();
    for client in &mut session.clients {
        client.sim.watch_view_changes();
    }
    Ok((session, playback, first))
}

/// On the session thread: the replay back to the recording's first frame,
/// re-simulated (a scrub back starts there); its divergence there.
pub(super) fn restart(side: &mut Side) -> Result<Option<Divergence>, String> {
    let Some(playback) = side.playback.as_ref() else {
        return Ok(None);
    };
    let (session, playback, first) = begin(playback.recording().clone())?;
    side.session = session;
    side.playback = Some(playback);
    side.diverged = first.is_some();
    Ok(first)
}

/// The peer a replay shows: `view` while the session has it, else the
/// first player, else the server.
pub(super) fn view_in(side: &Side, view: rbx_sim::Peer) -> rbx_sim::Peer {
    let count = side.session.clients.len();
    match view {
        rbx_sim::Peer::Client(i) if i < count => view,
        _ if count > 0 => rbx_sim::Peer::Client(0),
        _ => rbx_sim::Peer::Server,
    }
}

impl Shell {
    pub(crate) fn local_run_replaying(&self) -> bool {
        self.play
            .live
            .local
            .running
            .as_ref()
            .is_some_and(|run| run.replay.is_some())
    }

    /// The recording Replay and Save recording would take, when this
    /// thread has it: the replay's, else the last run's. A live run's is
    /// on the session's thread.
    fn local_run_current_recording(&self) -> Option<Recording> {
        match &self.play.live.local.running {
            Some(run) => run.replay.as_ref().map(|replay| replay.recording.clone()),
            None => self.play.live.local.recording.clone(),
        }
    }

    pub(crate) fn local_run_has_recording(&self) -> bool {
        match &self.play.live.local.running {
            Some(_) => true,
            None => self.play.live.local.recording.is_some(),
        }
    }

    /// Save recording: into the user's data directory, named after the
    /// place and the time.
    pub(crate) fn local_run_save_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(run) = self
            .play
            .live
            .local
            .running
            .as_ref()
            .filter(|run| run.replay.is_none())
        {
            let recording = run.worker.ask(|side| side.session.recording());
            cx.spawn(async move |this, cx| {
                if let Ok(Some(recording)) = recording.await {
                    let _ = this.update(cx, |shell, cx| shell.local_run_save(recording, cx));
                }
            })
            .detach();
            return;
        }
        if let Some(recording) = self.local_run_current_recording() {
            self.local_run_save(recording, cx);
        }
    }

    fn local_run_save(&mut self, recording: Recording, cx: &mut Context<Self>) {
        let row = match rbx_sim::replay::default_dir() {
            Some(dir) => {
                let stem = self
                    .path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("place");
                let path = dir.join(format!("{stem}-{}.rbxnrec", seed() / 1_000_000));
                match recording.save(&path) {
                    Ok(()) => Feedback::Info(tn!(
                        recording.frame_count(),
                        "localrun3-recording-saved",
                        path = path.display()
                    )),
                    Err(why) => Feedback::Error(t!("localrun3-save-failed", why = why)),
                }
            }
            None => Feedback::Error(t!("localrun3-save-no-directory").into()),
        };
        push_row(&mut self.output, row);
        cx.notify();
    }

    /// Replay: the run in progress stops (keeping its recording) and its
    /// recording, or the last one, plays back once it has.
    pub(crate) fn local_run_replay(&mut self, cx: &mut Context<Self>) {
        if self.local_run_active() {
            let recording = self.local_run_current_recording();
            self.play.live.local.after_stop = Some(super::AfterStop::Replay(recording));
            self.local_run_stop(cx);
            return;
        }
        if let Some(recording) = self.local_run_current_recording() {
            self.local_run_replay_recording(recording, cx);
        }
    }

    /// `RBX_STUDIO_LOCAL_RUN=replay:<file>`: plays a saved recording back
    /// at startup.
    pub(super) fn local_run_replay_file(&mut self, file: &Path, cx: &mut Context<Self>) {
        match Recording::load(file) {
            Ok(recording) => self.local_run_replay_recording(recording, cx),
            Err(why) => push_row(
                &mut self.output,
                Feedback::Error(t!("localrun3-open-failed", why = why)),
            ),
        }
    }

    /// A `.rbxnrec` opened as a window of its own (see
    /// `main::open_run_recording`): it replays at once, and Replay and Save
    /// recording keep working on it after Stop.
    pub(in crate::shell) fn local_run_open_recording(
        &mut self,
        opened: crate::playtests::repro::OpenedRun,
        cx: &mut Context<Self>,
    ) {
        self.play.live.local.opened = Some(opened.file);
        self.play.live.local.recording = Some(opened.recording.clone());
        self.local_run_replay_recording(opened.recording, cx);
    }

    /// Plays `recording` back: its session starts on a thread of its own,
    /// then shows here.
    pub(super) fn local_run_replay_recording(
        &mut self,
        recording: Recording,
        cx: &mut Context<Self>,
    ) {
        if !self.local_run_can_start() {
            return;
        }
        let cancel = self.local_run_begin_start();
        let kept = recording.clone();
        let edited = self.dom.clone();
        let (worker, started) = Worker::spawn(move || {
            let (session, playback, first) = begin(recording)?;
            let mut side = Side::new(session);
            side.playback = Some(playback);
            side.diverged = first.is_some();
            let view = view_in(&side, rbx_sim::Peer::Client(0));
            side.slots = vec![(Slot::Main, view)];
            let shown = side.shown(view);
            let changes = changes_between(&edited, &shown);
            let snapshots = shown.snapshot(&changes);
            let started = Started {
                status: side.status(),
                shown,
                changes,
                snapshots,
                output: Vec::new(),
            };
            Ok((side, (started, view, first)))
        });
        cx.spawn(async move |this, cx| {
            let started = started
                .await
                .unwrap_or_else(|_| Err(t!("localrun-session-lost").to_owned()));
            let _ = this.update(cx, |shell, cx| {
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                shell.play.live.local.starting = false;
                shell.local_run_replay_started(worker, kept, started, cx);
            });
        })
        .detach();
    }

    /// A replay's session is up on its thread (or couldn't start).
    fn local_run_replay_started(
        &mut self,
        worker: Worker,
        recording: Recording,
        started: Result<(Started, rbx_sim::Peer, Option<Divergence>), String>,
        cx: &mut Context<Self>,
    ) {
        let (started, view, first) = match started {
            Ok(started) => started,
            Err(why) => {
                push_row(
                    &mut self.output,
                    Feedback::Error(t!("localrun3-replay-start-failed", why = why)),
                );
                cx.notify();
                return;
            }
        };
        let frames = recording.frame_count();
        let engine = recording.engine.clone();
        let history = std::mem::replace(&mut self.history, History::new(DEFAULT_CAP));
        let selection = self.selected_all().to_vec();
        self.deselect(cx);
        let dom = stash_edited(&mut self.dom, started.shown);
        let (snapshots, back) = (started.snapshots, started.changes);
        self.viewport
            .update(cx, |viewport, _| viewport.apply_changes(snapshots, back));
        if let Some(divergence) = &first {
            push_row(
                &mut self.output,
                Feedback::Error(t!("localrun3-replay-divergence", divergence = divergence)),
            );
        }
        let stash = Stash {
            dom,
            history,
            selection,
        };
        let mut run = Running::new(worker, started.status, view, stash);
        run.task = Some(Self::local_run_loop(&run.worker, cx));
        self.local_run_feed(&mut run, false, cx);
        run.replay = Some(ReplayState {
            recording,
            frames,
            speed: 1.0,
            divergence: first,
            seek: None,
        });
        self.play.live.local.running = Some(run);
        self.properties = Properties::new(self.database.clone());
        self.rebuild_explorer(cx);
        let seconds = format!("{:.1}", frames as f64 / super::FRAME_HZ);
        let line = if engine == rbx_sim::replay::ENGINE {
            tn!(frames, "localrun3-replaying", seconds = seconds)
        } else {
            tn!(
                frames,
                "localrun3-replaying-engine",
                seconds = seconds,
                recorded = engine,
                current = rbx_sim::replay::ENGINE
            )
        };
        push_row(&mut self.output, Feedback::Info(line));
        cx.notify();
    }

    fn local_run_replay_speed(&mut self, cx: &mut Context<Self>) {
        if let Some(replay) = self
            .play
            .live
            .local
            .running
            .as_mut()
            .and_then(|r| r.replay.as_mut())
        {
            let at = SPEEDS.iter().position(|s| *s == replay.speed).unwrap_or(2);
            replay.speed = SPEEDS[(at + 1) % SPEEDS.len()];
            cx.notify();
        }
    }

    /// A scrub on the rail: `fraction` of the way through the recording.
    fn local_run_replay_seek(&mut self, fraction: f32, cx: &mut Context<Self>) {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        if let Some(replay) = run.replay.as_mut() {
            let target = (f64::from(fraction) * replay.frames as f64).round() as u64;
            replay.seek = Some(target);
            run.seeks += 1;
            let id = run.seeks;
            run.worker.post(move |side| side.clock.seek(id, target));
            cx.notify();
        }
    }

    fn replay_rail(&mut self, cx: &mut Context<Self>) -> Entity<SliderState> {
        if let Some(rail) = &self.play.live.local.rail {
            return rail.clone();
        }
        let rail = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.0005));
        cx.subscribe(&rail, |shell, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change(SliderValue::Single(value)) = event {
                shell.local_run_replay_seek(*value, cx);
            }
        })
        .detach();
        self.play.live.local.rail = Some(rail.clone());
        rail
    }

    /// The replay transport, under the ribbon while a replay runs.
    pub(crate) fn replay_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let run = self.play.live.local.running.as_ref()?;
        let replay = run.replay.as_ref()?;
        let frames = replay.frames.max(1);
        let frame = run.status.frame.min(frames);
        let (paused, speed, seek) = (run.paused, replay.speed, replay.seek);
        let seeking = seek.is_some();
        let divergence = replay.divergence.clone();
        let rail = self.replay_rail(cx);
        // A scrub on its way shows where it's going.
        let at = seek.unwrap_or(frame).min(frames) as f32 / frames as f32;
        if rail.read(cx).value().end() != at {
            rail.update(cx, |rail, cx| rail.set_value(at, window, cx));
        }
        let tool = |id: &'static str, icon, label, enabled: bool| {
            chrome::icon_button(id, icon, label)
                .debug_selector(move || id.into())
                .when(!enabled, |this| this.opacity(0.4).cursor_not_allowed())
        };
        let status = match &divergence {
            Some(d) => {
                // The headline; the changes that differed are in the Output.
                let full = d.to_string();
                let text = match full.split_once("; in the replay") {
                    Some((head, _)) => t!("localrun3-divergence-details", head = head),
                    None => full,
                };
                h_flex()
                    .id("replay-status")
                    .gap(px(5.))
                    .items_center()
                    .text_color(tokens::warning())
                    .child(Icon::new(IconName::TriangleAlert).size(tokens::text_sm()))
                    .child(t!("localrun3-diverged-at", frame = d.frame))
                    .tooltip(move |window, cx| {
                        crate::shell::tooltip::text(text.clone(), window, cx)
                    })
            }
            None => h_flex()
                .id("replay-status")
                .gap(px(5.))
                .items_center()
                .text_color(tokens::diff_add())
                .child(Icon::new(IconName::CircleCheck).size(tokens::text_sm()))
                .child(t!("localrun3-matches"))
                .tooltip(|window, cx| {
                    crate::shell::tooltip::text(t!("localrun3-matches-tooltip"), window, cx)
                }),
        };
        let readout = format!(
            "{frame} / {frames}  \u{b7}  {:.2} s",
            frame as f64 / super::FRAME_HZ
        );
        let speed_label = match speed {
            s if s < 1.0 => format!("{s}\u{d7}"),
            s => format!("{}\u{d7}", s as u32),
        };
        Some(
            h_flex()
                .id("replay-bar")
                .w_full()
                .h(tokens::dock_tabs_height())
                .flex_none()
                .items_center()
                .gap(px(4.))
                .px(px(10.))
                .bg(tokens::chrome())
                .border_b(px(1.))
                .border_color(tokens::border())
                .text_size(tokens::text_sm())
                .text_color(tokens::text_label())
                .child(
                    h_flex()
                        .gap(px(6.))
                        .items_center()
                        .pr(px(6.))
                        .child(Icon::new(IconName::Film).size(tokens::text_sm()))
                        .child(
                            div()
                                .text_color(tokens::text_strong())
                                .child(t!("localrun3-replay")),
                        ),
                )
                .child(
                    tool(
                        "replay-restart",
                        IconName::RotateCcw,
                        t!("localrun3-back-to-start"),
                        true,
                    )
                    .on_click(cx.listener(|shell, _, _, cx| shell.local_run_replay_seek(0., cx))),
                )
                .child(
                    tool(
                        "replay-play",
                        if paused {
                            IconName::Play
                        } else {
                            IconName::Pause
                        },
                        t!("localrun3-play-pause"),
                        true,
                    )
                    .on_click(cx.listener(|shell, _, _, cx| shell.local_run_pause(cx))),
                )
                .child(
                    tool(
                        "replay-step",
                        IconName::ChevronRight,
                        t!("localrun3-step-frame"),
                        paused,
                    )
                    .on_click(cx.listener(|shell, _, _, cx| shell.local_run_step_frame(cx))),
                )
                .child(
                    div()
                        .id("replay-speed")
                        .debug_selector(|| "replay-speed".into())
                        .min_w(px(40.))
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(tokens::radius())
                        .text_center()
                        .text_color(tokens::text_strong())
                        .hover(|this| this.bg(tokens::accent_soft()))
                        .cursor_pointer()
                        .child(speed_label)
                        .tooltip(|window, cx| {
                            crate::shell::tooltip::text(t!("localrun3-playback-speed"), window, cx)
                        })
                        .on_click(cx.listener(|shell, _, _, cx| shell.local_run_replay_speed(cx))),
                )
                .child(
                    div()
                        .flex_1()
                        .mx(px(8.))
                        .when(seeking, |this| this.opacity(0.6))
                        .child(crate::shell::rows::rail_slider(&rail, cx)),
                )
                .child(
                    div()
                        .min_w(px(132.))
                        .text_color(tokens::text_muted())
                        .child(readout),
                )
                .child(status)
                .child(div().w(px(8.)))
                .child(
                    tool(
                        "replay-save",
                        IconName::Save,
                        t!("localrun3-save-recording"),
                        true,
                    )
                    .on_click(cx.listener(|shell, _, _, cx| shell.local_run_save_recording(cx))),
                )
                .child(
                    tool(
                        "replay-exit",
                        IconName::Close,
                        t!("localrun3-leave-replay"),
                        true,
                    )
                    .on_click(cx.listener(|shell, _, _, cx| shell.local_run_stop(cx))),
                )
                .into_any_element(),
        )
    }
}
