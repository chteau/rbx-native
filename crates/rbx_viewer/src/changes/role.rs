//! What each instance is to the picture, see [`Role`], and the memory of
//! it that outlives the instance, see [`Roles`].

use crate::hash::FastMap;
use std::cell::RefCell;

use crate::scene::{descendants, descendants_of, EffectKind};
use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

/// What one instance is to the picture: which of the renderer's passes an
/// edit to it has to reach. Decided by class alone, so it can be decided
/// for an instance that has already left the DOM (see [`Roles`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// A `BasePart` that draws: its box or mesh, its shadow caster, its
    /// selection outline, and everything projected onto or hung off it.
    Part,
    /// A `Decal`/`Texture`, projected onto its parent part's own mesh.
    Face,
    /// A `PointLight`/`SpotLight`/`SurfaceLight`: one entry of the local
    /// light buffer, placed from its parent part.
    Light,
    /// `Lighting` itself, an `Atmosphere`, `Clouds` or a `PostEffect`: the
    /// per-frame lighting uniform and the post chain's settings.
    Lighting,
    /// The `Sky`: see [`Rebuild::Sky`].
    Sky,
    /// A `ParticleEmitter`, `Beam` or `Trail`: one of the three effect
    /// lists, re-planned whole (see `scene::effects`).
    Effect(EffectKind),
    /// An `Attachment`: the endpoint of any number of beams and trails, and
    /// where a light parented to it stands.
    Attachment,
    /// A `SpecialMesh`/`BlockMesh`/`CylinderMesh`: the shape or the file
    /// mesh its parent part draws as.
    MeshChild,
    /// A `SurfaceAppearance`: the map set its parent `MeshPart` is skinned
    /// with.
    Appearance,
    /// A `Shirt`, `Pants` or `ShirtGraphic`: what the parts of the character
    /// it hangs off wear, read off the garment's template and `Color3`.
    Clothing,
    /// A `ScreenGui`/`BillboardGui`/`SurfaceGui` or anything inside one:
    /// a change to it is a change to the one tree it sits in.
    Gui,
    /// The styling family (`StyleSheet`, `StyleRule`, `StyleDerive`,
    /// `StyleLink`): nothing of theirs is drawn, yet any GUI tree may be
    /// planned through them, so a change to one reaches them all. Told
    /// apart from [`Role::Gui`] so that it still can be once the instance
    /// is gone.
    Styling,
    /// A `MaterialVariant` or `MaterialService`: see [`Rebuild::Materials`].
    Material,
    /// `Workspace.Terrain`: its voxels, material colours and water look,
    /// see `scene::terrain`. Never a part (see `scene::EXCLUDED_CLASS`).
    Terrain,
    /// Nothing the renderer draws from: a `Script`, a `Model`, a `Folder`, a
    /// value object.
    /// A container is still walked when it moves, its subtree is what
    /// moved, but the container itself has no picture to update.
    Inert,
}

/// What [`Role::work_out`] said of each class, for one database.
type ClassRoles = (*const ReflectionDatabase, FastMap<String, Role>);

thread_local! {
    /// Next to always the one database, so a list rather than a map.
    static KNOWN: RefCell<Vec<ClassRoles>> = const { RefCell::new(Vec::new()) };
}

impl Role {
    /// Asked of every child of every part a running game moves, every
    /// frame, for the same two dozen classes: worked out once for each.
    pub(crate) fn of(database: &ReflectionDatabase, class: &str) -> Self {
        KNOWN.with_borrow_mut(|known| {
            let database_at = std::ptr::from_ref(database);
            let at = match known.iter().position(|(held, _)| *held == database_at) {
                Some(at) => at,
                None => {
                    known.push((database_at, FastMap::default()));
                    known.len() - 1
                }
            };
            let known = &mut known[at].1;
            if let Some(role) = known.get(class) {
                return *role;
            }
            let role = Role::work_out(database, class);
            known.insert(class.to_owned(), role);
            role
        })
    }

