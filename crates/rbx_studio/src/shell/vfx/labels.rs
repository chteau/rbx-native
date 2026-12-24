//! Everyday words for a recipe's own: "rate" is "Per second", an "inout"
//! ease is "Smooth". The recipe keeps its spelling, which the tooltips and
//! `edit_effect` use.

use super::rows::plain_name;

/// What the panel calls a setting or a property.
pub(super) fn field(key: &str) -> String {
    let known = match key {
        "name" => t!("vfx-field-name"),
        "start" => t!("vfx-field-start"),
        "length" => t!("vfx-field-length"),
        "looped" => t!("vfx-field-looped"),
        "rate" => t!("vfx-field-rate"),
        "burst" => t!("vfx-field-burst"),
        "texture" => t!("vfx-field-texture"),
        "position" => t!("vfx-field-position"),
        "turn" => t!("vfx-field-turn"),
        "area" => t!("vfx-field-area"),
        "count" => t!("vfx-field-count"),
        "path" => t!("vfx-field-path"),
        "shape" => t!("vfx-field-shape"),
        "mesh" => t!("vfx-field-mesh"),
        "material" => t!("vfx-field-material"),
        "stagger" => t!("vfx-field-stagger"),
        "size" => t!("vfx-field-size"),
        "vary" => t!("vfx-field-vary"),
        "color" => t!("vfx-field-color"),
        "transparency" => t!("vfx-field-transparency"),
        "aim" => t!("vfx-field-aim"),
        "along" => t!("vfx-field-along"),
        "taper" => t!("vfx-field-taper"),
        "tumble" => t!("vfx-field-tumble"),
        "palette" => t!("vfx-field-palette"),
        "mirror" => t!("vfx-field-mirror"),
        "from" => t!("vfx-field-from"),
        "to" => t!("vfx-field-to"),
        "width" => t!("vfx-field-width"),
        "jag" => t!("vfx-field-jag"),
        "segments" => t!("vfx-field-segments"),
        "spread" => t!("vfx-field-spread"),
        "flicker" => t!("vfx-field-flicker"),
        "class" => t!("vfx-field-class"),
        "brightness" => t!("vfx-field-brightness"),
        "range" => t!("vfx-field-range"),
        "sound" => t!("vfx-field-sound"),
        "volume" => t!("vfx-field-volume"),
        "speed" => t!("vfx-field-speed"),
        "look_at" => t!("vfx-field-look-at"),
        "fov" => t!("vfx-field-fov"),
        "roll" => t!("vfx-field-roll"),
        "shake" => t!("vfx-field-shake"),
        "scale" => t!("vfx-field-scale"),
        "cycles" => t!("vfx-field-cycles"),
        "smear" => t!("vfx-field-smear"),
        "skin" => t!("vfx-field-skin"),
        "shirt" => t!("vfx-field-shirt"),
        "trousers" => t!("vfx-field-trousers"),
        "outline" => t!("vfx-field-outline"),
        "radius" => t!("vfx-field-radius"),
        "turns" => t!("vfx-field-turns"),
        "arms" => t!("vfx-field-arms"),
        "loose" => t!("vfx-field-loose"),
        "arc" => t!("vfx-field-arc"),
        "height" => t!("vfx-field-height"),
        "tilt" => t!("vfx-field-tilt"),
        "ease" => t!("vfx-field-ease"),
        "torso" => t!("vfx-field-torso"),
        "head" => t!("vfx-field-head"),
        "left_arm" => t!("vfx-field-left-arm"),
        "right_arm" => t!("vfx-field-right-arm"),
        "left_leg" => t!("vfx-field-left-leg"),
        "right_leg" => t!("vfx-field-right-leg"),
        "bob" => t!("vfx-field-bob"),
        "Lifetime" => t!("vfx-prop-lifetime"),
        "Speed" => t!("vfx-prop-speed"),
        "SpreadAngle" => t!("vfx-prop-spread-angle"),
        "Size" => t!("vfx-prop-size"),
        "Color" => t!("vfx-prop-color"),
        "Transparency" => t!("vfx-prop-transparency"),
        "LightEmission" => t!("vfx-prop-light-emission"),
        "LightInfluence" => t!("vfx-prop-light-influence"),
        "Brightness" => t!("vfx-prop-brightness"),
        "Drag" => t!("vfx-prop-drag"),
        "Rotation" => t!("vfx-prop-rotation"),
        "RotSpeed" => t!("vfx-prop-rot-speed"),
        "Acceleration" => t!("vfx-prop-acceleration"),
        "Squash" => t!("vfx-prop-squash"),
        "Orientation" => t!("vfx-prop-orientation"),
        "ZOffset" => t!("vfx-prop-z-offset"),
        "EmissionDirection" => t!("vfx-prop-emission-direction"),
        "ClockTime" => t!("vfx-prop-clock-time"),
        "Ambient" => t!("vfx-prop-ambient"),
        "OutdoorAmbient" => t!("vfx-prop-outdoor-ambient"),
        "TintColor" => t!("vfx-prop-tint-color"),
        "Contrast" => t!("vfx-prop-contrast"),
        "Saturation" => t!("vfx-prop-saturation"),
        "Intensity" => t!("vfx-prop-intensity"),
        "Threshold" => t!("vfx-prop-threshold"),
        _ => return plain_name(key),
    };
    known.to_owned()
}

