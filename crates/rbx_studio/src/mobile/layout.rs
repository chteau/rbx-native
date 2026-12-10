//! Which touch layout the editor wears, and what it remembers between runs.
//!
//! A phone held upright gets bottom tabs, each one a full-height pane over
//! the 3D view (Scene, Explorer, Properties, Scripts, Play). Anything wider,
//! a tablet or a phone turned sideways, gets a rail down the left edge and
//! panes beside the view that fold back into the rail, so the view keeps as
//! much of the screen as the user lets it. The choice follows the window's
//! size every frame, so turning the device switches it live.
//!
//! On the desktop none of this runs unless `RBXN_MOBILE_UI` asks for it
//! (`phone`, `wide`, or anything else for the automatic choice), which is
//! how the touch layout is worked on without an emulator.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The variable that turns the touch layout on off Android.
pub(crate) const VARIABLE: &str = "RBXN_MOBILE_UI";

/// Narrower than this is a phone held upright, whatever its height.
const WIDE_MIN_WIDTH: f32 = 600.;
/// From this width on a window is wide even when it is short (a phone on
/// its side); between the two it also takes a tall one (a tablet upright).
const LANDSCAPE_MIN_WIDTH: f32 = 720.;
const TABLET_MIN_HEIGHT: f32 = 600.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// Bottom tabs, one full-height pane at a time.
    Phone,
    /// The rail and its collapsible panes beside the view.
    Wide,
}

/// The layout for a window this many logical pixels (dp) across and down.
pub(crate) fn form_for(width: f32, height: f32) -> Form {
    let wide =
        width >= LANDSCAPE_MIN_WIDTH || (width >= WIDE_MIN_WIDTH && height >= TABLET_MIN_HEIGHT);
    if wide {
        Form::Wide
    } else {
        Form::Phone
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
        "phone" => Forced::Form(Form::Phone),
        "wide" | "tablet" => Forced::Form(Form::Wide),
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

/// A phone's bottom tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Tab {
    #[default]
    Scene,
    Explorer,
    Properties,
    Scripts,
    Play,
}

impl Tab {
    pub(crate) const ALL: [Tab; 5] = [
        Tab::Scene,
        Tab::Explorer,
        Tab::Properties,
        Tab::Scripts,
        Tab::Play,
    ];

    /// The pane a tab shows on a wide screen, `None` for Scene, which is
    /// the view itself there.
    pub(crate) fn pane(self) -> Option<Pane> {
        match self {
            Tab::Scene => None,
            Tab::Explorer => Some(Pane::Explorer),
            Tab::Properties => Some(Pane::Properties),
            Tab::Scripts => Some(Pane::Scripts),
            Tab::Play => Some(Pane::Play),
        }
    }

    /// The tab beside this one, for an edge swipe; `None` past either end.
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

/// A pane on a wide screen, and the side it opens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Pane {
    Explorer,
    Properties,
    Scripts,
    Play,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

impl Pane {
    pub(crate) const ALL: [Pane; 4] = [Pane::Explorer, Pane::Properties, Pane::Scripts, Pane::Play];

    /// Explorer and Scripts open beside the rail, Properties and Play on
    /// the far side, so the two a user works between most sit apart.
    pub(crate) fn side(self) -> Side {
        match self {
            Pane::Explorer | Pane::Scripts => Side::Left,
            Pane::Properties | Pane::Play => Side::Right,
        }
    }

    pub(crate) fn tab(self) -> Tab {
        match self {
            Pane::Explorer => Tab::Explorer,
            Pane::Properties => Tab::Properties,
            Pane::Scripts => Tab::Scripts,
            Pane::Play => Tab::Play,
        }
    }
}

/// `<config>/mobile.json`: the touch layout's own state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Prefs {
    /// The phone tab last shown.
    pub(crate) tab: Tab,
    /// The wide layout's open panes, one a side.
    pub(crate) left: Option<Pane>,
    pub(crate) right: Option<Pane>,
    /// The panes folded away with the quick toggle; tapping it again brings
    /// back exactly these.
    pub(crate) folded: Option<(Option<Pane>, Option<Pane>)>,
    /// The rail itself put away.
    pub(crate) rail_hidden: bool,
    /// The first-run walkthrough was finished or skipped.
    pub(crate) walkthrough_done: bool,
    /// Property groups last edited, most recent first: Properties shows
    /// them above the rest.
    pub(crate) pinned: Vec<String>,
}

/// How many recently used property groups stay on top.
pub(crate) const PINNED: usize = 3;

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            tab: Tab::Scene,
            left: Some(Pane::Explorer),
            right: Some(Pane::Properties),
            folded: None,
            rail_hidden: false,
            walkthrough_done: false,
            pinned: Vec::new(),
        }
    }
}

impl Prefs {
    fn path() -> Option<PathBuf> {
        crate::settings::default_config_dir().map(|dir| dir.join("mobile.json"))
    }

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

