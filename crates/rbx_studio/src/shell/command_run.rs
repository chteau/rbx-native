//! Running Command Bar scripts the way Studio's bar does: one persistent
//! `rbx_lua::Runtime` over the place, a run that yields (`task.wait`, signals)
//! is resumed from the UI loop between frames, and what each resume printed
//! and changed reaches the Output panel, the Explorer and the viewport as it
//! happens, the editor stays live while a script waits.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{Context, Task, Window};
use rbx_dom::{Change, Ref, WeakDom};
use rbx_lua::plugin::{Arg, HistorySignal};
use rbx_lua::{RunState, Runtime, Step};

use crate::command_bar::{failure, stream, Feedback, RunUndo};

use super::Shell;

/// The shortest sleep between resumes: a `task.wait()` of zero would
/// otherwise spin the UI thread.
const FRAME: Duration = Duration::from_millis(16);

/// Everything the shell keeps about Command Bar runs.
#[derive(Default)]
pub(super) struct CommandRun {
    /// Built on the first run, lent the place's DOM for each resume only.
    runtime: Option<Runtime>,
    /// The timer loop resuming a waiting run; dropping it stops the loop.
    timer: Option<Task<()>>,
    /// The undo step the newest run's changes belong to.
    undo: Option<RunUndo>,
    /// The newest run's source, the heading its Output rows carry. Threads of
    /// an earlier run that are still waiting report under it too.
    source: String,
    /// Whether the newest run has put a row in the Output panel yet.
    emitted: bool,
    /// The identifier of the recording the newest run is, while it runs
    /// (see `begin_recording`), and how many there were.
    recording: Option<String>,
    recordings: u64,
}

/// What Studio 0.751 calls a Command Bar run's recording and undo step.
const COMMAND_BAR_RUN: &str = "Command Bar Run";

impl Shell {
    /// Ctrl+Enter in the Command Bar: runs the input's text and leaves it
    /// there, as Studio's own bar does, so a command can be run again or
    /// tweaked.
    pub(super) fn run_typed_command(&mut self, cx: &mut Context<Self>) {
        let source = self.command_bar.input().read(cx).value().to_string();
        match source
            .trim_start()
            .strip_prefix(super::query_select::SELECT_COMMAND)
        {
            Some(query) => self.run_select_command(&source, query, cx),
            None => self.run_command(&source, cx),
        }
    }

