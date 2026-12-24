//! Effects to start from: each a whole recipe, meant to be changed.

use serde_json::Value;

use crate::Effect;

/// The big ones first, as the tab shows them.
const ALL: [(&str, &str); 17] = [
    ("supernova", include_str!("starters/supernova.json")),
    ("eclipse", include_str!("starters/eclipse.json")),
    ("black-hole", include_str!("starters/black-hole.json")),
    ("meteor", include_str!("starters/meteor.json")),
    ("explosion", include_str!("starters/explosion.json")),
    ("dragon-breath", include_str!("starters/dragon-breath.json")),
    ("lightning", include_str!("starters/lightning.json")),
    ("slash-combo", include_str!("starters/slash-combo.json")),
    ("impact", include_str!("starters/impact.json")),
    ("muzzle-flash", include_str!("starters/muzzle-flash.json")),
    ("magic-circle", include_str!("starters/magic-circle.json")),
    ("healing-aura", include_str!("starters/healing-aura.json")),
    ("teleport", include_str!("starters/teleport.json")),
    ("charge-up", include_str!("starters/charge-up.json")),
    ("portal", include_str!("starters/portal.json")),
    ("fire", include_str!("starters/fire.json")),
    ("smear-run", include_str!("starters/smear-run.json")),
];

pub fn names() -> impl Iterator<Item = &'static str> {
    ALL.iter().map(|(name, _)| *name)
}

pub fn get(name: &str) -> Option<Effect> {
    let recipe: Value = serde_json::from_str(text(name)?).ok()?;
    Effect::read(&recipe).ok().map(|read| read.effect)
}

/// The recipe as it is written in its file.
pub(crate) fn text(name: &str) -> Option<&'static str> {
    let (_, text) = ALL.iter().find(|(known, _)| *known == name)?;
    Some(text)
}