    /// The pane open on `side`.
    pub(crate) fn open_on(&self, side: Side) -> Option<Pane> {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
        }
    }

    /// A rail button: opens `pane` on its side, or closes it when it is
    /// the one already open there. Unfolds first, so the tap is never lost
    /// to a fold the user forgot about.
    pub(crate) fn toggle(&mut self, pane: Pane) {
        self.folded = None;
        let slot = match pane.side() {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        };
        *slot = if *slot == Some(pane) {
            None
        } else {
            Some(pane)
        };
    }

    /// Opens `pane` whatever was there (a phone tab's choice carried over
    /// when the device turns).
    pub(crate) fn show(&mut self, pane: Pane) {
        self.folded = None;
        match pane.side() {
            Side::Left => self.left = Some(pane),
            Side::Right => self.right = Some(pane),
        }
    }

    /// The quick toggle: folds every pane away, remembering which were
    /// open, or brings exactly those back.
    pub(crate) fn toggle_fold(&mut self) {
        match self.folded.take() {
            Some((left, right)) => {
                self.left = left;
                self.right = right;
            }
            None if self.left.is_some() || self.right.is_some() => {
                self.folded = Some((self.left.take(), self.right.take()));
            }
            // Nothing open and nothing folded: the toggle opens the usual two.
            None => {
                self.left = Some(Pane::Explorer);
                self.right = Some(Pane::Properties);
            }
        }
    }

    /// A property in `group` was just edited: the group moves to the top.
    pub(crate) fn note_group(&mut self, group: &str) {
        self.pinned.retain(|g| g != group);
        self.pinned.insert(0, group.to_owned());
        self.pinned.truncate(PINNED);
    }

    /// `groups` in the order Properties lists them: the pinned ones first,
    /// most recent first, then the rest as they came.
    pub(crate) fn order_groups<T>(&self, mut groups: Vec<(String, T)>) -> Vec<(String, T)> {
        let rank = |name: &str| self.pinned.iter().position(|g| g == name).unwrap_or(PINNED);
        groups.sort_by_key(|(name, _)| rank(name));
        groups
    }

    pub(crate) fn is_folded(&self) -> bool {
        self.folded.is_some()
    }
}

#[cfg(test)]
mod tests {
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

    use super::*;

    #[test]
    fn an_upright_phone_gets_tabs_and_anything_wider_the_rail() {
        // Pixel 7 upright and on its side, a small phone on its side, a
        // tablet both ways.
        assert_eq!(form_for(412., 915.), Form::Phone);
        assert_eq!(form_for(915., 412.), Form::Wide);
        assert_eq!(form_for(640., 360.), Form::Phone);
        assert_eq!(form_for(800., 1280.), Form::Wide);
        assert_eq!(form_for(1280., 800.), Form::Wide);
        assert_eq!(form_for(599., 1000.), Form::Phone);
    }

    #[test]
    fn the_variable_forces_a_form_or_leaves_it_automatic() {
        assert_eq!(parse_forced(None), None);
        assert_eq!(parse_forced(Some("")), None);
        assert_eq!(parse_forced(Some("0")), None);
        assert_eq!(parse_forced(Some("phone")), Some(Forced::Form(Form::Phone)));
        assert_eq!(parse_forced(Some("Wide")), Some(Forced::Form(Form::Wide)));
        assert_eq!(parse_forced(Some("1")), Some(Forced::Auto));
    }

    #[test]
    fn a_rail_button_opens_and_closes_its_own_side_only() {
        let mut prefs = Prefs::default();
        prefs.toggle(Pane::Scripts);
        assert_eq!(
            (prefs.left, prefs.right),
            (Some(Pane::Scripts), Some(Pane::Properties))
        );
        prefs.toggle(Pane::Scripts);
        assert_eq!(prefs.left, None);
        prefs.toggle(Pane::Play);
        assert_eq!(prefs.right, Some(Pane::Play));
    }

    #[test]
    fn the_fold_remembers_what_was_open() {
        let mut prefs = Prefs::default();
        prefs.toggle_fold();
        assert_eq!((prefs.left, prefs.right), (None, None));
        assert!(prefs.is_folded());
        prefs.toggle_fold();
        assert_eq!(
            (prefs.left, prefs.right),
            (Some(Pane::Explorer), Some(Pane::Properties))
        );
        // A rail tap while folded unfolds into just that pane.
        prefs.toggle_fold();
        prefs.toggle(Pane::Play);
        assert!(!prefs.is_folded());
        assert_eq!((prefs.left, prefs.right), (None, Some(Pane::Play)));
    }

    #[test]
    fn edge_swipes_step_through_the_tabs_and_stop_at_the_ends() {
        assert_eq!(Tab::Scene.step(true), Some(Tab::Explorer));
        assert_eq!(Tab::Scene.step(false), None);
        assert_eq!(Tab::Play.step(true), None);
        assert_eq!(Tab::Play.step(false), Some(Tab::Scripts));
    }

    #[test]
    fn prefs_round_trip_and_survive_a_missing_field() {
        let mut prefs = Prefs::default();
        prefs.toggle_fold();
        prefs.walkthrough_done = true;
        let text = serde_json::to_string(&prefs).unwrap();
        assert_eq!(serde_json::from_str::<Prefs>(&text).unwrap(), prefs);
        let partial: Prefs = serde_json::from_str(r#"{"tab":"scripts"}"#).unwrap();
        assert_eq!(partial.tab, Tab::Scripts);
        assert_eq!(partial.left, Some(Pane::Explorer));
    }
}
