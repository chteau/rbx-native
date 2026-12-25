//! Layered clothing, wrapped to the body.
//!
//! A layered garment's `WrapLayer` carries its inner cage (`ReferenceMeshId`,
//! in the garment's own frame, shifted by `ReferenceOrigin`) and its outer
//! cage (`CageMeshId`, shifted by `CageOrigin`); each body part of the
//! character it is worn on carries a `WrapTarget` whose `CageMeshId` is the
//! body as it is now. Roblox fits the garment cage to cage: the inner cage
//! goes onto the body cage vertex for vertex, and a layer above goes onto the
//! outer cage of the layer below. [`cage_map`] does that pairing by template
//! UV and binds each garment vertex to the closest spot on its inner cage,
//! rebuilt at the same spot of the body with the same clearance; layers are fitted lowest `Order` first, each one's outer cage laid over
//! the surface the next one is worn on. Then each vertex rises a little
//! along its normal by the layer's `Order`, so stacked layers do not fight
//! over one surface.
//!
//! An inner cage that is not made from the body's template (no UV pairing)
//! falls back to the nearest-vertex fit: every reference vertex is matched to
//! the nearest body cage vertex in the world, and each garment vertex moves
//! by the inverse-distance blend of the four nearest reference vertices'
//! displacements. The reference cage rests in the garment's frame, which need
//! not be where the body stands (the real Black Detective Trench Coat's sits
//! 0.8 studs high), so for that fit the reference is first slid onto the body
//! (`nearest::register`); matching vertices across that gap would pick the wrong
//! surface and tear the garment.
//!
//! `BindOffset` moves the fitted garment as a whole, a `CFrame` about the
//! character's `HumanoidRootPart`: Studio, given `(0, 0.5, 0)`, wears the
//! catalog Denim Jacket (8516609675) half a stud higher, unchanged in shape,
//! and given `CFrame.Angles(0, 0, 0.3)` turns it 0.3 radians about the root
//! part, not the handle. The cages stay where they are, so the layer above
//! is worn over the same outer cage.
//!
//! `Puffiness` and `ShrinkFactor` are not applied, as Studio applies neither:
//! <https://create.roblox.com/docs/reference/engine/classes/WrapLayer> marks
//! both deprecated, and in Studio the same jacket draws pixel for pixel the
//! same at `Puffiness` -1, 0.5 and 1 and `ShrinkFactor` -1, 0.5 and 1, alone
//! on the body or over a second layer. Studio clamps both to -1..1.

