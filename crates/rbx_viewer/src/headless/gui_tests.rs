//! A change to one GUI tree re-plans that tree, and a change to one effect
//! re-plans its list from the instances already found: neither walks the
//! place again, and both leave the lists what a whole build would make
//! them.

use rbx_dom::{Change, Ref, Variant, WeakDom};

use super::*;
use crate::scene::{
    gui_canvas_layout as resolve_canvas, gui_layout as resolve, WHOLE_GUI_PLANS as WHOLE_PLANS,
};
use crate::Applied;

const VIEWPORT: [f32; 2] = [800.0, 600.0];

fn headless(dom: &WeakDom) -> Headless {
    let mut headless = Headless::build(
        dom,
        undrawn_toggles(),
        ReflectionDatabase::embedded(),
        View::default(),
        3,
        Some(On::Given(noop_device())),
        false,
    )
    .expect("the no-op device builds anything");
    headless.reload(dom).expect("reloads");
    headless
}

fn part(dom: &mut WeakDom, parent: Ref, x: f32) -> Ref {
    let part = dom.new_instance("Part", "Part", Some(parent));
    let size = rbx_dom::Vector3Data {
        x: 2.0,
        y: 2.0,
        z: 2.0,
    };
    let cframe = rbx_dom::CFrameData {
        position: rbx_dom::Vector3Data { x, y: 0.0, z: 0.0 },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };
    dom.set_property(part, "size", Variant::Vector3(size))
        .unwrap();
    dom.set_property(part, "CFrame", Variant::CFrame(cframe))
        .unwrap();
    part
}

fn frame(dom: &mut WeakDom, parent: Ref) -> Ref {
    let frame = dom.new_instance("Frame", "Frame", Some(parent));
    let half = rbx_dom::UDim {
        scale: 0.5,
        offset: 10,
    };
    let size = rbx_dom::UDim2 { x: half, y: half };
    dom.set_property(frame, "Size", Variant::UDim2(size))
        .unwrap();
    frame
}

/// A canvas of `class` on `parent` with one frame on it.
fn canvas(dom: &mut WeakDom, class: &str, parent: Ref) -> Ref {
    let gui = dom.new_instance(class, class, Some(parent));
    if class == "BillboardGui" {
        let pixels = |offset| rbx_dom::UDim { scale: 0.0, offset };
        let size = rbx_dom::UDim2 {
            x: pixels(200),
            y: pixels(50),
        };
        dom.set_property(gui, "Size", Variant::UDim2(size)).unwrap();
    }
    frame(dom, gui);
    gui
}

struct Place {
    dom: WeakDom,
    workspace: Ref,
    starter: Ref,
    /// Three parts in a row; the first and the last carry a `BillboardGui`.
    parts: [Ref; 3],
    billboards: [Ref; 2],
    screens: [Ref; 2],
}

fn place() -> Place {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let starter = dom.new_instance("StarterGui", "StarterGui", None);
    let parts = [0.0, 10.0, 20.0].map(|x| part(&mut dom, workspace, x));
    let billboards = [parts[0], parts[2]].map(|on| canvas(&mut dom, "BillboardGui", on));
    let screens = [(); 2].map(|()| canvas(&mut dom, "ScreenGui", starter));
    dom.take_changes();
    Place {
        dom,
        workspace,
        starter,
        parts,
        billboards,
        screens,
    }
}

/// Everything the scene draws of the GUI, in a form two scenes compare in.
fn drawn(headless: &Headless) -> impl PartialEq + std::fmt::Debug {
    let scene = headless.loaded.scene();
    let screens = scene.gui_screens();
    let trees: Vec<_> = screens
        .iter()
        .map(|screen| {
            (
                screen.referent,
                screen.enabled,
                resolve(std::slice::from_ref(screen), VIEWPORT),
            )
        })
        .collect();
    let canvases: Vec<_> = (scene.drawn_gui_spaces().iter())
        .map(|gui| (gui.referent, gui.adornee, resolve_canvas(gui)))
        .collect();
    (trees, canvases)
}

