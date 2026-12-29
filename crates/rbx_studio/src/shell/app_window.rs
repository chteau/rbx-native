//! File › Export › Export as App: the place as a program of its own, for
//! computers and phones, that needs neither Roblox nor an account. Shows
//! which assets go along and which can't before anything is written.

use std::path::PathBuf;
use std::sync::Arc;

use futures::StreamExt;
use gpui_kit::component::input::InputState;
use gpui_kit::component::Root;
use gpui_kit::*;
use rbx_player::body::{self, Body};
use rbx_player::export::Target;
use rbx_player::together::{Login, Mode, MOST_SEATS};
use rbx_sim::own::Style;

use super::Shell;
use crate::app_export::job::{self, Doing, Found, Job, Made, Players, Problem};
use crate::app_export::kept::Kept;
use crate::app_export::stores::{AdsFrom, Chosen};
use crate::home;
use crate::tokens;

mod online;
mod view;

const WIDTH: f32 = 760.;
const HEIGHT: f32 = 780.;
const MIN_WIDTH: f32 = 600.;
const MIN_HEIGHT: f32 = 520.;

enum Phase {
    Idle,
    Working(Doing),
    Exists(PathBuf),
    Failed(String),
    Done(Made),
}

struct AppWindow {
    shell: Entity<Shell>,
    title: Entity<InputState>,
    id: Entity<InputState>,
    icon: Option<PathBuf>,
    out: Option<PathBuf>,
    target: Target,
    style: Style,
    body: Body,
    play: Mode,
    seats: Entity<InputState>,
    servers: Entity<InputState>,
    logins: Vec<Login>,
    /// The marks of what the user said is no key.
    not_keys: Vec<String>,
    /// The version in it is what was last exported; the fields have today's.
    stores: Chosen,
    version: Entity<InputState>,
    code: Entity<InputState>,
    /// `None` until the first look at the assets ends.
    found: Option<Found>,
    phase: Phase,
    scroll: ScrollHandle,
    lang: usize,
}

impl Shell {
    /// Brings Export as App forward, opening it if it isn't.
    pub(crate) fn open_app_export(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.app_export {
            if open.update(cx, |_, w, _| w.activate_window()).is_ok() {
                return;
            }
        }
        // Deferred: the window's first render reads this `Shell`, which is
        // still being updated here.
        let shell = cx.entity();
        cx.defer(move |cx| {
            let opened = AppWindow::open(shell.clone(), cx);
            shell.update(cx, |shell, _| shell.app_export = opened);
        });
    }

    /// The place as it is on screen, as a file's bytes.
    fn encode_for_app(&mut self, cx: &mut Context<Self>) -> Result<Vec<u8>, String> {
        self.flush_script_edits(cx);
        // Without layers and 3D notes, which are only for who edits it.
        self.format.encode(&crate::strip::stripped(&self.dom))
    }
}

