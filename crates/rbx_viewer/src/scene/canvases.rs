//! The `BillboardGui`/`SurfaceGui` canvases a scene lists, found by
//! themselves and by what they hang off without reading the list: every
//! part a game moves asks what hangs on it, every frame.

use std::ops::Deref;

use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::gui::{placed_again, plan_space, plan_space_one, SpaceGui, Unlisted};
use super::resync::MOST_PLACED;
use super::{order, Scene, Standings};
use crate::hash::{FastMap, FastSet};

/// The canvases in tree order, which is their paint order.
#[derive(Default)]
pub(super) struct Canvases {
    list: Vec<SpaceGui>,
    /// Where each stands in `list`, and those each instance has hanging off
    /// it. As of the last [`Canvases::index`].
    at: FastMap<Ref, usize>,
    hanging: FastMap<Ref, Vec<Ref>>,
    /// The containers last found to list no canvas whatever they hang off
    /// (see [`Unlisted::Blank`]), a tag a game keeps switched off being the
    /// usual one: moving its part owes it nothing. Any edit to one plans it
    /// again, which is what takes it out.
    blank: FastSet<Ref>,
}

impl Deref for Canvases {
    type Target = [SpaceGui];

    fn deref(&self) -> &[SpaceGui] {
        &self.list
    }
}

impl Canvases {
    pub(super) fn of(list: Vec<SpaceGui>) -> Self {
        let mut canvases = Canvases {
            list,
            ..Canvases::default()
        };
        canvases.index();
        canvases
    }

    /// To paint into, never to move, add or drop one.
    pub(super) fn iter_mut(&mut self) -> std::slice::IterMut<'_, SpaceGui> {
        self.list.iter_mut()
    }

    fn index(&mut self) {
        self.at.clear();
        self.hanging.clear();
        for (index, gui) in self.list.iter().enumerate() {
            self.at.insert(gui.referent, index);
            (self.hanging.entry(gui.adornee).or_default()).push(gui.referent);
        }
    }

    /// Where `canvas` stands, right even while a batch has moved others
    /// about since the last [`Canvases::index`].
    fn position(&self, canvas: Ref) -> Option<usize> {
        let at = *self.at.get(&canvas)?;
        match self.list.get(at) {
            Some(gui) if gui.referent == canvas => Some(at),
            _ => self.list.iter().position(|gui| gui.referent == canvas),
        }
    }
}

impl Scene {
    /// Re-reads every `BillboardGui`/`SurfaceGui` canvas from `dom`,
    /// measured against the parts as this scene now draws them, the way
    /// [`Scene::from_dom`] did. The whole list, for the same reason
    /// [`Scene::replan_effect`] re-reads a whole effect list: paint order is
    /// tree order, and a canvas re-placed on its own would lose its place in
    /// it.
    pub(crate) fn replan_gui_spaces(&mut self, dom: &WeakDom, database: &ReflectionDatabase) {
        let placements = Standings {
            parts: &self.parts,
            standing: &self.standing,
        };
        self.gui_spaces = Canvases::of(plan_space(dom, database, &placements, &mut self.materials));
        self.sweep_effects(&|at| dom.parent(at));
    }

