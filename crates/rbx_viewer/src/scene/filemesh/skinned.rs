//! Skinned `MeshPart`s deformed live by the parts their bones are named
//! after.
//!
//! Roblox binds a mesh bone to the part (or `Bone`) of the same name in the
//! character, so a skinned R15 body part follows its own part and bends at the
//! joints into its neighbours. Here a bone binds to a part **among the
//! `MeshPart`'s siblings in its `Model`**, matched by `Name`; a bone that
//! names none stays at its bind pose.
//!
//! A rig binds wherever its mesh part comes from, the place as opened, a
//! patch inserting it later (the auto-rigger swaps its whole `Model` on every
//! edit), or a mesh streaming in after either, and binds again whenever its
//! `MeshId`, `Size` or model changes, or a part in that model arrives,
//! leaves or is renamed (see [`bind`]).
//!
//! # Convention
//!
//! A bone's stored CFrame `bind_b` is its bind pose in the mesh's native
//! space: relative to the part, unrotated, before the `Size`/`InitialSize`
//! fit scale `S` (see [`super::Fit::transform`]). The bone's joint frame is
//! `J_b = part_b.CFrame · K_b`, where `K_b` is that part's fixed offset to its
//! joint, taken from the parts' rest frames (see [`Poses`]) so that
//! `J_b` at rest equals `meshPart.CFrame · S·bind_b`:
//!
//! ```text
//! K_b = part_b_rest.CFrame⁻¹ · meshPart_rest.CFrame · S·bind_b
//! ```
//!
//! the translation `o_b` alone when the bind rotation agrees with the two
//! parts' rest orientation (what the auto-rigger writes), the full transform
//! otherwise so a part already turned at rest does not twist its skin. Each
//! bone's skinning matrix, in the part's (scaled) space, is then
//!
//! ```text
//! M_b = meshPart.CFrame⁻¹ · J_b · (S·bind_b)⁻¹
//! ```
//!
//! identity at rest, and in native space `S⁻¹ · M_b · S`, which is what
//! each vertex is blended through: `v' = Σ wᵢ · M_bᵢ · v` (weights
//! renormalized to sum to 1). Normals go through each matrix's
//! inverse-transpose and keep their stored length.
//!
//! The deformed copy is a mesh of its own under [`key`], so the renderer,
//! the hit test and the export all read it like any other derived mesh (see
//! `wrap`); it keeps the source's `bounds`, so its fit never changes with
//! the pose.

use crate::hash::{FastMap, FastSet};
use std::collections::HashMap;
use std::sync::Arc;

use glam::{Mat3, Mat4, Vec3};
use rbx_assets::AssetRef;
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::{Entry, Fit};
use crate::scene::cframe_matrix;

mod face;

/// The derived mesh `referent` draws through while skinned with `asset`.
///
/// Per mesh as well as per part: a rig rebuilt for another `MeshId` gets a
/// key (and so a GPU batch) of its own, so a re-upload in place only ever
/// meets the vertex count it was made for.
pub(crate) fn key(referent: Ref, asset: &AssetRef) -> AssetRef {
    AssetRef::Thumb(format!("skinned-mesh/{referent:?}/{asset:?}"))
}

/// Matrices closer than this to the last ones applied leave the mesh alone.
const EPSILON: f32 = 1e-6;

/// Whether `model` is somewhere a skinned mesh's bones look for parts: a
/// `Model`, but not the world itself.
fn is_rig_model(dom: &WeakDom, database: &ReflectionDatabase, model: Ref) -> bool {
    dom.get(model).is_some_and(|instance| {
        let class = instance.class();
        database.is_subclass_of(class, "Model")
            && !database.is_subclass_of(class, "WorldRoot")
            && class != "Workspace"
    })
}

/// The `Model` a `MeshPart`'s bones look for their parts in: its parent,
/// when that is a `Model` but not the world itself.
pub(super) fn model_of(dom: &WeakDom, database: &ReflectionDatabase, referent: Ref) -> Option<Ref> {
    let parent = dom.parent(referent)?;
    is_rig_model(dom, database, parent).then_some(parent)
}

fn cframe_of(dom: &WeakDom, referent: Ref) -> Option<Mat4> {
    match dom.get(referent)?.properties().get("CFrame") {
        Some(Variant::CFrame(cframe)) => Some(cframe_matrix(cframe)),
        _ => None,
    }
}

fn ref_of(dom: &WeakDom, referent: Ref, property: &str) -> Option<Ref> {
    match dom.get(referent)?.properties().get(property) {
        Some(Variant::Ref(target)) if dom.get(*target).is_some() => Some(*target),
        _ => None,
    }
}

