//! Our take on Studio's Server Authority visualizer (Ctrl+Shift+F6 in a
//! Server Authority playtest, creator-docs
//! `projects/server-authority/techniques`, Debugging): a panel of the
//! client's prediction numbers at the bottom left, its misprediction
//! timeline (Ctrl+Shift+I) with boxes where the client had each instance
//! and where the server did, and its stitching counters (Ctrl+Shift+S).
//!
//! Studio's panels also sort (Ctrl+Shift+F8), compensate the timeline for
//! resimulation, draw pre-rollback and post-resim boxes and hover or
//! non-spatial instances; what those show isn't documented or visible
//! from outside, so their keys and hints are left out rather than guessed.

use std::time::Instant;

use gpui_kit::*;
use rbx_dom::{CFrameData, Vector3Data};
use rbx_sim::{AuthorityStats, Misprediction};

use crate::workspace_view::WorkspaceView;

use self::panels::{main_panel, stitch_panel, timeline_panel};

mod panels;

/// Studio's colours, read off its panels.
const PANEL: u32 = 0x1e1e1fdd;
const TEXT: u32 = 0xe3e3e3;
const HINT: u32 = 0x5e905e;
const PREDICTED: u32 = 0x5787b7;
const SERVER: u32 = 0x70cf70;
const LINK: u32 = 0xd04040;

/// The visualizer's panels and what they show.
#[derive(Default)]
pub(crate) struct AuthorityViz {
    shown: bool,
    timeline: bool,
    stitch: bool,
    boxes: bool,
    labels: bool,
    paused: bool,
    stats: Option<AuthorityStats>,
    /// The timeline's mispredictions, kept while paused.
    frames: Vec<Misprediction>,
    /// The frame shown, back from the newest.
    back: usize,
    /// Frames counted since `since`, and the last second's rate.
    counted: u32,
    since: Option<Instant>,
    fps: f64,
    /// The Clear key, for the shell to pass on.
    pub(crate) clear: bool,
}

impl AuthorityViz {
    /// Whether the panels are up and want the numbers each frame.
    pub(crate) fn shown(&self) -> bool {
        self.shown
    }

    /// The client's numbers for this frame; `None` off Server Authority.
    pub(crate) fn push(&mut self, stats: Option<AuthorityStats>) {
        let now = Instant::now();
        self.counted += 1;
        let since = *self.since.get_or_insert(now);
        let elapsed = now.duration_since(since).as_secs_f64();
        if elapsed >= 1.0 {
            self.fps = f64::from(self.counted) / elapsed;
            self.counted = 0;
            self.since = Some(now);
        }
        if !self.paused {
            self.frames = stats
                .as_ref()
                .map(|s| s.mispredictions.clone())
                .unwrap_or_default();
            self.back = 0;
        }
        self.stats = stats;
    }

    /// A key while the game has the keyboard: `true` when it was one of
    /// the visualizer's.
    pub(crate) fn key(&mut self, keystroke: &Keystroke) -> bool {
        let m = keystroke.modifiers;
        // Cmd too on a Mac, where Ctrl+P below is already Cmd+P.
        if !(m.control || m.secondary()) || m.alt {
            return false;
        }
        match (m.shift, keystroke.key.as_str()) {
            (true, "f6") => self.shown = !self.shown,
            (true, "f7") if self.shown => {
                self.clear = true;
                self.frames.clear();
                self.back = 0;
            }
            (true, "i") if self.shown => self.timeline = !self.timeline,
            (true, "s") if self.shown => self.stitch = !self.stitch,
            (false, "u") if self.shown && self.timeline => self.boxes = !self.boxes,
            (false, "l") if self.shown && self.timeline => self.labels = !self.labels,
            _ => return false,
        }
        true
    }

    /// Ctrl+P, which comes as the editor's Quick Open: the timeline's pause
    /// while it's up (`true` when it took it).
    pub(crate) fn pause_key(&mut self) -> bool {
        let open = self.shown && self.timeline;
        if open {
            self.paused = !self.paused;
        }
        open
    }

    /// Ctrl+Wheel over the view: through the timeline's frames. `true`
    /// when the timeline took it.
    pub(crate) fn scrub(&mut self, notches: f32) -> bool {
        if !(self.shown && self.timeline) || self.frames.is_empty() || notches == 0.0 {
            return false;
        }
        let last = self.frames.len() - 1;
        self.back = if notches > 0.0 {
            (self.back + 1).min(last)
        } else {
            self.back.saturating_sub(1)
        };
        true
    }

    fn frame(&self) -> Option<&Misprediction> {
        self.frames.iter().rev().nth(self.back)
    }
}

fn vec3(v: Vector3Data) -> glam::Vec3 {
    glam::Vec3::new(v.x, v.y, v.z)
}