use crate::hash::FastMap;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use rbx_assets::AssetRef;
use rbx_dom::{Instance, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use self::cage_map::{CageMap, Key, Surface, WorldCage};
pub(crate) use self::hsr::{cull, Hsr};
use self::nearest::deform;
use super::fit::{self, Fit};
use super::skinned::Poses;
use super::{parsed_asset_ref, Entry};
use crate::scene::cframe_matrix;

/// Neighbours blended per garment vertex.
const BLEND: usize = 4;
/// Studs of lift per `Order` step.
const LIFT: f32 = 0.004;
/// `Enum.WrapLayerAutoSkin.EnabledOverride`.
const AUTO_SKIN_OVERRIDE: u32 = 2;

#[derive(Clone)]
pub(super) struct Wrap {
    reference: AssetRef,
    /// `ReferenceOrigin`, in the garment's mesh space.
    origin: Mat4,
    /// `CageMeshId` and `CageOrigin`: the outer cage the layer above is
    /// worn over.
    outer: Option<(AssetRef, Mat4)>,
    order: f32,
    /// `AutoSkin` is `EnabledOverride`: the body's skin replaces the
    /// garment's own.
    reskin: bool,
    /// `BindOffset`, `None` when it is the identity.
    bind: Option<Bind>,
    targets: Vec<Target>,
    /// The layer's hidden surface data, see [`hsr`].
    hsr: Option<HsrSource>,
    /// The character the garment is worn on: the handle's accessory's parent,
    /// whose parts the wrapped garment is skinned to.
    pub(super) character: Ref,
}

/// `BindOffset` and the character's root part, which it is about.
#[derive(Clone, Copy)]
struct Bind {
    root: Ref,
    frame: Mat4,
    offset: Mat4,
}

impl Bind {
    /// The offset as a world transform.
    fn world(&self) -> Mat4 {
        self.frame * self.offset * self.frame.inverse()
    }
}

#[derive(Clone)]
struct Target {
    cage: AssetRef,
    origin: Mat4,
    /// The body part's own mesh and fit: the cage shares its space.
    mesh: AssetRef,
    fit: Fit,
    /// The body part's `Name`: the bone its cage's vertices lend the garment.
    part: String,
    /// The body part itself, whose faces under the clothing are hidden.
    referent: Ref,
    hsr: Option<HsrSource>,
}

/// Where a wrap's hidden surface data is: inline in `HSRData`, or in the
/// `HiddenSurfaceRemovalAsset` its `HSRAssetId` names.
#[derive(Clone)]
enum HsrSource {
    Inline(Arc<Hsr>),
    Asset(AssetRef),
}

impl HsrSource {
    fn of(wrap: &rbx_dom::Instance) -> Option<HsrSource> {
        let properties = wrap.properties();
        match hsr::data(properties.get("HSRData")).and_then(Hsr::parse) {
            Some(inline) => Some(HsrSource::Inline(Arc::new(inline))),
            None => parsed_asset_ref(properties.get("HSRAssetId")?).map(HsrSource::Asset),
        }
    }

    fn get<'a>(&'a self, assets: &'a HashMap<AssetRef, Arc<Hsr>>) -> Option<&'a Hsr> {
        match self {
            HsrSource::Inline(inline) => Some(inline),
            HsrSource::Asset(asset) => assets.get(asset).map(|hsr| &**hsr),
        }
    }

    fn asset(&self) -> Option<&AssetRef> {
        match self {
            HsrSource::Asset(asset) => Some(asset),
            HsrSource::Inline(_) => None,
        }
    }
}

/// A cage's asset under `key`. Places Studio saves now hold it as the
/// `...Content` property that replaced `...Id` (`CageMeshContent`,
/// `ReferenceMeshContent`), so that is read when `key` is missing.
fn cage_ref(node: &Instance, key: &str) -> Option<AssetRef> {
    let props = node.properties();
    let renamed = key.strip_suffix("Id").map(|stem| format!("{stem}Content"));
    parsed_asset_ref(props.get(key).or_else(|| props.get(renamed.as_deref()?))?)
}

/// The wrap of `handle`, when it carries a `WrapLayer` with a reference cage
/// and sits in a character that has cages to wrap to.
pub(super) fn of(dom: &WeakDom, database: &ReflectionDatabase, handle: Ref) -> Option<Wrap> {
    let layer = dom
        .get(handle)?
        .children()
        .iter()
        .filter_map(|&c| dom.get(c))
        .find(|c| c.class() == "WrapLayer")?;
    let reference = cage_ref(layer, "ReferenceMeshId")?;
    let hsr = HsrSource::of(layer);
    let origin = match layer.properties().get("ReferenceOrigin") {
        Some(Variant::CFrame(c)) => cframe_matrix(c),
        _ => Mat4::IDENTITY,
    };
    let outer = cage_ref(layer, "CageMeshId").map(|cage| {
        let origin = match layer.properties().get("CageOrigin") {
            Some(Variant::CFrame(c)) => cframe_matrix(c),
            _ => Mat4::IDENTITY,
        };
        (cage, origin)
    });
    let order = crate::scene::number(layer.properties().get("Order"));
    let reskin = matches!(
        layer.properties().get("AutoSkin"),
        Some(&Variant::Enum(AUTO_SKIN_OVERRIDE))
    );
    let rig = dom.parent(dom.parent(handle)?)?;
    let bind = match layer.properties().get("BindOffset") {
        Some(Variant::CFrame(c)) if cframe_matrix(c) != Mat4::IDENTITY => {
            let root = dom
                .get(rig)?
                .children()
                .iter()
                .filter_map(|&c| dom.get(c))
                .find(|c| c.name() == "HumanoidRootPart")
                .or_else(|| dom.get(handle))
                .map(|part| match part.properties().get("CFrame") {
                    Some(Variant::CFrame(c)) => (part.referent(), cframe_matrix(c)),
                    _ => (part.referent(), Mat4::IDENTITY),
                });
            root.map(|(root, frame)| Bind {
                root,
                frame,
                offset: cframe_matrix(c),
            })
        }
        _ => None,
    };
    let targets: Vec<Target> = dom
        .get(rig)?
        .children()
        .iter()
        .filter_map(|&referent| {
            let part = dom.get(referent)?;
            let (mesh, fit) = fit::mesh_part(database, part)?;
            let name = part.name().to_owned();
            let target = part
                .children()
                .iter()
                .filter_map(|&c| dom.get(c))
                .find(|c| c.class() == "WrapTarget")?;
            Some(Target {
                cage: cage_ref(target, "CageMeshId")?,
                origin: match target.properties().get("CageOrigin") {
                    Some(Variant::CFrame(c)) => cframe_matrix(c),
                    _ => Mat4::IDENTITY,
                },
                mesh,
                fit,
                part: name,
                referent,
                hsr: HsrSource::of(target),
            })
        })
        .collect();
    (!targets.is_empty()).then_some(Wrap {
        reference,
        origin,
        outer,
        order,
        reskin,
        bind,
        targets,
        hsr,
        character: rig,
    })
}

impl Wrap {
    /// The parts of the body it is worn over.
    pub(super) fn bodies(&self) -> impl Iterator<Item = Ref> + '_ {
        self.targets.iter().map(|target| target.referent)
    }

    /// The meshes the wrap needs besides the garment's own.
    pub(super) fn meshes(&self) -> impl Iterator<Item = &AssetRef> {
        std::iter::once(&self.reference)
            .chain(self.targets.iter().flat_map(|t| [&t.cage, &t.mesh]))
            .chain(self.outer.iter().map(|(cage, _)| cage))
    }

    /// The dynamic head the garment is worn on, the body part whose mesh
    /// carries FACS data: the part, its mesh and how that is fitted.
    pub(super) fn head<'a>(
        &self,
        meshes: &'a HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
    ) -> Option<(Ref, &'a Arc<rbx_mesh::SkinnedMesh>, Fit)> {
        self.targets.iter().find_map(|target| {
            let mesh = meshes.get(&target.mesh)?;
            mesh.skin.as_ref()?.facs.as_ref()?;
            Some((target.referent, mesh, target.fit))
        })
    }

    /// The `HiddenSurfaceRemovalAsset`s the wrap and its body name.
    pub(super) fn hsr_assets(&self) -> impl Iterator<Item = &AssetRef> {
        self.hsr
            .iter()
            .chain(self.targets.iter().flat_map(|t| t.hsr.iter()))
            .filter_map(HsrSource::asset)
    }
}

