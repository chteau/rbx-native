//! A part or a joint as physics reads it from the DOM.

use std::f64::consts::PI;
use std::sync::Arc;

use rapier3d::prelude::*;
use rbx_dom::{CFrameData, Instance, PhysicalProperties, Ref, Variant, Vector3Data};
use rbx_reflection::ReflectionDatabase;

/// `Enum.Material.Plastic`, what a part with no material reads as.
pub(crate) const PLASTIC: [f32; 5] = [0.7, 0.3, 0.5, 1.0, 1.0];

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Block,
    Ball,
    /// Along the part's X axis, as Roblox's cylinder is.
    Cylinder,
    Wedge,
    CornerWedge,
    /// A `MeshPart`: collides per its `CollisionFidelity`, see `mesh.rs`.
    Mesh,
    /// A union's convex pieces, in its space as made, and the size it was
    /// made at (`union.rs`).
    Union(Arc<Vec<super::union::Hull>>, Vector3Data),
    /// A union carved here (or saved with a carved mesh and no convex
    /// pieces): collides like a `MeshPart` per its `CollisionFidelity`, and
    /// weighs its real volume. The mesh's volume, centroid and extent.
    Operation {
        volume: f64,
        centroid: [f64; 3],
        extent: [f64; 3],
    },
}

/// The mesh of the head every unset avatar wears, and how much of its box
/// it weighs: 0.69443 in Studio 0.751 at any size, renamed or out of its
/// character, where a bought head and the block limbs weigh their whole box.
const BLOCK_HEAD: (&str, f64) = ("123480233606534", 0.69443);

pub(crate) struct PartData {
    pub(crate) referent: Ref,
    pub(super) shape: Shape,
    pub(crate) size: Vector3Data,
    pub(crate) cframe: CFrameData,
    pub(super) anchored: bool,
    pub(crate) can_query: bool,
    pub(crate) can_collide: bool,
    pub(super) can_touch: bool,
    pub(super) massless: bool,
    /// An accessory a character holds: weighs nothing, even alone.
    pub(super) worn: bool,
    pub(crate) collision_group: String,
    /// Density, friction, elasticity, friction weight, elasticity weight.
    pub(super) physics: [f32; 5],
    /// `MeshPart.MeshId` and the name of its `CollisionFidelity`.
    pub(super) mesh_id: String,
    pub(super) fidelity: String,
    pub(super) linear_velocity: Vector3Data,
    pub(super) angular_velocity: Vector3Data,
}

fn read<'a>(
    db: &'a ReflectionDatabase,
    instance: &'a Instance,
    name: &'a str,
) -> Option<&'a Variant> {
    db.stored_or_default(instance, name).map(|(_, v)| v)
}

fn flag(db: &ReflectionDatabase, instance: &Instance, name: &str, default: bool) -> bool {
    match read(db, instance, name) {
        Some(Variant::Bool(on)) => *on,
        _ => default,
    }
}

fn vector(db: &ReflectionDatabase, instance: &Instance, names: &[&str]) -> Vector3Data {
    names
        .iter()
        .find_map(|name| match read(db, instance, name) {
            Some(Variant::Vector3(v)) => Some(*v),
            _ => None,
        })
        .unwrap_or(Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        })
}

impl PartData {
    /// [`PartData::read`], and what the part is to the instances around it.
    pub(super) fn read_in(
        dom: &rbx_dom::WeakDom,
        db: &ReflectionDatabase,
        part: Ref,
    ) -> Option<PartData> {
        let mut data = PartData::read(db, dom.get(part)?)?;
        data.worn = crate::accessories::is_worn(dom, db, part);
        data.massless |= data.worn;
        if let Some(custom) = rbx_lua::variant_physics(dom, db, part) {
            data.physics = values(&custom).unwrap_or(data.physics);
        }
        Some(data)
    }

    pub(crate) fn read(db: &ReflectionDatabase, instance: &Instance) -> Option<PartData> {
        Some(PartData {
            anchored: flag(db, instance, "Anchored", false),
            can_touch: flag(db, instance, "CanTouch", true),
            massless: flag(db, instance, "Massless", false),
            physics: physics(db, instance),
            linear_velocity: vector(db, instance, &["AssemblyLinearVelocity", "Velocity"]),
            angular_velocity: vector(db, instance, &["AssemblyAngularVelocity", "RotVelocity"]),
            ..PartData::read_solid(db, instance)?
        })
    }

