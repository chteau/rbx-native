use rbx_sim::gui::{HotbarSlot, PlayerRow};

use super::*;

const DESKTOP: Bounds = Bounds {
    size: [1280., 720.],
    insets: [0.; 4],
    touch: false,
};
const PHONE: Bounds = Bounds {
    size: [800., 360.],
    insets: [30., 0., 0., 20.],
    touch: true,
};

fn playing() -> CoreGui {
    CoreGui {
        health: Some((40., 100.)),
        hotbar: Some(vec![
            HotbarSlot {
                name: "Sword".into(),
                ..HotbarSlot::default()
            };
            2
        ]),
        players: Some(vec![PlayerRow {
            name: "Player".into(),
            stats: vec!["250".into()],
            ..PlayerRow::default()
        }]),
        stats: vec!["Coins".into()],
        can_reset: true,
        ..CoreGui::default()
    }
}

fn overlay(bounds: Bounds) -> (Overlay, WeakDom) {
    let mut overlay = Overlay::new("My Game".into(), bounds);
    let mut world = WeakDom::new();
    overlay.update(playing(), Instant::now());
    overlay.sync(&mut world);
    (overlay, world)
}

/// Every text there is, checking that the world holds what is laid out.
fn texts(overlay: &Overlay, world: &WeakDom) -> Vec<String> {
    let screen = world.get(Ref::new(SCREEN)).expect("the screen");
    assert_eq!(screen.children().len(), overlay.shown.len());
    let mut texts = Vec::new();
    for (at, element) in overlay.shown.iter().enumerate() {
        let own = Ref::new(SCREEN + 1 + at as u32 * REFS);
        let instance = world.get(own).expect("an element's instance");
        assert_eq!(instance.class(), element.class);
        for (name, value) in element.properties(at) {
            assert_eq!(instance.properties().get(name), Some(&value), "{name}");
        }
        let extras = element.extras().iter().flatten().count();
        assert_eq!(instance.children().len(), extras);
        if let Some(Variant::String(text)) = instance.properties().get("Text") {
            texts.push(text.clone());
        }
    }
    texts
}

fn key(code: &str, down: bool) -> Input {
    let code = code.to_owned();
    Input::Key { code, down }
}

fn middle(overlay: &Overlay, spot: Spot) -> [f32; 2] {
    let mut spots = overlay.spots.iter();
    let (area, _) = spots.find(|(_, s)| *s == spot).expect("a spot");
    [area[0] + area[2] / 2., area[1] + area[3] / 2.]
}

fn click(overlay: &mut Overlay, spot: Spot) -> Vec<Act> {
    let position = middle(overlay, spot);
    overlay.input(Input::Move {
        position,
        delta: [0.; 2],
    });
    let acts = overlay.input(Input::Button {
        button: 1,
        down: true,
    });
    let let_go = overlay.input(Input::Button {
        button: 1,
        down: false,
    });
    assert_eq!(let_go, [], "a click here isn't the game's");
    acts
}

#[test]
fn a_game_shows_its_player_stats_and_tools() {
    let (overlay, world) = overlay(DESKTOP);
    let texts = texts(&overlay, &world);
    for text in ["Coins", "Player", "250", "Sword"] {
        assert!(texts.iter().any(|t| t == text), "{text} in {texts:?}");
    }
}

#[test]
fn nothing_changes_while_nothing_new_is_to_be_seen() {
    let (mut overlay, mut world) = overlay(DESKTOP);
    overlay.update(playing(), Instant::now());
    assert_eq!(overlay.sync(&mut world), []);

    let mut hurt = playing();
    hurt.health = Some((60., 100.));
    overlay.update(hurt, Instant::now());
    let changes = overlay.sync(&mut world);
    assert!(!changes.is_empty());
    let only_writes = |change: &Change| matches!(change, Change::Property { .. });
    assert!(changes.iter().all(only_writes), "{changes:?}");
}

