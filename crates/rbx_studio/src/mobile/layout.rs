//! Which touch layout the editor wears, and what it remembers between runs.
//!
//! Landscape comes first: the app starts sideways (`mobile::orientation`),
//! so a phone on its side is the layout most people see. It gets the
//! ribbon's tiles down the left edge and one dock beside the 3D view. A
//! tablet, either way up, gets the same rail with a dock on each side. A
//! phone held upright, for whoever picks Portrait, gets a tile strip along
//! the bottom with one full-height pane at a time (Scene, Explorer,
//! Properties, Scripts, Output). The choice follows the window's size every
//! frame, so turning the device switches it live.
//!
//! On the desktop none of this runs unless `RBXN_MOBILE_UI` asks for it
//! (`phone`, `landscape`, `tablet`, or anything else for the automatic
//! choice), which is how the touch layout is worked on without an emulator.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::orientation::Orientation;

/// The variable that turns the touch layout on off Android.
pub(crate) const VARIABLE: &str = "RBXN_MOBILE_UI";

/// A window whose shorter side reaches this is a tablet, whichever way up;
/// under it, it is a phone, on its side or upright.
const TABLET_MIN_SIDE: f32 = 600.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// A phone upright: the bottom tile strip, one full-height pane.
    Portrait,
    /// A phone on its side: the rail and one dock beside the view.
    Landscape,
    /// A tablet: the rail and a dock on each side of the view.
    Tablet,
}

/// The layout for a window this many logical pixels (dp) across and down.
pub(crate) fn form_for(width: f32, height: f32) -> Form {
    if width.min(height) >= TABLET_MIN_SIDE {
        Form::Tablet
    } else if width > height {
        Form::Landscape
    } else {
        Form::Portrait
    }
}

/// What `RBXN_MOBILE_UI` holds: `None` when it is unset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Forced {
    Auto,
    Form(Form),
}

pub(crate) fn parse_forced(value: Option<&str>) -> Option<Forced> {
    let value = value?.trim();
    if value.is_empty() || value == "0" {
        return None;
    }
    Some(match value.to_ascii_lowercase().as_str() {
        "phone" | "portrait" => Forced::Form(Form::Portrait),
        "landscape" => Forced::Form(Form::Landscape),
        "wide" | "tablet" => Forced::Form(Form::Tablet),
        _ => Forced::Auto,
    })
}

fn forced() -> Option<Forced> {
    static FORCED: std::sync::OnceLock<Option<Forced>> = std::sync::OnceLock::new();
    *FORCED.get_or_init(|| parse_forced(std::env::var(VARIABLE).ok().as_deref()))
}

/// Whether the editor wears the touch layout at all.
pub(crate) fn enabled() -> bool {
    cfg!(target_os = "android") || forced().is_some()
}

/// The layout for a window of this size, `RBXN_MOBILE_UI` overriding.
pub(crate) fn form(width: f32, height: f32) -> Form {
    match forced() {
        Some(Forced::Form(form)) => form,
        _ => form_for(width, height),
    }
}

/// A phone's bottom tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Tab {
    #[default]
    Scene,
    Explorer,
    Properties,
    Scripts,
    #[serde(alias = "play")]
    Output,
}

impl Tab {
    pub(crate) const ALL: [Tab; 5] = [
        Tab::Scene,
        Tab::Explorer,
        Tab::Properties,
        Tab::Scripts,
        Tab::Output,
    ];

    /// The pane this tab shows; the Scene tab is the 3D view itself.
    pub(crate) fn pane(self) -> Option<Pane> {
        match self {
            Tab::Scene => None,
            Tab::Explorer => Some(Pane::Explorer),
            Tab::Properties => Some(Pane::Properties),
            Tab::Scripts => Some(Pane::Scripts),
            Tab::Output => Some(Pane::Output),
        }
    }

    /// The tab beside this one, `forward` to the right; `None` past either
    /// end, so an edge swipe stops rather than wrapping.
    pub(crate) fn step(self, forward: bool) -> Option<Tab> {
        let index = Tab::ALL.iter().position(|tab| *tab == self)?;
        let next = if forward {
            index.checked_add(1)?
        } else {
            index.checked_sub(1)?
        };
        Tab::ALL.get(next).copied()
    }
}

/// What a dock shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Pane {
    Explorer,
    Properties,
    Scripts,
    #[serde(alias = "play")]
    Output,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

impl Pane {
    pub(crate) const ALL: [Pane; 4] = [
        Pane::Explorer,
        Pane::Properties,
        Pane::Scripts,
        Pane::Output,
    ];

    /// Which side of a tablet's view it docks on: the tree and the code on
    /// the left, what the selection is and what the game printed on the
    /// right.
    pub(crate) fn side(self) -> Side {
        match self {
            Pane::Explorer | Pane::Scripts => Side::Left,
            Pane::Properties | Pane::Output => Side::Right,
        }
    }