    /// Only what a query needs: where the part is, its shape and what may
    /// hit it. A script's first raycast reads every part of the place, and
    /// waits for it.
    pub(crate) fn read_solid(db: &ReflectionDatabase, instance: &Instance) -> Option<PartData> {
        let class = instance.class();
        // Terrain is a BasePart with voxels, not a shape: not simulated yet.
        if !db.is_subclass_of(class, "BasePart") || class == "Terrain" {
            return None;
        }
        let shape = match class {
            "WedgePart" => Shape::Wedge,
            "CornerWedgePart" => Shape::CornerWedge,
            "MeshPart" => Shape::Mesh,
            _ if db.is_subclass_of(class, "PartOperation") => {
                let hulls = match (
                    read(db, instance, "PhysicalConfigData"),
                    read(db, instance, "InitialSize"),
                ) {
                    (Some(Variant::Unknown { raw, .. }), Some(Variant::Vector3(made))) => {
                        super::union::hulls(raw).map(|hulls| (hulls, *made))
                    }
                    _ => None,
                };
                match hulls {
                    Some((hulls, made)) => Shape::Union(hulls, made),
                    None => match super::mesh::operation(instance.referent(), instance) {
                        Some(geometry) => {
                            let (volume, centroid, extent) = geometry.mass();
                            Shape::Operation {
                                volume,
                                centroid,
                                extent,
                            }
                        }
                        None => Shape::Block,
                    },
                }
            }
            _ if db.is_subclass_of(class, "Part") => match read(db, instance, "Shape") {
                Some(Variant::Enum(0)) => Shape::Ball,
                Some(Variant::Enum(2)) => Shape::Cylinder,
                Some(Variant::Enum(3)) => Shape::Wedge,
                Some(Variant::Enum(4)) => Shape::CornerWedge,
                // Capsule (5): Studio 0.750 still treats it as its Block
                // ("PartType.Capsule is not available yet"), mass and
                // queries included.
                _ => Shape::Block,
            },
            _ => Shape::Block,
        };
        let still = Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        let cframe = match read(db, instance, "CFrame") {
            Some(Variant::CFrame(cf)) => *cf,
            _ => return None,
        };
        let collision_group = match read(db, instance, "CollisionGroup") {
            Some(Variant::String(name)) if !name.is_empty() => name.clone(),
            _ => "Default".to_owned(),
        };
        // The only shapes made from an asset.
        let meshed = matches!(shape, Shape::Mesh | Shape::Operation { .. });
        Some(PartData {
            referent: instance.referent(),
            shape,
            size: vector(db, instance, &["Size"]),
            cframe,
            anchored: false,
            can_query: flag(db, instance, "CanQuery", true),
            can_collide: flag(db, instance, "CanCollide", true),
            can_touch: true,
            massless: false,
            worn: false,
            collision_group,
            physics: PLASTIC,
            mesh_id: if meshed {
                mesh_id(db, instance)
            } else {
                String::new()
            },
            fidelity: match read(db, instance, "CollisionFidelity") {
                Some(Variant::Enum(raw)) if meshed => db
                    .enum_name("CollisionFidelity", *raw)
                    .map(|name| name.to_string()),
                _ => None,
            }
            .unwrap_or_else(|| "Default".to_owned()),
            linear_velocity: still,
            angular_velocity: still,
        })
    }

    #[cfg(test)]
    pub(crate) fn asset(&self) -> (String, String) {
        (self.mesh_id.clone(), self.fidelity.clone())
    }

    /// The part's volume as Roblox counts it for `Mass`: exact for blocks,
    /// wedges, balls; the cylinder as its solid of revolution.
    /// A `MeshPart` counts as its `Size` box whatever its fidelity, but for
    /// the block body's head ([`BLOCK_HEAD`]).
    pub(super) fn volume(&self) -> f64 {
        let [x, y, z] = [self.size.x, self.size.y, self.size.z].map(f64::from);
        match self.shape {
            Shape::Mesh if self.mesh_id.ends_with(BLOCK_HEAD.0) => x * y * z * BLOCK_HEAD.1,
            Shape::Block | Shape::Mesh | Shape::Union(..) => x * y * z,
            Shape::Operation { volume, extent, .. } => {
                let scale = self.operation_scale(extent);
                volume * scale[0] * scale[1] * scale[2]
            }
            Shape::Wedge => x * y * z / 2.0,
            Shape::CornerWedge => x * y * z / 3.0,
            Shape::Ball => {
                let d = x.min(y).min(z);
                PI * d * d * d / 6.0
            }
            Shape::Cylinder => {
                let r = y.min(z) / 2.0;
                PI * r * r * x
            }
        }
    }