#[test]
fn escape_opens_the_menu_and_the_game_hears_no_more_keys() {
    let (mut overlay, mut world) = overlay(DESKTOP);
    overlay.input(key("W", true));
    let open = overlay.input(key("Escape", true));
    assert_eq!(open, [Act::Game(Action::MenuOpen(true))]);
    assert_eq!(overlay.input(key("Escape", false)), []);
    overlay.sync(&mut world);
    let up = texts(&overlay, &world);
    for text in ["My Game", "Resume", "Reset character", "Leave"] {
        assert!(up.iter().any(|t| t == text), "{text} in {up:?}");
    }
    assert!(!up.iter().any(|t| t == "Sword"));

    assert_eq!(overlay.input(key("S", true)), []);
    let ends = overlay.input(key("W", false));
    assert_eq!(ends, [Act::Game(Action::Input(key("W", false)))]);

    let shut = click(&mut overlay, Spot::Resume);
    assert_eq!(shut, [Act::Game(Action::MenuOpen(false))]);
    overlay.sync(&mut world);
    assert!(texts(&overlay, &world).iter().any(|t| t == "Sword"));
}

#[test]
fn the_menu_resets_and_leaves() {
    let (mut overlay, mut world) = overlay(DESKTOP);
    overlay.input(key("Escape", true));
    overlay.sync(&mut world);
    assert_eq!(click(&mut overlay, Spot::Leave), [Act::Leave]);
    let reset = click(&mut overlay, Spot::Reset);
    assert!(reset.contains(&Act::Game(Action::Reset)));
    assert!(!overlay.menu());

    let mut fixed = playing();
    fixed.can_reset = false;
    overlay.update(fixed, Instant::now());
    overlay.input(key("Escape", true));
    overlay.sync(&mut world);
    assert!(overlay.spots.iter().all(|(_, spot)| *spot != Spot::Reset));
}

#[test]
fn a_finger_picks_a_tool_and_the_rest_is_the_games() {
    let (mut overlay, _) = overlay(PHONE);
    let position = middle(&overlay, Spot::Slot(1));
    let touch = |id, position, phase| Input::Touch {
        id,
        position,
        phase,
    };
    let acts = overlay.input(touch(7, position, Phase::Began));
    let two = |down| Act::Game(Action::Input(key("Two", down)));
    assert_eq!(acts, [two(true), two(false)]);
    assert_eq!(overlay.input(touch(7, [0.; 2], Phase::Moved)), []);
    assert_eq!(overlay.input(touch(7, [0.; 2], Phase::Ended)), []);

    let look = touch(7, [500., 100.], Phase::Began);
    let heard = overlay.input(look.clone());
    assert_eq!(heard, [Act::Game(Action::Input(look))]);
}

#[test]
fn escape_is_the_games_while_it_takes_typing() {
    let (mut overlay, _) = overlay(DESKTOP);
    let mut typing = playing();
    typing.typing = true;
    overlay.update(typing, Instant::now());
    let heard = overlay.input(key("Escape", true));
    assert_eq!(heard, [Act::Game(Action::Input(key("Escape", true)))]);
    assert!(!overlay.menu());
}

#[test]
fn a_notification_goes_away_by_itself() {
    let (mut overlay, mut world) = overlay(DESKTOP);
    let now = Instant::now();
    let mut news = playing();
    news.notifications = vec![("Quest".into(), "Find the key".into())];
    overlay.update(news, now);
    overlay.sync(&mut world);
    assert!(texts(&overlay, &world).iter().any(|t| t == "Find the key"));
    overlay.update(playing(), now + TOAST);
    overlay.sync(&mut world);
    assert!(!texts(&overlay, &world).iter().any(|t| t == "Find the key"));
}

#[test]
fn everything_fits_a_phone() {
    let (mut overlay, mut world) = overlay(PHONE);
    let [width, height] = PHONE.size;
    for menu in [false, true] {
        assert_eq!(overlay.menu(), menu);
        for element in &overlay.shown {
            let [x, y, w, h] = element.area;
            let fits = x >= 0. && y >= 0. && x + w <= width && y + h <= height;
            assert!(fits, "{element:?}");
        }
        overlay.input(key("Escape", true));
        overlay.sync(&mut world);
    }
}
