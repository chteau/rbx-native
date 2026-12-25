//! The VFX tab, a beta: an effect made of layers on a timeline, its picture
//! on top and the picked layer's settings beside it. What it edits is an
//! `rbx_vfx` recipe, the same one `edit_effect` takes, and what it saves is
//! ordinary instances and one ModuleScript.
//!
//! The picture is the saved script itself, filmed in a scratch place on a
//! thread of its own (`preview`), so it can't show what the game wouldn't.
//! Nothing is filmed while another document is up.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::input::InputState;
use gpui_kit::*;
use rbx_dom::Ref;
use rbx_vfx::{Effect, Kind};

use super::animation::toast::{self, Toast, ToastKind};
use super::chrome::Document;
use super::play::live::edit_dom_of;
use super::Shell;
use crate::timeline::Timeline;

mod edit;
mod gallery;
mod labels;
mod panel;
mod preview;
mod rows;
pub(in crate::shell) mod save;
pub(in crate::shell) mod stage;
mod steps;
mod timeline;
mod view;
mod words;

use edit::{Editor, Grab};
use preview::{Orbit, Preview};

pub(crate) const BETA_ID: &str = "vfx-editor";

/// How often the tab draws itself while it plays, and while a clip comes in.
const PLAYING: Duration = Duration::from_millis(33);
const WAITING: Duration = Duration::from_millis(60);

#[derive(Debug, Clone, Copy)]
enum Gesture {
    Scrub,
    Bar {
        layer: usize,
        grab: Grab,
        was: (f32, f32),
        x: f32,
        moved: bool,
    },
    Orbit {
        at: Point<Pixels>,
    },
}

pub(super) struct Vfx {
    editor: Editor,
    /// The folder in the place it was opened from or saved to.
    folder: Option<Ref>,
    preview: Preview,
    orbit: Orbit,
    time: f32,
    playing: bool,
    /// The preview starts over at the end, whatever the effect does.
    again: bool,
    stepped: Option<Instant>,
    ticking: bool,
    gesture: Option<Gesture>,
    timeline: Timeline,
    /// Where the bars are drawn, as last laid out.
    bars: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Where the picture is drawn, which the clip is filmed to fill.
    pane: Rc<Cell<Option<Bounds<Pixels>>>>,
    fields: HashMap<(usize, Vec<String>), (Entity<InputState>, Subscription)>,
    pickers: HashMap<(usize, Vec<String>), steps::Picker>,
    /// The layer the fields are of.
    fields_of: Option<usize>,
    /// The effects to start from are up instead of the one being made.
    gallery: bool,
    pictures: HashMap<&'static str, Option<Arc<RenderImage>>>,
    /// The panel shows every setting, not only the first ones to try.
    more: bool,
    pub(super) focus: FocusHandle,
    pub(super) toast: Option<Toast>,
    /// A scripted run's `vfx-shot`: the clip's middle, once it's all in.
    shot: Option<std::path::PathBuf>,
}

impl Vfx {
    pub(super) fn new(cx: &mut Context<Shell>) -> Vfx {
        Vfx {
            editor: Editor::new(Effect::new("Effect")),
            folder: None,
            preview: Preview::default(),
            orbit: Orbit::default(),
            time: 0.0,
            playing: false,
            again: true,
            stepped: None,
            ticking: false,
            gesture: None,
            timeline: Timeline {
                fps: 20,
                ..Timeline::default()
            },
            bars: Rc::default(),
            pane: Rc::default(),
            fields: HashMap::new(),
            pickers: HashMap::new(),
            fields_of: None,
            gallery: true,
            pictures: HashMap::new(),
            more: false,
            focus: cx.focus_handle(),
            toast: None,
            shot: None,
        }
    }

    pub(super) fn say(&mut self, kind: ToastKind, text: impl Into<SharedString>) {
        toast::show(&mut self.toast, kind, text.into());
    }

    pub(super) fn effect(&self) -> &Effect {
        &self.editor.effect
    }

    /// They are kept by their place in the layer, which has changed.
    fn forget_fields(&mut self) {
        self.fields.clear();
        self.pickers.clear();
    }

    /// The effect isn't what the clip shows any more.
    fn touched(&mut self) {
        self.preview.touch();
        self.time = self.time.min(self.editor.effect.total());
    }

