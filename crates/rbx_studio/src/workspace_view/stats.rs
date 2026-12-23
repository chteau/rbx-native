//! Where a second's worth of frames spent their time.
//!
//! Sampled only while something is reading it, the Viewport dock, or
//! `RBX_STUDIO_STATS=1` (see [`Stats::set_sampling`] and
//! `Shell::sync_stats`), and then also printed once a second on stderr in a
//! debug build, and in a release one with that variable set. Both threads write to it, the uploads are timed on
//! the UI thread, the rest on the render thread, which is what the atomics
//! are for.
//!
//! The line carries both threads' rates on purpose: the render thread's count
//! is what it drew, `shown` is what the UI thread actually collected and put
//! on screen. They part ways only when the UI thread was too busy to keep up,
//! frames it overtakes are dropped unseen (see `WorkspaceView::advance`), and
//! that is invisible to the render thread's own counter, which keeps reading a
//! full frame rate through a view that visibly stutters.

use std::env;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

const STATS_VARIABLE: &str = "RBX_STUDIO_STATS";
const REPORT_EVERY: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub(super) struct Stats {
    frames: AtomicU64,
    render: AtomicU64,
    readback: AtomicU64,
    uploads: AtomicU64,
    upload: AtomicU64,
    /// Steps of a running game taken off its feed (`pump::feed`).
    poses: AtomicU64,
    /// When the last new picture was painted, in nanoseconds since the
    /// shared start; zero before the first. The render thread keeps its
    /// own beat in step with it, see `pump::phase`.
    painted: AtomicU64,
    /// Nanoseconds since the last line was printed, against a start the whole
    /// process shares so both threads can read the same clock without one.
    opened: AtomicU64,
    /// The last second's frame rate, as `f32` bits, for the Viewport dock,
    /// kept regardless of [`enabled`], which only gates the stderr dump.
    /// `0.0` until the first full second since sampling started is in.
    latest_fps: AtomicU32,
    /// Whether the render thread rested at any point in the current window,
    /// see [`Stats::rested`].
    rested: AtomicBool,
    /// The window's frame totals and the docks rebuilt, as of the last
    /// line: the UI thread's side, read off GPUI's own counters.
    ui: [AtomicU64; 4],
    /// Whether anything is counted at all. Off unless the Viewport dock is
    /// on screen: a readout nobody can see is per-frame work for nothing.
    sampling: AtomicBool,
}

impl Stats {
    /// Starts or stops counting. Starting opens a fresh window, so the first
    /// rate shown is a whole second measured *after* the dock opened rather
    /// than a stale one from before it closed, or a partial one.
    pub(super) fn set_sampling(&self, on: bool) {
        if self.sampling.swap(on, Ordering::Relaxed) == on {
            return;
        }
        for counter in [
            &self.frames,
            &self.render,
            &self.readback,
            &self.uploads,
            &self.upload,
            &self.poses,
        ] {
            counter.store(0, Ordering::Relaxed);
        }
        self.latest_fps.store(0, Ordering::Relaxed);
        self.ui_since_last_report();
        self.opened
            .store(nanos(started().elapsed()), Ordering::Relaxed);
    }

    fn sampling(&self) -> bool {
        self.sampling.load(Ordering::Relaxed)
    }

    /// One frame queued and one collected, as [`rbx_viewer::Rendered`] timed them.
    pub(super) fn drew(&self, render: Duration, readback: Duration) {
        if !self.sampling() {
            return;
        }
        self.frames.fetch_add(1, Ordering::Relaxed);
        add(&self.render, render);
        add(&self.readback, readback);
    }

    /// One new frame painted, which is where GPUI copies its pixels into the
    /// window's atlas texture: `took` is that paint, the UI thread's share of
    /// a frame (see the viewport's own canvas in `WorkspaceView::render`).
    pub(super) fn uploaded(&self, took: Duration) {
        self.painted
            .store(nanos(started().elapsed()).max(1), Ordering::Relaxed);
        if !self.sampling() {
            return;
        }
        self.uploads.fetch_add(1, Ordering::Relaxed);
        add(&self.upload, took);
    }

    /// `steps` of a running game reached the render thread.
    pub(super) fn posed(&self, steps: u32) {
        if steps > 0 && self.sampling() {
            self.poses.fetch_add(u64::from(steps), Ordering::Relaxed);
        }
    }

    /// When the UI thread last painted a new picture.
    pub(super) fn last_paint(&self) -> Option<Instant> {
        match self.painted.load(Ordering::Relaxed) {
            0 => None,
            at => Some(started() + Duration::from_nanos(at)),
        }
    }

