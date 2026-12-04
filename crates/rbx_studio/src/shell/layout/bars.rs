//! Where the ribbon sits and which custom toolbars there are, as part of a
//! [`Layout`](super::Layout): a named layout keeps its ribbon on the left
//! and its own toolbars the way it keeps its docks.
//!
//! A toolbar holds commands by their palette label (`Edit: Undo`), the one
//! name the command palette, its recents and the shortcuts window already
//! share, so a toolbar can hold anything the palette can run and nothing
//! it cannot.

/// Where a bar (the ribbon, or a custom toolbar) is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum BarPlace {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
    /// Over the window, where it was let go.
    Floating,
}

impl BarPlace {
    pub(crate) const ALL: [BarPlace; 5] = [
        BarPlace::Top,
        BarPlace::Bottom,
        BarPlace::Left,
        BarPlace::Right,
        BarPlace::Floating,
    ];

    /// A side bar lays its buttons out top to bottom.
    pub(crate) fn is_vertical(self) -> bool {
        matches!(self, BarPlace::Left | BarPlace::Right)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            BarPlace::Top => t!("layout-side-top"),
            BarPlace::Bottom => t!("layout-side-bottom"),
            BarPlace::Left => t!("layout-side-left"),
            BarPlace::Right => t!("layout-side-right"),
            BarPlace::Floating => t!("layout-side-floating"),
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            BarPlace::Top => "top",
            BarPlace::Bottom => "bottom",
            BarPlace::Left => "left",
            BarPlace::Right => "right",
            BarPlace::Floating => "floating",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<BarPlace> {
        BarPlace::ALL.into_iter().find(|place| place.key() == key)
    }
}

/// A user's own toolbar.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Toolbar {
    pub(crate) name: String,
    pub(crate) place: BarPlace,
    /// Palette labels, in button order, each at most once.
    pub(crate) commands: Vec<String>,
    /// Its top-left corner in the window while [`BarPlace::Floating`].
    pub(crate) at: (f32, f32),
}

/// The ribbon's place and the custom toolbars.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Bars {
    pub(crate) ribbon: BarPlace,
    /// The floating ribbon's top-left corner.
    pub(crate) ribbon_at: (f32, f32),
    pub(crate) toolbars: Vec<Toolbar>,
}

/// Where a bar floats when it was never let go anywhere: under the
/// window's top rows, clear of the title bar.
pub(crate) const FLOAT_START: (f32, f32) = (96., 160.);

impl Default for Bars {
    fn default() -> Self {
        Bars {
            ribbon: BarPlace::Top,
            ribbon_at: FLOAT_START,
            toolbars: Vec::new(),
        }
    }
}

impl Bars {
    /// `saved` made consistent: a toolbar without a name or with a name an
    /// earlier one has is dropped (names are how the View menu and the
    /// editor tell them apart), a command named twice keeps its first
    /// place, and a position that is not a finite number goes back to
    /// [`FLOAT_START`]. Total, like `Layout::restore`.
    pub(crate) fn restored(saved: &Bars) -> Bars {
        let mut toolbars: Vec<Toolbar> = Vec::new();
        for toolbar in &saved.toolbars {
            let name = toolbar.name.trim();
            if name.is_empty() || toolbars.iter().any(|kept| kept.name == name) {
                continue;
            }
            let mut commands: Vec<String> = Vec::new();
            for command in &toolbar.commands {
                if !command.is_empty() && !commands.contains(command) {
                    commands.push(command.clone());
                }
            }
            toolbars.push(Toolbar {
                name: name.to_owned(),
                place: toolbar.place,
                commands,
                at: finite(toolbar.at),
            });
        }
        Bars {
            ribbon: saved.ribbon,
            ribbon_at: finite(saved.ribbon_at),
            toolbars,
        }
    }

    pub(crate) fn toolbar(&self, name: &str) -> Option<&Toolbar> {
        self.toolbars.iter().find(|toolbar| toolbar.name == name)
    }

    fn toolbar_mut(&mut self, name: &str) -> Option<&mut Toolbar> {
        self.toolbars
            .iter_mut()
            .find(|toolbar| toolbar.name == name)
    }

    /// The first "Toolbar N" no toolbar is called yet.
    pub(crate) fn unused_name(&self) -> String {
        (1..)
            .map(|n| t!("layout-toolbar-name", n = n))
            .find(|name| self.toolbar(name).is_none())
            .unwrap_or_default()
    }