/// The eight corners of a box `size` big at `cframe`.
fn corners(cframe: &CFrameData, size: [f32; 3]) -> [glam::Vec3; 8] {
    let r = cframe.rotation;
    let p = vec3(cframe.position);
    let axes = [
        glam::Vec3::new(r[0], r[3], r[6]) * size[0] * 0.5,
        glam::Vec3::new(r[1], r[4], r[7]) * size[1] * 0.5,
        glam::Vec3::new(r[2], r[5], r[8]) * size[2] * 0.5,
    ];
    std::array::from_fn(|i| {
        let sign = |bit: usize| if i >> bit & 1 == 1 { 1.0 } else { -1.0 };
        p + axes[0] * sign(0) + axes[1] * sign(1) + axes[2] * sign(2)
    })
}

/// Corner pairs one bit apart: a box's 12 edges.
const EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

/// A line on the view, in its own logical pixels.
type Segment = (Point<Pixels>, Point<Pixels>, u32);

fn stroke(window: &mut Window, origin: Point<Pixels>, (a, b, colour): &Segment) {
    let mut builder = PathBuilder::stroke(px(1.5));
    builder.add_polygon(&[origin + *a, origin + *b], false);
    if let Ok(path) = builder.build() {
        window.paint_path(path, rgb(*colour));
    }
}

impl WorkspaceView {
    /// The visualizer over the view, while it's up.
    pub(super) fn authority_viz(&self, scale: f32) -> Option<AnyElement> {
        let viz = &self.core_gui.authority;
        if !viz.shown {
            return None;
        }
        let mut root = div().absolute().inset_0();
        let mut column = div()
            .absolute()
            .left(px(4.))
            .bottom(px(4.))
            .flex()
            .flex_col()
            .gap(px(4.));
        if viz.stitch {
            column = column.child(stitch_panel(viz.stats.as_ref()));
        }
        if viz.timeline {
            column = column.child(timeline_panel(viz));
            if let Some(frame) = viz.frame().filter(|_| viz.boxes) {
                root = root.child(self.mispredicted_boxes(frame, scale));
                if viz.labels {
                    for instance in &frame.instances {
                        let at = vec3(instance.server.position)
                            + glam::Vec3::Y * (instance.size[1] * 0.5 + 0.6);
                        if let Some(at) = self.project_world(at, scale) {
                            root = root.child(
                                div()
                                    .absolute()
                                    .left(at.x)
                                    .top(at.y)
                                    .px(px(3.))
                                    .bg(rgba(PANEL))
                                    .font_family(crate::tokens::font_mono())
                                    .text_size(px(10.))
                                    .text_color(rgb(TEXT))
                                    .child(instance.name.clone()),
                            );
                        }
                    }
                }
            }
        }
        column = column.child(main_panel(viz));
        Some(root.child(column).into_any_element())
    }

    /// Each instance of `frame` where the client had it (blue) and where
    /// the server did (green), a red line between.
    fn mispredicted_boxes(&self, frame: &Misprediction, scale: f32) -> impl IntoElement {
        let mut segments: Vec<Segment> = Vec::new();
        for instance in &frame.instances {
            let size = if instance.size == [0.0; 3] {
                [1.0; 3]
            } else {
                instance.size
            };
            for (cframe, colour) in [(&instance.predicted, PREDICTED), (&instance.server, SERVER)] {
                let at = corners(cframe, size).map(|c| self.project_world(c, scale));
                segments.extend(
                    EDGES
                        .iter()
                        .filter_map(|&(a, b)| Some((at[a]?, at[b]?, colour))),
                );
            }
            let ends = [&instance.predicted, &instance.server]
                .map(|cf| self.project_world(vec3(cf.position), scale));
            if let [Some(a), Some(b)] = ends {
                segments.push((a, b, LINK));
            }
        }
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                for segment in &segments {
                    stroke(window, bounds.origin, segment);
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::Keystroke;
    use rbx_dom::{CFrameData, Vector3Data};

    use super::{corners, AuthorityViz};

    fn key(text: &str, shift: bool) -> Keystroke {
        let mut k = Keystroke::parse(text).unwrap();
        k.modifiers.control = true;
        k.modifiers.shift = shift;
        k
    }

    #[test]
    fn the_keys_open_and_close_the_panels() {
        let mut viz = AuthorityViz::default();
        assert!(
            !viz.key(&key("i", true)),
            "the timeline waits for the panel"
        );
        assert!(viz.key(&key("f6", true)) && viz.shown());
        assert!(viz.key(&key("i", true)) && viz.timeline);
        assert!(viz.key(&key("u", false)) && viz.boxes);
        assert!(viz.key(&key("f7", true)) && viz.clear);
        assert!(!viz.key(&key("q", false)));
        assert!(viz.key(&key("f6", true)) && !viz.shown());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn the_keys_take_cmd_on_a_mac() {
        let mut viz = AuthorityViz::default();
        assert!(viz.key(&Keystroke::parse("cmd-shift-f6").unwrap()) && viz.shown());
        assert!(!viz.key(&Keystroke::parse("shift-f6").unwrap()));
    }

    #[test]
    fn a_box_has_its_corners_half_its_size_out() {
        let cframe = CFrameData {
            position: Vector3Data {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        };
        let c = corners(&cframe, [2.0, 4.0, 6.0]);
        assert_eq!(c[0], glam::Vec3::new(0.0, 0.0, 0.0));
        assert_eq!(c[7], glam::Vec3::new(2.0, 4.0, 6.0));
    }
}
