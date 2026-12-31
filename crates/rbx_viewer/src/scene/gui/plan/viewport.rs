//! Reads a `ViewportFrame`: the `Camera` it looks through, the lighting its
//! docs give it, one directional lamp plus an ambient term, nothing else,
//! and every `BasePart` under it, built into the very same `Part`s the
//! `Workspace`'s own become (`scene::build_part`, against the scene's one
//! material catalog) so the renderer can draw them through its ordinary
//! shape pipelines, into a texture of the frame's own pixel size.
//!
//! `MeshPart`s and file `SpecialMesh`es under it are planned too (see
//! [`meshes`]), and draw as their real meshes once those are in. So are
//! unions (see [`unions`]), once they are carved.
//!
//! What ends up in that texture is then an image as far as the GUI is
//! concerned: `ImageColor3`/`ImageTransparency` are read like an
//! `ImageLabel`'s, and the renderer composites the texture exactly as one.

mod meshes;
mod unions;

use glam::camera::rh::proj::directx::perspective_infinite_reverse;
use glam::{Mat4, Vec3};
use rbx_dom::{Instance, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::props::{alpha, color, float};
use crate::camera::NEAR_PLANE;
use crate::hash::FastMap;
use crate::scene::{self, cframe_matrix, Catalog, Part, Resolved};
pub(crate) use meshes::ViewportMeshes;
pub(crate) use unions::ViewportUnions;

const FRAME_CLASS: &str = "ViewportFrame";
const CAMERA_CLASS: &str = "Camera";

/// `Camera.FieldOfView`'s own default, in degrees.
const DEFAULT_FOV_DEGREES: f32 = 70.0;

/// Straight off `ViewportFrame.yaml`: `Ambient` defaults to
/// `Color3.fromRGB(200, 200, 200)`, `LightColor` to `fromRGB(140, 140, 140)`
/// and `LightDirection` to `(-1, -1, -1)`.
const DEFAULT_AMBIENT: [f32; 3] = [200.0 / 255.0; 3];
const DEFAULT_LIGHT_COLOR: [f32; 3] = [140.0 / 255.0; 3];
const DEFAULT_LIGHT_DIRECTION: Vec3 = Vec3::new(-1.0, -1.0, -1.0);

/// The camera a frame renders through, reduced to what a projection needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ViewCamera {
    /// The camera's world `CFrame`: it looks down its own -Z, with +Y up.
    pub(crate) cframe: Mat4,
    /// Vertical field of view, in degrees.
    pub(crate) fov_degrees: f32,
}

impl ViewCamera {
    /// World to clip space for a target of `aspect` (width over height), on
    /// the same reversed-Z, infinite-far projection the main camera draws
    /// with, so the frame's depth buffer is cleared and compared the same
    /// way (see `crate::camera`).
    pub(crate) fn view_projection(&self, aspect: f32) -> Mat4 {
        // A zero-sized frame would make the projection singular; a square one
        // is at least drawable.
        let aspect = match aspect.is_finite() && aspect > 0.0 {
            true => aspect,
            false => 1.0,
        };
        perspective_infinite_reverse(self.fov_degrees.to_radians(), aspect, NEAR_PLANE)
            * self.cframe.inverse()
    }

    pub(crate) fn eye(&self) -> Vec3 {
        self.cframe.w_axis.truncate()
    }
}

/// One `ViewportFrame`'s 3D content and how it is lit and composited.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Viewport {
    /// `None` where no camera could be resolved (see [`camera`]): the docs
    /// give `CurrentCamera` no default but `nil`, and a frame with nothing to
    /// look through draws nothing but its own background.
    pub(crate) camera: Option<ViewCamera>,
    /// `Ambient`, linear.
    pub(crate) ambient: [f32; 3],
    /// `LightColor`, linear.
    pub(crate) light_color: [f32; 3],
    /// Unit vector pointing *at* the lamp, `L` in `dot(N, L)`, the way
    /// `crate::lighting::Lighting::sun_direction` is held.
    pub(crate) light: Vec3,
    /// `ImageColor3`, linear, and `1 - ImageTransparency`: what the rendered
    /// image is multiplied by on its way into the GUI.
    pub(crate) tint: [f32; 3],
    pub(crate) alpha: f32,
    /// Every `BasePart` under the frame, wherever in its subtree it sits,
    /// nested `GuiObject`s are unsupported by Roblox itself, so nothing under
    /// the frame is anything but 3D content or a `Camera`.
    pub(crate) parts: Vec<Part>,
    /// The meshes among them.
    pub(crate) meshes: ViewportMeshes,
    /// The unions among them.
    pub(crate) unions: ViewportUnions,
}