    /// Ctrl+Up/Down in the Command Bar: swaps the input's text for the older
    /// or newer submitted command.
    pub(super) fn walk_command_history(
        &mut self,
        older: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.command_bar.input().read(cx).value().to_string();
        let text = if older {
            self.command_bar.recall_older(&current)
        } else {
            self.command_bar.recall_newer()
        };
        if let Some(text) = text {
            self.command_bar
                .input()
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }

    /// Starts `source` as a run of its own (any run still waiting keeps going)
    /// and resumes once at once; a run that yields is then resumed from a
    /// timer.
    pub(super) fn run_command(&mut self, source: &str, cx: &mut Context<Self>) {
        self.command_bar.remember(source);
        self.output.begin_run();
        // During a local run the line is the game's, as in Studio's Play:
        // its output comes back tagged with the peer it ran on.
        if self.local_run_command(source, cx) {
            let echo = Feedback::Silent;
            self.output.push_run(source, echo.clone(), Vec::new());
            self.command_bar.set_feedback(echo);
            cx.notify();
            return;
        }
        let _ = self.run_with(source, cx, |runtime, source| {
            runtime.start(source);
        });
    }

    /// `run_command` for MCP's execute_luau: the same undo step and Output
    /// rows, with the first returned value serialized into the answer.
    pub(super) fn run_command_reported(
        &mut self,
        source: &str,
        cx: &mut Context<Self>,
    ) -> rbx_lua::Reported {
        let mut reported = None;
        let started = self.run_with(source, cx, |runtime, source| {
            reported = Some(runtime.start_reported(source, rbx_play::exec::PROBE_SERIALIZE));
        });
        match (reported, started) {
            (Some(reported), _) => reported,
            (None, Err(err)) => Rc::new(RefCell::new(Some(Err(err)))),
            (None, Ok(())) => Rc::new(RefCell::new(Some(Err(
                "the Command Bar could not start the code".to_owned(),
            )))),
        }
    }

    /// Opens the run's undo step, builds the runtime if needed, lets `start`
    /// queue the code and resumes once. Err when the runtime cannot be built.
    fn run_with(
        &mut self,
        source: &str,
        cx: &mut Context<Self>,
        start: impl FnOnce(&mut Runtime, &str),
    ) -> Result<(), String> {
        // Snapshotted before the run touches anything, and pushed only once
        // it changes something (see `command_bar::undo`). The run's changes
        // all join that one entry.
        self.command_run.undo = Some(RunUndo::pending(
            self.history_snapshot(),
            self.history.revision(),
        ));
        self.command_run.source = source.to_owned();
        self.command_run.emitted = false;
        self.begin_recording(cx);

        if self.command_run.runtime.is_none() {
            match Runtime::lent(&mut self.dom, self.database.clone()) {
                Ok(mut runtime) => {
                    runtime.set_log_history(self.output.log_history());
                    self.command_run.runtime = Some(runtime);
                }
                Err(err) => {
                    let message = err.to_string();
                    self.show_run_error(&message);
                    cx.notify();
                    return Err(message);
                }
            }
        }
        if let Some(runtime) = self.command_run.runtime.as_mut() {
            runtime.set_selection(self.selection.all().to_vec());
            runtime.set_theme(match crate::theme::active().mode {
                gpui_kit::component::ThemeMode::Light => "Light",
                _ => "Dark",
            });
            start(runtime, source);
        }
        if let Some(wait) = self.command_step(cx) {
            self.arm_command_timer(wait, cx);
        }
        Ok(())
    }

    /// Studio makes each Command Bar run a `ChangeHistoryService`
    /// recording, which plugins hear start and finish. A run still going
    /// when the next starts is finished first.
    fn begin_recording(&mut self, cx: &mut Context<Self>) {
        self.end_recording(false, cx);
        self.command_run.recordings += 1;
        self.command_run.recording = Some(format!("recording_{}", self.command_run.recordings));
        let started = HistorySignal::RecordingStarted {
            name: COMMAND_BAR_RUN.to_owned(),
            display_name: None,
        };
        self.plugins_history(started, cx);
    }

    /// Finishes the run's recording: `Commit`, or `Cancel` when the run
    /// failed, with the empty options table Studio passes.
    fn end_recording(&mut self, failed: bool, cx: &mut Context<Self>) {
        let Some(id) = self.command_run.recording.take() else {
            return;
        };
        let finished = HistorySignal::RecordingFinished {
            name: COMMAND_BAR_RUN.to_owned(),
            display_name: None,
            id,
            operation: if failed { "Cancel" } else { "Commit" }.to_owned(),
            options: Arg::Table(Vec::new()),
        };
        self.plugins_history(finished, cx);
    }

    /// Stops whatever a run left waiting: its sleeping threads, timers and
    /// event connections. Called when the place closes.
    pub(super) fn cancel_command_run(&mut self) {
        if let Some(runtime) = self.command_run.runtime.as_mut() {
            runtime.cancel();
        }
        self.command_run.timer = None;
        self.command_run.undo = None;
        self.command_run.recording = None;
    }

    /// Sleeps `wait` and resumes, again and again until nothing is left
    /// waiting. A newer run replaces the loop, so its shorter sleep is not
    /// stuck behind an older one.
    fn arm_command_timer(&mut self, mut wait: Duration, cx: &mut Context<Self>) {
        self.command_run.timer = Some(cx.spawn(async move |shell, cx| {
            loop {
                cx.background_executor().timer(wait).await;
                match shell.update(cx, |shell, cx| shell.command_step(cx)) {
                    Ok(Some(next)) => wait = next,
                    _ => break,
                }
            }
            let _ = shell.update(cx, |shell, _| shell.command_run.timer = None);
        }));
    }

    /// One resume: runs the threads that are due, shows what they printed,
    /// and reflects what they changed. The sleep until the next resume, or
    /// `None` once the run is over.
    fn command_step(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        // Something else pushed an undo entry since the last step (an edit, an
        // undo, a second command): this step's changes open an entry of their
        // own instead of landing in, or overwriting, that one.
        let revision = self.history.revision();
        if self
            .command_run
            .undo
            .as_ref()
            .is_some_and(|undo| undo.interrupted(revision))
        {
            self.command_run.undo = Some(RunUndo::pending(self.history_snapshot(), revision));
        }

        let selected = self.selection.all().to_vec();
        let (undo, redo) = (self.history.next_undo(), self.history.next_redo());
        let runtime = self.command_run.runtime.as_mut()?;
        runtime.set_history(undo, redo);
        let (step, changes, selection) = resume(runtime, &mut self.dom, selected);

        // A frame connection is resumed 60 times a second: a frame that did
        // nothing doesn't redraw the window.
        let idle = self.command_run.recording.is_none()
            && matches!(step.state, RunState::Listening { .. })
            && step.output.is_empty()
            && changes.is_empty()
            && selection.is_none();
        let source = self.command_run.source.clone();
        for (kind, range) in stream::segments(step.output.kinds()) {
            let lines = &step.output.lines()[range.clone()];
            let feedback = stream::feedback_for(kind, lines);
            match kind {
                // A row per `print`, as Studio's Output has.
                rbx_lua::LineKind::Print => {
                    for (line, printed) in lines.iter().zip(&step.output.printed()[range]) {
                        self.output.push_run(
                            &source,
                            Feedback::Output(line.clone()),
                            vec![printed.clone()],
                        );
                    }
                }
                // A thread the run spawned failed: its error and stack, as
                // Studio prints one, each on rows of their own.
                rbx_lua::LineKind::Error => {
                    for row in lines.iter().flat_map(|line| failure::rows(line, false)) {
                        self.output.push_run(&source, row, Vec::new());
                    }
                }
                rbx_lua::LineKind::Warn => {
                    for line in lines {
                        self.output
                            .push_run(&source, Feedback::Warning(line.clone()), Vec::new());
                    }
                }
            }
            self.command_bar.set_feedback(feedback);
            self.command_run.emitted = true;
        }

        let failed = matches!(step.state, RunState::Failed(_));
        let over = !matches!(step.state, RunState::Pending { .. });
        // Only frame connections are left: the run is over, and what they
        // go on changing joins its undo step.
        let listening = match step.state {
            RunState::Listening { wake_in } => Some(wake_in.max(FRAME)),
            _ => None,
        };
        let wait = match step.state {
            RunState::Pending { wake_in } => Some(wake_in.max(FRAME)),
            RunState::Finished | RunState::Listening { .. } => {
                if !self.command_run.emitted {
                    // A silent success still says it ran.
                    let feedback = Feedback::Silent;
                    self.output.push_run(&source, feedback.clone(), Vec::new());
                    self.command_bar.set_feedback(feedback);
                    self.command_run.emitted = true;
                }
                listening
            }
            RunState::Failed(err) => {
                self.show_run_error(&err.to_string());
                None
            }
        };
        self.reflect_command_changes(changes, cx);
        self.reflect_editables(cx);
        if let Some(selection) = selection {
            self.reselect(selection, cx);
        }
        if wait.is_none() {
            self.command_run.undo = None;
        }
        if over {
            self.end_recording(failed, cx);
        }
        if !idle {
            cx.notify();
        }
        wait
    }

    /// The run itself failed: its error and stack, then the error again,
    /// which is how Studio's bar reports a run of its own failing.
    fn show_run_error(&mut self, error: &str) {
        for row in failure::rows(error, true) {
            self.output
                .push_run(&self.command_run.source, row, Vec::new());
        }
        self.command_run.emitted = true;
        self.command_bar
            .set_feedback(Feedback::Error(failure::message(error)));
    }

    /// Shows this step's DOM changes in the Explorer and the viewport, also
    /// after an error, since what the script did before it failed is kept,
    /// and files them under the run's undo step, pushing it on the first.
    fn reflect_command_changes(&mut self, changes: Vec<Change>, cx: &mut Context<Self>) {
        if changes.is_empty() {
            return;
        }
        // The run's first change opens its entry, before anything reacting
        // to the change (a plugin) can push one of its own under it.
        if let Some(before) = self
            .command_run
            .undo
            .as_mut()
            .and_then(RunUndo::take_before)
        {
            self.push_history_snapshot(before);
            self.history.name_last(COMMAND_BAR_RUN);
            let revision = self.history.revision();
            if let Some(undo) = self.command_run.undo.as_mut() {
                undo.opened(revision);
            }
        }
        self.sync_explorer(&changes, cx);
        self.reflect_changes(&changes, cx);
        if let Some(undo) = self.command_run.undo.as_mut() {
            let log = undo.absorb(changes).to_vec();
            self.record_history_change(log);
        }
    }
}

/// One resume of `runtime` over `dom`: the step, the changes it logged and
/// the selection it left, if it set one. The changes come off the log here,
/// before the selection is applied: a selection change is handed to the
/// plugins, and handing them anything clears the log (see
/// `Shell::plugin_input`), which would drop every write made alongside
/// `Selection:Set`, a camera move among them, from the view and from undo.
fn resume(
    runtime: &mut Runtime,
    dom: &mut WeakDom,
    selected: Vec<Ref>,
) -> (Step, Vec<Change>, Option<Vec<Ref>>) {
    runtime.set_selection(selected);
    let step = runtime.resume_in(dom);
    (step, dom.take_changes(), runtime.take_selection())
}

#[cfg(test)]
mod tests;