impl Place {
    /// Patches what was done to the DOM since the last call into
    /// `headless`, and checks it against a scene built from scratch. How
    /// many times the patch walked the whole place for its GUI.
    fn patch(&mut self, headless: &mut Headless) -> usize {
        let changes: Vec<Change> = self.dom.take_changes();
        assert!(!changes.is_empty());
        let before = WHOLE_PLANS.get();
        let applied = headless
            .apply_changes(&self.dom, &changes)
            .expect("patches");
        assert!(matches!(applied, Applied::Patched));
        let whole = WHOLE_PLANS.get() - before;
        let rebuilt = self::headless(&self.dom);
        assert_eq!(
            format!("{:?}", drawn(headless)),
            format!("{:?}", drawn(&rebuilt))
        );
        whole
    }
}

#[test]
fn a_change_inside_one_tree_plans_that_tree_and_no_other() {
    let mut place = place();
    let mut headless = headless(&place.dom);
    let [first, last] = place.billboards;
    let [screen, other] = place.screens;
    assert_eq!(headless.loaded.scene().drawn_gui_spaces().len(), 2);

    // An element made in one canvas, as a game fills a name tag in.
    let label = place.dom.new_instance("TextLabel", "Name", Some(first));
    place
        .dom
        .set_property(label, "Text", Variant::String("Zed".into()))
        .unwrap();
    assert_eq!(place.patch(&mut headless), 0);

    // One taken out of a screen, one written to in another.
    let gone = place.dom.get(screen).unwrap().children()[0];
    place.dom.remove(gone);
    let written = place.dom.get(other).unwrap().children()[0];
    place
        .dom
        .set_property(written, "Visible", Variant::Bool(false))
        .unwrap();
    assert_eq!(place.patch(&mut headless), 0);

    // An element moved from one canvas to the other: both, and only they.
    place.dom.set_parent(label, Some(last));
    assert_eq!(place.patch(&mut headless), 0);
}

#[test]
fn a_tree_made_moved_or_destroyed_takes_its_place_without_a_walk() {
    let mut place = place();
    let mut headless = headless(&place.dom);
    let [first, last] = place.billboards;
    let middle = place.parts[1];

    // A canvas spawned on the part between the two that have one lands
    // between them, where the whole walk lists it.
    let spawned = canvas(&mut place.dom, "BillboardGui", middle);
    assert_eq!(place.patch(&mut headless), 0);
    let listed: Vec<Ref> = (headless.loaded.scene().drawn_gui_spaces().iter())
        .map(|gui| gui.referent)
        .collect();
    assert_eq!(listed, [first, spawned, last]);

    // A model spawned whole, its part and the canvas on it in one batch.
    let model = place
        .dom
        .new_instance("Model", "Npc", Some(place.workspace));
    let body = part(&mut place.dom, model, 40.0);
    canvas(&mut place.dom, "SurfaceGui", body);
    assert_eq!(place.patch(&mut headless), 0);
    assert_eq!(headless.loaded.scene().drawn_gui_spaces().len(), 4);

    // Destroyed with everything under it, and a canvas moved to another
    // part, ahead of where it was.
    place.dom.remove(model);
    place.dom.set_parent(last, Some(place.parts[0]));
    assert_eq!(place.patch(&mut headless), 0);
    assert_eq!(headless.loaded.scene().drawn_gui_spaces().len(), 3);

    // A screen made, one disabled, one destroyed.
    let made = canvas(&mut place.dom, "ScreenGui", place.starter);
    place
        .dom
        .set_property(place.screens[1], "Enabled", Variant::Bool(false))
        .unwrap();
    place.dom.remove(place.screens[0]);
    assert_eq!(place.patch(&mut headless), 0);
    let listed: Vec<Ref> = (headless.loaded.scene().gui_screens().iter())
        .map(|screen| screen.referent)
        .filter(|referent| [place.screens[1], made].contains(referent))
        .collect();
    assert_eq!(listed, [place.screens[1], made]);

    // A canvas taken off its part and brought back.
    place.dom.set_parent(first, None);
    assert_eq!(place.patch(&mut headless), 0);
    place.dom.set_parent(first, Some(middle));
    assert_eq!(place.patch(&mut headless), 0);
}

