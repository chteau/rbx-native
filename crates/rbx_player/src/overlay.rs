//! What Roblox's own app lays over every game and an exported one has to
//! bring itself: the menu, the health bar, the hotbar, the player list with
//! its `leaderstats`, and `SendNotification`'s cards. Our own look, made of
//! plain frames: no picture of Roblox's.
//!
//! It lives in a `CoreGui` in the *picture's* copy of the world alone, so the
//! game's scripts can't see it, move it or clear it away.

use std::time::{Duration, Instant};

use rbx_dom::{Change, Color3Data, Font, FontStyle, Instance, Ref, UDim, UDim2, Variant, WeakDom};
use rbx_sim::gui::CoreGui;
use rbx_sim::input::{Input, Phase};
use rbx_sim::replay::Action;

/// Far above every referent a game gets to.
const ROOT: u32 = 0xF000_0000;
const SCREEN: u32 = ROOT + 1;
/// What an element's own instance, rounding and outline take.
const REFS: u32 = 3;
/// How long a notification stays.
const TOAST: Duration = Duration::from_secs(5);
const MOST_TOASTS: usize = 3;
/// A screen lower than this is a phone's.
const PHONE_HEIGHT: f32 = 500.;
const MARGIN: f32 = 12.;
const GAP: f32 = 5.;

const WHITE: u32 = 0xffffff;
const MUTED: u32 = 0xb8bcc4;
const PANEL: u32 = 0x17191d;
const BUTTON: u32 = 0x2c3038;
const LINE: u32 = 0x4a505c;
const HOVERED: u32 = 0xdfe3ea;
const HELD: u32 = 0x4f9dff;

/// What pressing something here asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Game(Action),
    Leave,
}

/// Points: left, top, width, height.
type Area = [f32; 4];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Spot {
    Menu,
    Resume,
    Reset,
    Leave,
    Slot(usize),
}

#[derive(Debug, Clone, PartialEq)]
struct Element {
    class: &'static str,
    area: Area,
    fill: u32,
    /// 0 is solid, 1 is nothing.
    clear: f32,
    corner: f32,
    outline: Option<(u32, f32)>,
    text: String,
    size: f32,
    color: u32,
    /// `Enum.TextXAlignment`.
    align: u32,
}

const LEFT: u32 = 0;
const RIGHT: u32 = 1;
const CENTER: u32 = 2;

impl Element {
    fn frame(area: Area, fill: u32, clear: f32, corner: f32) -> Element {
        Element {
            class: "Frame",
            area,
            fill,
            clear,
            corner,
            outline: None,
            text: String::new(),
            size: 0.,
            color: WHITE,
            align: CENTER,
        }
    }

    fn text(area: Area, text: impl Into<String>, size: f32, color: u32, align: u32) -> Element {
        Element {
            class: "TextLabel",
            text: text.into(),
            size,
            color,
            align,
            ..Element::frame(area, WHITE, 1., 0.)
        }
    }

    fn image(area: Area, uri: &str) -> Element {
        Element {
            class: "ImageLabel",
            text: uri.to_owned(),
            ..Element::frame(area, WHITE, 1., 0.)
        }
    }

    fn outlined(self, color: u32, width: f32) -> Element {
        Element {
            outline: Some((color, width)),
            ..self
        }
    }

    fn properties(&self, order: usize) -> Vec<(&'static str, Variant)> {
        let [x, y, w, h] = self.area.map(|side| side.round() as i32);
        let point = |x, y| {
            Variant::UDim2(UDim2 {
                x: UDim {
                    scale: 0.,
                    offset: x,
                },
                y: UDim {
                    scale: 0.,
                    offset: y,
                },
            })
        };
        let mut all = vec![
            ("Position", point(x, y)),
            ("Size", point(w, h)),
            ("BackgroundColor3", color3(self.fill)),
            ("BackgroundTransparency", Variant::Float32(self.clear)),
            ("BorderSizePixel", Variant::Int32(0)),
            ("ZIndex", Variant::Int32(order as i32 + 1)),
        ];
        match self.class {
            "TextLabel" => all.extend([
                ("Text", Variant::String(self.text.clone())),
                ("TextSize", Variant::Float32(self.size)),
                ("TextColor3", color3(self.color)),
                ("TextXAlignment", Variant::Enum(self.align)),
                ("TextWrapped", Variant::Bool(true)),
                // AtEnd.
                ("TextTruncate", Variant::Enum(1)),
                ("FontFace", face()),
            ]),
            "ImageLabel" => all.push(("Image", Variant::String(self.text.clone()))),
            _ => {}
        }
        all
    }