/// What a choice is called, itself if it is a word already.
pub(super) fn choice(name: &'static str) -> &'static str {
    match name {
        "linear" => t!("vfx-choice-linear"),
        "in" => t!("vfx-choice-in"),
        "out" => t!("vfx-choice-out"),
        "inout" => t!("vfx-choice-inout"),
        "step" => t!("vfx-choice-step"),
        "orbit" => t!("vfx-choice-orbit"),
        "spiral" => t!("vfx-choice-spiral"),
        "pull" => t!("vfx-choice-pull"),
        "burst" => t!("vfx-choice-burst"),
        "sphere" => t!("vfx-choice-sphere"),
        "scatter" => t!("vfx-choice-scatter"),
        other => other,
    }
}

/// The gallery's three shelves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shelf {
    Cinematic,
    Combat,
    Magic,
}

impl Shelf {
    pub(super) const ALL: [Shelf; 3] = [Shelf::Cinematic, Shelf::Combat, Shelf::Magic];

    pub(super) fn title(self) -> &'static str {
        match self {
            Shelf::Cinematic => t!("vfx-shelf-cinematic"),
            Shelf::Combat => t!("vfx-shelf-combat"),
            Shelf::Magic => t!("vfx-shelf-magic"),
        }
    }
}

/// A starter as the gallery shows it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Card {
    pub(super) starter: &'static str,
    pub(super) title: &'static str,
    pub(super) about: &'static str,
    pub(super) shelf: Shelf,
    /// One of its moments, a JPEG.
    pub(super) picture: &'static [u8],
}

/// `None` for a starter nobody has written a card for.
pub(super) fn card(starter: &'static str) -> Option<Card> {
    let (title, about, shelf, picture): (_, _, _, &'static [u8]) = match starter {
        "supernova" => (
            t!("vfx-starter-supernova"),
            t!("vfx-about-supernova"),
            Shelf::Cinematic,
            include_bytes!("pictures/supernova.jpg"),
        ),
        "eclipse" => (
            t!("vfx-starter-eclipse"),
            t!("vfx-about-eclipse"),
            Shelf::Cinematic,
            include_bytes!("pictures/eclipse.jpg"),
        ),
        "smear-run" => (
            t!("vfx-starter-smear-run"),
            t!("vfx-about-smear-run"),
            Shelf::Cinematic,
            include_bytes!("pictures/smear-run.jpg"),
        ),
        "meteor" => (
            t!("vfx-starter-meteor"),
            t!("vfx-about-meteor"),
            Shelf::Combat,
            include_bytes!("pictures/meteor.jpg"),
        ),
        "explosion" => (
            t!("vfx-starter-explosion"),
            t!("vfx-about-explosion"),
            Shelf::Combat,
            include_bytes!("pictures/explosion.jpg"),
        ),
        "dragon-breath" => (
            t!("vfx-starter-dragon-breath"),
            t!("vfx-about-dragon-breath"),
            Shelf::Combat,
            include_bytes!("pictures/dragon-breath.jpg"),
        ),
        "lightning" => (
            t!("vfx-starter-lightning"),
            t!("vfx-about-lightning"),
            Shelf::Combat,
            include_bytes!("pictures/lightning.jpg"),
        ),
        "slash-combo" => (
            t!("vfx-starter-slash-combo"),
            t!("vfx-about-slash-combo"),
            Shelf::Combat,
            include_bytes!("pictures/slash-combo.jpg"),
        ),
        "impact" => (
            t!("vfx-starter-impact"),
            t!("vfx-about-impact"),
            Shelf::Combat,
            include_bytes!("pictures/impact.jpg"),
        ),
        "muzzle-flash" => (
            t!("vfx-starter-muzzle-flash"),
            t!("vfx-about-muzzle-flash"),
            Shelf::Combat,
            include_bytes!("pictures/muzzle-flash.jpg"),
        ),
        "black-hole" => (
            t!("vfx-starter-black-hole"),
            t!("vfx-about-black-hole"),
            Shelf::Magic,
            include_bytes!("pictures/black-hole.jpg"),
        ),
        "magic-circle" => (
            t!("vfx-starter-magic-circle"),
            t!("vfx-about-magic-circle"),
            Shelf::Magic,
            include_bytes!("pictures/magic-circle.jpg"),
        ),
        "healing-aura" => (
            t!("vfx-starter-healing-aura"),
            t!("vfx-about-healing-aura"),
            Shelf::Magic,
            include_bytes!("pictures/healing-aura.jpg"),
        ),
        "teleport" => (
            t!("vfx-starter-teleport"),
            t!("vfx-about-teleport"),
            Shelf::Magic,
            include_bytes!("pictures/teleport.jpg"),
        ),
        "charge-up" => (
            t!("vfx-starter-charge-up"),
            t!("vfx-about-charge-up"),
            Shelf::Magic,
            include_bytes!("pictures/charge-up.jpg"),
        ),
        "portal" => (
            t!("vfx-starter-portal"),
            t!("vfx-about-portal"),
            Shelf::Magic,
            include_bytes!("pictures/portal.jpg"),
        ),
        "fire" => (
            t!("vfx-starter-fire"),
            t!("vfx-about-fire"),
            Shelf::Magic,
            include_bytes!("pictures/fire.jpg"),
        ),
        _ => return None,
    };
    Some(Card {
        starter,
        title,
        about,
        shelf,
        picture,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_starter_has_a_card_with_a_picture() {
        for name in rbx_vfx::starters::names() {
            let card = card(name).unwrap_or_else(|| panic!("{name}"));
            let picture = image::load_from_memory(card.picture).unwrap();
            assert_eq!((picture.width(), picture.height()), (320, 180), "{name}");
        }
    }

    #[test]
    fn a_setting_without_a_word_still_reads() {
        assert_eq!(field("rate"), "Per second");
        assert_eq!(field("WindAffectsDrag"), "Wind affects drag");
        assert_eq!(choice("inout"), "Smooth");
        assert_eq!(choice("Ball"), "Ball");
    }
}