    /// Opens another effect, played from its start.
    fn open(&mut self, effect: Effect, folder: Option<Ref>) {
        self.editor = Editor::new(effect);
        self.folder = folder;
        self.gallery = false;
        self.forget_fields();
        self.time = 0.0;
        self.playing = true;
        self.touched();
    }
}

impl Shell {
    /// The tab comes up: the selected effect opens, unless what is there
    /// has changes nobody saved.
    pub(super) fn enter_vfx(&mut self, _cx: &mut Context<Self>) {
        let selected = self.selected_effect();
        match selected {
            Some((folder, effect)) if !self.vfx.editor.dirty && self.vfx.folder != Some(folder) => {
                self.vfx.open(effect, Some(folder));
            }
            _ => self.vfx.touched(),
        }
    }

    /// Another document comes up: the clip and its thread go.
    pub(super) fn leave_vfx(&mut self, cx: &mut Context<Self>) {
        self.vfx.playing = false;
        self.vfx.stepped = None;
        self.vfx.gesture = None;
        let mut preview = std::mem::take(&mut self.vfx.preview);
        if let Some(image) = preview.take_shown() {
            // After this update, when the window can be asked again.
            cx.defer(move |cx| cx.drop_image(image, None));
        }
    }

    fn selected_effect(&self) -> Option<(Ref, Effect)> {
        let selected = *self.selected_all().first()?;
        save::effect_at(self.edit_dom(), selected)
    }

    fn open_selected_effect(&mut self, cx: &mut Context<Self>) {
        match self.selected_effect() {
            Some((folder, effect)) => self.vfx.open(effect, Some(folder)),
            None => {
                self.ask_explorer();
                self.vfx.say(ToastKind::Warning, t!("vfx-open-none"));
            }
        }
        cx.notify();
    }

    fn save_vfx(&mut self, cx: &mut Context<Self>) {
        let effect = self.vfx.editor.effect.clone();
        match self.save_effect(&effect, self.vfx.folder, cx) {
            Ok(folder) => {
                self.vfx.folder = Some(folder);
                // A name somebody else had was changed on the way.
                if let Some(saved) = self.dom.get(folder) {
                    self.vfx.editor.effect.name = saved.name().to_string();
                }
                self.vfx.editor.dirty = false;
                let name = self.vfx.editor.effect.name.clone();
                self.vfx.say(ToastKind::Info, t!("vfx-saved", name = name));
            }
            Err(err) => self.vfx.say(ToastKind::Error, err),
        }
        cx.notify();
    }

    /// What `edit_effect` made, while the tab is up to show it.
    pub(super) fn show_effect(
        &mut self,
        effect: &Effect,
        folder: Option<Ref>,
        saved: bool,
        cx: &mut Context<Self>,
    ) {
        if self.document != Document::Vfx {
            return;
        }
        if folder == self.vfx.folder {
            // The same effect: one step back brings the person's own back.
            self.vfx.gallery = false;
            self.vfx.editor.replace(effect.clone());
            self.vfx.forget_fields();
            self.vfx.touched();
        } else {
            self.vfx.open(effect.clone(), folder);
        }
        self.vfx.editor.dirty = !saved;
        cx.notify();
    }

    /// The effect the tab holds and where it is saved, while the tab is up.
    pub(super) fn shown_effect(&self) -> Option<(&Effect, Option<Ref>)> {
        let up = self.document == Document::Vfx && !self.vfx.editor.effect.layers.is_empty();
        up.then_some((&self.vfx.editor.effect, self.vfx.folder))
    }

    /// Ctrl+Z while the tab is up undoes its own last edit first; it never
    /// reached the place's history.
    pub(super) fn undo_vfx(&mut self, cx: &mut Context<Self>) -> bool {
        let done = self.document == Document::Vfx && self.vfx.editor.undo();
        self.vfx_stepped(done, cx)
    }

    pub(super) fn redo_vfx(&mut self, cx: &mut Context<Self>) -> bool {
        let done = self.document == Document::Vfx && self.vfx.editor.redo();
        self.vfx_stepped(done, cx)
    }

    fn vfx_stepped(&mut self, done: bool, cx: &mut Context<Self>) -> bool {
        if done {
            self.vfx.forget_fields();
            self.vfx.touched();
            cx.notify();
        }
        done
    }