/// The parts skinned meshes can bind to, with their rest and current frames.
///
/// A `Model` is watched from the first time a `MeshPart` in it is planned or
/// patched in, and its child parts are read again whenever one of them
/// arrives, leaves or is renamed (see [`Poses::note`],
/// [`Poses::forget_part`]); a part that only moves costs a lookup.
///
/// A part's rest frame is fixed when it is first read: from the model's
/// animated joints where it hangs off one (see [`joint_rests`]), so a place
/// saved mid-pose still rests where its joints say, otherwise its `CFrame`
/// at that moment, which is rest for a rig inserted the way the
/// auto-rigger inserts one.
#[derive(Default, Clone)]
pub(crate) struct Poses {
    /// Per watched model: its child parts by `Name`, the first of a name (in
    /// child order) winning.
    models: FastMap<Ref, HashMap<String, Ref>>,
    /// Every child part of a watched model: the model and its name.
    members: FastMap<Ref, (Ref, String)>,
    rest: FastMap<Ref, Mat4>,
    /// `CFrame` as of the last edit `track` saw.
    current: FastMap<Ref, Mat4>,
    /// The non-zero `FaceControls` values under each `MeshPart` that has
    /// any (see `face`).
    faces: FastMap<Ref, Vec<(String, f32)>>,
    /// Some tracked part moved since [`super::super::Scene::pose_skins`] ran.
    dirty: bool,
    /// Which: the parts, and the models they are in.
    moved: FastSet<Ref>,
}

impl Poses {
    pub(super) fn plan(dom: &WeakDom, database: &ReflectionDatabase, entries: &[Entry]) -> Self {
        let mut poses = Poses::default();
        let models = entries.iter().filter_map(|entry| entry.model);
        let characters = entries
            .iter()
            .filter_map(|entry| Some(entry.wrap.as_ref()?.character));
        for model in models.chain(characters) {
            if !poses.watches(model) {
                poses.watch(dom, database, model);
            }
        }
        for entry in entries.iter().filter(|entry| entry.wrap.is_some()) {
            poses.follow(dom, entry.referent);
        }
        for entry in entries {
            poses.face(dom, entry.referent);
        }
        poses.dirty = false;
        poses.moved.clear();
        poses
    }

    pub(crate) fn watches(&self, model: Ref) -> bool {
        self.models.contains_key(&model)
    }

    /// (Re-)reads `model`'s child parts, starting to watch it if need be or
    /// letting it go if it is no longer a model with parts. Answers whether
    /// a bone name could now find another part there than before, what
    /// makes the skinned meshes in it bind again.
    pub(crate) fn watch(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        model: Ref,
    ) -> bool {
        let before = self.models.remove(&model);
        let parts: Vec<(Ref, String, Mat4)> = match is_rig_model(dom, database, model) {
            false => Vec::new(),
            true => dom
                .get(model)
                .map(|instance| instance.children())
                .unwrap_or_default()
                .iter()
                .filter_map(|&child| {
                    let instance = dom.get(child)?;
                    database
                        .is_subclass_of(instance.class(), "BasePart")
                        .then_some(())?;
                    Some((child, instance.name().to_owned(), cframe_of(dom, child)?))
                })
                .collect(),
        };
        let leaving: Vec<Ref> = self
            .members
            .iter()
            .filter(|(part, (owner, _))| {
                *owner == model && !parts.iter().any(|(kept, ..)| kept == *part)
            })
            .map(|(part, _)| *part)
            .collect();
        for part in leaving {
            self.drop_member(part);
        }
        if parts.is_empty() {
            return before.is_some_and(|names| !names.is_empty());
        }

        let members: Vec<Ref> = parts.iter().map(|(part, ..)| *part).collect();
        let rests = joint_rests(dom, database, model, &members, &self.rest, Rests::All);
        let mut names = HashMap::new();
        for (part, name, cframe) in parts {
            names.entry(name.clone()).or_insert(part);
            self.members.insert(part, (model, name));
            if self
                .current
                .insert(part, cframe)
                .is_some_and(|held| held != cframe)
            {
                self.moved.insert(model);
                self.dirty = true;
            }
            let rest = rests.get(&part).copied().unwrap_or(cframe);
            self.rest.entry(part).or_insert(rest);
        }
        let changed = before.as_ref() != Some(&names);
        self.models.insert(model, names);
        changed
    }