    /// Notes that the render thread had nothing to draw on this tick. A second
    /// it rested in counts fewer frames than the view can draw, only because
    /// nothing asked for more, so it is not what the Viewport dock's readout
    /// shows: that keeps the last second drawn without a break.
    pub(super) fn rested(&self) {
        self.rested.store(true, Ordering::Relaxed);
    }

    /// Prints the last second, if a second has passed and anything was drawn in
    /// it. `interval` is the budget a frame had, for the line to be read against,
    /// and `level` the graphics quality those frames were drawn at.
    pub(super) fn report(&self, interval: Duration, level: u8) {
        if !self.sampling() {
            return;
        }
        let elapsed = self.since_last_report();
        if elapsed < REPORT_EVERY {
            return;
        }

        let frames = self.frames.swap(0, Ordering::Relaxed);
        let render = self.render.swap(0, Ordering::Relaxed);
        let readback = self.readback.swap(0, Ordering::Relaxed);
        let uploads = self.uploads.swap(0, Ordering::Relaxed);
        let upload = self.upload.swap(0, Ordering::Relaxed);
        let poses = self.poses.swap(0, Ordering::Relaxed);
        let rested = self.rested.swap(false, Ordering::Relaxed);
        let ui = self.ui_since_last_report();
        if frames == 0 {
            return;
        }

        if !rested {
            self.latest_fps
                .store(fps(frames, elapsed).to_bits(), Ordering::Relaxed);
        }
        if !enabled() {
            return;
        }

        eprintln!(
            "rbxstudio: {}",
            line(
                Counted {
                    frames,
                    uploads,
                    poses
                },
                Totals {
                    render,
                    readback,
                    upload
                },
                elapsed,
                interval,
                level,
            ) + &ui.line(elapsed)
        );
    }

    /// What the window's frames cost since the last line, and how many
    /// docks were rebuilt for them.
    fn ui_since_last_report(&self) -> Ui {
        let times = gpui_kit::frame_times();
        let now = [
            times.frames,
            nanos(times.draw),
            nanos(times.present),
            DOCKS_BUILT.load(Ordering::Relaxed),
        ];
        let [frames, draw, present, docks] = std::array::from_fn(|i| {
            now[i].saturating_sub(self.ui[i].swap(now[i], Ordering::Relaxed))
        });
        Ui {
            frames,
            draw,
            present,
            docks,
        }
    }

    /// How long since the last report, resetting the window when a second is up.
    fn since_last_report(&self) -> Duration {
        let now = nanos(started().elapsed());
        let opened = self.opened.load(Ordering::Relaxed);
        let elapsed = Duration::from_nanos(now.saturating_sub(opened));
        if elapsed >= REPORT_EVERY {
            self.opened.store(now, Ordering::Relaxed);
        }

        elapsed
    }

    /// The frame rate `report` last measured, for the Viewport dock to show
    /// see the field.
    pub(super) fn latest_fps(&self) -> f32 {
        f32::from_bits(self.latest_fps.load(Ordering::Relaxed))
    }
}

struct Counted {
    frames: u64,
    uploads: u64,
    poses: u64,
}

/// The UI thread's share of a reporting window: the frames the window
/// drew, the nanoseconds they took, and the docks rebuilt for them.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Ui {
    frames: u64,
    draw: u64,
    present: u64,
    docks: u64,
}

impl Ui {
    /// The tail of the line: nothing when the window drew nothing.
    fn line(self, elapsed: Duration) -> String {
        if self.frames == 0 {
            return String::new();
        }
        format!(
            " · ui {:.0}/s · draw {} · present {} · docks {:.0}/s",
            fps(self.frames, elapsed),
            average(self.draw, self.frames),
            average(self.present, self.frames),
            fps(self.docks, elapsed),
        )
    }
}

/// Docks and bars rebuilt (not reused from the frame before) since the
/// process started, see `shell::part_view`.
static DOCKS_BUILT: AtomicU64 = AtomicU64::new(0);

/// One dock or bar was rebuilt for a frame of the window.
pub(crate) fn dock_built() {
    DOCKS_BUILT.fetch_add(1, Ordering::Relaxed);
}

/// Nanoseconds summed over the reporting window.
struct Totals {
    render: u64,
    readback: u64,
    upload: u64,
}

/// The whole process's clock, so both threads measure against the same zero.
fn started() -> Instant {
    use std::sync::OnceLock;

    static STARTED: OnceLock<Instant> = OnceLock::new();
    *STARTED.get_or_init(Instant::now)
}

