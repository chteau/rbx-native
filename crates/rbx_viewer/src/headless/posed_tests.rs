//! Parts posed between two steps of a game, and all that hangs on them,
//! stand where a scene built from the same place has them, and keep to
//! that whatever happens to the tree between two poses.

use std::sync::Arc;

use rbx_assets::AssetRef;
use rbx_dom::{CFrameData, Change, Ref, UDim, UDim2, Variant, Vector3Data, WeakDom};

use super::tests::{noop_headless, settle, Triangles};
use super::*;
use crate::assets::{Failure, Image};

/// [`Triangles`], with one white texel for every image.
pub(super) struct Painted;

impl crate::load::Source for Painted {
    fn image(&self, _: &AssetRef) -> Result<Image, Failure> {
        Ok(Image {
            width: 1,
            height: 1,
            pixels: vec![255; 4],
        })
    }

    fn mesh(&self, mesh: &AssetRef) -> Result<rbx_mesh::SkinnedMesh, Failure> {
        Triangles.mesh(mesh)
    }

    fn bytes(&self, asset: &AssetRef) -> Result<Vec<u8>, Failure> {
        Triangles.bytes(asset)
    }
}

pub(super) fn opened(dom: &WeakDom) -> Headless {
    let mut headless = noop_headless();
    headless.toggles.textures = true;
    headless.resident = Resident::fed_by(Arc::new(Painted));
    headless.reload(dom).expect("reloads");
    settle(&mut headless);
    headless
}

pub(super) fn standing(x: f32) -> CFrameData {
    CFrameData {
        position: Vector3Data { x, y: 5.0, z: 0.0 },
        rotation: [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0],
    }
}

pub(super) fn set(dom: &mut WeakDom, referent: Ref, name: &str, value: Variant) {
    dom.set_property(referent, name, value).expect("writes");
}

pub(super) fn part(dom: &mut WeakDom, class: &str, parent: Ref, x: f32) -> Ref {
    let part = dom.new_instance(class, class, Some(parent));
    if class == "MeshPart" {
        let mesh = Variant::String("rbxassetid://101".into());
        set(dom, part, "MeshId", mesh);
    }
    let size = Vector3Data {
        x: 2.0,
        y: 1.0,
        z: 3.0,
    };
    set(dom, part, "size", Variant::Vector3(size));
    set(dom, part, "CFrame", Variant::CFrame(standing(x)));
    part
}

pub(super) fn decal(dom: &mut WeakDom, parent: Ref) -> Ref {
    let decal = dom.new_instance("Decal", "Decal", Some(parent));
    let image = Variant::String("rbxassetid://7".into());
    set(dom, decal, "Texture", image);
    decal
}

pub(super) fn tag(dom: &mut WeakDom, parent: Ref) -> Ref {
    let tag = dom.new_instance("BillboardGui", "Tag", Some(parent));
    let side = UDim {
        scale: 2.0,
        offset: 0,
    };
    let size = Variant::UDim2(UDim2 { x: side, y: side });
    set(dom, tag, "Size", size.clone());
    let frame = dom.new_instance("Frame", "Frame", Some(tag));
    set(dom, frame, "Size", size);
    tag
}

/// Where everything is drawn, and every canvas hung.
pub(super) fn drawn(headless: &mut Headless) -> (Vec<String>, [Vec<String>; 5]) {
    let mut tags: Vec<String> = (headless.loaded.scene().drawn_gui_spaces().iter())
        .map(|gui| format!("{:?} {:?} {:?}", gui.referent, gui.adornee, gui.anchor))
        .collect();
    tags.sort();
    let records = (headless.offscreen).with_renderer(|r, _, _| r.drawn_records());
    (tags, records)
}

struct Posing {
    dom: WeakDom,
    headless: Headless,
    at: f32,
}

impl Posing {
    /// Moves `parts` on, then checks the picture against one built anew.
    fn pose(&mut self, parts: &[Ref]) {
        let mut posed = Vec::new();
        for &part in parts {
            self.at += 3.0;
            let to = standing(self.at);
            set(&mut self.dom, part, "CFrame", Variant::CFrame(to));
            posed.push((part, to));
        }
        self.dom.take_changes();
        let mut rest = Vec::new();
        (self.headless)
            .pose_parts(&self.dom, &posed, &mut rest)
            .expect("poses");
        assert_eq!(rest, vec![], "every one of them takes the short road");
        self.check();
    }

    fn patch(&mut self) {
        let changes: Vec<Change> = self.dom.take_changes();
        (self.headless)
            .apply_changes(&self.dom, &changes)
            .expect("patches");
        settle(&mut self.headless);
        self.check();
    }

    fn check(&mut self) {
        assert_eq!(drawn(&mut self.headless), drawn(&mut opened(&self.dom)));
    }
}