/// A game groups its billboards in a `ScreenGui`, and prompt cards and chat
/// bubbles are kept that way too: each is a canvas of its own there, not
/// part of the screen, whatever happens to it once the place is open.
#[test]
fn a_canvas_kept_in_a_screen_is_drawn_from_the_moment_it_comes() {
    let mut place = place();
    let mut headless = headless(&place.dom);
    let shown = |headless: &Headless| headless.loaded.scene().drawn_gui_spaces().len();

    let screen = place
        .dom
        .new_instance("ScreenGui", "Tags", Some(place.starter));
    let tag = canvas(&mut place.dom, "BillboardGui", screen);
    let on = Variant::Ref(place.parts[1]);
    place.dom.set_property(tag, "Adornee", on).unwrap();
    place.patch(&mut headless);
    assert_eq!(shown(&headless), 3);

    let label = place.dom.new_instance("TextLabel", "Name", Some(tag));
    place
        .dom
        .set_property(label, "Text", Variant::String("Zed".into()))
        .unwrap();
    place.patch(&mut headless);

    for (enabled, listed) in [(false, 2), (true, 3)] {
        place
            .dom
            .set_property(tag, "Enabled", Variant::Bool(enabled))
            .unwrap();
        place.patch(&mut headless);
        assert_eq!(shown(&headless), listed);
    }

    place.dom.set_parent(screen, Some(place.workspace));
    place.patch(&mut headless);
    place.dom.remove(screen);
    place.patch(&mut headless);
    assert_eq!(shown(&headless), 2);
}

#[test]
fn a_template_kept_outside_every_tree_costs_nothing_to_write_to() {
    let mut place = place();
    let storage = place
        .dom
        .new_instance("ReplicatedStorage", "ReplicatedStorage", None);
    let template = frame(&mut place.dom, storage);
    place.dom.take_changes();
    let mut headless = headless(&place.dom);

    place
        .dom
        .set_property(template, "Visible", Variant::Bool(false))
        .unwrap();
    frame(&mut place.dom, template);
    assert_eq!(place.patch(&mut headless), 0);
}

#[test]
fn a_style_sheet_still_reaches_every_tree() {
    let mut place = place();
    let mut headless = headless(&place.dom);
    let sheet = place
        .dom
        .new_instance("StyleSheet", "Sheet", Some(place.starter));
    place.dom.new_instance("StyleRule", "Rule", Some(sheet));
    assert!(place.patch(&mut headless) > 0);
    place.dom.remove(sheet);
    assert!(place.patch(&mut headless) > 0);
    // And `ShowDevelopmentGui`, which hides every screen under it.
    place
        .dom
        .set_property(place.starter, "ShowDevelopmentGui", Variant::Bool(false))
        .unwrap();
    assert!(place.patch(&mut headless) > 0);
}

#[test]
fn past_the_most_trees_one_batch_places_the_list_is_planned_whole() {
    let mut place = place();
    let mut headless = headless(&place.dom);
    for at in 0..40 {
        let on = part(&mut place.dom, place.workspace, 100.0 + at as f32 * 4.0);
        canvas(&mut place.dom, "BillboardGui", on);
    }
    assert!(place.patch(&mut headless) > 0);
    assert_eq!(headless.loaded.scene().drawn_gui_spaces().len(), 42);
}

/// A `Beam` between two attachments on `on`.
fn beam(dom: &mut WeakDom, on: Ref) -> Ref {
    let ends = [0.0, 3.0].map(|y| {
        let end = dom.new_instance("Attachment", "End", Some(on));
        let cframe = rbx_dom::CFrameData {
            position: rbx_dom::Vector3Data { x: 0.0, y, z: 0.0 },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        };
        dom.set_property(end, "CFrame", Variant::CFrame(cframe))
            .unwrap();
        end
    });
    let beam = dom.new_instance("Beam", "Beam", Some(on));
    for (name, end) in ["Attachment0", "Attachment1"].into_iter().zip(ends) {
        dom.set_property(beam, name, Variant::Ref(end)).unwrap();
    }
    beam
}