    /// The moments of inertia about the part's own axes through its centre
    /// for `mass`: a box's, a ball's, or a cylinder's along X.
    /// The centre of mass in the part's own space and the inertia about it
    /// for `mass`. A wedge's (a right prism whose slope faces front and
    /// up) sits a third of the way towards the back bottom edge, and its
    /// slope couples Y and Z, as the PartPhysics golden shows.
    pub(super) fn local_mass(&self, mass: f64) -> (Vector, Mat3) {
        let [x, y, z] = [self.size.x, self.size.y, self.size.z].map(f64::from);
        let box_inertia = |m: f64| {
            Vector::new(
                m * (y * y + z * z),
                m * (x * x + z * z),
                m * (x * x + y * y),
            ) / 12.0
        };
        match self.shape {
            Shape::Ball => {
                let r = x.min(y).min(z) / 2.0;
                (
                    Vector::ZERO,
                    Mat3::from_diagonal(Vector::splat(0.4 * mass * r * r)),
                )
            }
            Shape::Cylinder => {
                let r = y.min(z) / 2.0;
                let side = mass * (3.0 * r * r + x * x) / 12.0;
                (
                    Vector::ZERO,
                    Mat3::from_diagonal(Vector::new(mass * r * r / 2.0, side, side)),
                )
            }
            Shape::Wedge => {
                let (yy, zz, xx) = (y * y / 18.0, z * z / 18.0, x * x / 12.0);
                let yz = y * z / 36.0;
                let inertia = Mat3::from_cols(
                    Vector::new(yy + zz, 0.0, 0.0),
                    Vector::new(0.0, xx + zz, -yz),
                    Vector::new(0.0, -yz, xx + yy),
                ) * mass;
                (Vector::new(0.0, -y / 6.0, z / 6.0), inertia)
            }
            Shape::Mesh => (
                super::mesh::mass_centre(self),
                Mat3::from_diagonal(box_inertia(mass)),
            ),
            Shape::Operation {
                centroid, extent, ..
            } => {
                let scale = self.operation_scale(extent);
                let at = Vector::new(
                    centroid[0] * scale[0],
                    centroid[1] * scale[1],
                    centroid[2] * scale[2],
                );
                (at, Mat3::from_diagonal(box_inertia(mass)))
            }
            _ => (Vector::ZERO, Mat3::from_diagonal(box_inertia(mass))),
        }
    }

    /// How far a carved mesh of `extent` stretches to fill `Size`.
    fn operation_scale(&self, extent: [f64; 3]) -> [f64; 3] {
        let size = [self.size.x, self.size.y, self.size.z].map(f64::from);
        std::array::from_fn(|i| {
            if extent[i] > 0.0 {
                size[i] / extent[i]
            } else {
                1.0
            }
        })
    }

    pub(crate) fn shape_collider(&self) -> ColliderBuilder {
        let half = |v: f32| Real::from(v) / 2.0;
        let (hx, hy, hz) = (half(self.size.x), half(self.size.y), half(self.size.z));
        let along_x = Pose::from_rotation(Rotation::from_rotation_z(std::f64::consts::FRAC_PI_2));
        match &self.shape {
            Shape::Block => ColliderBuilder::cuboid(hx, hy, hz),
            Shape::Union(hulls, made) => {
                let scale = [
                    self.size.x / made.x,
                    self.size.y / made.y,
                    self.size.z / made.z,
                ]
                .map(|s| {
                    if s.is_finite() && s > 0.0 {
                        Real::from(s)
                    } else {
                        1.0
                    }
                });
                let pieces: Vec<_> = hulls
                    .iter()
                    .filter_map(|piece| {
                        let points: Vec<Vector> = piece
                            .iter()
                            .map(|p| {
                                Vector::new(
                                    Real::from(p[0]) * scale[0],
                                    Real::from(p[1]) * scale[1],
                                    Real::from(p[2]) * scale[2],
                                )
                            })
                            .collect();
                        SharedShape::convex_hull(&points).map(|s| (Pose::IDENTITY, s))
                    })
                    .collect();
                if pieces.is_empty() {
                    ColliderBuilder::cuboid(hx, hy, hz)
                } else {
                    ColliderBuilder::compound(pieces)
                }
            }
            Shape::Mesh | Shape::Operation { .. } => super::mesh::collider(self),
            Shape::Ball => ColliderBuilder::ball(hx.min(hy).min(hz)),
            Shape::Cylinder => {
                ColliderBuilder::compound(vec![(along_x, SharedShape::cylinder(hx, hy.min(hz)))])
            }
            Shape::Wedge => hull(&[
                [-hx, -hy, -hz],
                [hx, -hy, -hz],
                [-hx, -hy, hz],
                [hx, -hy, hz],
                [-hx, hy, hz],
                [hx, hy, hz],
            ])
            .unwrap_or_else(|| ColliderBuilder::cuboid(hx, hy, hz)),
            Shape::CornerWedge => hull(&[
                [-hx, -hy, -hz],
                [hx, -hy, -hz],
                [-hx, -hy, hz],
                [hx, -hy, hz],
                [hx, hy, -hz],
            ])
            .unwrap_or_else(|| ColliderBuilder::cuboid(hx, hy, hz)),
        }
    }
}

