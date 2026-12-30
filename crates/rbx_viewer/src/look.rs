//! Whose pictures a place's built-in materials and default sky are drawn
//! with: Roblox's own, or the ones [`rbx_look`] makes, which is all a
//! standalone game has.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;

use rbx_assets::AssetRef;
use rbx_look::{materials, sky};
use rbx_materials::{Grade, MapKind, Set};

use crate::assets::Image;
use crate::textures::SkyFace;

/// See [`set_look`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Look {
    /// Roblox's materials and sky, and plain surfaces where they can't be
    /// had.
    #[default]
    Roblox,
    /// Roblox's, and ours in the place of any that can't be had: a machine
    /// with no Roblox on it and no network, say.
    RobloxOrOwn,
    /// Ours alone. Roblox's are never asked for.
    Own,
}

static LOOK: AtomicU8 = AtomicU8::new(Look::Roblox as u8);

/// Picks the look of every place opened from now on in this process; one
/// that is open keeps the look it was opened with until it is loaded again.
pub fn set_look(look: Look) {
    LOOK.store(look as u8, Ordering::Relaxed);
}

pub fn look() -> Look {
    match LOOK.load(Ordering::Relaxed) {
        x if x == Look::Own as u8 => Look::Own,
        x if x == Look::RobloxOrOwn as u8 => Look::RobloxOrOwn,
        _ => Look::Roblox,
    }
}

/// Our material for the built-in one called `name`, when places are drawn
/// with ours.
pub(crate) fn material(name: &str) -> Option<&'static materials::Material> {
    (look() == Look::Own)
        .then(|| materials::material_named(name))
        .flatten()
}

/// What the colour of ground made of `name` is multiplied by: nothing but
/// where it is drawn with ours, for the whole place or because ours `stands_in`.
pub(crate) fn on_ground(name: &str, set: Set, stands_in: bool) -> [f32; 3] {
    let ours = match stands_in {
        true => materials::material_named(name),
        false => material(name),
    };
    match ours {
        Some(ours) => materials::on_ground(ours.name, set == Set::Legacy),
        None => [1.0; 3],
    }
}

pub(crate) fn map_of(material: &materials::Material, kind: MapKind) -> Option<AssetRef> {
    let map = materials::Map::ALL[kind.index()];
    material
        .has(map)
        .then(|| AssetRef::Native(material.path(map)))
}

/// `reference`, or ours when it names a picture of Roblox's that we have one
/// for and places are drawn with ours.
pub(crate) fn dressed(reference: AssetRef) -> AssetRef {
    match look() {
        Look::Own => stand_in(&reference).unwrap_or(reference),
        _ => reference,
    }
}

/// `reference` as [`dressed`] has it, or `None` when it can't be had and
/// ours may be shown in its place.
pub(crate) fn within_reach(reference: AssetRef) -> Option<AssetRef> {
    let reference = dressed(reference);
    let gone = look() != Look::Roblox && rbx_assets::out_of_reach(&reference);
    (!gone).then_some(reference)
}

/// Our picture for the built-in material's map or default sky's file that
/// `reference` names.
fn stand_in(reference: &AssetRef) -> Option<AssetRef> {
    match reference {
        AssetRef::Id(id) => {
            let (name, kind) = rbx_materials::builtin_map(*id)?;
            map_of(materials::material_named(name)?, kind)
        }
        AssetRef::Native(path) => {
            let path = path.replace('\\', "/").to_ascii_lowercase();
            let file = path.strip_prefix("textures/").unwrap_or(&path);
            let own = match file.strip_prefix("sky/")? {
                "sun.jpg" => sky::SUN.to_owned(),
                "moon.jpg" => sky::MOON.to_owned(),
                panel => {
                    let name = panel.strip_prefix("sky512_")?.split('.').next()?;
                    sky::Side::ALL
                        .into_iter()
                        .find(|side| side.name() == name)?
                        .path()
                }
            };
            Some(AssetRef::Native(own))
        }
        AssetRef::Thumb(_) | AssetRef::Empty => None,
    }
}