    pub(crate) fn tab(self) -> Tab {
        match self {
            Pane::Explorer => Tab::Explorer,
            Pane::Properties => Tab::Properties,
            Pane::Scripts => Tab::Scripts,
            Pane::Output => Tab::Output,
        }
    }
}

/// `<config>/mobile.json`: the touch layout's own state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Prefs {
    /// The phone tab last shown.
    pub(crate) tab: Tab,
    /// A tablet's open docks, one a side.
    pub(crate) left: Option<Pane>,
    pub(crate) right: Option<Pane>,
    /// A phone on its side has room for one dock: which, if any.
    pub(crate) dock: Option<Pane>,
    /// The rail itself put away.
    pub(crate) rail_hidden: bool,
    /// The first-run walkthrough was finished or skipped.
    pub(crate) walkthrough_done: bool,
    /// Property groups last edited, most recent first: Properties shows
    /// them above the rest.
    pub(crate) pinned: Vec<String>,
    /// Which way up the app runs (Settings › Layout).
    pub(crate) orientation: Orientation,
}

/// How many recently used property groups stay on top.
pub(crate) const PINNED: usize = 3;

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            tab: Tab::Scene,
            left: Some(Pane::Explorer),
            right: Some(Pane::Properties),
            dock: Some(Pane::Explorer),
            rail_hidden: false,
            walkthrough_done: false,
            pinned: Vec::new(),
            orientation: Orientation::default(),
        }
    }
}

impl Prefs {
    fn path() -> Option<PathBuf> {
        crate::settings::default_config_dir().map(|dir| dir.join("mobile.json"))
    }

