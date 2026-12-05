//! The emotes menu as the editor drives it: its open flag against
//! `GuiService` and the `EmotesMenu` switch, its slots from the character's
//! description, and what a pick that can't play reports.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::emotes::{EmoteFailure, EmoteSlot};
use rbx_sim::replay::Action;
use rbx_sim::{conformance, Input, Peer, Session};

const ME: Peer = Peer::Client(0);

/// A place whose LocalScript in StarterCharacterScripts runs `client`.
fn place(client: &str) -> WeakDom {
    let mut dom: WeakDom = conformance::bare_place();
    let starter = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterPlayer"))
        .unwrap_or_else(|| dom.new_instance("StarterPlayer", "StarterPlayer", None));
    let existing = dom.get(starter).and_then(|s| {
        s.children().iter().copied().find(|c| {
            dom.get(*c)
                .is_some_and(|i| i.class() == "StarterCharacterScripts")
        })
    });
    let scripts = existing.unwrap_or_else(|| {
        dom.new_instance(
            "StarterCharacterScripts",
            "StarterCharacterScripts",
            Some(starter),
        )
    });
    let local = dom.new_instance("LocalScript", "Emotes", Some(scripts));
    let _ = dom.set_property(local, "Source", Variant::String(client.into()));
    dom.take_changes();
    dom
}

fn playing(client: &str) -> Session {
    joined(place(client), None)
}

fn joined(dom: WeakDom, template: Option<WeakDom>) -> Session {
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, template).expect("joins");
    session.run_for(1.0);
    session
}

/// Gives the character two emotes in slots 1 and 3, the second one an asset
/// that can't load; `rig` is the `HumanoidRigType` it claims.
fn equipped(rig: &str) -> String {
    format!(
        r#"
local humanoid = script.Parent:WaitForChild("Humanoid")
humanoid.RigType = Enum.HumanoidRigType.{rig}
local description = humanoid:FindFirstChildOfClass("HumanoidDescription")
    or Instance.new("HumanoidDescription", humanoid)
description:SetEmotes({{ Hello = {{ 3576686446 }}, Broken = {{ 1 }} }})
description:SetEquippedEmotes({{ "Hello", "Nope", "Broken" }})
"#
    )
}

fn failures(session: &mut Session) -> Vec<EmoteFailure> {
    session.sim_mut(ME).unwrap().core_gui().emote_failures
}

#[test]
fn the_slots_are_the_descriptions_equipped_emotes() {
    let mut session = playing(&equipped("R15"));
    let menu = session.sim_mut(ME).unwrap().core_gui().emotes.expect("on");
    assert!(!menu.open);
    assert_eq!(
        menu.slots,
        [
            EmoteSlot {
                slot: 1,
                name: "Hello".into(),
                asset_id: 3576686446
            },
            EmoteSlot {
                slot: 3,
                name: "Broken".into(),
                asset_id: 1
            },
        ]
    );
}

#[test]
fn opening_on_screen_is_what_gui_service_reads() {
    let mut session = playing("");
    session.act(ME, Action::EmotesMenu(true));
    session.run_for(0.1);
    assert!(
        session
            .sim_mut(ME)
            .unwrap()
            .core_gui()
            .emotes
            .expect("on")
            .open
    );
    session.act(ME, Action::EmotesMenu(false));
    session.run_for(0.1);
    assert!(!session.sim_mut(ME).unwrap().core_gui().emotes.unwrap().open);
}

#[test]
fn turning_the_menu_off_hides_it_but_keeps_it_open() {
    let mut session = playing(
        r#"
local GuiService = game:GetService("GuiService")
local StarterGui = game:GetService("StarterGui")
GuiService:SetEmotesMenuOpen(true)
task.wait(0.2)
StarterGui:SetCoreGuiEnabled(Enum.CoreGuiType.EmotesMenu, false)
GuiService:SetEmotesMenuOpen(true)
task.wait(0.2)
StarterGui:SetCoreGuiEnabled(Enum.CoreGuiType.EmotesMenu, true)
"#,
    );
    // Opened by the script while off, it shows once back on.
    session.run_for(0.5);
    let menu = session
        .sim_mut(ME)
        .unwrap()
        .core_gui()
        .emotes
        .expect("on again");
    assert!(menu.open);
}