    fn work_out(database: &ReflectionDatabase, class: &str) -> Self {
        // One lookup of the class's chain, then every question asked of
        // it: this is asked of each instance a batch of changes names.
        let chain = database.superclasses(class);
        let is = |ancestor: &str| chain.iter().any(|name| &**name == ancestor);
        if class == crate::scene::EXCLUDED_CLASS {
            return Role::Terrain;
        }
        if is("BasePart") {
            return Role::Part;
        }
        // An `AdGui` alongside the `Decal` family: with no ad to serve, it
        // is one image on one face and is drawn as exactly that (see
        // `textures::part`), so an edit to one has to reach the same pass.
        if is("Decal") || is("AdGui") {
            return Role::Face;
        }
        if is("Light") {
            return Role::Light;
        }
        if is("Sky") {
            return Role::Sky;
        }
        if ["Lighting", "Atmosphere", "Clouds", "PostEffect"]
            .iter()
            .any(|ancestor| is(ancestor))
        {
            return Role::Lighting;
        }
        if let Some(kind) = EffectKind::of(database, class) {
            return Role::Effect(kind);
        }
        if is("Attachment") {
            return Role::Attachment;
        }
        if is("DataModelMesh") {
            return Role::MeshChild;
        }
        if is("SurfaceAppearance") {
            return Role::Appearance;
        }
        if is("Clothing") || is("ShirtGraphic") {
            return Role::Clothing;
        }
        // The styling family (`StyleBase` covers `StyleSheet`/`StyleRule`;
        // `StyleDerive`/`StyleLink` hang off `Instance` directly) never
        // draws, but every GUI tree is planned through it, see
        // `scene::gui::style`: so an edit to a rule has to reach the same
        // pass an edit to the styled `Frame` would, and every tree of it:
        // a sheet can sit in one tree and style another through a
        // `StyleLink` anywhere.
        //
        // `StarterGui` has no role here: a write to it is the one thing
        // that reaches the GUI (see `Headless::apply_changes`), and gone,
        // its screens are gone with it.
        if is("StyleBase") || is("StyleDerive") || is("StyleLink") {
            return Role::Styling;
        }
        if is("GuiBase") || is("UIBase") {
            return Role::Gui;
        }
        if is("MaterialVariant") || is("MaterialService") {
            return Role::Material;
        }
        Role::Inert
    }
}

/// Whether `referent`'s own subtree holds anything a GUI pass draws.
///
/// The question an instance with no role of its own has to answer as it
/// moves: a GUI tree is planned from its `ScreenGui`/`BillboardGui`/
/// `SurfaceGui` down, and a plain container is allowed to sit anywhere in
/// one (see `scene::gui::plan::Group`), so a `Folder` of frames dragged out
/// of an overlay leaves that overlay still drawing them unless it is
/// re-planned too. The walk stops at the first element found, which for a
/// container that holds no GUI at all is the price of the whole subtree,
/// paid only on a reparent, and only for a class the renderer draws nothing
/// from.
pub(crate) fn holds_gui(dom: &WeakDom, database: &ReflectionDatabase, referent: Ref) -> bool {
    descendants_of(dom, referent).any(|descendant| {
        dom.get(descendant).is_some_and(|instance| {
            matches!(
                Role::of(database, instance.class()),
                Role::Gui | Role::Styling
            )
        })
    })
}

/// One instance the scene was built from, as remembered for the moment it
/// leaves the DOM: a `Change::Removed` carries nothing but a referent, and
/// by the time it is applied the instance's class and parent are gone with
/// it, yet which pass to take it out of, and which part to redraw without
/// it, depend on exactly those two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Known {
    pub(crate) role: Role,
    pub(crate) parent: Option<Ref>,
}

/// Every instance's [`Known`] as of the DOM the scene was last built or
/// patched from, kept in step by `Headless::apply_changes`, rebuilt by a
/// full reload.
#[derive(Debug, Default)]
pub(crate) struct Roles {
    known: FastMap<Ref, Known>,
    /// How many of them are of the styling family, see
    /// [`Roles::any_styling`].
    styling: usize,
}

impl Roles {
    /// Classifies every instance of `dom`. One reflection walk per distinct
    /// class rather than per instance: a place has tens of classes and tens
    /// of thousands of instances, and `is_subclass_of` is a chain of hash
    /// lookups each time.
    pub(crate) fn of_dom(dom: &WeakDom, database: &ReflectionDatabase) -> Self {
        let mut by_class: FastMap<String, Role> = FastMap::default();
        let mut known = FastMap::default();
        let mut styling = 0;
        for referent in descendants(dom) {
            let Some(instance) = dom.get(referent) else {
                continue;
            };
            let role = *by_class
                .entry(instance.class().to_string())
                .or_insert_with(|| Role::of(database, instance.class()));
            styling += usize::from(role == Role::Styling);
            known.insert(
                referent,
                Known {
                    role,
                    parent: dom.parent(referent),
                },
            );
        }
        Roles { known, styling }
    }

    pub(crate) fn insert(&mut self, referent: Ref, known: Known) {
        self.styling += usize::from(known.role == Role::Styling);
        if let Some(was) = self.known.insert(referent, known) {
            self.styling -= usize::from(was.role == Role::Styling);
        }
    }

    pub(crate) fn remove(&mut self, referent: Ref) -> Option<Known> {
        let was = self.known.remove(&referent)?;
        self.styling -= usize::from(was.role == Role::Styling);
        Some(was)
    }

    /// Whether the DOM holds anything of the styling family (a
    /// `StyleSheet`, a `StyleRule`, a `StyleDerive`, a `StyleLink`): where
    /// it holds none, no GUI tree is styled from outside itself, and one
    /// planned alone has no link to look for on the way down to it.
    pub(crate) fn any_styling(&self) -> bool {
        self.styling > 0
    }

