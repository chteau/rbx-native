//! The scratch place an effect is filmed in: a floor, the place's own
//! lighting and the effect, nothing of the rest, so a big place costs no
//! more than an empty one.

use rbx_dom::{Ref, WeakDom};
use rbx_vfx::{compile, Effect};

/// Its folder's name in the scratch copy.
const NAME: &str = "EffectOnStage";
/// Where the effect plays: a body's height off the floor, so what falls has
/// somewhere to fall.
pub(in crate::shell) const ORIGIN: [f32; 3] = [0.0, 5.0, 0.0];

fn service(dom: &WeakDom, class: &str) -> Option<Ref> {
    dom.root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
}

fn copy(from: &WeakDom, source: Ref, into: &mut WeakDom, parent: Option<Ref>) {
    let Some(instance) = from.get(source) else {
        return;
    };
    let made = into.new_instance(instance.class(), instance.name(), parent);
    if let Some(made) = into.get_mut(made) {
        *made.properties_mut() = instance.properties().clone();
    }
    for child in instance.children() {
        copy(from, *child, into, Some(made));
    }
}

/// The stage with `effect` on it and its script put in `dom`'s lighting.
pub(in crate::shell) fn bare(place: &WeakDom, effect: &Effect) -> WeakDom {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("StarterPlayer", "StarterPlayer", None);
    match service(place, "Lighting") {
        Some(lighting) => copy(place, lighting, &mut dom, None),
        None => {
            dom.new_instance("Lighting", "Lighting", None);
        }
    }
    put(&mut dom, effect);
    dom
}

/// `effect` where [`code`] looks for it.
pub(in crate::shell) fn put(dom: &mut WeakDom, effect: &Effect) {
    let storage = service(dom, "ReplicatedStorage")
        .unwrap_or_else(|| dom.new_instance("ReplicatedStorage", "ReplicatedStorage", None));
    let effect = Effect {
        name: NAME.to_owned(),
        ..effect.clone()
    };
    compile::write(&effect, dom, Some(storage));
}

/// Plays it at `at`, over a dark floor: light and glow drown on a pale one.
/// The player's character stands to the left, for scale.
pub(in crate::shell) fn code([x, y, z]: [f32; 3], aside: f32) -> String {
    format!(
        "local floor = workspace:FindFirstChild(\"Baseplate\")\n\
         if floor then\n\
         \tfloor.Color, floor.Material = Color3.fromRGB(58, 60, 68), Enum.Material.Concrete\n\
         end\n\
         local character = game.Players.LocalPlayer.Character\n\
         if character then\n\
         \tlocal root = character:FindFirstChild(\"HumanoidRootPart\")\n\
         \tif root then root.Anchored = true end\n\
         \tcharacter:PivotTo(CFrame.new({x} - {aside}, character:GetPivot().Y, {z}))\n\
         end\n\
         require(game.ReplicatedStorage.{NAME}.{module}).play(CFrame.new({x}, {y}, {z}))\n",
        module = rbx_vfx::MODULE,
    )
}

/// How far from the effect the character stands: beside it, not in it, and
/// out of the way of one that brings its own shots.
pub(in crate::shell) fn aside(effect: &Effect) -> f32 {
    match effect.has_camera() {
        true => 400.0,
        false => (effect.reach() * 0.8).clamp(4.0, 30.0),
    }
}

/// An eye that takes the whole effect in, turned `yaw` and `pitch` radians
/// round it, `zoom` times its usual distance.
pub(in crate::shell) fn eye(
    effect: &Effect,
    at: [f32; 3],
    yaw: f32,
    pitch: f32,
    zoom: f32,
) -> ([f32; 3], [f32; 3]) {
    let distance = effect.reach() * 1.2 * zoom + 2.0;
    let target = glam::Vec3::from(at);
    let way = glam::Vec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        yaw.cos() * pitch.cos(),
    );
    let mut eye = target + way * distance;
    // Never under the floor.
    eye.y = eye.y.max(0.5);
    (eye.to_array(), at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stage_takes_the_lighting_and_nothing_else_of_the_place() {
        let mut place = WeakDom::new();
        let workspace = place.new_instance("Workspace", "Workspace", None);
        place.new_instance("Part", "Tower", Some(workspace));
        let lighting = place.new_instance("Lighting", "Lighting", None);
        place.new_instance("Sky", "Night", Some(lighting));
        let effect = rbx_vfx::starters::get("impact").unwrap();
        let dom = bare(&place, &effect);
        let workspace = service(&dom, "Workspace").unwrap();
        assert!(dom.get(workspace).unwrap().children().is_empty());
        let lighting = dom.get(service(&dom, "Lighting").unwrap()).unwrap();
        assert_eq!(dom.get(lighting.children()[0]).unwrap().name(), "Night");
        let storage = dom
            .get(service(&dom, "ReplicatedStorage").unwrap())
            .unwrap();
        assert_eq!(dom.get(storage.children()[0]).unwrap().name(), NAME);
        assert!(code(ORIGIN, 4.0).contains(NAME));
    }

    #[test]
    fn the_eye_backs_off_with_the_effect_and_stays_over_the_floor() {
        let far = |name: &str, zoom: f32| {
            let effect = rbx_vfx::starters::get(name).unwrap();
            let (eye, at) = eye(&effect, ORIGIN, 0.0, 0.2, zoom);
            glam::Vec3::from(eye).distance(at.into())
        };
        assert!(far("explosion", 1.0) > far("muzzle-flash", 1.0));
        assert!(far("explosion", 0.6) < far("explosion", 1.0));
        let effect = rbx_vfx::starters::get("explosion").unwrap();
        assert!(eye(&effect, ORIGIN, 0.0, -1.4, 1.0).0[1] >= 0.5);
    }
}