    /// Adds an empty toolbar under the ribbon and returns its name.
    pub(crate) fn create(&mut self) -> String {
        let name = self.unused_name();
        self.toolbars.push(Toolbar {
            name: name.clone(),
            place: BarPlace::Top,
            commands: Vec::new(),
            at: FLOAT_START,
        });
        name
    }

    /// Renames a toolbar. A blank name, or one another toolbar has, leaves
    /// it as it was; returns whether it was renamed.
    pub(crate) fn rename(&mut self, from: &str, to: &str) -> bool {
        let to = to.trim();
        if to.is_empty() || to == from || self.toolbar(to).is_some() {
            return false;
        }
        match self.toolbar_mut(from) {
            Some(toolbar) => {
                toolbar.name = to.to_owned();
                true
            }
            None => false,
        }
    }

    pub(crate) fn delete(&mut self, name: &str) {
        self.toolbars.retain(|toolbar| toolbar.name != name);
    }

    pub(crate) fn place(&mut self, name: &str, place: BarPlace) {
        if let Some(toolbar) = self.toolbar_mut(name) {
            toolbar.place = place;
        }
    }

    /// Floats a toolbar with its corner at `at`.
    pub(crate) fn float_at(&mut self, name: &str, at: (f32, f32)) {
        if let Some(toolbar) = self.toolbar_mut(name) {
            toolbar.place = BarPlace::Floating;
            toolbar.at = finite(at);
        }
    }

    /// Appends `command` to a toolbar unless it already has it; returns
    /// whether it was added.
    pub(crate) fn add(&mut self, name: &str, command: &str) -> bool {
        match self.toolbar_mut(name) {
            Some(toolbar) if !toolbar.commands.iter().any(|held| held == command) => {
                toolbar.commands.push(command.to_owned());
                true
            }
            _ => false,
        }
    }

    pub(crate) fn remove(&mut self, name: &str, index: usize) {
        if let Some(toolbar) = self.toolbar_mut(name) {
            if index < toolbar.commands.len() {
                toolbar.commands.remove(index);
            }
        }
    }

    /// Moves button `index` one place earlier (`earlier`) or later; a move
    /// past either end does nothing.
    pub(crate) fn shift(&mut self, name: &str, index: usize, earlier: bool) {
        let Some(toolbar) = self.toolbar_mut(name) else {
            return;
        };
        let to = match earlier {
            true => index.checked_sub(1),
            false => Some(index + 1),
        };
        if let Some(to) = to.filter(|to| *to < toolbar.commands.len()) {
            if index < toolbar.commands.len() {
                toolbar.commands.swap(index, to);
            }
        }
    }

    /// The toolbars docked at `place`, in creation order.
    pub(crate) fn at(&self, place: BarPlace) -> impl Iterator<Item = &Toolbar> {
        self.toolbars
            .iter()
            .filter(move |toolbar| toolbar.place == place)
    }
}

fn finite((x, y): (f32, f32)) -> (f32, f32) {
    match x.is_finite() && y.is_finite() {
        true => (x, y),
        false => FLOAT_START,
    }
}

/// Where a floating bar `size` big may sit in a `window`-sized window:
/// `at`, pulled back so at least its grip stays inside. A window made
/// smaller after the bar was let go would otherwise leave it out of reach.
pub(crate) fn clamp_float(at: (f32, f32), size: (f32, f32), window: (f32, f32)) -> (f32, f32) {
    let max_x = (window.0 - size.0).max(0.);
    let max_y = (window.1 - size.1).max(0.);
    (at.0.clamp(0., max_x), at.1.clamp(0., max_y))
}

#[cfg(test)]
mod tests {
    use super::super::{Layout, SavedLayout};
    use super::{clamp_float, BarPlace, Bars, Toolbar, FLOAT_START};

    fn toolbar(name: &str, commands: &[&str]) -> Toolbar {
        Toolbar {
            name: name.to_owned(),
            place: BarPlace::Left,
            commands: commands.iter().map(|c| (*c).to_owned()).collect(),
            at: (10., 20.),
        }
    }