#[test]
fn an_r6_character_gets_the_r15_notice() {
    let mut session = playing(&equipped("R6"));
    session.act(ME, Action::PlayEmote(1));
    session.run_for(0.1);
    assert_eq!(failures(&mut session), [EmoteFailure::NotR15]);
}

#[test]
fn an_emote_that_cant_load_gets_the_unavailable_notice() {
    let mut session = playing(&equipped("R15"));
    session.act(ME, Action::PlayEmote(3));
    let mut seen = Vec::new();
    for _ in 0..40 {
        session.run_for(0.05);
        seen.extend(failures(&mut session));
    }
    assert_eq!(seen, [EmoteFailure::Unavailable]);
}

#[test]
fn an_empty_slot_or_a_moving_character_plays_nothing() {
    let mut session = playing(&equipped("R15"));
    session.act(ME, Action::PlayEmote(2));
    session.act(
        ME,
        Action::Input(Input::Key {
            code: "W".into(),
            down: true,
        }),
    );
    session.run_for(0.3);
    session.act(ME, Action::PlayEmote(3));
    let mut seen = Vec::new();
    for _ in 0..20 {
        session.run_for(0.05);
        seen.extend(failures(&mut session));
    }
    assert!(seen.is_empty(), "{seen:?}");
}

/// An avatar wearing the emote Hello in slot 1.
fn dancer() -> WeakDom {
    let mut dom = WeakDom::new();
    let model = rbx_sim::character::noob(&mut dom, "Player1", None);
    let humanoid = dom
        .get(model)
        .unwrap()
        .children()
        .iter()
        .copied()
        .find(|c| dom.get(*c).is_some_and(|i| i.class() == "Humanoid"))
        .unwrap();
    let description =
        dom.new_instance("HumanoidDescription", "HumanoidDescription", Some(humanoid));
    let values = rbx_sim::emotes::raw_values(&[(1, "Hello", 3576686446)]);
    for (key, value) in rbx_sim::emotes::RAW.iter().zip(values) {
        let _ = dom.set_property(description, key, Variant::String(value));
    }
    dom
}

#[test]
fn the_players_own_emotes_fill_the_menu() {
    let mut session = joined(place(""), Some(dancer()));
    let menu = session.sim_mut(ME).unwrap().core_gui().emotes.expect("on");
    assert_eq!(menu.slots.len(), 1);
    assert_eq!(menu.slots[0].name, "Hello");
}

#[test]
fn user_emotes_off_keeps_the_players_own_out() {
    let mut dom = place("");
    let starter = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterPlayer"))
        .unwrap();
    let _ = dom.set_property(starter, "UserEmotesEnabled", Variant::Bool(false));
    dom.take_changes();
    let mut session = joined(dom, Some(dancer()));
    let menu = session.sim_mut(ME).unwrap().core_gui().emotes.expect("on");
    assert!(menu.slots.is_empty(), "{:?}", menu.slots);
}

#[test]
fn a_signed_out_player_opens_an_empty_menu() {
    // Signed out, the noob plays: no description emotes, like an account
    // with nothing equipped, which the real client shows as an empty wheel.
    let mut noob = WeakDom::new();
    rbx_sim::character::noob(&mut noob, "Player1", None);
    let mut session = joined(place(""), Some(noob));
    session.act(ME, Action::EmotesMenu(true));
    session.run_for(0.1);
    let menu = session.sim_mut(ME).unwrap().core_gui().emotes.expect("on");
    assert!(menu.open);
    assert!(menu.slots.is_empty(), "{:?}", menu.slots);
}