    /// Re-plans the canvases `roots` alone, as [`Scene::replan_gui_roots`]
    /// does the trees: planned again in place, taken out, or put where tree
    /// order has one that is newly placeable or in `placed`. Answers whether
    /// anything listed changed, which a root that was not listed and still
    /// is not leaves alone, or `None` where the list has to be planned whole.
    pub(crate) fn replan_gui_space_roots(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        roots: &[Ref],
        placed: &FastSet<Ref>,
        links: bool,
    ) -> Option<bool> {
        let placements = Standings {
            parts: &self.parts,
            standing: &self.standing,
        };
        let canvases = &mut self.gui_spaces;
        let mut budget = MOST_PLACED;
        let mut changed = false;
        for &root in roots {
            let materials = &mut self.materials;
            let planned = plan_space_one(dom, database, &placements, materials, root, links);
            match &planned {
                Err(Unlisted::Blank) => canvases.blank.insert(root),
                _ => canvases.blank.remove(&root),
            };
            let at = canvases.position(root);
            changed |= at.is_some() || planned.is_ok();
            match (at, planned) {
                (Some(index), Ok(gui)) if !placed.contains(&root) => canvases.list[index] = gui,
                (at, planned) => {
                    if let Some(index) = at {
                        canvases.list.remove(index);
                    }
                    let Ok(gui) = planned else {
                        continue;
                    };
                    if budget == 0 || !order::insert(dom, &mut canvases.list, |g| g.referent, gui) {
                        return None;
                    }
                    budget -= 1;
                }
            }
        }
        if changed {
            canvases.index();
            self.sweep_effects(&|at| dom.parent(at));
        }
        Some(changed)
    }

    /// The listed canvases among `canvases` hung again off what they hang
    /// from, where only that moved (see `gui::placed_again`); the rest are
    /// handed back for a re-plan. The first answer is whether any was hung.
    pub(crate) fn rehang_gui_spaces(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        canvases: impl IntoIterator<Item = Ref>,
    ) -> (bool, Vec<Ref>) {
        let placements = Standings {
            parts: &self.parts,
            standing: &self.standing,
        };
        let mut hung = false;
        let mut again = Vec::new();
        for canvas in canvases {
            let at = self.gui_spaces.position(canvas);
            if at.is_none() && self.gui_spaces.blank.contains(&canvas) {
                continue;
            }
            let gui = at.map(|at| &mut self.gui_spaces.list[at]);
            let anchor =
                (gui.as_deref()).and_then(|gui| placed_again(dom, database, &placements, gui));
            match (gui, anchor) {
                (Some(gui), Some(anchor)) => {
                    gui.anchor = anchor;
                    hung = true;
                }
                _ => again.push(canvas),
            }
        }
        (hung, again)
    }

    /// The `BillboardGui`/`SurfaceGui` canvases this scene placed that hang
    /// off `referent`: through `Adornee`, which can name a part anywhere,
    /// not only the container's parent, or a model holding it (a canvas
    /// on a model hangs off the middle of its parts).
    pub(crate) fn adorning(&self, dom: &WeakDom, referent: Ref) -> Vec<Ref> {
        let mut found = Vec::new();
        if self.gui_spaces.is_empty() {
            return found;
        }
        let mut at = Some(referent);
        while let Some(here) = at {
            found.extend_from_slice(self.hanging_off(here));
            at = dom.parent(here);
        }
        found
    }