pub(super) fn key(referent: Ref) -> AssetRef {
    AssetRef::Thumb(format!("wrapped-mesh/{referent:?}"))
}

/// The key a body part's mesh is drawn under once faces are hidden.
pub(super) fn hidden_key(referent: Ref) -> AssetRef {
    AssetRef::Thumb(format!("hidden-surfaces/{referent:?}"))
}

/// What the wraps of a place make: every wrapped garment's deformed mesh,
/// and the faces hidden under the clothing (see [`hsr`]) of each body part
/// that has any.
#[derive(Default)]
pub(super) struct Wrapped {
    pub(super) garments: FastMap<Ref, (AssetRef, Arc<rbx_mesh::SkinnedMesh>)>,
    pub(super) hidden: FastMap<Ref, Vec<bool>>,
}

/// Every wrapped garment's deformed mesh, by referent, for those whose cages
/// have all arrived. Each character's garments are fitted lowest `Order`
/// first, over the surface the ones below left. Each is skinned to the
/// character's parts: through the garment's own skin when its bones name the
/// body parts it wraps, otherwise through one lent by the body (see
/// [`lent_skin`]). Faces under a higher layer are left out of each garment,
/// and of the body under all of them, by the HSR data in `surfaces` or
/// inline. With `poses` each character is fitted at rest, for its skin to
/// pose; without, as it stands.
pub(super) fn derive(
    entries: &[Entry],
    meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
    surfaces: &HashMap<AssetRef, Arc<Hsr>>,
    kept: &kept::Kept,
    poses: Option<&Poses>,
) -> Wrapped {
    let mut worn: Vec<&Entry> = entries.iter().filter(|e| e.wrap.is_some()).collect();
    worn.sort_by(|a, b| {
        let order = |e: &Entry| e.wrap.as_ref().map_or(0.0, |w| w.order);
        order(a).total_cmp(&order(b))
    });
    let mut characters: Vec<(Ref, Vec<&Entry>)> = Vec::new();
    for entry in worn {
        let Some(wrap) = entry.wrap.as_ref() else {
            continue;
        };
        match characters.iter_mut().find(|(c, _)| *c == wrap.character) {
            Some((_, layers)) => layers.push(entry),
            None => characters.push((wrap.character, vec![entry])),
        }
    }
    let mut out = Wrapped::default();
    for (_, worn) in characters {
        let rested: Option<Vec<Entry>> =
            poses.and_then(|poses| worn.iter().map(|entry| at_rest(entry, poses)).collect());
        let worn = match &rested {
            Some(rested) => rested.iter().collect(),
            None => worn,
        };
        let print = kept::print(&worn, meshes, surfaces);
        let fitted = kept.get_or(print, || fit_character(&worn, meshes, surfaces));
        out.garments.extend(
            fitted
                .garments
                .iter()
                .map(|(referent, garment)| (*referent, garment.clone())),
        );
        out.hidden.extend(
            fitted
                .hidden
                .iter()
                .map(|(referent, hidden)| (*referent, hidden.clone())),
        );
    }
    out
}