/// One render tick's phases, printed with stats on when the tick ran long
/// enough to hold a capture or a frame up: what names the work to bound.
pub(super) struct Slow {
    started: Instant,
    at: Instant,
    laps: Vec<(&'static str, Duration)>,
}

/// A tick this long is a visible hitch, worth a line.
const SLOW_TICK: Duration = Duration::from_millis(250);

/// The same where the numbers were asked for: two frames missed.
const LATE_TICK: Duration = Duration::from_millis(33);

/// A running game's step on its own thread: a line for one that held the
/// game up, as [`Slow`] has for the viewport's.
pub(crate) fn stepped(time: f64, took: Duration) {
    if took >= LATE_TICK && requested() {
        eprintln!(
            "rbxstudio: slow game step {:.0} ms at {time:.1} s: {}",
            took.as_secs_f64() * 1e3,
            phases(&rbx_sim::laps::take())
        );
    }
}

/// The phases that took a millisecond or more, as `name ms, name ms`.
fn phases(laps: &[(bool, &'static str, Duration)]) -> String {
    let long: Vec<String> = laps
        .iter()
        .filter(|(.., took)| took.as_millis() >= 1)
        .map(|(client, phase, took)| {
            let whose = if *client { "client " } else { "" };
            format!("{whose}{phase} {:.0}", took.as_secs_f64() * 1e3)
        })
        .collect();
    long.join(", ")
}

impl Slow {
    pub(super) fn start() -> Self {
        let now = Instant::now();
        Slow {
            started: now,
            at: now,
            laps: Vec::new(),
        }
    }

    pub(super) fn lap(&mut self, phase: &'static str) {
        let now = Instant::now();
        self.laps.push((phase, now - self.at));
        self.at = now;
    }

    pub(super) fn report(&self) {
        let took = self.started.elapsed();
        let long = if requested() { LATE_TICK } else { SLOW_TICK };
        if took < long || !enabled() {
            return;
        }
        let laps: Vec<String> = self
            .laps
            .iter()
            .map(|(phase, took)| format!("{phase} {:.0}", took.as_secs_f64() * 1e3))
            .collect();
        eprintln!(
            "rbxstudio: slow render tick {:.0} ms: {}",
            took.as_secs_f64() * 1e3,
            laps.join(", ")
        );
    }
}

pub(super) fn enabled() -> bool {
    cfg!(debug_assertions) || requested()
}

/// Whether `RBX_STUDIO_STATS=1` asked for the numbers, which also keeps them
/// sampled with the Viewport dock shut (see `Shell::sync_stats`).
pub(crate) fn requested() -> bool {
    env::var(STATS_VARIABLE).is_ok_and(|value| value == "1")
}

fn add(total: &AtomicU64, took: Duration) {
    total.fetch_add(nanos(took), Ordering::Relaxed);
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

/// Frames per second over a reporting window, shared by the stderr line
/// below and [`Stats::latest_fps`], so both read the same number.
fn fps(frames: u64, elapsed: Duration) -> f32 {
    frames as f32 / elapsed.as_secs_f32()
}

/// The one line a second, averages per frame and the rate they came at.
fn line(
    counted: Counted,
    totals: Totals,
    elapsed: Duration,
    interval: Duration,
    level: u8,
) -> String {
    let rate = fps(counted.frames, elapsed);
    let shown = counted.uploads as f32 / elapsed.as_secs_f32();
    let cap = 1.0 / interval.as_secs_f32();

    let mut line = format!(
        "{rate:.0}/{cap:.0} fps · shown {shown:.0}/s · Q{level} · render {} · readback {} · upload {}",
        average(totals.render, counted.frames),
        average(totals.readback, counted.frames),
        average(totals.upload, counted.uploads),
    );
    // Only a running game has poses: how many of its steps a second the
    // frames above were drawn between.
    if counted.poses > 0 {
        let poses = counted.poses as f32 / elapsed.as_secs_f32();
        line.push_str(&format!(" · poses {poses:.0}/s"));
    }
    line
}

fn average(total: u64, count: u64) -> String {
    if count == 0 {
        return "n/a".to_string();
    }

    format!("{:.1} ms", total as f64 / count as f64 / 1e6)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use super::{average, fps, line, Counted, Stats, Totals, Ui};

    #[test]
    fn the_ui_threads_share_follows_the_line_only_when_the_window_drew() {
        assert_eq!(Ui::default().line(Duration::from_secs(1)), "");
        let ui = Ui {
            frames: 60,
            draw: 60 * 1_500_000,
            present: 60 * 500_000,
            docks: 30,
        };
        assert_eq!(
            ui.line(Duration::from_secs(2)),
            " · ui 30/s · draw 1.5 ms · present 0.5 ms · docks 15/s"
        );
    }

    #[test]
    fn the_line_reads_as_a_rate_against_its_cap_a_level_and_three_averages() {
        let reported = line(
            Counted {
                frames: 74,
                uploads: 40,
                poses: 0,
            },
            Totals {
                render: 74 * 800_000,
                readback: 74 * 9_500_000,
                // Averaged over the frames actually shown, not the ones drawn:
                // an upload only happens for a frame that reached the window.
                upload: 40 * 1_200_000,
            },
            Duration::from_secs(1),
            Duration::from_micros(13_333),
            17,
        );

        assert_eq!(
            reported,
            "74/75 fps · shown 40/s · Q17 · render 0.8 ms · readback 9.5 ms · upload 1.2 ms"
        );
    }

    // A window that is not exactly a second long still reports a per-second rate.
    #[test]
    fn the_rate_is_per_second_however_long_the_window_was() {
        let reported = line(
            Counted {
                frames: 30,
                uploads: 30,
                poses: 90,
            },
            Totals {
                render: 0,
                readback: 0,
                upload: 0,
            },
            Duration::from_millis(1500),
            Duration::from_micros(16_667),
            21,
        );

        assert!(reported.starts_with("20/60 fps"), "{reported}");
        assert!(reported.ends_with(" · poses 60/s"), "{reported}");
    }

    #[test]
    fn nothing_counted_averages_to_nothing_rather_than_to_zero() {
        assert_eq!(average(0, 0), "n/a");
        assert_eq!(average(5_000_000, 2), "2.5 ms");
    }

    // What `Stats::latest_fps` stores, the same rate `line` prints, computed
    // by the one function both read, so the Viewport dock and the stderr dump
    // can never disagree.
    #[test]
    fn fps_is_frames_over_the_window_they_were_counted_in() {
        assert_eq!(fps(60, Duration::from_secs(1)), 60.0);
        assert_eq!(fps(30, Duration::from_millis(1500)), 20.0);
    }

    // Shut, nothing is counted, the per-frame work stops, not just the
    // display of it.
    #[test]
    fn nothing_is_counted_until_sampling_starts() {
        let stats = Stats::default();
        stats.drew(Duration::from_millis(1), Duration::from_millis(2));
        stats.uploaded(Duration::from_millis(3));

        assert_eq!(stats.frames.load(Ordering::Relaxed), 0);
        assert_eq!(stats.uploads.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn sampling_counts_until_it_is_stopped_again() {
        let stats = Stats::default();
        stats.set_sampling(true);
        stats.drew(Duration::from_millis(1), Duration::from_millis(2));
        stats.uploaded(Duration::from_millis(3));
        assert_eq!(stats.frames.load(Ordering::Relaxed), 1);
        assert_eq!(stats.uploads.load(Ordering::Relaxed), 1);

        stats.set_sampling(false);
        stats.drew(Duration::from_millis(1), Duration::from_millis(2));
        assert_eq!(stats.frames.load(Ordering::Relaxed), 0);
    }

    // A second the render thread rested in counts only the frames something
    // asked for, a click's worth, which is not the rate the view draws at.
    #[test]
    fn a_second_with_a_rest_in_it_keeps_the_last_rate() {
        let stats = Stats::default();
        stats.set_sampling(true);
        stats.latest_fps.store(60f32.to_bits(), Ordering::Relaxed);
        stats.drew(Duration::ZERO, Duration::ZERO);
        stats.rested();
        stats.opened.store(0, Ordering::Relaxed);
        std::thread::sleep(super::REPORT_EVERY);

        stats.report(Duration::from_millis(16), 21);

        assert_eq!(stats.latest_fps(), 60.0);
        assert!(
            !stats.rested.load(Ordering::Relaxed),
            "the next second starts clean"
        );
    }

    // Reopening starts from nothing: the rate from before the dock closed is
    // not shown as though it were current, and frames counted before the
    // restart do not leak into its first second.
    #[test]
    fn restarting_forgets_the_last_rate_and_the_partial_count() {
        let stats = Stats::default();
        stats.set_sampling(true);
        stats.drew(Duration::ZERO, Duration::ZERO);
        stats.latest_fps.store(60f32.to_bits(), Ordering::Relaxed);

        stats.set_sampling(false);
        stats.set_sampling(true);

        assert_eq!(stats.latest_fps(), 0.0);
        assert_eq!(stats.frames.load(Ordering::Relaxed), 0);
    }

    // A report while shut neither measures nor prints, the window it would
    // read was never counted.
    #[test]
    fn a_report_while_shut_records_no_rate() {
        let stats = Stats::default();
        stats.frames.store(90, Ordering::Relaxed);
        stats.report(Duration::from_millis(16), 21);

        assert_eq!(stats.latest_fps(), 0.0);
    }
}
