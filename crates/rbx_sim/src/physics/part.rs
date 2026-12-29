//! A part or a joint as physics reads it from the DOM.

use std::f64::consts::PI;
use std::sync::Arc;

use rapier3d::prelude::*;
use rbx_dom::{CFrameData, Instance, PhysicalProperties, Ref, Variant, Vector3Data};
use rbx_reflection::ReflectionDatabase;

use super::union::Saved;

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
    /// A union: what it collides as, and what it was saved to weigh (its box
    /// when that is nothing, as live Roblox has it).
    Operation(Solid, Option<Weight>),
}

/// What a union collides as.
#[derive(Clone, Debug, PartialEq)]
pub enum Solid {
    /// Its `Size` box.
    Box,
    /// The convex pieces saved with it, in its space at the size they were
    /// made at (`union.rs`).
    Pieces(Arc<super::union::Hulls>, Vector3Data),
    /// Its carved mesh per its `CollisionFidelity`, for one with no pieces.
    Mesh,
}

/// What a union weighs, as saved with it at the size it was made at: Roblox
/// goes by these, not by its mesh (live, 2026-12-29).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weight {
    volume: f64,
    centre: Vector,
    /// How its volume spreads about that centre: the integrals of x², y² and
    /// z², then the inertia's xy, xz and yz terms.
    spread: Vector,
    products: Vector,
    made: Vector3Data,
}

impl Weight {
    fn read(db: &ReflectionDatabase, instance: &Instance, made: Vector3Data) -> Option<Weight> {
        let volume = match read(db, instance, "UnscaledVolume") {
            Some(Variant::Float32(volume)) if *volume > 0.0 => f64::from(*volume),
            _ => return None,
        };
        let saved = |name| {
            let v = vector(db, instance, &[name]);
            Vector::new(v.x.into(), v.y.into(), v.z.into())
        };
        let about = saved("UnscaledVolInertiaDiags");
        Some(Weight {
            volume,
            centre: saved("UnscaledCofm"),
            spread: Vector::splat((about.x + about.y + about.z) / 2.0) - about,
            products: saved("UnscaledVolInertiaOffDiags"),
            made,
        })
    }

    fn scale(&self, size: Vector3Data) -> Vector {
        Vector::from(stretch(size, self.made))
    }
}