    #[test]
    fn a_layout_keeps_its_ribbon_and_toolbars_through_a_save() {
        let mut layout = Layout::default();
        let bars = layout.bars_mut();
        bars.ribbon = BarPlace::Right;
        bars.toolbars
            .push(toolbar("Build", &["Edit: Undo", "Tool: Move"]));
        let restored = Layout::restore(&layout.saved());
        assert_eq!(restored, layout);
        assert_eq!(restored.bars().ribbon, BarPlace::Right);
    }

    #[test]
    fn a_layout_saved_before_bars_existed_has_the_ribbon_on_top() {
        let restored = Layout::restore(&SavedLayout::default());
        assert_eq!(restored.bars(), &Bars::default());
        assert_eq!(restored.bars().ribbon, BarPlace::Top);
    }

    #[test]
    fn a_hand_edited_file_is_made_consistent() {
        let saved = Bars {
            ribbon: BarPlace::Floating,
            ribbon_at: (f32::NAN, 3.),
            toolbars: vec![
                toolbar("  ", &["Edit: Undo"]),
                toolbar("Build", &["Edit: Undo", "", "Edit: Undo", "Tool: Move"]),
                toolbar("Build", &["Edit: Redo"]),
                Toolbar {
                    at: (f32::INFINITY, 0.),
                    ..toolbar(" Play ", &[])
                },
            ],
        };
        let bars = Bars::restored(&saved);
        assert_eq!(bars.ribbon_at, FLOAT_START);
        let names: Vec<&str> = bars.toolbars.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Build", "Play"]);
        assert_eq!(bars.toolbars[0].commands, ["Edit: Undo", "Tool: Move"]);
        assert_eq!(bars.toolbars[1].at, FLOAT_START);
    }

    #[test]
    fn toolbars_are_made_renamed_filled_and_reordered() {
        let mut bars = Bars::default();
        assert_eq!(bars.create(), "Toolbar 1");
        assert_eq!(bars.create(), "Toolbar 2");
        assert!(bars.rename("Toolbar 1", "Build"));
        assert!(!bars.rename("Build", "Toolbar 2"), "a name another has");
        assert!(!bars.rename("Build", "   "), "a blank name");
        assert_eq!(bars.create(), "Toolbar 1", "the freed name is reused");

        assert!(bars.add("Build", "Edit: Undo"));
        assert!(bars.add("Build", "Edit: Redo"));
        assert!(!bars.add("Build", "Edit: Undo"), "each command once");
        assert!(bars.add("Build", "Tool: Move"));
        bars.shift("Build", 2, true);
        bars.shift("Build", 0, true);
        bars.shift("Build", 2, false);
        assert_eq!(
            bars.toolbar("Build").map(|t| t.commands.clone()),
            Some(vec![
                "Edit: Undo".into(),
                "Tool: Move".into(),
                "Edit: Redo".into()
            ])
        );
        bars.remove("Build", 1);
        bars.remove("Build", 9);
        assert_eq!(bars.toolbar("Build").map(|t| t.commands.len()), Some(2));

        bars.place("Build", BarPlace::Bottom);
        assert_eq!(bars.at(BarPlace::Bottom).count(), 1);
        bars.float_at("Build", (40., 50.));
        assert_eq!(
            bars.toolbar("Build").map(|t| (t.place, t.at)),
            Some((BarPlace::Floating, (40., 50.)))
        );
        bars.delete("Build");
        assert!(bars.toolbar("Build").is_none());
    }

    #[test]
    fn a_floating_bar_stays_within_reach_of_a_smaller_window() {
        assert_eq!(
            clamp_float((300., 200.), (120., 48.), (1600., 900.)),
            (300., 200.)
        );
        assert_eq!(
            clamp_float((1590., 880.), (120., 48.), (800., 600.)),
            (680., 552.)
        );
        assert_eq!(
            clamp_float((-30., -5.), (120., 48.), (800., 600.)),
            (0., 0.)
        );
        // A window smaller than the grip pins it to the corner.
        assert_eq!(clamp_float((50., 50.), (120., 48.), (100., 40.)), (0., 0.));
    }

    #[test]
    fn every_place_round_trips_through_its_key() {
        for place in BarPlace::ALL {
            assert_eq!(BarPlace::from_key(place.key()), Some(place));
        }
        assert_eq!(BarPlace::from_key("diagonal"), None);
    }
}