    /// The rounding and the outline, as the instances they are.
    fn extras(&self) -> [Option<(&'static str, Vec<(&'static str, Variant)>)>; 2] {
        let corner = UDim {
            scale: 0.,
            offset: self.corner.round() as i32,
        };
        [
            (self.corner > 0.).then(|| ("UICorner", vec![("CornerRadius", Variant::UDim(corner))])),
            self.outline.map(|(color, width)| {
                let thickness = ("Thickness", Variant::Float32(width));
                ("UIStroke", vec![("Color", color3(color)), thickness])
            }),
        ]
    }
}

fn color3(rgb: u32) -> Variant {
    let part = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.;
    Variant::Color3(Color3Data {
        r: part(16),
        g: part(8),
        b: part(0),
    })
}

fn face() -> Variant {
    Variant::Font(Font {
        family: "rbxasset://fonts/families/BuilderSans.json".into(),
        weight: 500,
        style: FontStyle::Normal,
        cached_face_id: None,
    })
}

/// The screen the overlay is laid out on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    /// Points.
    pub size: [f32; 2],
    /// Points a notch or a home bar covers: left, top, right, bottom.
    pub insets: [f32; 4],
    /// Whether fingers play, with their controls in the lower corners.
    pub touch: bool,
}

pub struct Overlay {
    title: String,
    bounds: Bounds,
    core: CoreGui,
    toasts: Vec<(Instant, String, String)>,
    menu: bool,
    /// The player list, `None` until Tab decides against the screen's size.
    list: Option<bool>,
    cursor: [f32; 2],
    /// The menu's row under the cursor.
    hover: Option<Spot>,
    /// The mouse button and the fingers that went down on something here:
    /// letting go of them isn't the game's either.
    pressed: bool,
    fingers: Vec<u32>,
    /// What is up now, where it can be pressed, and whether it still holds.
    shown: Vec<Element>,
    spots: Vec<(Area, Spot)>,
    stale: bool,
    /// Whether the picture's world has the `CoreGui` yet.
    built: bool,
}

impl Overlay {
    pub fn new(title: String, bounds: Bounds) -> Overlay {
        Overlay {
            title,
            bounds,
            core: CoreGui::default(),
            toasts: Vec::new(),
            menu: false,
            list: None,
            cursor: [0.; 2],
            hover: None,
            pressed: false,
            fingers: Vec::new(),
            shown: Vec::new(),
            spots: Vec::new(),
            stale: true,
            built: false,
        }
    }

    pub fn resize(&mut self, bounds: Bounds) {
        self.stale |= bounds != self.bounds;
        self.bounds = bounds;
    }

    /// Whether the menu is up: the mouse is the player's then.
    pub fn menu(&self) -> bool {
        self.menu
    }

    /// Takes what the game's step left to show.
    pub fn update(&mut self, mut core: CoreGui, now: Instant) {
        let news = std::mem::take(&mut core.notifications);
        self.stale |= !news.is_empty();
        self.toasts
            .extend(news.into_iter().map(|(title, text)| (now, title, text)));
        let before = self.toasts.len();
        self.toasts
            .retain(|(at, ..)| now.duration_since(*at) < TOAST);
        let most = self.toasts.len().saturating_sub(MOST_TOASTS);
        self.toasts.drain(..most);
        self.stale |= self.toasts.len() != before;
        // Neither is drawn here, and both change with every step.
        core.heads.clear();
        core.labels.clear();
        self.stale |= core != self.core;
        self.core = core;
    }

    /// A new world has none of this in it.
    pub fn forget(&mut self) {
        self.shown.clear();
        self.built = false;
        self.stale = true;
    }