/// How far a union made at `made` stretches to fill `size`.
fn stretch(size: Vector3Data, made: Vector3Data) -> [Real; 3] {
    [size.x / made.x, size.y / made.y, size.z / made.z].map(|s| {
        if s.is_finite() && s > 0.0 {
            Real::from(s)
        } else {
            1.0
        }
    })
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
                let made = vector(db, instance, &["InitialSize"]);
                let saved = match read(db, instance, "PhysicalConfigData") {
                    Some(Variant::Unknown { raw, .. }) => Saved::read(raw),
                    _ => None,
                };
                let solid = match saved {
                    Some(Saved::Hulls(hulls)) => Solid::Pieces(hulls, made),
                    Some(Saved::Box) => Solid::Box,
                    None => match super::mesh::operation(instance.referent(), instance) {
                        Some(_) => Solid::Mesh,
                        None => Solid::Box,
                    },
                };
                Shape::Operation(solid, Weight::read(db, instance, made))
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
        let meshed = matches!(shape, Shape::Mesh | Shape::Operation(Solid::Mesh, _));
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
            Shape::Block | Shape::Mesh | Shape::Operation(_, None) => x * y * z,
            Shape::Operation(_, Some(weight)) => {
                let scale = weight.scale(self.size);
                weight.volume * scale.x * scale.y * scale.z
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
            Shape::Operation(_, Some(weight)) => {
                let scale = weight.scale(self.size);
                // Per unit of volume, so the stretched volume cancels out.
                let per = mass / weight.volume;
                let spread = weight.spread * scale * scale * per;
                let [xy, xz, yz] = [
                    weight.products.x * scale.x * scale.y * per,
                    weight.products.y * scale.x * scale.z * per,
                    weight.products.z * scale.y * scale.z * per,
                ];
                let inertia = Mat3::from_cols(
                    Vector::new(spread.y + spread.z, xy, xz),
                    Vector::new(xy, spread.x + spread.z, yz),
                    Vector::new(xz, yz, spread.x + spread.y),
                );
                (weight.centre * scale, inertia)
            }
            _ => (Vector::ZERO, Mat3::from_diagonal(box_inertia(mass))),
        }
    }

    /// What the part weighs in its body, at `density`: its Roblox mass, never
    /// what the shape it collides as would. A mesh's pieces overlap or leave
    /// some of its box out, and working their mass out costs more than the
    /// rest of the part.
    pub(super) fn body_mass(&self, density: f64) -> ColliderMassProps {
        // The other shapes are their collider, to the last digit.
        if density == 0.0 || !matches!(self.shape, Shape::Mesh | Shape::Operation(..)) {
            return ColliderMassProps::Density(density);
        }
        let mass = self.volume() * density;
        let (centre, inertia) = self.local_mass(mass);
        MassProperties::with_inertia_matrix(centre, mass, inertia).into()
    }

    pub(crate) fn shape_collider(&self) -> ColliderBuilder {
        let half = |v: f32| Real::from(v) / 2.0;
        let (hx, hy, hz) = (half(self.size.x), half(self.size.y), half(self.size.z));
        let along_x = Pose::from_rotation(Rotation::from_rotation_z(std::f64::consts::FRAC_PI_2));
        match &self.shape {
            Shape::Block | Shape::Operation(Solid::Box, _) => ColliderBuilder::cuboid(hx, hy, hz),
            Shape::Operation(Solid::Pieces(hulls, made), _) => {
                match hulls.shape(stretch(self.size, *made)) {
                    Some(shape) => ColliderBuilder::new(shape),
                    None => ColliderBuilder::cuboid(hx, hy, hz),
                }
            }
            Shape::Mesh | Shape::Operation(Solid::Mesh, _) => super::mesh::collider(self),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn vec3(x: f32, y: f32, z: f32) -> Vector3Data {
        Vector3Data { x, y, z }
    }

    fn union(size: Vector3Data, volume: f32) -> PartData {
        let mut dom = rbx_dom::WeakDom::new();
        let part = dom.new_instance("UnionOperation", "Union", None);
        for (name, value) in [
            ("Size", size),
            ("InitialSize", vec3(8.0, 4.0, 8.0)),
            ("UnscaledCofm", vec3(1.0, 0.0, 0.0)),
            ("UnscaledVolInertiaDiags", vec3(700.0, 800.0, 900.0)),
            ("UnscaledVolInertiaOffDiags", vec3(50.0, 60.0, 70.0)),
        ] {
            dom.set_property(part, name, Variant::Vector3(value))
                .unwrap();
        }
        let still = CFrameData {
            position: vec3(0.0, 0.0, 0.0),
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        };
        dom.set_property(part, "CFrame", Variant::CFrame(still))
            .unwrap();
        dom.set_property(part, "UnscaledVolume", Variant::Float32(volume))
            .unwrap();
        PartData::read(&ReflectionDatabase::embedded(), dom.get(part).unwrap()).unwrap()
    }

    /// Live Roblox, 2026-12-29: a union that says it is 100 studs³ weighs
    /// and turns as that, whatever its mesh; one that says 0 is its box.
    #[test]
    fn a_union_weighs_and_turns_as_saved() {
        let density = 0.7;
        let turning = |part: &PartData| {
            let (centre, inertia) = part.local_mass(part.volume() * density);
            let row = |i: usize| inertia.row(i).to_array().map(|v| v.round());
            (centre.to_array(), [row(0), row(1), row(2)])
        };
        let made = union(vec3(8.0, 4.0, 8.0), 100.0);
        assert!((made.volume() - 100.0).abs() < 1e-6);
        let expected = [
            [490.0, 35.0, 42.0],
            [35.0, 560.0, 49.0],
            [42.0, 49.0, 630.0],
        ];
        assert_eq!(turning(&made), ([1.0, 0.0, 0.0], expected));

        let wide = union(vec3(16.0, 4.0, 8.0), 100.0);
        assert!((wide.volume() - 200.0).abs() < 1e-6);
        let expected = [
            [980.0, 140.0, 168.0],
            [140.0, 3220.0, 98.0],
            [168.0, 98.0, 3360.0],
        ];
        assert_eq!(turning(&wide), ([2.0, 0.0, 0.0], expected));

        let unsaid = union(vec3(8.0, 4.0, 8.0), 0.0);
        assert!((unsaid.volume() - 256.0).abs() < 1e-6);
        let expected = [[1195.0, 0.0, 0.0], [0.0, 1911.0, 0.0], [0.0, 0.0, 1195.0]];
        assert_eq!(turning(&unsaid), ([0.0; 3], expected));
    }

    /// The body it is in weighs and balances as the part says, not as the
    /// shape it collides as.
    #[test]
    fn a_body_weighs_what_its_part_says() {
        let made = union(vec3(8.0, 4.0, 8.0), 100.0);
        let (mut bodies, mut colliders) = (RigidBodySet::new(), ColliderSet::new());
        let body = bodies.insert(RigidBodyBuilder::dynamic());
        let mut collider = made.shape_collider();
        collider.mass_properties = made.body_mass(0.7);
        colliders.insert_with_parent(collider, body, &mut bodies);
        let body = &mut bodies[body];
        body.recompute_mass_properties_from_colliders(&colliders);
        assert!((body.mass() - 70.0).abs() < 1e-6, "{}", body.mass());
        let off = body.center_of_mass() - Vector::new(1.0, 0.0, 0.0);
        assert!(off.length() < 1e-6, "{off}");
        let ColliderMassProps::Density(none) = made.body_mass(0.0) else {
            panic!("a massless part has a mass");
        };
        assert_eq!(none, 0.0);
    }
}