/// The default sky's panel on `face`.
pub(crate) fn sky_panel(face: SkyFace) -> AssetRef {
    dressed(AssetRef::Native(format!(
        "sky/sky512_{}.tex",
        face.default_suffix()
    )))
}

/// The picture `reference` is shown with, when that is one of ours, made on
/// the spot.
pub(crate) fn picture(reference: &AssetRef) -> Option<Image> {
    let AssetRef::Native(path) = dressed(reference.clone()) else {
        return None;
    };
    // As large as this GPU's material layers, which is also what tells a
    // machine too small for the whole sky.
    let made = rbx_look::picture(path.strip_prefix(rbx_look::PREFIX)?, side())?;
    Some(match std::sync::Arc::try_unwrap(made) {
        Ok(made) => Image {
            width: made.width,
            height: made.height,
            pixels: made.rgba,
        },
        Err(shared) => Image {
            width: shared.width,
            height: shared.height,
            pixels: shared.rgba.clone(),
        },
    })
}

/// Whether the texels of `reference` need not be kept once they are on the
/// GPU, as [`again`] has them back: a standalone game's materials, which
/// would take four megabytes a picture for as long as it runs.
pub(crate) fn can_repaint(reference: &AssetRef) -> bool {
    look() == Look::Own
        && match dressed(reference.clone()) {
            AssetRef::Native(path) => rbx_look::has(&path) && path.starts_with(rbx_look::PREFIX),
            _ => false,
        }
}

/// `image`, painted once more if its texels were let go of.
pub(crate) fn again<'a>(reference: &AssetRef, image: &'a Image) -> Cow<'a, Image> {
    match image.is_spent().then(|| picture(reference)).flatten() {
        Some(painted) => Cow::Owned(painted),
        None => Cow::Borrowed(image),
    }
}

fn side() -> u32 {
    crate::gpu::material_resolution()
}

/// One of ours, handed out for a file of Roblox's.
#[derive(Clone, Copy)]
struct StandIn {
    /// The material the file is a map of.
    material: Option<&'static materials::Material>,
    /// Whether the file may be had another time: it was missing for want of
    /// a network, say, not for good.
    passing: bool,
}

/// The files of Roblox's ours were handed out for.
static STOOD_IN: Mutex<Option<HashMap<AssetRef, StandIn>>> = Mutex::new(None);
static ANY_STOOD_IN: AtomicBool = AtomicBool::new(false);

/// Ours for `reference`, which could not be had, for now if `passing`, if the
/// look allows that.
pub(crate) fn instead_of(reference: &AssetRef, passing: bool) -> Option<Image> {
    if look() != Look::RobloxOrOwn {
        return None;
    }
    let image = picture(&stand_in(reference)?)?;
    let material = match reference {
        AssetRef::Id(id) => {
            rbx_materials::builtin_map(*id).and_then(|(name, _)| materials::material_named(name))
        }
        _ => None,
    };
    let mut stood_in = STOOD_IN.lock().unwrap_or_else(|e| e.into_inner());
    stood_in
        .get_or_insert_default()
        .insert(reference.clone(), StandIn { material, passing });
    ANY_STOOD_IN.store(true, Ordering::Release);
    Some(image)
}

/// `reference` itself was had: nothing stands in for it any more.
pub(crate) fn had(reference: &AssetRef) {
    if ANY_STOOD_IN.load(Ordering::Acquire) {
        let mut stood_in = STOOD_IN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(stood_in) = stood_in.as_mut() {
            stood_in.remove(reference);
        }
    }
}

fn stand_in_of(reference: &AssetRef) -> Option<StandIn> {
    if !ANY_STOOD_IN.load(Ordering::Acquire) {
        return None;
    }
    let stood_in = STOOD_IN.lock().unwrap_or_else(|e| e.into_inner());
    stood_in.as_ref()?.get(reference).copied()
}

