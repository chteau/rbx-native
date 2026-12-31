//! Which body the players of an exported game have: the one the place says,
//! or the one picked for the export, which writes it in the place.

use rbx_dom::{attributes, Ref, Variant, WeakDom};
pub use rbx_own::Body;

/// `StarterPlayer`'s attribute with a [`Body`]'s name. Without it, its
/// `GameSettingsAvatar` decides, as on Roblox.
pub const ATTRIBUTE: &str = "RbxNativeBody";

fn starter_player(dom: &WeakDom) -> Option<Ref> {
    let mut roots = dom.root_refs().iter().copied();
    roots.find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterPlayer"))
}

/// Any place but one set to R6 plays R15, player's choice being everyone's
/// R15 one here.
pub fn of(dom: &WeakDom) -> Body {
    const R6: u32 = 0;
    let Some(settings) = starter_player(dom).and_then(|r| dom.get(r)) else {
        return Body::default();
    };
    if let Some(Variant::String(name)) = settings.attributes().get(ATTRIBUTE) {
        if let Some(body) = Body::parse(name) {
            return body;
        }
    }
    match settings.properties().get("GameSettingsAvatar") {
        Some(Variant::Enum(R6)) => Body::R6,
        _ => Body::default(),
    }
}

/// `place` with its players in `body`.
pub(crate) fn put(place: &[u8], body: Body) -> Result<Vec<u8>, String> {
    let mut dom = rbx_sim::load::parse_place(place)?;
    let settings = starter_player(&dom)
        .unwrap_or_else(|| dom.new_instance("StarterPlayer", "StarterPlayer", None));
    let old = dom
        .get(settings)
        .and_then(|i| i.properties().get("AttributesSerialize"));
    let name = Variant::String(body.name().into());
    let new = attributes::set_attribute(old, ATTRIBUTE, Some(&name), None)
        .ok_or("StarterPlayer's attributes can't be read")?;
    dom.set_property(settings, "AttributesSerialize", new)
        .map_err(|err| err.to_string())?;
    rbx_binary::serialize(&dom).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_export_s_pick_beats_the_place_s() {
        let mut dom = WeakDom::new();
        let settings = dom.new_instance("StarterPlayer", "StarterPlayer", None);
        assert_eq!(of(&dom), Body::R15);
        dom.set_property(settings, "GameSettingsAvatar", Variant::Enum(0))
            .unwrap();
        assert_eq!(of(&dom), Body::R6);
        let place = rbx_binary::serialize(&dom).unwrap();
        for body in Body::ALL {
            let put = rbx_sim::load::parse_place(&put(&place, body).unwrap()).unwrap();
            assert_eq!(of(&put), body);
            assert_eq!(Body::parse(&body.name().to_lowercase()), Some(body));
        }
        assert_eq!(Body::parse("R7"), None);
    }
}