/// `entry` with its garment and the body it is worn on standing at rest, what
/// its skin is bound to: fitted to a body caught mid-stride, it would be bent
/// by the stride once here and once more by its skin. `None` where some part
/// has no rest.
fn at_rest(entry: &Entry, poses: &Poses) -> Option<Entry> {
    let mut entry = entry.clone();
    entry.fit = entry.fit.at(poses.rest(entry.referent)?);
    let wrap = entry.wrap.as_mut()?;
    for target in &mut wrap.targets {
        target.fit = target.fit.at(poses.rest(target.referent)?);
    }
    if let Some(bind) = &mut wrap.bind {
        bind.frame = poses.rest(bind.root)?;
    }
    Some(entry)
}

/// The garments of one character, `worn` lowest `Order` first, and what they
/// hide of its body.
fn fit_character(
    worn: &[&Entry],
    meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
    surfaces: &HashMap<AssetRef, Arc<Hsr>>,
) -> Wrapped {
    let mut surface: Option<Surface> = None;
    let mut out = Wrapped::default();
    for entry in worn {
        let Some(wrap) = entry.wrap.as_ref() else {
            continue;
        };
        let Some(garment) = meshes.get(&entry.mesh) else {
            continue;
        };
        let model = entry.fit.transform(garment);
        let surface = surface.get_or_insert_with(|| body_surface(wrap, meshes));
        let Some(mut deformed) = deform_over(wrap, model, garment, meshes, surface) else {
            continue;
        };
        if let Some(bind) = wrap.bind {
            deformed = rebound(&deformed, model.inverse() * bind.world() * model);
        }
        let own = garment
            .skin
            .as_ref()
            .filter(|own| names_the_body(wrap, own, meshes));
        let skin = match own {
            Some(own) if !wrap.reskin => {
                Some(faced_skin(wrap, model, &deformed, own, meshes).unwrap_or_else(|| own.clone()))
            }
            _ => lent_skin(wrap, model, &deformed, meshes).or(own.cloned()),
        };
        let mut fitted = rbx_mesh::SkinnedMesh {
            mesh: deformed,
            skin,
        };
        let above = covered(worn, wrap.character, Some(wrap.order), meshes, surfaces);
        let outer = wrap.outer.as_ref().and_then(|(cage, _)| meshes.get(cage));
        if let (Some(hsr), Some(outer)) = (wrap.hsr.as_ref().and_then(|h| h.get(surfaces)), outer) {
            fitted = hsr::cull(&fitted, &hsr.hidden(outer, &above));
        }
        out.garments
            .insert(entry.referent, (key(entry.referent), Arc::new(fitted)));
    }
    // The body, under every layer.
    if let Some(wrap) = worn.iter().find_map(|e| e.wrap.as_ref()) {
        let all = covered(worn, wrap.character, None, meshes, surfaces);
        for target in &wrap.targets {
            let (Some(hsr), Some(cage)) = (
                target.hsr.as_ref().and_then(|h| h.get(surfaces)),
                meshes.get(&target.cage),
            ) else {
                continue;
            };
            let hidden = hsr.hidden(cage, &all);
            if hidden.contains(&true) {
                out.hidden.insert(target.referent, hidden);
            }
        }
    }
    out
}