    pub(crate) fn get(&self, referent: Ref) -> Option<Known> {
        self.known.get(&referent).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_the_renderer_draws_from_has_its_role() {
        let database = ReflectionDatabase::embedded();
        for (class, role) in [
            ("Part", Role::Part),
            ("MeshPart", Role::Part),
            ("UnionOperation", Role::Part),
            ("TrussPart", Role::Part),
            ("Decal", Role::Face),
            ("Texture", Role::Face),
            ("AdGui", Role::Face),
            ("PointLight", Role::Light),
            ("SpotLight", Role::Light),
            ("SurfaceLight", Role::Light),
            ("Lighting", Role::Lighting),
            ("Atmosphere", Role::Lighting),
            ("Clouds", Role::Lighting),
            ("BloomEffect", Role::Lighting),
            ("Sky", Role::Sky),
            ("ParticleEmitter", Role::Effect(EffectKind::Particles)),
            ("Fire", Role::Effect(EffectKind::Particles)),
            ("Smoke", Role::Effect(EffectKind::Particles)),
            ("Sparkles", Role::Effect(EffectKind::Particles)),
            ("Beam", Role::Effect(EffectKind::Beams)),
            ("Trail", Role::Effect(EffectKind::Trails)),
            ("SelectionBox", Role::Effect(EffectKind::Adornments)),
            ("Handles", Role::Effect(EffectKind::Adornments)),
            ("BoxHandleAdornment", Role::Effect(EffectKind::Adornments)),
            ("Attachment", Role::Attachment),
            ("SpecialMesh", Role::MeshChild),
            ("BlockMesh", Role::MeshChild),
            ("SurfaceAppearance", Role::Appearance),
            ("Shirt", Role::Clothing),
            ("Pants", Role::Clothing),
            ("ShirtGraphic", Role::Clothing),
            ("ScreenGui", Role::Gui),
            ("StarterGui", Role::Inert),
            ("SurfaceGui", Role::Gui),
            ("BillboardGui", Role::Gui),
            ("Frame", Role::Gui),
            ("ImageLabel", Role::Gui),
            ("UIListLayout", Role::Gui),
            // Nothing in the styling family draws by itself, but the GUI
            // plan is read through it, so an edit to one has to rebuild
            // every GUI tree.
            ("StyleSheet", Role::Styling),
            ("StyleRule", Role::Styling),
            ("StyleDerive", Role::Styling),
            ("StyleLink", Role::Styling),
            ("MaterialVariant", Role::Material),
            ("MaterialService", Role::Material),
        ] {
            assert_eq!(Role::of(&database, class), role, "{class}");
        }
    }

    // A script's source, a model's name, a value object, the camera the
    // editor writes its own pose into: none of them reach the picture, and
    // none of them is a reason to touch the GPU.
    #[test]
    fn what_the_renderer_never_reads_is_inert() {
        let database = ReflectionDatabase::embedded();
        for class in [
            "Script",
            "LocalScript",
            "ModuleScript",
            "Model",
            "Folder",
            "Workspace",
            "Camera",
            "StringValue",
            "Humanoid",
            "Sound",
        ] {
            assert_eq!(Role::of(&database, class), Role::Inert, "{class}");
        }
        assert_eq!(Role::of(&database, "Terrain"), Role::Terrain);
    }

    // The GUI plan walks through plain containers, so one of them leaving a
    // `ScreenGui` takes a whole overlay's worth of elements with it, which
    // `Headless::left` can only know by looking inside.
    #[test]
    fn a_container_that_holds_gui_elements_says_so() {
        let database = ReflectionDatabase::embedded();
        let mut dom = WeakDom::new();
        let screen = dom.new_instance("ScreenGui", "ScreenGui", None);
        let hud = dom.new_instance("Folder", "Hud", Some(screen));
        let nested = dom.new_instance("Folder", "Nested", Some(hud));
        let frame = dom.new_instance("Frame", "Frame", Some(nested));
        let props = dom.new_instance("Folder", "Props", Some(screen));
        dom.new_instance("Part", "Part", Some(props));

        assert!(holds_gui(&dom, &database, hud));
        assert!(holds_gui(&dom, &database, nested));
        // The element itself, not only a container above it.
        assert!(holds_gui(&dom, &database, frame));
        // A folder of parts is no reason to re-plan a GUI.
        assert!(!holds_gui(&dom, &database, props));
    }

    #[test]
    fn roles_of_a_dom_remember_each_instances_class_and_parent() {
        let database = ReflectionDatabase::embedded();
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let part = dom.new_instance("Part", "Part", Some(workspace));
        let decal = dom.new_instance("Decal", "Decal", Some(part));

        let roles = Roles::of_dom(&dom, &database);

        assert_eq!(
            roles.get(decal),
            Some(Known {
                role: Role::Face,
                parent: Some(part),
            })
        );
        assert_eq!(
            roles.get(workspace),
            Some(Known {
                role: Role::Inert,
                parent: None,
            })
        );
        assert_eq!(roles.get(Ref::new(999)), None);
    }
}