    /// What `input` asks for: the game's own to deal with where nothing here
    /// takes it.
    pub fn input(&mut self, input: Input) -> Vec<Act> {
        match &input {
            Input::Key { code, down } if code == "Escape" && !self.core.typing => {
                return match down {
                    true => self.open_menu(!self.menu),
                    false => Vec::new(),
                };
            }
            Input::Key { code, down: true } if code == "Tab" && !self.core.typing => {
                self.list = Some(!self.lists_players());
                self.stale = true;
            }
            Input::Move { position, .. } => {
                self.cursor = *position;
                let hover = self.spot(*position).filter(|_| self.menu);
                self.stale |= hover != self.hover;
                self.hover = hover;
            }
            Input::Button { button: 1, down } => {
                if *down {
                    if let Some(spot) = self.spot(self.cursor) {
                        self.pressed = true;
                        return self.press(spot);
                    }
                } else if std::mem::take(&mut self.pressed) {
                    return Vec::new();
                }
            }
            Input::Touch {
                id,
                position,
                phase,
            } => {
                let (id, position) = (*id, *position);
                match phase {
                    Phase::Began => {
                        if let Some(spot) = self.spot(position) {
                            self.fingers.push(id);
                            return self.press(spot);
                        }
                    }
                    Phase::Moved if self.fingers.contains(&id) => return Vec::new(),
                    Phase::Ended if self.fingers.contains(&id) => {
                        self.fingers.retain(|&held| held != id);
                        return Vec::new();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        // The game hears what ends, so nothing stays held behind the menu.
        let ends = matches!(
            &input,
            Input::Key { down: false, .. }
                | Input::Button { down: false, .. }
                | Input::GamepadButton { down: false, .. }
                | Input::Touch {
                    phase: Phase::Ended,
                    ..
                }
        );
        match self.menu && !ends {
            true => Vec::new(),
            false => vec![Act::Game(Action::Input(input))],
        }
    }

    fn open_menu(&mut self, open: bool) -> Vec<Act> {
        self.menu = open;
        self.stale = true;
        vec![Act::Game(Action::MenuOpen(open))]
    }

    fn spot(&self, [x, y]: [f32; 2]) -> Option<Spot> {
        let within = |[left, top, width, height]: Area| {
            (left..left + width).contains(&x) && (top..top + height).contains(&y)
        };
        let mut spots = self.spots.iter().rev();
        spots.find(|(area, _)| within(*area)).map(|(_, spot)| *spot)
    }

    fn press(&mut self, spot: Spot) -> Vec<Act> {
        match spot {
            Spot::Menu => self.open_menu(!self.menu),
            Spot::Resume => self.open_menu(false),
            Spot::Reset => {
                let mut acts = self.open_menu(false);
                acts.push(Act::Game(Action::Reset));
                acts
            }
            Spot::Leave => vec![Act::Leave],
            // The number keys are what the game equips tools by.
            Spot::Slot(slot) => [true, false]
                .map(|down| {
                    let code = NUMBERS[slot].to_owned();
                    Act::Game(Action::Input(Input::Key { code, down }))
                })
                .into(),
        }
    }

    fn phone(&self) -> bool {
        self.bounds.size[1] < PHONE_HEIGHT
    }

    fn lists_players(&self) -> bool {
        self.list.unwrap_or(!self.phone())
    }

    fn lay_out(&self) -> (Vec<Element>, Vec<(Area, Spot)>) {
        let (mut up, mut spots) = (Vec::new(), Vec::new());
        self.lay_menu_button(&mut up, &mut spots);
        if self.menu {
            self.lay_menu(&mut up, &mut spots);
            return (up, spots);
        }
        let below = self.lay_health(&mut up);
        self.lay_players(&mut up, below);
        self.lay_hotbar(&mut up, &mut spots);
        self.lay_toasts(&mut up);
        (up, spots)
    }

    fn lay_menu_button(&self, up: &mut Vec<Element>, spots: &mut Vec<(Area, Spot)>) {
        let [left, top, ..] = self.bounds.insets;
        let area = [left + MARGIN, top + MARGIN, 44., 44.];
        up.push(Element::frame(area, PANEL, 0.25, 22.));
        for line in 0..3 {
            let y = area[1] + 15. + line as f32 * 6.;
            up.push(Element::frame([area[0] + 13., y, 18., 2.], WHITE, 0., 1.));
        }
        spots.push((area, Spot::Menu));
    }

    fn lay_menu(&self, up: &mut Vec<Element>, spots: &mut Vec<(Area, Spot)>) {
        let [width, height] = self.bounds.size;
        up.insert(0, Element::frame([0., 0., width, height], 0, 0.45, 0.));
        let (row, gap) = match self.phone() {
            true => (44., 8.),
            false => (48., 10.),
        };
        let wide = (width - 2. * MARGIN).min(340.);
        let pad = 20.;
        let tall = pad * 2. + 36. + 3. * (row + gap);
        let (x, y) = ((width - wide) / 2., (height - tall) / 2.);
        up.push(Element::frame([x, y, wide, tall], PANEL, 0.04, 14.).outlined(LINE, 1.));
        let inner = wide - 2. * pad;
        let title = [x + pad, y + pad, inner, 28.];
        up.push(Element::text(title, &self.title, 22., WHITE, CENTER));
        let rows = [
            ("Resume", Spot::Resume, true),
            ("Reset character", Spot::Reset, self.core.can_reset),
            ("Leave", Spot::Leave, true),
        ];
        for (at, (label, spot, works)) in rows.into_iter().enumerate() {
            let y = y + pad + 36. + gap + at as f32 * (row + gap);
            let area = [x + pad, y, inner, row];
            let (fill, color) = match spot {
                Spot::Resume if self.hover == Some(spot) => (HOVERED, PANEL),
                Spot::Resume => (WHITE, PANEL),
                _ if works && self.hover == Some(spot) => (LINE, WHITE),
                _ if works => (BUTTON, WHITE),
                _ => (BUTTON, LINE),
            };
            up.push(Element::frame(area, fill, 0., 8.));
            up.push(Element::text(area, label, 18., color, CENTER));
            if works {
                spots.push((area, spot));
            }
        }
    }

    /// Where what comes under the health bar starts.
    fn lay_health(&self, up: &mut Vec<Element>) -> f32 {
        let [_, top, right, _] = self.bounds.insets;
        let y = top + MARGIN;
        let Some((health, most)) = self.core.health else {
            return y;
        };
        // A full bar says nothing, and Roblox hides it too.
        if most <= 0. || health >= most {
            return y;
        }
        let share = (health / most).clamp(0., 1.) as f32;
        let wide = if self.phone() { 140. } else { 200. };
        let x = self.bounds.size[0] - right - MARGIN - wide;
        up.push(Element::frame([x, y, wide, 10.], 0, 0.5, 5.));
        let color = match share {
            s if s > 0.5 => 0x4ade80,
            s if s > 0.25 => 0xfacc15,
            _ => 0xf87171,
        };
        if share > 0. {
            let filled = (wide * share).max(10.);
            up.push(Element::frame([x, y, filled, 10.], color, 0., 5.));
        }
        y + 10. + MARGIN
    }

    fn lay_players(&self, up: &mut Vec<Element>, y: f32) {
        let Some(players) = self.core.players.as_ref() else {
            return;
        };
        if !self.lists_players() || players.is_empty() {
            return;
        }
        const NAME: f32 = 130.;
        const COLUMN: f32 = 74.;
        const ROW: f32 = 28.;
        let stats = &self.core.stats[..self.core.stats.len().min(4)];
        let wide = NAME + COLUMN * stats.len() as f32 + 20.;
        let x = self.bounds.size[0] - self.bounds.insets[2] - MARGIN - wide;
        let heading = if stats.is_empty() { 0. } else { 24. };
        let tall = heading + ROW * players.len() as f32 + 4.;
        up.push(Element::frame([x, y, wide, tall], PANEL, 0.3, 8.));
        let column = |at: usize| x + 10. + NAME + COLUMN * at as f32;
        for (at, stat) in stats.iter().enumerate() {
            let area = [column(at), y + 2., COLUMN, heading];
            up.push(Element::text(area, stat, 13., MUTED, RIGHT));
        }
        for (row, player) in players.iter().enumerate() {
            let y = y + 2. + heading + ROW * row as f32;
            let name = match player.display_name.is_empty() {
                true => &player.name,
                false => &player.display_name,
            };
            let area = [x + 10., y, NAME, ROW];
            up.push(Element::text(area, name, 16., WHITE, LEFT));
            for (at, value) in player.stats.iter().take(stats.len()).enumerate() {
                let area = [column(at), y, COLUMN, ROW];
                up.push(Element::text(area, value, 16., WHITE, RIGHT));
            }
        }
    }

    fn lay_hotbar(&self, up: &mut Vec<Element>, spots: &mut Vec<(Area, Spot)>) {
        let Some(slots) = self.core.hotbar.as_ref() else {
            return;
        };
        let [width, height] = self.bounds.size;
        let side = if self.phone() { 50. } else { 60. };
        // Between the thumbstick and the jump button, on a touch screen.
        let room = width - if self.bounds.touch { 400. } else { 2. * MARGIN };
        let fit = ((room + GAP) / (side + GAP)).floor().max(3.) as usize;
        let count = slots.len().min(fit).min(NUMBERS.len());
        let wide = count as f32 * (side + GAP) - GAP;
        let y = height - self.bounds.insets[3] - GAP - side;
        for (at, slot) in slots.iter().take(count).enumerate() {
            let x = (width - wide) / 2. + at as f32 * (side + GAP);
            let area = [x, y, side, side];
            let back = Element::frame(area, PANEL, 0.35, 6.);
            up.push(match slot.held {
                true => back.outlined(HELD, 3.),
                false => back.outlined(LINE, 1.),
            });
            let inner = [x + 5., y + 5., side - 10., side - 10.];
            up.push(match slot.icon.is_empty() {
                true => Element::text(inner, &slot.name, 13., WHITE, CENTER),
                false => Element::image(inner, &slot.icon),
            });
            if !self.bounds.touch {
                let area = [x + 5., y + 2., 14., 14.];
                let number = ((at + 1) % 10).to_string();
                up.push(Element::text(area, number, 12., MUTED, LEFT));
            }
            spots.push((area, Spot::Slot(at)));
        }
    }

    fn lay_toasts(&self, up: &mut Vec<Element>) {
        let [width, height] = self.bounds.size;
        let wide = (width - 2. * MARGIN).min(260.);
        let x = width - self.bounds.insets[2] - MARGIN - wide;
        let mut y = height - self.bounds.insets[3] - MARGIN;
        // Out of the jump button's way.
        if self.bounds.touch {
            y -= 150.;
        }
        for (_, title, text) in self.toasts.iter().rev() {
            y -= 64.;
            up.push(Element::frame([x, y, wide, 64.], PANEL, 0.1, 8.));
            let line = [x + 12., y + 6., wide - 24., 20.];
            up.push(Element::text(line, title, 16., WHITE, LEFT));
            let body = [x + 12., y + 26., wide - 24., 32.];
            up.push(Element::text(body, text, 14., MUTED, LEFT));
            y -= GAP;
        }
    }

    /// Brings `world`, the picture's copy, up to date, and says what changed.
    pub fn sync(&mut self, world: &mut WeakDom) -> Vec<Change> {
        if !std::mem::take(&mut self.stale) {
            return Vec::new();
        }
        world.take_changes();
        if !std::mem::replace(&mut self.built, true) {
            add(world, ROOT, "CoreGui", None, Vec::new());
            let screen = vec![
                ("DisplayOrder", Variant::Int32(i32::MAX)),
                ("IgnoreGuiInset", Variant::Bool(true)),
                ("Enabled", Variant::Bool(true)),
                // Sibling.
                ("ZIndexBehavior", Variant::Enum(1)),
            ];
            add(world, SCREEN, "ScreenGui", Some(ROOT), screen);
        }
        let (next, spots) = self.lay_out();
        self.spots = spots;
        let last = std::mem::take(&mut self.shown);
        for at in 0..next.len().max(last.len()) {
            let own = SCREEN + 1 + at as u32 * REFS;
            let (old, new) = (last.get(at), next.get(at));
            if old == new {
                continue;
            }
            let kept = matches!((old, new), (Some(old), Some(new)) if old.class == new.class);
            if old.is_some() && !kept {
                world.remove(Ref::new(own));
            }
            let Some(new) = new else {
                continue;
            };
            let old = old.filter(|_| kept);
            let before = old.map(|old| old.properties(at)).unwrap_or_default();
            match old {
                Some(_) => write(world, own, &before, new.properties(at)),
                None => add(world, own, new.class, Some(SCREEN), new.properties(at)),
            }
            let before = old.map(Element::extras).unwrap_or_default();
            for (nth, (was, is)) in before.into_iter().zip(new.extras()).enumerate() {
                let extra = own + 1 + nth as u32;
                match (was, is) {
                    (Some((_, was)), Some((_, is))) => write(world, extra, &was, is),
                    (Some(_), None) => {
                        world.remove(Ref::new(extra));
                    }
                    (None, Some((class, is))) => add(world, extra, class, Some(own), is),
                    (None, None) => {}
                }
            }
        }
        self.shown = next;
        world.take_changes()
    }
}

const NUMBERS: [&str; 10] = [
    "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Zero",
];

fn add(
    world: &mut WeakDom,
    own: u32,
    class: &'static str,
    parent: Option<u32>,
    properties: Vec<(&'static str, Variant)>,
) {
    let mut instance = Instance::new(Ref::new(own), class, class);
    for (name, value) in properties {
        instance.properties_mut().insert(name.into(), value);
    }
    world.insert(instance);
    world.set_parent(Ref::new(own), parent.map(Ref::new));
}

fn write(
    world: &mut WeakDom,
    own: u32,
    before: &[(&'static str, Variant)],
    after: Vec<(&'static str, Variant)>,
) {
    for (at, (name, value)) in after.into_iter().enumerate() {
        if before.get(at).map(|(_, old)| old) != Some(&value) {
            // It was put there by `add`.
            let _ = world.set_property(Ref::new(own), name, value);
        }
    }
}

#[cfg(test)]
mod tests;