/// The template UVs the layers worn on `character` cover: those above
/// `order`, or all of them for the body.
fn covered(
    worn: &[&Entry],
    character: Ref,
    order: Option<f32>,
    meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
    surfaces: &HashMap<AssetRef, Arc<Hsr>>,
) -> HashSet<Key> {
    worn.iter()
        .filter_map(|e| e.wrap.as_ref())
        .filter(|w| w.character == character && order.is_none_or(|o| w.order > o))
        .filter_map(|w| Some((w.hsr.as_ref()?.get(surfaces)?, meshes.get(&w.reference)?)))
        .flat_map(|(hsr, inner)| hsr.covered(inner).collect::<Vec<_>>())
        .collect()
}

/// `garment` moved by `by`, in its own mesh space: the fitted garment as
/// `BindOffset` moves it.
fn rebound(garment: &rbx_mesh::Mesh, by: Mat4) -> rbx_mesh::Mesh {
    let mut out = garment.clone();
    for vertex in &mut out.vertices {
        vertex.position = by.transform_point3(Vec3::from(vertex.position)).to_array();
        vertex.normal = by
            .transform_vector3(Vec3::from(vertex.normal))
            .normalize_or_zero()
            .to_array();
    }
    out
}

/// The body's cages as the surface the first layer is worn over.
fn body_surface(wrap: &Wrap, meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>) -> Surface {
    let mut surface = Surface::default();
    for target in &wrap.targets {
        // A part whose mesh or cage didn't load (a head behind
        // authentication) leaves a hole, not a bare body.
        let (Some(cage), Some(part)) = (meshes.get(&target.cage), meshes.get(&target.mesh)) else {
            continue;
        };
        let to_world = target.fit.transform(part) * target.origin;
        surface.lay(&world_cage(cage, to_world));
    }
    surface
}

fn world_cage(cage: &rbx_mesh::Mesh, to_world: Mat4) -> WorldCage<'_> {
    WorldCage {
        positions: cage
            .vertices
            .iter()
            .map(|v| to_world.transform_point3(Vec3::from(v.position)))
            .collect(),
        mesh: cage,
    }
}

/// The garment fitted over `surface` by its cages, then its outer cage laid
/// over `surface` for the layer above. Falls back to [`deform`] when the
/// inner cage does not pair with the surface.
fn deform_over(
    wrap: &Wrap,
    model: Mat4,
    garment: &rbx_mesh::Mesh,
    meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
    surface: &mut Surface,
) -> Option<rbx_mesh::Mesh> {
    let reference = meshes.get(&wrap.reference)?;
    let inner = world_cage(reference, model * wrap.origin);
    let Some(map) = CageMap::pair(&inner, surface) else {
        return deform(wrap, model, garment, meshes);
    };
    let back = model.inverse();
    let lift = LIFT * (wrap.order + 1.0);
    let mut out = garment.clone();
    for vertex in &mut out.vertices {
        let at = model.transform_point3(Vec3::from(vertex.position));
        let normal = model
            .transform_vector3(Vec3::from(vertex.normal))
            .normalize_or_zero();
        let (moved, turned) = map.carry(at, normal);
        vertex.position = back.transform_point3(moved + turned * lift).to_array();
        vertex.normal = back
            .transform_vector3(turned)
            .normalize_or_zero()
            .to_array();
    }
    if let Some((cage, origin)) = &wrap.outer {
        if let Some(outer) = meshes.get(cage) {
            let mut laid = world_cage(outer, model * *origin);
            for p in &mut laid.positions {
                *p = map.carry(*p, Vec3::ZERO).0;
            }
            surface.lay(&laid);
        }
    }
    Some(out)
}

