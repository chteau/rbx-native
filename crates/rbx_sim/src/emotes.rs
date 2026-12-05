//! The emotes menu's side of a client: what its eight slots hold and why
//! playing one failed. The slots come from the local character's
//! `HumanoidDescription`, its `SetEmotes` and `SetEquippedEmotes` (kept as
//! JSON in the two raw properties `rbx_lua`'s avatar service writes).
//!
//! Read off the real client (Sober and the macOS client, 2026-12-05): only
//! slots 1 to 8 show, in the order equipped; an equipped name the emotes
//! don't hold is an empty slot; an emote whose asset can't load still shows,
//! with no picture, and playing it fails; an R6 character opens the menu
//! but can't play from it.

use rbx_dom::{Ref, Variant, WeakDom};

/// The description's raw properties: the emotes (name to asset ids), then
/// the equipped ones (`{ Slot, Name }`).
pub const RAW: [&str; 2] = ["EmotesDataInternal", "EquippedEmotesDataInternal"];

/// How many slots the wheel has.
pub const SLOTS: u8 = 8;

/// The emotes menu, while `CoreGuiType.EmotesMenu` and the top bar are on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EmotesMenu {
    /// `GuiService:GetEmotesMenuOpen()`.
    pub open: bool,
    /// The filled slots, by slot number.
    pub slots: Vec<EmoteSlot>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EmoteSlot {
    /// 1 to [`SLOTS`], clockwise from the top.
    pub slot: u8,
    pub name: String,
    /// The emote's catalog asset (its picture, and what plays).
    pub asset_id: u64,
}

/// Why a pick from the menu didn't play, for the notice the client shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmoteFailure {
    /// The character isn't R15.
    NotR15,
    /// The emote's animation couldn't be loaded.
    Unavailable,
}

fn raw(dom: &WeakDom, description: Ref, key: &str) -> serde_json::Value {
    match dom.get(description).and_then(|i| i.properties().get(key)) {
        Some(Variant::String(text)) => serde_json::from_str(text).unwrap_or_default(),
        _ => serde_json::Value::Null,
    }
}

/// The slots `description` fills.
pub(crate) fn slots(dom: &WeakDom, description: Ref) -> Vec<EmoteSlot> {
    let emotes = raw(dom, description, RAW[0]);
    let equipped = raw(dom, description, RAW[1]);
    let mut slots: Vec<EmoteSlot> = equipped
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let slot = u8::try_from(entry.get("Slot")?.as_u64()?).ok()?;
            let name = entry.get("Name")?.as_str()?;
            let asset_id = emotes.get(name)?.as_array()?.first()?.as_f64()? as u64;
            (1..=SLOTS).contains(&slot).then(|| EmoteSlot {
                slot,
                name: name.to_owned(),
                asset_id,
            })
        })
        .collect();
    slots.sort_by_key(|s| s.slot);
    slots.dedup_by_key(|s| s.slot);
    slots
}

/// The JSON [`RAW`] holds for `equipped` emotes, as (slot, name, asset id).
pub fn raw_values(equipped: &[(u32, &str, u64)]) -> [String; 2] {
    let mut emotes = serde_json::Map::new();
    let mut order: Vec<_> = equipped.to_vec();
    order.sort_by_key(|e| e.0);
    for (_, name, id) in &order {
        emotes.insert((*name).to_owned(), serde_json::json!([id]));
    }
    let slots: Vec<_> = order
        .iter()
        .map(|(slot, name, _)| serde_json::json!({ "Slot": slot, "Name": name }))
        .collect();
    [
        serde_json::Value::Object(emotes).to_string(),
        serde_json::Value::Array(slots).to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn described(emotes: &str, equipped: &str) -> (WeakDom, Ref) {
        let mut dom = WeakDom::new();
        let d = dom.new_instance("HumanoidDescription", "HumanoidDescription", None);
        for (key, text) in RAW.iter().zip([emotes, equipped]) {
            let _ = dom.set_property(d, key, Variant::String(text.into()));
        }
        (dom, d)
    }

    #[test]
    fn only_the_first_eight_slots_show() {
        let ten: Vec<String> = (1..=10).map(|i| format!("E{i}")).collect();
        let entries: Vec<(u32, &str, u64)> = ten
            .iter()
            .enumerate()
            .map(|(i, n)| (i as u32 + 1, n.as_str(), 3576686446))
            .collect();
        let [emotes, equipped] = raw_values(&entries);
        let (dom, d) = described(&emotes, &equipped);
        let slots = slots(&dom, d);
        assert_eq!(slots.len(), 8);
        assert_eq!(slots[7].name, "E8");
    }

    #[test]
    fn a_name_without_an_emote_is_an_empty_slot() {
        let (dom, d) = described(
            r#"{"Missing":[1],"Wave":[507770239]}"#,
            r#"[{"Slot":1,"Name":"Wave"},{"Slot":2,"Name":"Missing"},{"Slot":3,"Name":"NotOwned"}]"#,
        );
        let slots = slots(&dom, d);
        assert_eq!(
            slots
                .iter()
                .map(|s| (s.slot, s.asset_id))
                .collect::<Vec<_>>(),
            [(1, 507770239), (2, 1)]
        );
    }

    #[test]
    fn sparse_slots_keep_their_places() {
        let (dom, d) = described(
            r#"{"Hello":[3576686446],"Tilt":[3360692915]}"#,
            r#"[{"Slot":8,"Name":"Tilt"},{"Slot":3,"Name":"Hello"}]"#,
        );
        let slots = slots(&dom, d);
        assert_eq!(
            slots
                .iter()
                .map(|s| (s.slot, s.name.as_str()))
                .collect::<Vec<_>>(),
            [(3, "Hello"), (8, "Tilt")]
        );
    }

    #[test]
    fn no_description_data_is_no_slots() {
        let mut dom = WeakDom::new();
        let d = dom.new_instance("HumanoidDescription", "HumanoidDescription", None);
        assert!(slots(&dom, d).is_empty());
    }
}