#[test]
fn what_is_on_a_posed_part_goes_with_it_whatever_changed_in_between() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let models = [(); 2].map(|()| dom.new_instance("Model", "Model", Some(workspace)));
    let limbs = models.map(|model| {
        [
            part(&mut dom, "Part", model, 0.0),
            part(&mut dom, "MeshPart", model, 10.0),
        ]
    });
    let all = limbs.concat();
    let face = decal(&mut dom, limbs[0][0]);
    decal(&mut dom, limbs[1][1]);
    // One on a part, and one on a whole model, from another's part.
    tag(&mut dom, limbs[0][0]);
    let far = tag(&mut dom, limbs[0][1]);
    set(&mut dom, far, "Adornee", Variant::Ref(models[1]));
    dom.take_changes();
    let headless = opened(&dom);
    let mut posing = Posing {
        dom,
        headless,
        at: 0.0,
    };
    posing.check();
    let (tags, [meshes, shapes, .., decals]) = drawn(&mut posing.headless);
    assert_eq!(
        [tags.len(), meshes.len(), shapes.len(), decals.len()],
        [2, 2, 2, 2],
        "all of it is in the picture to begin with"
    );
    posing.pose(&all);

    // A decal and a tag moved to another part.
    posing.dom.set_parent(face, Some(limbs[1][0]));
    set(&mut posing.dom, far, "Adornee", Variant::Ref(limbs[0][1]));
    posing.patch();
    posing.pose(&all);

    // A limb handed to the other model, and a new one made there.
    posing.dom.set_parent(limbs[0][0], Some(models[1]));
    set(&mut posing.dom, far, "Adornee", Variant::Ref(models[1]));
    let new = part(&mut posing.dom, "Part", models[0], 50.0);
    decal(&mut posing.dom, new);
    tag(&mut posing.dom, new);
    posing.patch();
    posing.pose(&[all.clone(), vec![new]].concat());

    // Everything on it gone again, then the limb itself.
    for child in posing.dom.get(new).expect("made").children().to_vec() {
        posing.dom.remove(child);
    }
    posing.patch();
    posing.pose(&[all.clone(), vec![new]].concat());
    posing.dom.remove(new);
    posing.patch();
    posing.pose(&all);
}

// What a model brings is named one by one and built once, wherever in the log
// each of it stands: a decal made ahead of the part it ends up on is painted
// all the same.
#[test]
fn a_model_put_in_is_drawn_whole_in_whatever_order_its_log_names_it() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    part(&mut dom, "Part", workspace, 0.0);
    dom.take_changes();
    let headless = opened(&dom);
    let mut posing = Posing {
        dom,
        headless,
        at: 0.0,
    };

    let dom = &mut posing.dom;
    let early = dom.new_instance("Decal", "Early", None);
    let image = Variant::String("rbxassetid://7".into());
    set(dom, early, "Texture", image);
    let outer = dom.new_instance("Model", "Outer", Some(workspace));
    let inner = dom.new_instance("Model", "Inner", Some(outer));
    let block = part(dom, "Part", inner, 10.0);
    let mesh = part(dom, "MeshPart", inner, 20.0);
    let shaped = part(dom, "Part", inner, 30.0);
    dom.new_instance("BlockMesh", "Mesh", Some(shaped));
    for on in [block, mesh, shaped] {
        decal(dom, on);
        tag(dom, on);
    }
    dom.set_parent(early, Some(block));
    posing.patch();

    let (tags, [meshes, shapes, .., decals]) = drawn(&mut posing.headless);
    assert_eq!(
        [tags.len(), meshes.len(), shapes.len(), decals.len()],
        [3, 1, 3, 4],
        "all of it is in the picture"
    );
    posing.pose(&[block, mesh]);

    // One model out of the other, then taken away.
    posing.dom.set_parent(inner, Some(workspace));
    posing.dom.remove(outer);
    posing.patch();
    posing.dom.remove(inner);
    posing.patch();
}

#[test]
fn a_part_in_a_viewport_frame_is_refused_next_to_one_that_is_not() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let out = [0.0, 4.0].map(|x| part(&mut dom, "Part", workspace, x));
    let starter = dom.new_instance("StarterGui", "StarterGui", None);
    let screen = dom.new_instance("ScreenGui", "Screen", Some(starter));
    let frame = dom.new_instance("ViewportFrame", "View", Some(screen));
    let model = dom.new_instance("Model", "Model", Some(frame));
    let framed = [0.0, 4.0].map(|x| part(&mut dom, "Part", model, x));
    let mut headless = opened(&dom);
    let posed = [out[0], framed[0], framed[1], out[1]].map(|part| (part, standing(9.0)));
    let mut rest = Vec::new();
    headless.pose_parts(&dom, &posed, &mut rest).expect("poses");
    assert_eq!(rest, framed);
}