    /// Keeps `referent`'s membership of the watched models in step with the
    /// DOM, it may have just arrived in one, left one or been renamed,
    /// answering with every model whose bindings that changed. A part whose
    /// model and name stand as they were costs two lookups.
    pub(crate) fn note(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        referent: Ref,
    ) -> Vec<Ref> {
        let before = self
            .members
            .get(&referent)
            .map(|(model, name)| (*model, name.clone()));
        let now = dom.get(referent).and_then(|instance| {
            let parent = dom.parent(referent)?;
            (self.watches(parent) && database.is_subclass_of(instance.class(), "BasePart"))
                .then(|| (parent, instance.name().to_owned()))
        });
        if before == now {
            return Vec::new();
        }
        let mut models: Vec<Ref> = before
            .into_iter()
            .chain(now)
            .map(|(model, _)| model)
            .collect();
        models.dedup();
        models.retain(|&model| self.watch(dom, database, model));
        models
    }

    /// `referent` is gone from the DOM: it binds nothing any more. Answers
    /// with its model when a bone there was bound to it.
    pub(crate) fn forget_part(&mut self, referent: Ref) -> Option<Ref> {
        let (model, name) = self.drop_member(referent)?;
        let names = self.models.get_mut(&model)?;
        if names.get(&name) != Some(&referent) {
            return None;
        }
        names.remove(&name);
        // Another part of the same name takes the bone over; without the DOM
        // to say which comes first among the children, the oldest referent.
        let next = self
            .members
            .iter()
            .filter(|(_, (owner, other))| *owner == model && *other == name)
            .map(|(part, _)| *part)
            .min();
        if let Some(next) = next {
            names.insert(name, next);
        }
        if names.is_empty() {
            self.models.remove(&model);
        }
        Some(model)
    }

    fn drop_member(&mut self, part: Ref) -> Option<(Ref, String)> {
        self.rest.remove(&part);
        self.current.remove(&part);
        self.members.remove(&part)
    }

    /// Starts tracking a layered garment's handle, which is no member of the
    /// character its garment binds in. It rests where its weld to a member
    /// puts it with that member at rest, so a place saved mid-pose still
    /// rests the garment on the body at rest, else where it stands.
    pub(crate) fn follow(&mut self, dom: &WeakDom, handle: Ref) {
        if self.current.contains_key(&handle) {
            return;
        }
        let Some(cframe) = cframe_of(dom, handle) else {
            return;
        };
        let partner = dom
            .get(handle)
            .map(|instance| instance.children())
            .unwrap_or_default()
            .iter()
            .flat_map(|&weld| [ref_of(dom, weld, "Part0"), ref_of(dom, weld, "Part1")])
            .flatten()
            .find(|part| *part != handle && self.members.contains_key(part));
        let rest = partner
            .and_then(|part| Some(*self.rest.get(&part)? * self.current(part)?.inverse() * cframe))
            .unwrap_or(cframe);
        self.current.insert(handle, cframe);
        self.rest.insert(handle, rest);
    }

    /// Notes where `referent` stands now if a skinned mesh could bind to it;
    /// a no-op for every other part.
    pub(crate) fn track(&mut self, dom: &WeakDom, referent: Ref) {
        let Some(held) = self.current.get_mut(&referent) else {
            return;
        };
        if let Some(cframe) = cframe_of(dom, referent) {
            if *held != cframe {
                *held = cframe;
                self.dirty = true;
                self.moved.insert(referent);
                self.moved
                    .extend(self.members.get(&referent).map(|(model, _)| *model));
            }
        }
    }

    /// Whether anything moved since the last call, clearing the flag.
    pub(crate) fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// The parts that moved since the last call, and their models.
    pub(crate) fn take_moved(&mut self) -> FastSet<Ref> {
        std::mem::take(&mut self.moved)
    }

    /// Where `referent` stands at rest, for a part a skin could bind to.
    pub(super) fn rest(&self, referent: Ref) -> Option<Mat4> {
        self.rest.get(&referent).copied()
    }

    fn current(&self, referent: Ref) -> Option<Mat4> {
        self.current.get(&referent).copied()
    }

    /// The watched model whose skins `joint` (a `Motor6D`, `Motor` or
    /// `AnimationConstraint`) holds together.
    pub(crate) fn rig_of(
        &self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        joint: Ref,
    ) -> Option<Ref> {
        let instance = dom.get(joint)?;
        let (one, other) = match instance.class() {
            "AnimationConstraint" => (
                ref_of(dom, joint, "Attachment0").and_then(|a| dom.parent(a)),
                ref_of(dom, joint, "Attachment1").and_then(|a| dom.parent(a)),
            ),
            class if database.is_subclass_of(class, "Motor") => {
                (ref_of(dom, joint, "Part0"), ref_of(dom, joint, "Part1"))
            }
            _ => return None,
        };
        [other, one]
            .into_iter()
            .flatten()
            .find_map(|part| Some(self.members.get(&part)?.0))
    }