/// Every body cage vertex where the wrap lays it, with the target it is
/// from; `None` until every cage and body mesh has arrived.
fn body(
    wrap: &Wrap,
    meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
) -> Option<(Vec<Vec3>, Vec<u16>)> {
    let (mut points, mut owners) = (Vec::new(), Vec::new());
    for (index, target) in wrap.targets.iter().enumerate() {
        // A part whose mesh or cage didn't load (a head behind
        // authentication) leaves a hole, not a bare body.
        let (Some(cage), Some(part)) = (meshes.get(&target.cage), meshes.get(&target.mesh)) else {
            continue;
        };
        let to_world = target.fit.transform(part) * target.origin;
        points.extend(
            cage.vertices
                .iter()
                .map(|v| to_world.transform_point3(Vec3::from(v.position))),
        );
        owners.resize(points.len(), index as u16);
    }
    Some((points, owners))
}

/// Whether a bone of `skin` is named after a body part the garment wraps,
/// or after a face bone of the dynamic head it is worn on.
fn names_the_body(
    wrap: &Wrap,
    skin: &rbx_mesh::Skin,
    meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
) -> bool {
    let face = Face::of(wrap, meshes);
    skin.bones.iter().any(|bone| {
        wrap.targets.iter().any(|target| target.part == bone.name)
            || face.as_ref().is_some_and(|face| face.names(&bone.name))
    })
}

/// The dynamic head among a wrap's targets, as [`lent_skin`] reads it: its
/// vertices where they stand and whose bones they follow.
struct Face<'a> {
    /// The head's index among the wrap's targets, its bone in a lent skin.
    owner: u16,
    skin: &'a rbx_mesh::Skin,
    /// Per bone of `skin`, whether the face moves it.
    moved: Vec<bool>,
    points: Vec<Vec3>,
}

impl<'a> Face<'a> {
    fn of(wrap: &Wrap, meshes: &'a HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>) -> Option<Self> {
        wrap.targets.iter().enumerate().find_map(|(owner, target)| {
            let mesh = meshes.get(&target.mesh)?;
            let skin = mesh.skin.as_ref()?;
            skin.facs.as_ref()?;
            let to_world = target.fit.transform(mesh);
            Some(Face {
                owner: u16::try_from(owner).ok()?,
                skin,
                moved: skin.face_bones(),
                points: mesh
                    .vertices
                    .iter()
                    .map(|v| to_world.transform_point3(Vec3::from(v.position)))
                    .collect(),
            })
        })
    }

    /// Whether `name` is a bone the face moves.
    fn names(&self, name: &str) -> bool {
        self.skin
            .bones
            .iter()
            .zip(&self.moved)
            .any(|(bone, moved)| *moved && bone.name == name)
    }

    /// The bones of a skin lent over this head, after the wrap's parts:
    /// per bone of the head's skin its index there (a face bone gets one
    /// of its own, a bone named after a wrapped part that part's, any
    /// other the head's), and the face bones' names in order.
    fn bones(&self, wrap: &Wrap) -> (Vec<u16>, Vec<&'a str>) {
        let mut names = Vec::new();
        let slots = self
            .skin
            .bones
            .iter()
            .zip(&self.moved)
            .map(|(bone, moved)| {
                let part = wrap.targets.iter().position(|t| t.part == bone.name);
                match (part, moved) {
                    (Some(part), _) => part as u16,
                    (None, true) => {
                        names.push(bone.name.as_str());
                        (wrap.targets.len() + names.len() - 1) as u16
                    }
                    (None, false) => self.owner,
                }
            })
            .collect();
        (slots, names)
    }