/// `None` for any class but a `ViewportFrame`.
///
/// `materials` is the scene's own catalog: the frame's parts sample the same
/// material arrays as the workspace's, so their layers have to come from the
/// one place those arrays are built from.
pub(in crate::scene::gui) fn read(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    instance: &Instance,
    properties: &rbx_dom::Properties,
    making: &mut super::Making,
) -> Option<Viewport> {
    if !database.is_subclass_of(instance.class(), FRAME_CLASS) {
        return None;
    }

    let (parts, meshes, unions) = match making.kept.remove(&instance.referent()) {
        Some(before) => (before.parts, before.meshes, before.unions),
        None => contents(dom, database, instance, making.materials),
    };

    // "The direction of the light source from position (0, 0, 0)": the docs
    // never say which way round, but read as the direction the light *travels*
    // the default `(-1, -1, -1)` lights a part's top and its camera-facing
    // side, and read the other way it would light only the faces the camera
    // cannot see, so the lamp sits opposite the vector.
    let direction = vector3(properties, "LightDirection").unwrap_or(DEFAULT_LIGHT_DIRECTION);
    let light = -direction.normalize_or(DEFAULT_LIGHT_DIRECTION.normalize());

    Some(Viewport {
        camera: camera(dom, database, properties),
        ambient: color(properties, "Ambient", DEFAULT_AMBIENT),
        light_color: color(properties, "LightColor", DEFAULT_LIGHT_COLOR),
        light,
        tint: color(properties, "ImageColor3", [1.0, 1.0, 1.0]),
        alpha: alpha(properties, "ImageTransparency"),
        parts,
        meshes,
        unions,
    })
}

/// Everything the frame `instance` shows.
fn contents(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    instance: &Instance,
    materials: &mut Catalog,
) -> (Vec<Part>, ViewportMeshes, ViewportUnions) {
    let parts: Vec<Part> = scene::descendants_of(dom, instance.referent())
        .filter(|&referent| scene::is_drawable(dom, database, referent))
        .filter_map(|referent| scene::build_part(dom, database, referent, materials))
        .collect();
    let meshes = ViewportMeshes::new(scene::filemesh::plan_under(
        dom,
        database,
        instance.referent(),
        materials,
    ));
    let unions = ViewportUnions::new(scene::union::plan_among(
        dom,
        database,
        parts.iter().map(Part::referent),
        materials,
    ));
    (parts, meshes, unions)
}

impl Viewport {
    /// Whether anything draws through the mesh pipelines.
    pub(crate) fn has_meshes(&self) -> bool {
        !self.meshes.instances.is_empty() || !self.unions.instances.is_empty()
    }

    /// What the renderer draws the frame's meshes and unions from.
    pub(crate) fn resolved(&self) -> Resolved {
        let mut resolved = self.meshes.resolved();
        self.unions.join(&mut resolved);
        resolved
    }

    /// What a game only moved inside the frame, each with that frame (a
    /// part's `CFrame`, the `Camera`), drawn where it is now without planning the frame
    /// again: an animated avatar in a frame moves every part every step,
    /// and a whole plan of its tree each time, its meshes joined anew,
    /// held the render thread for seconds with twenty of them. `Some(true)`
    /// where the meshes owe a join (see `ViewportMeshes::repose`), `None`
    /// where only planning it again will do.
    pub(crate) fn repose(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        materials: &mut Catalog,
        moved: &[(rbx_dom::Ref, rbx_dom::Ref)],
    ) -> Option<bool> {
        // Looked up rather than searched for: a frame showing a map holds
        // thousands of parts, and all of them turn.
        let mut slots = FastMap::default();
        for (slot, part) in self.parts.iter().enumerate() {
            slots.entry(part.referent()).or_insert(slot);
        }
        let mut rejoin = false;
        for &(frame, referent) in moved {
            let slot = slots.get(&referent).copied();
            rejoin |= self.repose_one(dom, database, materials, frame, (referent, slot))?;
        }
        Some(rejoin)
    }

    fn repose_one(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        materials: &mut Catalog,
        frame: rbx_dom::Ref,
        (referent, slot): (rbx_dom::Ref, Option<usize>),
    ) -> Option<bool> {
        let instance = dom.get(referent)?;
        if database.is_subclass_of(instance.class(), CAMERA_CLASS) {
            self.camera = camera(dom, database, dom.get(frame)?.properties());
            return Some(false);
        }
        if let Some(slot) = slot {
            let mut part = scene::build_part(dom, database, referent, materials)?;
            part.suppressed = self.parts[slot].suppressed;
            self.parts[slot] = part;
        }
        self.unions.repose(dom, &mut self.parts, referent)?;
        self.meshes.repose(dom, database, referent)
    }
}

/// The `ViewportFrame` `referent` names among `nodes`, wherever it is
/// planned.
pub(in crate::scene::gui) fn find_mut<'a>(
    nodes: &'a mut [super::Node],
    groups: &'a mut [super::Group],
    referent: rbx_dom::Ref,
) -> Option<&'a mut Viewport> {
    for node in nodes {
        if node.referent == referent {
            return node.viewport.as_mut();
        }
        if let Some(found) = find_mut(&mut node.children, &mut node.groups, referent) {
            return Some(found);
        }
    }
    for group in groups {
        if let Some(found) = find_mut(&mut group.children, &mut group.groups, referent) {
            return Some(found);
        }
    }
    None
}