    /// Joints of `model` were written:
    /// re-reads the rests of the parts its model's joints drive, the parts
    /// no joint drives keeping theirs. A rest is otherwise fixed once read,
    /// and an edit that turns a part about its centre and its joints with it
    /// (what the auto-rigger's publish does) moves its rest: left stale,
    /// every neighbouring bone would warp the skin at rest. Answers whether
    /// some rest moved, what makes its skinned meshes bind again; a write that leaves every rest where it was (a `Transform`)
    /// costs one walk of the model's joints.
    pub(crate) fn rejoint(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        model: Ref,
    ) -> bool {
        let members: Vec<Ref> = self
            .members
            .iter()
            .filter(|(_, (owner, _))| *owner == model)
            .map(|(part, _)| *part)
            .collect();
        let known: FastMap<Ref, Mat4> = members
            .iter()
            .filter_map(|part| Some((*part, *self.rest.get(part)?)))
            .collect();
        let fresh = joint_rests(dom, database, model, &members, &known, Rests::Undriven);
        let mut moved = false;
        for (part, rest) in fresh {
            let held = self.rest.insert(part, rest);
            moved |= !held.is_some_and(|held| held.abs_diff_eq(rest, 1e-5));
        }
        if moved {
            self.moved.insert(model);
            self.dirty = true;
        }
        moved
    }
}

/// Which rests [`joint_rests`] takes from what is already known.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rests {
    /// Every one it has: a part keeps its rest.
    All,
    /// Only those of the parts no joint drives; the rest are walked again.
    Undriven,
}

