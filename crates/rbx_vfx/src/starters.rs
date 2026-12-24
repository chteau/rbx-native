//! Effects to start from: each a whole recipe, meant to be changed.

use serde_json::Value;

use crate::Effect;

const ALL: [(&str, &str); 6] = [
    ("explosion", include_str!("starters/explosion.json")),
    ("muzzle-flash", include_str!("starters/muzzle-flash.json")),
    ("fire", include_str!("starters/fire.json")),
    ("impact", include_str!("starters/impact.json")),
    ("charge-up", include_str!("starters/charge-up.json")),
    ("portal", include_str!("starters/portal.json")),
];

pub fn names() -> impl Iterator<Item = &'static str> {
    ALL.iter().map(|(name, _)| *name)
}

pub fn get(name: &str) -> Option<Effect> {
    let (_, text) = ALL.iter().find(|(known, _)| *known == name)?;
    let recipe: Value = serde_json::from_str(text).ok()?;
    Effect::read(&recipe).ok().map(|read| read.effect)
}