/// `MeshPart.MeshId`: a string, or a `Content` whose URI is the first
/// quoted text of its debug form.
fn mesh_id(db: &ReflectionDatabase, instance: &Instance) -> String {
    let legacy = read(db, instance, "MeshId").or_else(|| read(db, instance, "MeshID"));
    // Studio now saves only the `Content` twin.
    let set = |v: &Variant| !matches!(v, Variant::String(s) if s.is_empty());
    match legacy
        .filter(|v| set(v))
        .or_else(|| read(db, instance, "MeshContent"))
    {
        Some(Variant::String(uri)) => uri.clone(),
        Some(Variant::Content(content)) => {
            let text = format!("{content:?}");
            text.split('"').nth(1).unwrap_or_default().to_owned()
        }
        _ => String::new(),
    }
}

fn hull(points: &[[Real; 3]]) -> Option<ColliderBuilder> {
    let points: Vec<Vector> = points
        .iter()
        .map(|p| Vector::new(p[0], p[1], p[2]))
        .collect();
    ColliderBuilder::convex_hull(&points)
}

fn values(custom: &PhysicalProperties) -> Option<[f32; 5]> {
    match custom {
        PhysicalProperties::Custom {
            density,
            friction,
            elasticity,
            friction_weight,
            elasticity_weight,
        } => Some([
            *density,
            *friction,
            *elasticity,
            *friction_weight,
            *elasticity_weight,
        ]),
        PhysicalProperties::Default => None,
    }
}

/// `CustomPhysicalProperties` when set, else the material's defaults
/// (`rbx_materials::physics`, from the creator-docs table).
fn physics(db: &ReflectionDatabase, instance: &Instance) -> [f32; 5] {
    if let Some(Variant::PhysicalProperties(own)) = read(db, instance, "CustomPhysicalProperties") {
        if let Some(values) = values(own) {
            return values;
        }
    }
    let material = match read(db, instance, "Material") {
        Some(Variant::Enum(raw)) => db.enum_name("Material", *raw),
        _ => None,
    };
    material
        .and_then(|name| {
            rbx_materials::physics::PHYSICS
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, p)| *p)
        })
        .unwrap_or(PLASTIC)
}

/// A rigid joint between two parts.
pub(super) struct Joint {
    pub(super) referent: Ref,
    pub(super) part0: Ref,
    pub(super) part1: Ref,
    /// A `WeldConstraint` just read: it keeps its parts as they stand now.
    pub(super) measures: bool,
}

impl Joint {
    pub(super) fn read(
        dom: &rbx_dom::WeakDom,
        db: &ReflectionDatabase,
        instance: &Instance,
    ) -> Option<Joint> {
        let class = instance.class();
        // A kinematic `AnimationConstraint` (an upgraded rig's joint) makes
        // one assembly of its parts as a Motor6D does (Studio 0.751: a
        // character of 15 weighs 14.255 as a whole), its `Transform` a pose
        // `animation::lay_out` puts them in. Any other is a drive.
        let kinematic = class == "AnimationConstraint" && flag(db, instance, "IsKinematic", false);
        if class == "RigidConstraint" || kinematic {
            return Self::rigid(dom, db, instance);
        }
        if !(db.is_subclass_of(class, "JointInstance") || class == "WeldConstraint") {
            return None;
        }
        // A file saves a `WeldConstraint`'s `Enabled` as `State`, 0 when off.
        let state_off = matches!(instance.properties().get("State"), Some(Variant::Int32(0)));
        if !flag(db, instance, "Enabled", true) || class == "WeldConstraint" && state_off {
            return None;
        }
        let part = |names: &[&str]| {
            names
                .iter()
                .find_map(|name| match instance.properties().get(name) {
                    Some(Variant::Ref(r)) => Some(*r),
                    _ => None,
                })
        };
        Some(Joint {
            referent: instance.referent(),
            part0: part(&["Part0", "Part0Internal"])?,
            part1: part(&["Part1", "Part1Internal"])?,
            measures: class == "WeldConstraint",
        })
    }

    /// A `RigidConstraint` (what `Humanoid:AddAccessory` holds a handle
    /// with) or a kinematic `AnimationConstraint` welds its attachments'
    /// parts where they stand.
    fn rigid(
        dom: &rbx_dom::WeakDom,
        db: &ReflectionDatabase,
        instance: &Instance,
    ) -> Option<Joint> {
        if !flag(db, instance, "Enabled", true) {
            return None;
        }
        let part = |name: &str| match instance.properties().get(name) {
            Some(Variant::Ref(a)) => dom.parent(*a),
            _ => None,
        };
        Some(Joint {
            referent: instance.referent(),
            part0: part("Attachment0")?,
            part1: part("Attachment1")?,
            measures: false,
        })
    }
}