    /// One edit of the effect that may have done nothing.
    fn vfx_edit(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Editor) -> bool) {
        if edit(&mut self.vfx.editor) {
            // Fields are kept by the layer's place in the list, which moved.
            self.vfx.forget_fields();
            self.vfx.touched();
        }
        cx.notify();
    }

    fn vfx_play(&mut self, cx: &mut Context<Self>) {
        let vfx = &mut self.vfx;
        vfx.playing = !vfx.playing;
        vfx.stepped = None;
        if vfx.playing && vfx.time >= vfx.editor.effect.total() - 0.01 {
            vfx.time = 0.0;
        }
        cx.notify();
    }

    /// One frame of the tab: the clock, the clip coming in, and the next
    /// frame asked for while either has something to show.
    fn vfx_frame(&mut self, cx: &mut Context<Self>) {
        let place = edit_dom_of(&self.dom, &self.play.live);
        let vfx = &mut self.vfx;
        let size = preview::size_for(vfx.pane.get().map(|pane| pane.size));
        vfx.preview.poll(place, &vfx.editor.effect, vfx.orbit, size);
        let now = Instant::now();
        if vfx.playing {
            let passed = vfx.stepped.map_or(0.0, |at| (now - at).as_secs_f32());
            let total = vfx.editor.effect.total();
            // Never ahead of the pictures: a heavy effect waits for them.
            let next = vfx.time + passed.min(0.25);
            if vfx.preview.has(next.min(total)) {
                vfx.time = next;
            }
            if vfx.time >= total {
                vfx.playing = vfx.again;
                vfx.time = if vfx.again { 0.0 } else { total };
            }
        }
        vfx.stepped = vfx.playing.then_some(now);
        self.vfx_take_shot(cx);
        let busy = self.vfx.preview.busy();
        if self.vfx.ticking || !(self.vfx.playing || busy) {
            return;
        }
        self.vfx.ticking = true;
        let wait = if self.vfx.playing { PLAYING } else { WAITING };
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(wait).await;
            let _ = shell.update(cx, |shell, cx| {
                shell.vfx.ticking = false;
                if shell.document == Document::Vfx {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// `vfx=<starter>`, or `vfx=<starter>:<layer>` with that one picked, and
    /// `vfx-shot=<path>` of a scripted run (see `shell::animation::debug`).
    pub(super) fn debug_vfx_starter(&mut self, name: &str, cx: &mut Context<Self>) {
        self.set_document(Document::Vfx, cx);
        let (name, layer) = name.split_once(':').unwrap_or((name, ""));
        match rbx_vfx::starters::get(name) {
            Some(effect) => {
                self.vfx.open(effect, None);
                self.vfx.editor.selected = layer.parse().ok();
            }
            None => eprintln!("vfx: there is no starter {name}"),
        }
    }

    pub(super) fn debug_vfx_shot(&mut self, path: &str) {
        self.vfx.shot = Some(path.into());
    }

    pub(super) fn debug_vfx_save(&mut self, cx: &mut Context<Self>) {
        self.save_vfx(cx);
    }

    fn vfx_take_shot(&mut self, cx: &mut Context<Self>) {
        if self.vfx.preview.busy() {
            return;
        }
        let Some(path) = self.vfx.shot.take() else {
            return;
        };
        let time = self.vfx.editor.effect.length * 0.15;
        let written = match self.vfx.preview.jpeg(time) {
            Some(jpeg) => std::fs::write(&path, jpeg).map_err(|err| err.to_string()),
            None => Err("no picture".to_owned()),
        };
        eprintln!("vfx-shot: {written:?}, {:?}", self.vfx.preview.error);
        self.resume_debug_steps(cx);
    }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Particles => t!("vfx-kind-particles"),
        Kind::Part => t!("vfx-kind-part"),
        Kind::Beam => t!("vfx-kind-beam"),
        Kind::Trail => t!("vfx-kind-trail"),
        Kind::Light => t!("vfx-kind-light"),
        Kind::Sound => t!("vfx-kind-sound"),
        Kind::Camera => t!("vfx-kind-camera"),
        Kind::Lighting => t!("vfx-kind-lighting"),
        Kind::Figure => t!("vfx-kind-figure"),
    }
}