    /// Shares `weight` of a vertex at `at` among the bones (through
    /// `slots`) of the [`BLEND`] head vertices nearest it, by inverse
    /// square distance; all of it goes to `rest` when none has a bone.
    fn share(&self, at: Vec3, weight: f32, slots: &[u16], rest: u16, into: &mut Vec<(u16, f32)>) {
        let mut near = [(f32::INFINITY, 0usize); BLEND];
        for (index, point) in self.points.iter().enumerate() {
            let d = point.distance_squared(at);
            if d < near[BLEND - 1].0 {
                near[BLEND - 1] = (d, index);
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
        }
        let mut shares: Vec<(u16, f32)> = Vec::new();
        for (d, index) in near.iter().filter(|(d, _)| d.is_finite()) {
            let Some(influences) = self.skin.influences.get(*index) else {
                continue;
            };
            for (bone, w) in influences.iter() {
                let Some(&slot) = slots.get(usize::from(bone)) else {
                    continue;
                };
                add(&mut shares, slot, w / (d + 1e-6));
            }
        }
        let total: f32 = shares.iter().map(|(_, w)| w).sum();
        if total <= 0.0 {
            return add(into, rest, weight);
        }
        for (slot, w) in shares {
            add(into, slot, weight * w / total);
        }
    }
}

fn add(weights: &mut Vec<(u16, f32)>, bone: u16, weight: f32) {
    match weights.iter_mut().find(|(held, _)| *held == bone) {
        Some((_, held)) => *held += weight,
        None => weights.push((bone, weight)),
    }
}

fn lent_bone(name: &str) -> rbx_mesh::Bone {
    rbx_mesh::Bone {
        name: name.to_owned(),
        parent: None,
        lod_parent: None,
        culling: 0.0,
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        position: [0.0; 3],
    }
}

/// An influence holds four bones: the heaviest of `weights`, summing to 1.
fn heaviest(mut weights: Vec<(u16, f32)>) -> rbx_mesh::Influences {
    weights.sort_by(|a, b| b.1.total_cmp(&a.1));
    weights.truncate(4);
    let total: f32 = weights.iter().map(|(_, w)| w).sum();
    let mut influence = rbx_mesh::Influences {
        bones: [0; 4],
        weights: [0.0; 4],
    };
    for (slot, (bone, weight)) in weights.into_iter().enumerate() {
        influence.bones[slot] = bone;
        influence.weights[slot] = weight / total;
    }
    influence
}

/// A garment's own skin on a dynamic head whose face bones it doesn't name,
/// made to follow that face: what a vertex gives the head's bone, or a bone
/// under it that is no body part (catalog brows 14532860329 name
/// `RightInnerBrow`, the Skeptic head they are worn on `R_brow_A`), is
/// shared among the bones of the head vertices nearest it, as [`lent_skin`]
/// does; the rest of the skin stays as authored. `None` when the head is
/// not dynamic, the skin names its face bones (then it follows them as they
/// are), or no vertex is on the head.
///
/// Studio 0.751 moves such a garment with the face whatever its `AutoSkin`:
/// those brows, loaded `Disabled`, rise and frown with the head. How it
/// gets there is not published; this follows the head's own skinning.
fn faced_skin(
    wrap: &Wrap,
    model: Mat4,
    wrapped: &rbx_mesh::Mesh,
    own: &rbx_mesh::Skin,
    meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
) -> Option<rbx_mesh::Skin> {
    let face = Face::of(wrap, meshes)?;
    if own.bones.iter().any(|bone| face.names(&bone.name)) {
        return None;
    }
    let head = wrap.targets.get(usize::from(face.owner))?.part.as_str();
    // Per bone, whether it is the head's or hangs under it short of any
    // other body part.
    let owed: Vec<bool> = (0..own.bones.len())
        .map(|index| {
            let mut at = Some(index);
            for _ in 0..own.bones.len() {
                let Some(bone) = at.and_then(|at| own.bones.get(at)) else {
                    return false;
                };
                if bone.name == head {
                    return true;
                }
                if wrap.targets.iter().any(|t| t.part == bone.name) {
                    return false;
                }
                at = bone.parent.map(usize::from);
            }
            false
        })
        .collect();
    let on_the_head = |influences: &rbx_mesh::Influences| {
        influences
            .iter()
            .any(|(bone, _)| owed.get(usize::from(bone)).copied().unwrap_or(false))
    };
    if !own.influences.iter().any(on_the_head) {
        return None;
    }
    let mut bones = own.bones.clone();
    let rest = match own.bone(head) {
        Some(index) => index,
        None => {
            bones.push(lent_bone(head));
            bones.len() - 1
        }
    };
    let slots: Vec<u16> = (face.skin.bones.iter().zip(&face.moved))
        .map(|(bone, moved)| {
            if *moved {
                bones.push(lent_bone(&bone.name));
                (bones.len() - 1) as u16
            } else {
                rest as u16
            }
        })
        .collect();
    if bones.len() > usize::from(u16::MAX) {
        return None;
    }
    let influences = (wrapped.vertices.iter().zip(&own.influences))
        .map(|(vertex, influences)| {
            if !on_the_head(influences) {
                return *influences;
            }
            let at = model.transform_point3(Vec3::from(vertex.position));
            let mut merged: Vec<(u16, f32)> = Vec::with_capacity(8);
            for (bone, weight) in influences.iter() {
                if owed[usize::from(bone)] {
                    face.share(at, weight, &slots, rest as u16, &mut merged);
                } else {
                    add(&mut merged, bone, weight);
                }
            }
            heaviest(merged)
        })
        .collect();
    Some(rbx_mesh::Skin {
        bones,
        subsets: Vec::new(),
        envelopes: Vec::new(),
        influences,
        facs: None,
    })
}

/// A skin for a garment without one of its own, the way Roblox's automatic
/// skinning transfer makes one
/// (<https://create.roblox.com/docs/avatar/automatic-skinning-transfer>):
/// each wrapped vertex takes the parts of the [`BLEND`] body cage vertices
/// nearest it, by inverse square distance, one bone per wrapped body part
/// (bound at the identity, which the rig's binding cancels out anyway).
///
/// On a dynamic head, what a vertex owes the head is shared again among the
/// bones of the head vertices nearest it, face bones included, so the
/// garment follows the face through the head's own skinning (see
/// `skinned::Rig::garment`). The weights Roblox's transfer gives are not
/// published; the `RBX_Leader`/`RBX_Follower` joints it documents are not
/// read.
fn lent_skin(
    wrap: &Wrap,
    model: Mat4,
    wrapped: &rbx_mesh::Mesh,
    meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
) -> Option<rbx_mesh::Skin> {
    let (body, owners) = body(wrap, meshes)?;
    if body.is_empty() || wrap.targets.len() > usize::from(u16::MAX) {
        return None;
    }
    let face = Face::of(wrap, meshes);
    let (slots, face_bones) = face
        .as_ref()
        .map(|face| face.bones(wrap))
        .unwrap_or_default();
    let influences = wrapped
        .vertices
        .iter()
        .map(|vertex| {
            let at = model.transform_point3(Vec3::from(vertex.position));
            let mut near = [(f32::INFINITY, 0u16); BLEND];
            for (point, &owner) in body.iter().zip(&owners) {
                let d = point.distance_squared(at);
                if d < near[BLEND - 1].0 {
                    near[BLEND - 1] = (d, owner);
                    near.sort_by(|a, b| a.0.total_cmp(&b.0));
                }
            }
            let mut parts: Vec<(u16, f32)> = Vec::with_capacity(BLEND);
            for (d, owner) in near.iter().filter(|(d, _)| d.is_finite()) {
                add(&mut parts, *owner, 1.0 / (d + 1e-6));
            }
            let mut merged: Vec<(u16, f32)> = Vec::with_capacity(BLEND);
            for (owner, weight) in parts {
                match &face {
                    Some(face) if face.owner == owner => {
                        face.share(at, weight, &slots, face.owner, &mut merged);
                    }
                    _ => add(&mut merged, owner, weight),
                }
            }
            heaviest(merged)
        })
        .collect();
    Some(rbx_mesh::Skin {
        bones: wrap
            .targets
            .iter()
            .map(|target| target.part.as_str())
            .chain(face_bones)
            .map(lent_bone)
            .collect(),
        subsets: Vec::new(),
        envelopes: Vec::new(),
        influences,
        facs: None,
    })
}

mod cage_map;
mod hsr;
pub(super) mod kept;
mod nearest;

#[cfg(test)]
#[path = "wrap/tests.rs"]
mod tests;