    /// The canvases that hang off `referent` itself, see [`Scene::adorning`].
    pub(crate) fn hanging_off(&self, referent: Ref) -> &[Ref] {
        (self.gui_spaces.hanging.get(&referent)).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use rbx_dom::{CFrameData, UDim, UDim2, Variant, Vector3Data};

    use super::*;

    struct Place {
        dom: WeakDom,
        scene: Scene,
        parts: [Ref; 2],
        tag: Ref,
    }

    fn database() -> ReflectionDatabase {
        ReflectionDatabase::embedded()
    }

    /// Two parts under one model, the first with a name tag in it.
    fn place(enabled: bool) -> Place {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let model = dom.new_instance("Model", "Model", Some(workspace));
        let parts = [0.0, 10.0].map(|x| {
            let part = dom.new_instance("Part", "Part", Some(model));
            let vector = |x, y, z| Vector3Data { x, y, z };
            let size = Variant::Vector3(vector(4.0, 1.0, 2.0));
            dom.set_property(part, "size", size).unwrap();
            let stands = Variant::CFrame(CFrameData {
                position: vector(x, 0.0, 0.0),
                rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            });
            dom.set_property(part, "CFrame", stands).unwrap();
            part
        });
        let tag = dom.new_instance("BillboardGui", "Tag", Some(parts[0]));
        let axis = UDim {
            scale: 4.0,
            offset: 0,
        };
        let size = Variant::UDim2(UDim2 { x: axis, y: axis });
        dom.set_property(tag, "Size", size).unwrap();
        dom.set_property(tag, "Enabled", Variant::Bool(enabled))
            .unwrap();
        let frame = dom.new_instance("Frame", "Frame", Some(tag));
        let axis = UDim {
            scale: 1.0,
            offset: 0,
        };
        let size = Variant::UDim2(UDim2 { x: axis, y: axis });
        dom.set_property(frame, "Size", size).unwrap();
        let scene = Scene::from_dom(&dom, &database()).unwrap();
        Place {
            dom,
            scene,
            parts,
            tag,
        }
    }

    impl Place {
        fn replan(&mut self) -> Option<bool> {
            let none = FastSet::default();
            (self.scene).replan_gui_space_roots(&self.dom, &database(), &[self.tag], &none, false)
        }

        fn rehang(&mut self) -> (bool, Vec<Ref>) {
            (self.scene).rehang_gui_spaces(&self.dom, &database(), [self.tag])
        }

        fn adorning(&self) -> [Vec<Ref>; 2] {
            self.parts.map(|part| self.scene.adorning(&self.dom, part))
        }
    }

    // A tag that is switched off owes its moving part nothing, until it is
    // switched on.
    #[test]
    fn a_tag_switched_off_is_left_alone_until_it_is_written_to() {
        let mut place = place(false);
        let tag = place.tag;
        assert_eq!(place.rehang(), (false, vec![tag]), "not looked at yet");
        assert_eq!(place.replan(), Some(false), "nothing listed changed");
        assert_eq!(place.rehang(), (false, vec![]));

        (place.dom)
            .set_property(tag, "Enabled", Variant::Bool(true))
            .unwrap();
        assert_eq!(place.replan(), Some(true));
        assert_eq!(place.rehang(), (true, vec![]));

        (place.dom)
            .set_property(tag, "Enabled", Variant::Bool(false))
            .unwrap();
        assert_eq!(place.replan(), Some(true), "taken out");
        assert!(place.scene.drawn_gui_spaces().is_empty());
        assert_eq!(place.rehang(), (false, vec![]));
    }

    #[test]
    fn what_hangs_off_a_part_follows_the_canvass_adornee() {
        let mut place = place(true);
        let tag = place.tag;
        assert_eq!(place.adorning(), [vec![tag], vec![]]);

        let other = Variant::Ref(place.parts[1]);
        place.dom.set_property(tag, "Adornee", other).unwrap();
        assert_eq!(
            place.rehang(),
            (true, vec![]),
            "hung as it was read, until its own write is seen to"
        );
        assert_eq!(place.replan(), Some(true));
        assert_eq!(place.adorning(), [vec![], vec![tag]]);

        // On the model both are in, it hangs off either.
        let model = Variant::Ref(place.dom.parent(place.parts[0]).unwrap());
        place.dom.set_property(tag, "Adornee", model).unwrap();
        assert_eq!(place.replan(), Some(true));
        assert_eq!(place.adorning(), [vec![tag], vec![tag]]);

        // Its adornee gone, it falls back on its parent, which only a new
        // plan can tell.
        let other = Variant::Ref(place.parts[1]);
        place.dom.set_property(tag, "Adornee", other).unwrap();
        assert_eq!(place.replan(), Some(true));
        place.dom.remove(place.parts[1]);
        assert_eq!(place.rehang(), (false, vec![tag]));
        assert_eq!(place.replan(), Some(true));
        assert_eq!(place.adorning(), [vec![tag], vec![]]);

        place.dom.remove(tag);
        assert_eq!(place.replan(), Some(true));
        assert_eq!(place.adorning(), [vec![], vec![]]);
    }
}