impl AppWindow {
    fn open(shell: Entity<Shell>, cx: &mut App) -> Option<WindowHandle<Root>> {
        let options = WindowOptions {
            app_id: Some(crate::APP_ID.to_owned()),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(tokens::scaled_width(WIDTH), tokens::scaled_width(HEIGHT)),
                cx,
            ))),
            is_resizable: true,
            window_min_size: Some(size(px(MIN_WIDTH), px(MIN_HEIGHT))),
            app_owns_titlebar_drag: true,
            titlebar: Some(TitlebarOptions {
                title: Some(t!("appexport-window-title").into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_decorations: Some(WindowDecorations::Client),
            window_background: crate::theme::active().effects.window,
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            let view = cx.new(|cx| AppWindow::new(shell, window, cx));
            cx.new(|cx| Root::new(crate::window_blur::wrap(view, cx), window, cx))
        })
        .ok()
    }

    fn new(shell: Entity<Shell>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let path = shell.read(cx).path.clone();
        let kept = Kept::of(&path).unwrap_or_default();
        let name = match kept.title.is_empty() {
            false => kept.title.clone(),
            true => home::link_of(&path)
                .and_then(|link| link.name)
                .or_else(|| Some(path.file_stem()?.to_string_lossy().into_owned()))
                .unwrap_or_default(),
        };
        let body = Body::parse(&kept.body).unwrap_or_else(|| body::of(&shell.read(cx).dom));
        let mut input = |hint: &'static str, value: String| {
            cx.new(|cx| {
                let mut state = InputState::new(window, cx).placeholder(hint);
                state.set_value(value, window, cx);
                state
            })
        };
        let mut view = AppWindow {
            title: input(t!("appexport-title-placeholder"), name),
            id: input("com.you.game", kept.id.clone()),
            icon: kept.icon.clone(),
            out: kept.out.clone(),
            target: kept.target(),
            style: kept.style(),
            body,
            play: kept.play(),
            seats: input("8", kept.seats.clone()),
            servers: input("Europe=play.example.com:7777", kept.servers.clone()),
            logins: kept.logins(),
            not_keys: kept.not_keys.clone(),
            version: input("1.0", kept.stores.version.clone()),
            code: input("1", kept.stores.code.clone()),
            stores: kept.stores,
            shell,
            found: None,
            phase: Phase::Idle,
            scroll: ScrollHandle::new(),
            lang: crate::i18n::generation(),
        };
        view.look(cx);
        view
    }

    fn busy(&self) -> bool {
        matches!(self.phase, Phase::Working(_))
    }

    /// Looks at the place's assets again.
    fn look(&mut self, cx: &mut Context<Self>) {
        self.start(None, cx);
    }

    fn export(&mut self, replace: bool, cx: &mut Context<Self>) {
        let Some(out) = self.out.clone() else {
            return;
        };
        let text = |state: &Entity<InputState>| state.read(cx).value().trim().to_string();
        let (title, id) = (text(&self.title), text(&self.id));
        let (seats, servers) = (text(&self.seats), text(&self.servers));
        let play = Players {
            mode: self.play,
            seats: match (self.play, seats.parse()) {
                (_, Ok(seats)) => seats,
                (mode, Err(_)) if mode == Mode::Solo || seats.is_empty() => 8,
                _ => {
                    self.phase = Phase::Failed(t!("appexport-seats-wrong", most = MOST_SEATS));
                    cx.notify();
                    return;
                }
            },
            servers: (servers.split(','))
                .map(|server| server.trim().to_owned())
                .filter(|server| !server.is_empty())
                .collect(),
            logins: self.logins.clone(),
        };
        self.stores.version = text(&self.version);
        self.stores.code = text(&self.code);
        let kept = Kept {
            title: title.clone(),
            id: id.clone(),
            icon: self.icon.clone(),
            out: Some(out.clone()),
            seats,
            servers,
            logins: (self.logins.iter())
                .map(|login| login.name().to_owned())
                .collect(),
            not_keys: self.not_keys.clone(),
            stores: self.stores.clone(),
            body: self.body.name().to_owned(),
            ..Kept::default()
        };
        kept.with(self.target, self.style, self.play)
            .keep(&self.shell.read(cx).path);
        let app = job::App {
            target: self.target,
            title,
            id: Some(id).filter(|id| !id.is_empty()),
            icon: self.icon.clone(),
            style: self.style,
            body: self.body,
            play,
            out,
            replace,
            stores: self.stores.clone(),
        };
        self.start(Some(app), cx);
    }

    fn start(&mut self, app: Option<job::App>, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let place = self.shell.update(cx, |shell, cx| shell.encode_for_app(cx));
        let place = match place {
            Ok(place) => place,
            Err(why) => {
                self.phase = Phase::Failed(why);
                cx.notify();
                return;
            }
        };
        let path = &self.shell.read(cx).path;
        let universe = home::link_of(path).map_or(0, |link| link.universe_id);
        let job = Job {
            place,
            beside: rbx_assets::beside::folder_of(path),
            universe,
            claims: self.found.take().map(|f| f.claims).unwrap_or_default(),
            not_keys: self.not_keys.clone(),
            app,
        };
        self.phase = Phase::Working(Doing::Assets(crate::app_export::Step::Asking(0)));
        cx.notify();
        let (say, mut heard) = futures::channel::mpsc::unbounded();
        let work = cx.background_executor().spawn(async move {
            job::run(job, |doing| {
                let _ = say.unbounded_send(doing);
            })
        });
        cx.spawn(async move |this, cx| {
            // Ends when the job does, which drops the other side.
            while let Some(doing) = heard.next().await {
                let _ = this.update(cx, |view, cx| {
                    view.phase = Phase::Working(doing);
                    cx.notify();
                });
            }
            let outcome = work.await;
            let _ = this.update(cx, |view, cx| {
                view.found = outcome.found;
                view.phase = match outcome.app {
                    Ok(None) => Phase::Idle,
                    Ok(Some(made)) => Phase::Done(made),
                    Err(Problem::Exists(path)) => Phase::Exists(path),
                    Err(Problem::Keys) => Phase::Failed(t!("appexport-keys-stop").to_owned()),
                    Err(Problem::Other(why)) => Phase::Failed(why),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn choose_icon(&mut self, cx: &mut Context<Self>) {
        self.choose(false, cx, |view, path| {
            let read = std::fs::read(&path).map_err(|err| err.to_string());
            match read.and_then(|bytes| rbx_player::export::read_icon(&bytes)) {
                Ok(_) => view.icon = Some(path),
                Err(why) => view.phase = Phase::Failed(t!("appexport-icon-unusable", why = why)),
            }
        });
    }

    fn choose_products(&mut self, cx: &mut Context<Self>) {
        self.choose(false, cx, |view, path| view.stores.products = Some(path));
    }

    fn choose_ads(&mut self, cx: &mut Context<Self>) {
        self.choose(false, cx, |view, path| {
            view.stores.ads = AdsFrom::File(path)
        });
    }

    fn choose_key(&mut self, cx: &mut Context<Self>) {
        self.choose(false, cx, |view, path| view.stores.key = Some(path));
    }

    fn choose_out(&mut self, cx: &mut Context<Self>) {
        self.choose(true, cx, |view, path| view.out = Some(path));
    }

    fn choose(
        &mut self,
        folder: bool,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf) + 'static,
    ) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: Some(t!("appexport-choose").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = prompt.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };
            let _ = this.update(cx, |view, cx| {
                if !view.busy() {
                    then(view, path);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The icon as an image element's source.
    fn icon_image(&self) -> Option<Arc<std::path::Path>> {
        self.icon.as_deref().map(Arc::from)
    }
}