/// Whether ours is what a look at `reference` shows for now.
pub(crate) fn stands_in(reference: &AssetRef) -> bool {
    stand_in_of(reference).is_some()
}

/// The material of ours that stands in for the map `reference`, `None` when
/// `reference` was had itself.
pub(crate) fn stood_in(reference: &AssetRef) -> Option<&'static materials::Material> {
    stand_in_of(reference)?.material
}

/// Whether ours stands in for `reference` and the file is worth asking for
/// again: whatever kept it away then may be over.
pub(crate) fn worth_another_try(reference: &AssetRef) -> bool {
    stand_in_of(reference).is_some_and(|ours| ours.passing) && rbx_assets::may_be_had(reference)
}

/// The file `reference` is drawn from: ours while that stands in for it.
pub(crate) fn drawn_from(reference: AssetRef) -> AssetRef {
    match stand_in_of(&reference) {
        Some(_) => stand_in(&reference).unwrap_or(reference),
        None => reference,
    }
}

/// The regrade `reference` is uploaded with: Roblox's maps have one, and ours
/// are painted as a place with the 2022 materials should look.
pub(crate) fn grade(reference: &AssetRef, set: Set) -> Option<Grade> {
    let ours = match reference {
        AssetRef::Native(_) => reference.clone(),
        AssetRef::Id(_) if stood_in(reference).is_some() => stand_in(reference)?,
        AssetRef::Id(id) => return rbx_materials::grade_for(*id, set),
        _ => return None,
    };
    let AssetRef::Native(path) = ours else {
        return None;
    };
    match set {
        Set::Current => None,
        Set::Legacy => {
            let (gain, contrast) = materials::before_2022(path.strip_prefix(rbx_look::PREFIX)?)?;
            Some(Grade { gain, contrast })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roblox_files_have_a_picture_of_ours() {
        let grass = rbx_materials::material("Grass", rbx_materials::Set::Current).unwrap();
        let color = AssetRef::Id(grass.map(MapKind::Color).unwrap());
        assert_eq!(
            stand_in(&color),
            Some(AssetRef::Native("rbxnative/materials/grass/color".into()))
        );
        for (path, ours) in [
            ("sky/sky512_up.tex", "rbxnative/sky/up"),
            ("textures\\sky\\sky512_bk.tex", "rbxnative/sky/bk"),
            ("sky/moon.jpg", "rbxnative/sky/moon"),
        ] {
            let found = stand_in(&AssetRef::Native(path.into()));
            assert_eq!(found, Some(AssetRef::Native(ours.into())), "{path}");
        }
        assert_eq!(
            stand_in(&AssetRef::Native("textures/face.png".into())),
            None
        );
        assert_eq!(stand_in(&AssetRef::Id(9001)), None);
    }

    #[test]
    fn every_material_roblox_draws_with_a_colour_map_has_one_of_ours() {
        let database = rbx_reflection::ReflectionDatabase::shared();
        let names = database.enum_items("Material").unwrap();
        let mut seen = 0;
        for (name, _) in names {
            let Some(theirs) = rbx_materials::material(name, rbx_materials::Set::Current) else {
                continue;
            };
            if theirs.map(MapKind::Color).is_some() {
                assert!(materials::material_named(name).is_some(), "{name}");
                seen += 1;
            }
        }
        assert!(seen > 35, "{seen}");
    }

    #[test]
    fn only_ours_are_drawn_here() {
        assert!(picture(&AssetRef::Native("sky/sun.jpg".into())).is_none());
        assert!(picture(&AssetRef::Native("sky/sun".into())).is_none());
        let sun = picture(&AssetRef::Native(sky::SUN.into())).unwrap();
        assert_eq!(sun.pixels.len(), (sun.width * sun.height * 4) as usize);
    }
}