fn beams(headless: &Headless) -> Vec<Ref> {
    (headless.loaded.scene().beams().iter())
        .map(|beam| beam.referent)
        .collect()
}

#[test]
fn a_beam_list_is_planned_from_the_beams_found_until_one_comes_or_moves() {
    let mut place = place();
    let [near, middle, far] = place.parts;
    let (one, two) = (beam(&mut place.dom, near), beam(&mut place.dom, far));
    place.dom.take_changes();
    let mut headless = headless(&place.dom);
    let whole = |dom: &WeakDom| beams(&self::headless(dom));
    assert_eq!(beams(&headless).len(), 2);
    let patch = |place: &mut Place, headless: &mut Headless| {
        let changes = place.dom.take_changes();
        headless
            .apply_changes(&place.dom, &changes)
            .expect("patches");
        assert_eq!(beams(headless), whole(&place.dom), "after {changes:?}");
    };
    let found = |headless: &Headless| {
        headless
            .loaded
            .scene()
            .effect_candidates(crate::scene::EffectKind::Beams)
            .is_some()
    };

    // The part one hangs off moves: planned again, and the beams are
    // found by the walk this once.
    let moved = rbx_dom::CFrameData {
        position: rbx_dom::Vector3Data {
            x: 0.0,
            y: 5.0,
            z: 0.0,
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };
    place
        .dom
        .set_property(near, "CFrame", Variant::CFrame(moved))
        .unwrap();
    patch(&mut place, &mut headless);
    assert!(found(&headless));

    // Written to, turned off and on, destroyed: still the beams found.
    place
        .dom
        .set_property(one, "Enabled", Variant::Bool(false))
        .unwrap();
    patch(&mut place, &mut headless);
    assert_eq!(beams(&headless), [two]);
    place
        .dom
        .set_property(one, "Enabled", Variant::Bool(true))
        .unwrap();
    patch(&mut place, &mut headless);
    place.dom.remove(two);
    patch(&mut place, &mut headless);
    assert_eq!(beams(&headless), [one]);
    assert!(found(&headless));

    // One made, and one moved to another part: found again, in the order
    // the whole walk lists them (checked against it by `patch`).
    let made = beam(&mut place.dom, middle);
    patch(&mut place, &mut headless);
    assert_eq!(beams(&headless).len(), 2);
    place.dom.set_parent(made, Some(far));
    patch(&mut place, &mut headless);
    place.dom.set_class(one, "Folder").unwrap();
    patch(&mut place, &mut headless);
    assert_eq!(beams(&headless), [made]);
}

/// A game animating avatars in a shop's `ViewportFrame`s moves their
/// parts, and writes their joints, every step: the frames are drawn where
/// those parts are now, and none of them is planned again for it.
#[test]
fn a_part_moved_in_a_viewport_frame_plans_no_frame_again() {
    let mut place = place();
    let [screen, _] = place.screens;
    let frames = [(); 2].map(|()| {
        let frame = place
            .dom
            .new_instance("ViewportFrame", "Slot", Some(screen));
        (frame, part(&mut place.dom, frame, 0.0))
    });
    let joint = place
        .dom
        .new_instance("Motor6D", "Waist", Some(frames[0].1));
    place.dom.take_changes();
    let mut headless = headless(&place.dom);
    // Marks every planned frame: one planned again starts over.
    let marks = |headless: &mut Headless, set: bool| {
        let mut marks = Vec::new();
        headless.loaded.scene_mut().each_viewport(&mut |viewport| {
            if set {
                viewport.meshes.joins = 99;
            }
            marks.push(viewport.meshes.joins);
        });
        marks
    };
    assert_eq!(marks(&mut headless, true), [99, 99]);

    let moved = rbx_dom::CFrameData {
        position: rbx_dom::Vector3Data {
            x: 4.0,
            y: 5.0,
            z: 6.0,
        },
        rotation: [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0],
    };
    place
        .dom
        .set_property(frames[0].1, "CFrame", Variant::CFrame(moved))
        .unwrap();
    place
        .dom
        .set_property(joint, "Transform", Variant::CFrame(moved))
        .unwrap();
    assert_eq!(place.patch(&mut headless), 0);
    assert_eq!(marks(&mut headless, false), [99, 99]);
    let placed = |headless: &mut Headless| {
        let mut parts = Vec::new();
        (headless.loaded.scene_mut())
            .each_viewport(&mut |viewport| parts.push(viewport.parts.clone()));
        parts
    };
    assert_eq!(
        placed(&mut headless),
        placed(&mut self::headless(&place.dom))
    );

    // Something beside the frames changed: their tree is planned again, what
    // they show is not.
    frame(&mut place.dom, screen);
    place
        .dom
        .set_property(frames[1].0, "BackgroundTransparency", Variant::Float32(0.5))
        .unwrap();
    assert_eq!(place.patch(&mut headless), 0);
    assert_eq!(marks(&mut headless, false), [99, 99]);

    // Something in one of them did: that one is read anew.
    place
        .dom
        .set_property(frames[1].1, "Transparency", Variant::Float32(0.5))
        .unwrap();
    part(&mut place.dom, frames[1].0, 9.0);
    assert_eq!(place.patch(&mut headless), 0);
    let after = marks(&mut headless, false);
    assert_eq!(after[0], 99);
    assert_ne!(after[1], 99);
    assert_eq!(
        placed(&mut headless),
        placed(&mut self::headless(&place.dom))
    );
}

#[test]
fn a_tree_in_a_place_with_styling_is_still_planned_alone() {
    let mut place = place();
    let mut unstyled = headless(&place.dom);
    assert!(!unstyled.roles.any_styling());
    let sheet = place.dom.new_instance("StyleSheet", "Sheet", None);
    let link = place
        .dom
        .new_instance("StyleLink", "StyleLink", Some(place.starter));
    place
        .dom
        .set_property(link, "StyleSheet", Variant::Ref(sheet))
        .unwrap();
    assert!(place.patch(&mut unstyled) > 0);
    assert!(unstyled.roles.any_styling());

    let mut headless = headless(&place.dom);
    assert!(headless.roles.any_styling());
    frame(&mut place.dom, place.screens[0]);
    frame(&mut place.dom, place.billboards[1]);
    assert_eq!(place.patch(&mut headless), 0);

    // The last of the styling gone, a tree is planned from itself alone.
    place.dom.remove(link);
    place.dom.remove(sheet);
    assert!(place.patch(&mut headless) > 0);
    assert!(!headless.roles.any_styling());
    frame(&mut place.dom, place.screens[1]);
    assert_eq!(place.patch(&mut headless), 0);
}

fn lamp(dom: &mut WeakDom, parent: Ref) -> Ref {
    let light = dom.new_instance("PointLight", "PointLight", Some(parent));
    dom.set_property(light, "Range", Variant::Float32(12.0))
        .unwrap();
    dom.set_property(light, "Brightness", Variant::Float32(2.0))
        .unwrap();
    light
}

impl Place {
    /// As [`Place::patch`], for the lights: how many times the patch walked
    /// the workspace for them, having left them and the parts that hold
    /// them what a build from scratch finds.
    fn patch_lights(&mut self, headless: &mut Headless) -> usize {
        let changes: Vec<Change> = self.dom.take_changes();
        assert!(!changes.is_empty());
        let before = crate::lighting::WHOLE_LIGHT_READS.get();
        let applied = headless
            .apply_changes(&self.dom, &changes)
            .expect("patches");
        assert!(matches!(applied, Applied::Patched));
        let whole = crate::lighting::WHOLE_LIGHT_READS.get() - before;
        let rebuilt = self::headless(&self.dom);
        assert_eq!(headless.loaded.lights(), rebuilt.loaded.lights());
        assert_eq!(
            headless.loaded.light_holders(),
            rebuilt.loaded.light_holders()
        );
        whole
    }
}

#[test]
fn a_light_made_changed_or_dropped_reads_its_own_part_and_no_other() {
    let mut place = place();
    let [first, middle, last] = place.parts;
    lamp(&mut place.dom, first);
    let kept = lamp(&mut place.dom, last);
    place.dom.take_changes();
    let mut headless = headless(&place.dom);
    assert_eq!(headless.loaded.lights().len(), 2);

    // One more, on a part between the two that hold one: listed between.
    let made = lamp(&mut place.dom, middle);
    assert_eq!(place.patch_lights(&mut headless), 0);
    assert_eq!(headless.loaded.light_holders()[1], middle);

    place
        .dom
        .set_property(kept, "Brightness", Variant::Float32(5.0))
        .unwrap();
    assert_eq!(place.patch_lights(&mut headless), 0);

    // On an attachment, it is the attachment's part that holds it.
    let attachment = place
        .dom
        .new_instance("Attachment", "Attachment", Some(middle));
    let up = rbx_dom::CFrameData {
        position: rbx_dom::Vector3Data {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };
    (place.dom)
        .set_property(attachment, "CFrame", Variant::CFrame(up))
        .unwrap();
    place.dom.set_parent(made, Some(attachment));
    assert_eq!(place.patch_lights(&mut headless), 0);
    assert_eq!(headless.loaded.lights().len(), 3);

    place.dom.remove(made);
    assert_eq!(place.patch_lights(&mut headless), 0);
    assert_eq!(headless.loaded.light_holders().len(), 2);

    // A lamp kept in storage, as a game's templates are, lights nothing.
    let storage = place
        .dom
        .new_instance("ReplicatedStorage", "ReplicatedStorage", None);
    let spare = part(&mut place.dom, storage, 30.0);
    lamp(&mut place.dom, spare);
    assert_eq!(place.patch_lights(&mut headless), 0);
    assert_eq!(headless.loaded.lights().len(), 2);

    // Cloned into the workspace, it lights from where it lands.
    place.dom.set_parent(spare, Some(place.workspace));
    assert_eq!(place.patch_lights(&mut headless), 0);
    assert_eq!(headless.loaded.light_holders().len(), 3);

    place.dom.remove(first);
    assert_eq!(place.patch_lights(&mut headless), 0);
    assert_eq!(headless.loaded.light_holders().len(), 2);
}

/// What a script does to show a model in a frame: a union kept in storage,
/// its mesh all it was saved with, cloned into the frame and into the world.
#[test]
fn a_union_cloned_from_storage_draws_in_a_frame_and_in_the_world() {
    let mut place = place();
    let storage = (place.dom).new_instance("ReplicatedStorage", "ReplicatedStorage", None);
    let union = |dom: &mut WeakDom, parent| {
        let union = part(dom, parent, 5.0);
        dom.set_class(union, "UnionOperation").unwrap();
        let raw = include_bytes!("../../../../assets/tests/csg/BallMinusCylinder.solidmesh");
        for (name, raw) in [
            ("ChildData2", Vec::new()),
            ("SolidMeshHolder", raw.to_vec()),
        ] {
            let value = Variant::Unknown {
                type_id: 0x1c,
                raw: raw.into(),
            };
            dom.set_property(union, name, value).unwrap();
        }
        union
    };
    union(&mut place.dom, storage);
    let frame = (place.dom).new_instance("ViewportFrame", "Slot", Some(place.screens[0]));
    place.dom.take_changes();
    let mut headless = headless(&place.dom);

    let shown = union(&mut place.dom, frame);
    let changes = place.dom.take_changes();
    let applied = headless.apply_changes(&place.dom, &changes);
    assert_eq!(applied, Ok(Applied::Patched));
    let mut drawn = Vec::new();
    (headless.loaded.scene_mut())
        .each_viewport(&mut |viewport| drawn.extend(viewport.resolved().instances));
    let drawn: Vec<Ref> = drawn.iter().map(|instance| instance.referent).collect();
    assert_eq!(drawn, [shown]);

    let placed = union(&mut place.dom, place.workspace);
    let changes = place.dom.take_changes();
    headless.apply_changes(&place.dom, &changes).unwrap();
    let world = headless.loaded.scene().resolved_file_meshes();
    let slot = world.slot_of(placed).expect("drawn in the world");
    assert!(world.meshes.contains_key(&world.instances[slot].mesh));
}