    /// The saved prefs, or the defaults when there are none or they don't
    /// read.
    pub(crate) fn load() -> Prefs {
        Self::path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub(crate) fn save(&self) {
        let Some(path) = Self::path() else {
            return;
        };
        let written = serde_json::to_vec_pretty(self)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                crate::settings::write_atomic(&path, &bytes).map_err(|e| e.to_string())
            });
        if let Err(error) = written {
            eprintln!("rbxstudio: could not save {}: {error}", path.display());
        }
    }

    /// Whether `pane` shows in `form`'s docks (or as the phone's tab).
    pub(crate) fn showing(&self, form: Form, pane: Pane) -> bool {
        match form {
            Form::Portrait => self.tab == pane.tab(),
            Form::Landscape => self.dock == Some(pane),
            Form::Tablet => self.open_on(pane.side()) == Some(pane),
        }
    }

    /// The tablet dock open on `side`.
    pub(crate) fn open_on(&self, side: Side) -> Option<Pane> {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
        }
    }

    /// A rail tile: shows `pane` in `form`'s dock for it, or closes that
    /// dock when it already shows `pane`.
    pub(crate) fn toggle(&mut self, form: Form, pane: Pane) {
        let slot = match form {
            Form::Portrait => {
                self.tab = if self.tab == pane.tab() {
                    Tab::Scene
                } else {
                    pane.tab()
                };
                return;
            }
            Form::Landscape => &mut self.dock,
            Form::Tablet => match pane.side() {
                Side::Left => &mut self.left,
                Side::Right => &mut self.right,
            },
        };
        *slot = if *slot == Some(pane) {
            None
        } else {
            Some(pane)
        };
    }

    /// Opens `pane` wherever each layout shows it, so a rotation finds it
    /// still open.
    pub(crate) fn show(&mut self, pane: Pane) {
        self.tab = pane.tab();
        self.dock = Some(pane);
        match pane.side() {
            Side::Left => self.left = Some(pane),
            Side::Right => self.right = Some(pane),
        }
    }

    /// `group` was just edited: it moves to the top of the pinned ones.
    pub(crate) fn note_group(&mut self, group: &str) {
        self.pinned.retain(|g| g != group);
        self.pinned.insert(0, group.to_owned());
        self.pinned.truncate(PINNED);
    }

    /// `groups` with the pinned ones first, most recent first, and the rest
    /// in their own order after them.
    pub(crate) fn order_groups<T>(&self, mut groups: Vec<(String, T)>) -> Vec<(String, T)> {
        let rank = |name: &str| self.pinned.iter().position(|g| g == name).unwrap_or(PINNED);
        groups.sort_by_key(|(name, _)| rank(name));
        groups
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_used_groups_stay_on_top() {
        let mut prefs = Prefs::default();
        for group in ["Data", "Appearance", "Behavior", "Part", "Appearance"] {
            prefs.note_group(group);
        }
        assert_eq!(prefs.pinned, ["Appearance", "Part", "Behavior"]);
        let groups = ["Appearance", "Behavior", "Data", "Part", "Transform"]
            .map(|g| (g.to_owned(), ()))
            .to_vec();
        let order: Vec<_> = prefs
            .order_groups(groups)
            .into_iter()
            .map(|(g, _)| g)
            .collect();
        assert_eq!(
            order,
            ["Appearance", "Part", "Behavior", "Data", "Transform"]
        );
    }

    #[test]
    fn a_phone_on_its_side_gets_the_rail_and_upright_the_strip() {
        // 2400x1080 at 420 dpi, 1600x720 at 320 dpi, both ways up; a small
        // 640x360 phone on its side; tablets both ways.
        assert_eq!(form_for(914., 411.), Form::Landscape);
        assert_eq!(form_for(411., 914.), Form::Portrait);
        assert_eq!(form_for(800., 360.), Form::Landscape);
        assert_eq!(form_for(360., 800.), Form::Portrait);
        assert_eq!(form_for(640., 360.), Form::Landscape);
        assert_eq!(form_for(1280., 800.), Form::Tablet);
        assert_eq!(form_for(800., 1280.), Form::Tablet);
        assert_eq!(form_for(599., 1000.), Form::Portrait);
    }

    #[test]
    fn the_variable_forces_a_form_or_leaves_it_automatic() {
        assert_eq!(parse_forced(None), None);
        assert_eq!(parse_forced(Some("")), None);
        assert_eq!(parse_forced(Some("0")), None);
        assert_eq!(
            parse_forced(Some("phone")),
            Some(Forced::Form(Form::Portrait))
        );
        assert_eq!(
            parse_forced(Some("Landscape")),
            Some(Forced::Form(Form::Landscape))
        );
        assert_eq!(parse_forced(Some("Wide")), Some(Forced::Form(Form::Tablet)));
        assert_eq!(parse_forced(Some("1")), Some(Forced::Auto));
    }

    #[test]
    fn a_rail_tile_opens_and_closes_its_own_dock_only() {
        let mut prefs = Prefs::default();
        prefs.toggle(Form::Tablet, Pane::Scripts);
        assert_eq!(
            (prefs.left, prefs.right),
            (Some(Pane::Scripts), Some(Pane::Properties))
        );
        prefs.toggle(Form::Tablet, Pane::Scripts);
        assert_eq!(prefs.left, None);
        prefs.toggle(Form::Tablet, Pane::Output);
        assert_eq!(prefs.right, Some(Pane::Output));
        // A phone on its side swaps its one dock, and the tablet's are
        // left as they were.
        prefs.toggle(Form::Landscape, Pane::Properties);
        assert_eq!(prefs.dock, Some(Pane::Properties));
        prefs.toggle(Form::Landscape, Pane::Properties);
        assert_eq!(prefs.dock, None);
        assert_eq!(prefs.right, Some(Pane::Output));
        assert!(!prefs.showing(Form::Landscape, Pane::Properties));
        assert!(prefs.showing(Form::Tablet, Pane::Output));
    }

    #[test]
    fn showing_a_pane_opens_it_in_every_layout() {
        let mut prefs = Prefs {
            dock: None,
            left: None,
            right: None,
            ..Prefs::default()
        };
        prefs.show(Pane::Properties);
        for form in [Form::Portrait, Form::Landscape, Form::Tablet] {
            assert!(prefs.showing(form, Pane::Properties), "{form:?}");
        }
    }

    #[test]
    fn edge_swipes_step_through_the_tabs_and_stop_at_the_ends() {
        assert_eq!(Tab::Scene.step(true), Some(Tab::Explorer));
        assert_eq!(Tab::Scene.step(false), None);
        assert_eq!(Tab::Output.step(true), None);
        assert_eq!(Tab::Output.step(false), Some(Tab::Scripts));
    }

    #[test]
    fn prefs_round_trip_and_survive_a_missing_field() {
        let prefs = Prefs {
            dock: Some(Pane::Scripts),
            walkthrough_done: true,
            orientation: Orientation::Portrait,
            ..Prefs::default()
        };
        let text = serde_json::to_string(&prefs).unwrap();
        assert_eq!(serde_json::from_str::<Prefs>(&text).unwrap(), prefs);
        let partial: Prefs = serde_json::from_str(r#"{"tab":"scripts"}"#).unwrap();
        assert_eq!(partial.tab, Tab::Scripts);
        assert_eq!(partial.left, Some(Pane::Explorer));
        assert_eq!(partial.orientation, Orientation::Landscape);
        // A file from before: its Play tab and pane are Output now, and the
        // fold it kept is dropped.
        let old: Prefs =
            serde_json::from_str(r#"{"tab":"play","right":"play","folded":[null,null]}"#).unwrap();
        assert_eq!((old.tab, old.right), (Tab::Output, Some(Pane::Output)));
    }
}