/// Rest frames for `members` of `model` read off its animated joints: a
/// `Motor6D` (or `Motor`) rests at `Part1 = Part0 · C0 · C1⁻¹`, an
/// `AnimationConstraint` at `Part1 = Part0 · A0 · A1⁻¹` (its attachments'
/// frames), whatever pose the place was saved in. Walked from every member
/// no joint drives, which rests where it stands (or where `known` already
/// has it); a member the walk never reaches is left out, to rest where it
/// stands. A part keeps a rest it already has, or with [`Rests::Undriven`]
/// only a part no joint drives does.
fn joint_rests(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    model: Ref,
    members: &[Ref],
    known: &FastMap<Ref, Mat4>,
    keep: Rests,
) -> FastMap<Ref, Mat4> {
    let member = |part: Ref| members.contains(&part);
    let mut joints: Vec<(Ref, Ref, Mat4)> = Vec::new();
    for joint in crate::scene::descendants_of(dom, model) {
        let Some(instance) = dom.get(joint) else {
            continue;
        };
        let class = instance.class();
        let edge = if database.is_subclass_of(class, "Motor") {
            (|| {
                let part0 = ref_of(dom, joint, "Part0")?;
                let part1 = ref_of(dom, joint, "Part1")?;
                let c0 = match instance.properties().get("C0") {
                    Some(Variant::CFrame(c)) => cframe_matrix(c),
                    _ => Mat4::IDENTITY,
                };
                let c1 = match instance.properties().get("C1") {
                    Some(Variant::CFrame(c)) => cframe_matrix(c),
                    _ => Mat4::IDENTITY,
                };
                Some((part0, part1, c0 * c1.inverse()))
            })()
        } else if class == "AnimationConstraint" {
            (|| {
                let a0 = ref_of(dom, joint, "Attachment0")?;
                let a1 = ref_of(dom, joint, "Attachment1")?;
                let part0 = dom.parent(a0)?;
                let part1 = dom.parent(a1)?;
                let frame0 = cframe_of(dom, a0).unwrap_or(Mat4::IDENTITY);
                let frame1 = cframe_of(dom, a1).unwrap_or(Mat4::IDENTITY);
                Some((part0, part1, frame0 * frame1.inverse()))
            })()
        } else {
            None
        };
        if let Some((part0, part1, offset)) = edge {
            if member(part0) && member(part1) && part0 != part1 {
                joints.push((part0, part1, offset));
            }
        }
    }

    let mut rests = FastMap::default();
    for &part in members {
        let driven = joints.iter().any(|&(_, part1, _)| part1 == part);
        let kept = match (keep, driven) {
            (Rests::Undriven, true) => None,
            _ => known.get(&part).copied(),
        };
        let rest = kept.or_else(|| match driven {
            true => None,
            false => cframe_of(dom, part),
        });
        if let Some(rest) = rest {
            rests.insert(part, rest);
        }
    }
    // One joint further from the roots each round.
    for _ in 0..joints.len() {
        let mut grew = false;
        for &(part0, part1, offset) in &joints {
            if rests.contains_key(&part1) {
                continue;
            }
            if let Some(&rest0) = rests.get(&part0) {
                rests.insert(part1, rest0 * offset);
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    rests
}

/// One bone bound to what moves it.
#[derive(Clone)]
enum Bound {
    Part {
        part: Ref,
        /// `K_b · (S·bind_b)⁻¹`: everything in `M_b` that does not move.
        tail: Mat4,
    },
    /// A layered garment's bone named after a face bone of the dynamic head
    /// it is worn on (see [`Lender`]): that bone's index in the head's skin.
    Face(usize),
}

/// The dynamic head a layered garment is worn on, which lends it its face.
///
/// Roblox poses a face accessory through the head's own face joints, the
/// ones its skin names or the ones automatic skinning transfer gave it
/// (<https://create.roblox.com/docs/avatar/automatic-skinning-transfer>).
/// Here a garment bone named after a face bone of the head takes that
/// bone's matrix: with `F_b` the head's native-space face matrix (see
/// [`face::palette`]) and `S_h` the head's fit scale, a point of the world
/// moves by
///
/// ```text
/// head.CFrame · S_h · F_b · S_h⁻¹ · head_rest.CFrame⁻¹
/// ```
///
/// which is where the head's own skinning takes the vertices of that bone,
/// so the garment stays on the skin under it whatever the face does, at no
/// cost but one more matrix in its palette.
#[derive(Clone)]
struct Lender {
    head: Ref,
    mesh: Arc<rbx_mesh::SkinnedMesh>,
    /// `S_h`.
    scale: Vec3,
}

/// A skinned instance: where its rest geometry comes from and which part
/// drives each of its bones.
#[derive(Clone)]
pub(crate) struct Rig {
    /// The `MeshId` the rig was built for; an instance that now draws another
    /// mesh is not this rig's any more.
    pub(crate) asset: AssetRef,
    pub(crate) key: AssetRef,
    referent: Ref,
    /// The model its bones were bound in; `None` for a dynamic head on its
    /// own.
    model: Option<Ref>,
    source: Arc<rbx_mesh::SkinnedMesh>,
    /// Per global bone, `None` for one no sibling part is named after.
    bones: Vec<Option<Bound>>,
    /// The fit scale `S` between native and part space.
    scale: Vec3,
    /// The native-space matrices last applied; identity at rest.
    applied: Vec<Mat4>,
    /// Whether this is a layered garment's rig, skinning its wrapped mesh to
    /// the character it is worn on.
    wrapped: bool,
    /// The dynamic head whose face some bones follow, for a garment.
    lender: Option<Lender>,
}

impl Rig {
    /// The rig for `entry` drawing `mesh`, or `None` when the mesh carries no
    /// skin, or no FACS block and either the part is not a `MeshPart` in a
    /// `Model` or no bone names a part there. A dynamic head is rigged
    /// wherever it stands, for its face alone when nothing else binds.
    pub(super) fn of(
        entry: &Entry,
        mesh: &Arc<rbx_mesh::SkinnedMesh>,
        poses: &Poses,
    ) -> Option<Rig> {
        let model = entry.model;
        if model.is_none() && !has_face(mesh) {
            return None;
        }
        let key = key(entry.referent, &entry.mesh);
        let scale = fit_scale(&entry.fit, mesh);
        Rig::build(entry, model, key, mesh, scale, None, poses)
    }

    /// The rig of a layered garment `entry` whose mesh `garment` wrapped as
    /// `wrapped` (skinned by [`super::wrap::derive`]): its bones bind to the
    /// parts of the character it is worn on, relative to the handle, and to
    /// the face of its dynamic head (see [`Lender`]), whose mesh is looked
    /// up in `meshes`.
    pub(super) fn garment(
        entry: &Entry,
        garment: &rbx_mesh::Mesh,
        wrapped: &Arc<rbx_mesh::SkinnedMesh>,
        meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
        poses: &Poses,
    ) -> Option<Rig> {
        let wrap = entry.wrap.as_ref()?;
        let model = Some(wrap.character);
        let key = key(entry.referent, &super::wrap::key(entry.referent));
        let lender = wrap.head(meshes).map(|(head, mesh, fit)| Lender {
            head,
            mesh: mesh.clone(),
            scale: fit_scale(&fit, mesh),
        });
        let mut rig = Rig::build(
            entry,
            model,
            key,
            wrapped,
            fit_scale(&entry.fit, garment),
            lender,
            poses,
        )?;
        rig.wrapped = true;
        Some(rig)
    }

    fn build(
        entry: &Entry,
        model: Option<Ref>,
        key: AssetRef,
        mesh: &Arc<rbx_mesh::SkinnedMesh>,
        scale: Vec3,
        lender: Option<Lender>,
        poses: &Poses,
    ) -> Option<Rig> {
        let skin = mesh.skin.as_ref()?;
        let Fit::Part { .. } = entry.fit else {
            return None;
        };
        let names = model.and_then(|model| poses.models.get(&model));
        let mesh_rest = poses.rest.get(&entry.referent).copied();
        let to_part = Mat4::from_scale(scale);

        // The head's face bones by name, the first of a name winning.
        let face_bones: HashMap<&str, usize> = lender
            .iter()
            .filter_map(|lender| lender.mesh.skin.as_ref())
            .flat_map(|head| {
                let moved = head.face_bones();
                head.bones
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(move |(index, _)| moved[*index])
                    .map(|(index, bone)| (bone.name.as_str(), index))
            })
            .collect();
        let bones: Vec<Option<Bound>> = skin
            .bones
            .iter()
            .map(|bone| {
                let Some(&part) = names.and_then(|names| names.get(&bone.name)) else {
                    return face_bones.get(bone.name.as_str()).copied().map(Bound::Face);
                };
                let (part_rest, mesh_rest) = (*poses.rest.get(&part)?, mesh_rest?);
                let bind = to_part * bone_matrix(bone) * to_part.inverse();
                // The bind position scaled into part space, its rotation kept.
                let offset = part_rest.inverse() * mesh_rest * bind;
                Some(Bound::Part {
                    part,
                    tail: offset * bind.inverse(),
                })
            })
            .collect();
        if bones.iter().all(Option::is_none) && !has_face(mesh) {
            return None;
        }
        let lender = lender.filter(|_| bones.iter().any(|b| matches!(b, Some(Bound::Face(_)))));
        Some(Rig {
            asset: entry.mesh.clone(),
            key,
            referent: entry.referent,
            model,
            source: mesh.clone(),
            applied: vec![Mat4::IDENTITY; bones.len()],
            bones,
            scale,
            wrapped: false,
            lender,
        })
    }

    /// Whether this rig is still the one `entry` would get skinning `source`
    /// (its mesh, or its wrapped mesh), fitted as its own mesh `own`: the
    /// same mesh, in the same model, at the same fit scale.
    fn fits(
        &self,
        entry: &Entry,
        source: &Arc<rbx_mesh::SkinnedMesh>,
        own: &rbx_mesh::Mesh,
    ) -> bool {
        let model = match &entry.wrap {
            Some(wrap) => Some(wrap.character),
            None => entry.model,
        };
        Arc::ptr_eq(&self.source, source)
            && self.asset == entry.mesh
            && self.wrapped == entry.wrap.is_some()
            && self.model == model
            && self.scale.abs_diff_eq(fit_scale(&entry.fit, own), 1e-6)
    }

    /// Whether this is a layered garment's rig (see [`Rig::garment`]).
    pub(crate) fn wraps(&self) -> bool {
        self.wrapped
    }

    /// The native-space skinning matrix of every bone for the pose in
    /// `poses`.
    /// A face posed by `FaceControls` goes first, in the rest pose, then
    /// the body pose carries it.
    fn palette(&self, poses: &Poses) -> Vec<Mat4> {
        let mut body = self.body_palette(poses);
        let face = self
            .source
            .skin
            .as_ref()
            .and_then(|skin| face::palette(skin, &poses.face_of(self.referent)));
        for (matrix, face) in body.iter_mut().zip(face.into_iter().flatten()) {
            *matrix *= face;
        }
        body
    }

    fn body_palette(&self, poses: &Poses) -> Vec<Mat4> {
        let Some(mesh) = poses.current(self.referent) else {
            return vec![Mat4::IDENTITY; self.bones.len()];
        };
        let mesh_inverse = mesh.inverse();
        let to_part = Mat4::from_scale(self.scale);
        let to_native = to_part.inverse();
        let lent = self.lent(poses);
        self.bones
            .iter()
            .map(|bone| match bone {
                Some(Bound::Part { part, tail }) => match poses.current(*part) {
                    Some(part) => to_native * mesh_inverse * part * *tail * to_part,
                    None => Mat4::IDENTITY,
                },
                Some(Bound::Face(index)) => match &lent {
                    Some((before, face, after)) => {
                        let face = face.as_ref().and_then(|face| face.get(*index));
                        to_native
                            * mesh_inverse
                            * *before
                            * face.copied().unwrap_or(Mat4::IDENTITY)
                            * *after
                            * to_part
                    }
                    None => Mat4::IDENTITY,
                },
                None => Mat4::IDENTITY,
            })
            .collect()
    }

    /// What the bones following the lender's face are posed through:
    /// `head.CFrame · S_h`, the head's face palette (`None` at rest) and
    /// `S_h⁻¹ · head_rest.CFrame⁻¹ · garment_rest.CFrame`.
    fn lent(&self, poses: &Poses) -> Option<(Mat4, Option<Vec<Mat4>>, Mat4)> {
        let lender = self.lender.as_ref()?;
        let head = poses.current(lender.head)?;
        let head_rest = poses.rest.get(&lender.head)?;
        let rest = poses.rest.get(&self.referent)?;
        let scale = Mat4::from_scale(lender.scale);
        let face = lender
            .mesh
            .skin
            .as_ref()
            .and_then(|skin| face::palette(skin, &poses.face_of(lender.head)));
        Some((
            head * scale,
            face,
            scale.inverse() * head_rest.inverse() * *rest,
        ))
    }

    /// Takes up the pose in `poses`: whether any bone moved since the pose
    /// last applied. Only the matrices are computed; [`Rig::posed`] deforms.
    /// Whether something it is bent by is among `moved` (see
    /// [`Poses::take_moved`]). A garment also follows a body and a face that
    /// are not its own, and is always looked at.
    pub(crate) fn follows(&self, moved: &FastSet<Ref>) -> bool {
        self.wrapped
            || self.lender.is_some()
            || moved.contains(&self.referent)
            || self.model.is_some_and(|model| moved.contains(&model))
    }

    pub(crate) fn repose(&mut self, poses: &Poses) -> bool {
        let palette = self.palette(poses);
        let same = palette
            .iter()
            .zip(&self.applied)
            .all(|(a, b)| a.abs_diff_eq(*b, EPSILON));
        if same {
            return false;
        }
        self.applied = palette;
        true
    }

    /// The deformed mesh for the pose last applied, deformed on the CPU,
    /// the source itself, bit for bit, at rest.
    pub(crate) fn posed(&self) -> Arc<rbx_mesh::SkinnedMesh> {
        let at_rest = self
            .applied
            .iter()
            .all(|matrix| matrix.abs_diff_eq(Mat4::IDENTITY, EPSILON));
        match at_rest {
            true => self.source.clone(),
            false => Arc::new(deform(&self.source, &self.applied).into()),
        }
    }

    /// The deformed mesh for the pose in `poses`, or `None` when it is the
    /// one last applied.
    pub(crate) fn pose(&mut self, poses: &Poses) -> Option<Arc<rbx_mesh::SkinnedMesh>> {
        self.repose(poses).then(|| self.posed())
    }

    /// The rest geometry and skin the GPU deforms from.
    pub(crate) fn source(&self) -> &Arc<rbx_mesh::SkinnedMesh> {
        &self.source
    }

    /// The native-space matrix of every global bone for the pose last
    /// applied, what [`deform`] takes.
    pub(crate) fn applied(&self) -> &[Mat4] {
        &self.applied
    }
}

/// What [`bind`] did.
#[derive(Default)]
pub(crate) struct Binding {
    /// Models first watched for this entry, whose other mesh parts may now
    /// bind too.
    pub(crate) models: Vec<Ref>,
    /// The derived mesh (re)built, whose GPU copy is now stale.
    pub(crate) key: Option<AssetRef>,
}

/// Brings the rig of `entry`'s part in step with the entry as just
/// re-planned off the DOM: built where its skinned mesh has landed and its
/// bones find parts, rebuilt when anything it was built from changed (or
/// `stale` says the parts of its model did), dropped otherwise. The new rig
/// starts out in the current pose.
pub(in crate::scene) fn bind(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    poses: &mut Poses,
    resolved: &mut super::Resolved,
    entry: &Entry,
    stale: bool,
) -> Binding {
    let mut bound = Binding::default();
    let character = entry.wrap.as_ref().map(|wrap| wrap.character);
    if let Some(model) = entry.model.or(character) {
        if !poses.watches(model) && poses.watch(dom, database, model) {
            bound.models.push(model);
        }
    }
    let referent = entry.referent;
    if character.is_some() {
        poses.follow(dom, referent);
    }
    let Some(own) = resolved.meshes.get(&entry.mesh).cloned() else {
        resolved.drop_rig(referent);
        return bound;
    };
    // A garment skins the mesh its wrap made, once that has been made.
    let mesh = match character {
        Some(_) => match resolved.meshes.get(&super::wrap::key(referent)) {
            Some(wrapped) => wrapped.clone(),
            None => {
                resolved.drop_rig(referent);
                return bound;
            }
        },
        None => own.clone(),
    };
    let current = resolved.rigs.get(&referent);
    if !stale && current.is_some_and(|rig| rig.fits(entry, &mesh, &own)) {
        return bound;
    }
    resolved.drop_rig(referent);
    poses.face(dom, referent);
    let rig = match character {
        Some(_) => Rig::garment(entry, &own, &mesh, &resolved.meshes, poses),
        None => Rig::of(entry, &mesh, poses),
    };
    let Some(mut rig) = rig else {
        return bound;
    };
    // On the GPU path the rest mesh stays under the key and the renderer
    // deforms it from the rig's matrices.
    let posed = match resolved.skins_on_gpu {
        true => {
            rig.repose(poses);
            mesh
        }
        false => rig.pose(poses).unwrap_or(mesh),
    };
    resolved.meshes.insert(rig.key.clone(), posed);
    bound.key = Some(rig.key.clone());
    resolved.rigs.insert(referent, rig);
    bound
}

fn has_face(mesh: &rbx_mesh::SkinnedMesh) -> bool {
    mesh.skin.as_ref().is_some_and(|skin| skin.facs.is_some())
}

/// `S`: how [`Fit::transform`] scales native geometry into part space.
fn fit_scale(fit: &Fit, mesh: &rbx_mesh::Mesh) -> Vec3 {
    // The scale column lengths of an otherwise rigid transform.
    let model = fit.transform(mesh);
    Vec3::new(
        model.x_axis.truncate().length(),
        model.y_axis.truncate().length(),
        model.z_axis.truncate().length(),
    )
    .max(Vec3::splat(f32::EPSILON))
}

/// A bone's stored CFrame as a matrix: rotation row-major, then position.
pub(crate) fn bone_matrix(bone: &rbx_mesh::Bone) -> Mat4 {
    let r = bone.rotation;
    let p = bone.position;
    Mat4::from_cols(
        glam::Vec4::new(r[0], r[3], r[6], 0.0),
        glam::Vec4::new(r[1], r[4], r[7], 0.0),
        glam::Vec4::new(r[2], r[5], r[8], 0.0),
        glam::Vec4::new(p[0], p[1], p[2], 1.0),
    )
}

/// Linear-blend skinning of `source` through `palette` (one matrix per global
/// bone). Positions are blended; normals are blended through each matrix's
/// inverse-transpose and keep their stored length. A vertex with no
/// influence, or no skin entry at all, is left where it is.
pub(crate) fn deform(source: &rbx_mesh::SkinnedMesh, palette: &[Mat4]) -> rbx_mesh::Mesh {
    let mut mesh = source.mesh.clone();
    let Some(skin) = &source.skin else {
        return mesh;
    };
    let normals: Vec<Mat3> = palette
        .iter()
        .map(|m| Mat3::from_mat4(*m).inverse().transpose())
        .collect();
    for (vertex, influences) in mesh.vertices.iter_mut().zip(&skin.influences) {
        let total: f32 = influences.iter().map(|(_, w)| w).sum();
        if total <= 0.0 {
            continue;
        }
        let position = Vec3::from(vertex.position);
        let normal = Vec3::from(vertex.normal);
        let (mut p, mut n) = (Vec3::ZERO, Vec3::ZERO);
        for (bone, weight) in influences.iter() {
            let bone = bone as usize;
            let (Some(matrix), Some(normal_matrix)) = (palette.get(bone), normals.get(bone)) else {
                // A bone past the palette is a bone at rest.
                p += position * weight;
                n += normal * weight;
                continue;
            };
            p += matrix.transform_point3(position) * weight;
            n += *normal_matrix * normal * weight;
        }
        vertex.position = (p / total).to_array();
        let length = normal.length();
        vertex.normal = match n.try_normalize() {
            Some(unit) => (unit * length).to_array(),
            None => vertex.normal,
        };
    }
    mesh
}

#[cfg(test)]
#[path = "skinned/tests.rs"]
mod tests;