/// `CurrentCamera` where it points at a live `Camera`, which is what a tree
/// built in code has; otherwise the pose Studio writes onto the frame itself.
/// `CurrentCamera` is `CanSave: false`: "when you set this property,
/// `Camera.CFrame` and `Camera.FieldOfView` will be saved and replicate with
/// the `ViewportFrame` internally", and a saved place carries those two as
/// the hidden `CameraCFrame` and `CameraFieldOfView` (the latter in radians,
/// unlike the `Camera`'s own property).
///
/// Always a perspective view, whatever the camera's `ProjectionType`: in
/// Studio 0.748 with its "Orthographic Camera" beta on, a frame looking
/// through an orthographic `Camera` (under the frame or in `Workspace`) still
/// draws it in perspective at its `FieldOfView`, and `OrthographicSize` and
/// `OrthographicMode` change nothing there; only the 3D view and the Play
/// client honour them.
fn camera(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    properties: &rbx_dom::Properties,
) -> Option<ViewCamera> {
    if let Some(&Variant::Ref(referent)) = properties.get("CurrentCamera") {
        let live = dom
            .get(referent)
            .filter(|camera| database.is_subclass_of(camera.class(), CAMERA_CLASS));
        if let Some(camera) = live {
            let properties = camera.properties();
            return Some(ViewCamera {
                cframe: match properties.get("CFrame") {
                    Some(Variant::CFrame(cframe)) => cframe_matrix(cframe),
                    _ => Mat4::IDENTITY,
                },
                fov_degrees: float(properties, "FieldOfView", DEFAULT_FOV_DEGREES),
            });
        }
    }

    let Some(Variant::CFrame(cframe)) = properties.get("CameraCFrame") else {
        return None;
    };
    Some(ViewCamera {
        cframe: cframe_matrix(cframe),
        fov_degrees: float(
            properties,
            "CameraFieldOfView",
            DEFAULT_FOV_DEGREES.to_radians(),
        )
        .to_degrees(),
    })
}

fn vector3(properties: &rbx_dom::Properties, name: &str) -> Option<Vec3> {
    match properties.get(name) {
        Some(Variant::Vector3(value)) => Some(Vec3::new(value.x, value.y, value.z)),
        _ => None,
    }
}

/// One `ViewportFrame` as an editor shows it on its own: its 3D content, and
/// the background the rendered image is laid over.
pub(crate) struct Framed<'a> {
    pub(crate) viewport: &'a Viewport,
    /// `BackgroundColor3`, linear, and `1 - BackgroundTransparency`.
    pub(crate) background: [f32; 3],
    pub(crate) background_alpha: f32,
}

impl super::Screen {
    /// The `ViewportFrame` `referent` names, if it is planned on this screen.
    pub(crate) fn viewport_frame(&self, referent: rbx_dom::Ref) -> Option<Framed<'_>> {
        let node = find(&self.roots, &self.groups, referent)?;
        Some(Framed {
            viewport: node.viewport.as_ref()?,
            background: node.background,
            background_alpha: node.background_alpha,
        })
    }
}

fn find<'a>(
    nodes: &'a [super::Node],
    groups: &'a [super::Group],
    referent: rbx_dom::Ref,
) -> Option<&'a super::Node> {
    nodes
        .iter()
        .find_map(|node| match node.referent == referent {
            true => Some(node),
            false => find(&node.children, &node.groups, referent),
        })
        .or_else(|| {
            groups
                .iter()
                .find_map(|group| find(&group.children, &group.groups, referent))
        })
}

/// Whether [`each_viewport`] would find anything.
pub(in crate::scene::gui) fn holds_viewport(
    nodes: &[super::Node],
    groups: &[super::Group],
) -> bool {
    nodes
        .iter()
        .any(|node| node.viewport.is_some() || holds_viewport(&node.children, &node.groups))
        || groups
            .iter()
            .any(|group| holds_viewport(&group.children, &group.groups))
}

/// Every `ViewportFrame` under `nodes` and `groups`, for what a scene joins to
/// them once assets land: the material re-read (see
/// `Scene::resolve_materials`), a frame's parts pointing at the same
/// layers the workspace's do, and its meshes (see
/// `Scene::resolve_viewport_meshes`), and for [`super::Screen`] to keep them.
pub(in crate::scene::gui) fn each_viewport(
    nodes: &mut [super::Node],
    groups: &mut [super::Group],
    apply: &mut impl FnMut(rbx_dom::Ref, &mut Option<Viewport>),
) {
    for node in nodes {
        if node.viewport.is_some() {
            apply(node.referent, &mut node.viewport);
        }
        each_viewport(&mut node.children, &mut node.groups, apply);
    }
    for group in groups {
        each_viewport(&mut group.children, &mut group.groups, apply);
    }
}
