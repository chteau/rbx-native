//! `PointLight`, `SpotLight` and `SurfaceLight` reduced to one shape the shader
//! can loop over: a position, a linear radiance, a reach and a cone.
//!
//! Entry point: [`local_lights`]. Roblox splats these into a voxel light grid,
//! so nothing here matches how the engine computes them, every light is
//! evaluated analytically per fragment instead, with no occlusion at all (a
//! light shines through walls, and `Light.Shadows` is ignored).

use glam::{Mat4, Vec3};
use rbx_dom::{Instance, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::{boolean, number, squared};
use crate::scene::{cframe_matrix, is_drawable, workspace_descendants};
use crate::textures::NormalId;

mod guides;

pub use guides::light_guides;

const LIGHT_CLASS: &str = "Light";
const SPOT_CLASS: &str = "SpotLight";
const SURFACE_CLASS: &str = "SurfaceLight";
const ATTACHMENT_CLASS: &str = "Attachment";

/// What Studio's `Range` slider stops at for all three classes.
const MAX_RANGE: f32 = 60.0;
const MAX_ANGLE_DEGREES: f32 = 180.0;

/// Radiance of a `Brightness = 1` white light at its falloff start.
///
/// Calibrated by eye rather than read off Roblox, which keeps these in a voxel
/// grid no place file carries: the sun lamp lands on `SUN_BASE * Brightness`
/// (see [`super`]), i.e. 1.35 in a default place, and a Roblox `PointLight` at
/// Brightness 1 is visibly a *local* light, it picks a lantern's surroundings
/// out of the night without reading as a second sun, and at noon it barely
/// shows. Half the sun is what lands both: a grey part four studs from a
/// Range 8 lamp is unmistakably lit at midnight and still plainly sunlit at
/// 14:00.
const RADIANCE_SCALE: f32 = 0.7;

/// Fraction of the cone's half-angle the edge is smoothed over, so a spot does
/// not end on a hard circle.
const CONE_SOFTNESS: f32 = 0.1;

/// `cos_outer` of a light that shines in every direction: below any real
/// cosine, so the cone factor saturates to 1 without a branch in the shader.
const OMNI_COS_OUTER: f32 = -2.0;
const OMNI_COS_INNER: f32 = -1.0;

/// Smallest gap the shader's `smoothstep(cos_outer, cos_inner, …)` can be given
/// without dividing by zero, which an `Angle` of 0 would otherwise do.
const MIN_CONE_GAP: f32 = 1e-3;

/// How many lights reach the GPU. Past this the buffer is capped rather than
/// grown: the shader loops over every light for every fragment, so a place with
/// thousands of them is already hopeless, and the ones nearest the scene centre
/// are the ones a screenshot is looking at.
pub(crate) const MAX_LOCAL_LIGHTS: usize = 1024;

/// One local light, in world space and linear radiance.
///
/// Invariant: `cos_outer < cos_inner`, which is what lets the shader smooth the
/// cone edge with no special case for a point light (see [`OMNI_COS_OUTER`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LocalLight {
    pub(crate) position: Vec3,
    /// `Color` linearized, times `Brightness`, times [`RADIANCE_SCALE`].
    pub(crate) color: Vec3,
    /// `Range`: where the falloff reaches zero.
    pub(crate) range: f32,
    /// Half the emitting face along its first axis, as a vector across it,
    /// and half of it along the second (`direction × face_u`). Only a
    /// `SurfaceLight` on a part has one: "light emits from the entire
    /// surface", so its reach is measured from the nearest point of the face
    /// rather than from `position`, its centre. Zero for a point source.
    pub(crate) face_u: Vec3,
    pub(crate) face_v: f32,
    /// Unit cone axis, or [`Vec3::ZERO`] for a light that shines everywhere.
    pub(crate) direction: Vec3,
    pub(crate) cos_outer: f32,
    pub(crate) cos_inner: f32,
    /// `Light.Shadows`. A cone light's map is one perspective
    /// (`renderer::shadow::local`); a `PointLight`, which has no axis to
    /// point one down, is six (`renderer::shadow::point`).
    pub(crate) shadows: bool,
    /// Half the extent, along each world axis, of the part a point or spot
    /// light hangs in, which its own shadow map leaves out: a lamp's bulb
    /// never shades its own light (Studio, Future). Zero on an attachment
    /// and for a `SurfaceLight`, whose map already starts at its face.
    pub(crate) holder: Vec3,
}

impl LocalLight {
    /// How far a voxel-lit light goes from its position: `voxel_reach` in
    /// `renderer/lights.wgsl`, and the size of its face.
    pub(crate) fn voxel_reach(&self) -> f32 {
        let own = if self.direction == Vec3::ZERO {
            14.7 + 0.805 * self.range
        } else if self.face_u == Vec3::ZERO {
            6.4 + 0.84 * self.range
        } else {
            18.3 + 0.583 * self.range
        };
        own + self.face_u.length() + self.face_v.abs()
    }
}

/// Every enabled light in the DOM whose parent is drawable, nearest the scene
/// centre first once there are more than [`MAX_LOCAL_LIGHTS`] of them.
///
/// Walks parts down to their children rather than lights up to their parents:
/// `WeakDom` has no parent lookup, and a light only counts when the part it
/// hangs on is one this renderer draws anyway, which, same as `Scene::from_dom`,
/// means a part actually parented under `Workspace`.
/// The place's local lights, and the parts they hang on, for
/// [`local_lights_on`] to read again when only those parts moved.
pub(crate) fn local_lights_and_holders(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    center: Vec3,
) -> (Vec<LocalLight>, Vec<Ref>) {
    #[cfg(test)]
    WHOLE_READS.set(WHOLE_READS.get() + 1);
    let mut holders = Vec::new();
    let mut lights = Vec::new();
    for referent in workspace_descendants(dom, database) {
        if !is_drawable(dom, database, referent) {
            continue;
        }
        let Some(part) = dom.get(referent) else {
            continue;
        };
        let on = on_part(dom, database, part);
        if !on.is_empty() {
            holders.push(referent);
            lights.extend(on);
        }
    }
    (nearest_kept(lights, center), holders)
}

/// The lights on `holders` as they stand: what [`local_lights_and_holders`] gives when
/// only parts that already held lights moved, without walking the whole
/// workspace (a city's cars driving their headlights around did that
/// every frame).
pub(crate) fn local_lights_on(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    holders: &[Ref],
    center: Vec3,
) -> Vec<LocalLight> {
    let lights = holders
        .iter()
        .filter(|&&referent| in_workspace(dom, referent) && is_drawable(dom, database, referent))
        .filter_map(|&referent| dom.get(referent))
        .flat_map(|part| on_part(dom, database, part))
        .collect();
    nearest_kept(lights, center)
}

#[cfg(test)]
thread_local! {
    /// How many times this thread walked a workspace for its lights.
    pub(crate) static WHOLE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether `part` is one [`local_lights_and_holders`] would list: a part
/// under `Workspace` this renderer draws, with a light on it.
pub(crate) fn holds_lights(dom: &WeakDom, database: &ReflectionDatabase, part: Ref) -> bool {
    in_workspace(dom, part)
        && is_drawable(dom, database, part)
        && dom
            .get(part)
            .is_some_and(|part| !on_part(dom, database, part).is_empty())
}

fn in_workspace(dom: &WeakDom, referent: Ref) -> bool {
    let mut at = referent;
    while let Some(parent) = dom.parent(at) {
        at = parent;
        match dom.get(at).map(|i| i.class()) {
            Some("Workspace") => return true,
            // Lights nothing outside the frame.
            Some("ViewportFrame") => return false,
            _ => {}
        }
    }
    false
}

/// Past [`MAX_LOCAL_LIGHTS`], the nearest the scene centre.
fn nearest_kept(mut lights: Vec<LocalLight>, center: Vec3) -> Vec<LocalLight> {
    if lights.len() > MAX_LOCAL_LIGHTS {
        eprintln!(
            "rbxview: {} local lights, keeping the {MAX_LOCAL_LIGHTS} nearest the scene centre",
            lights.len()
        );
        lights.sort_by(|a, b| {
            let distance = |light: &LocalLight| light.position.distance_squared(center);
            distance(a).total_cmp(&distance(b))
        });
        lights.truncate(MAX_LOCAL_LIGHTS);
    }
    lights
}

fn on_part(dom: &WeakDom, database: &ReflectionDatabase, part: &Instance) -> Vec<LocalLight> {
    let Some(frame) = frame_of(part) else {
        return Vec::new();
    };
    let size = size_of(part).unwrap_or(Vec3::ZERO);
    let mut lights = Vec::new();

    for &child in part.children() {
        let Some(instance) = dom.get(child) else {
            continue;
        };
        if database.is_subclass_of(instance.class(), ATTACHMENT_CLASS) {
            // An attachment carries no extent of its own, so a `SurfaceLight`
            // on one gets no near field, it is a plain spot at that point.
            let Some(local) = frame_of(instance) else {
                continue;
            };
            let attached = frame * local;
            lights.extend(
                instance
                    .children()
                    .iter()
                    .filter_map(|&grandchild| dom.get(grandchild))
                    .filter_map(|light| read(database, light, attached, Vec3::ZERO)),
            );
            continue;
        }
        lights.extend(read(database, instance, frame, size));
    }
    lights
}

/// One `Light` instance, placed by the frame and extent of the part it hangs on.
fn read(
    database: &ReflectionDatabase,
    instance: &Instance,
    frame: Mat4,
    size: Vec3,
) -> Option<LocalLight> {
    let class = instance.class();
    if !database.is_subclass_of(class, LIGHT_CLASS) {
        return None;
    }
    let value = |name: &str| property(database, instance, name);
    if !boolean(value("Enabled")).unwrap_or(true) {
        return None;
    }

    let spot = database.is_subclass_of(class, SPOT_CLASS);
    let surface = database.is_subclass_of(class, SURFACE_CLASS);
    let range = range(value("Range"));
    let brightness = number(value("Brightness")).unwrap_or_default().max(0.0);
    let color = squared(value("Color")).unwrap_or(Vec3::ONE) * brightness * RADIANCE_SCALE;

    let mut light = LocalLight {
        position: frame.w_axis.truncate(),
        color,
        range,
        face_u: Vec3::ZERO,
        face_v: 0.0,
        direction: Vec3::ZERO,
        cos_outer: OMNI_COS_OUTER,
        cos_inner: OMNI_COS_INNER,
        shadows: boolean(value("Shadows")).unwrap_or_default(),
        holder: 0.5
            * (frame.x_axis.truncate().abs() * size.x
                + frame.y_axis.truncate().abs() * size.y
                + frame.z_axis.truncate().abs() * size.z),
    };
    if !spot && !surface {
        return Some(light);
    }

    // Both cone classes aim along a face of their part, so an unreadable
    // `Face` leaves nothing sensible to point at.
    let face = face(value("Face"))?;
    let axis = face.axis();
    light.direction = frame.transform_vector3(axis).normalize_or(Vec3::Y);
    (light.cos_outer, light.cos_inner) = cone(value("Angle"));
    if surface {
        // The whole face emits, not the part's centre, the reach
        // `SurfaceLight`'s guide draws: every point of the face shining the
        // cone, out to `Range` (see `guides`).
        let (normal, u, v) = face.axes();
        let half = |axis: Vec3| 0.5 * size.dot(axis.abs());
        light.position += light.direction * half(normal);
        light.face_u = frame.transform_vector3(u).normalize_or_zero() * half(u);
        light.face_v = half(v);
        light.holder = Vec3::ZERO;
    }
    Some(light)
}

/// `name` as `instance` stores it, or else as a fresh one of its class
/// holds it: an instance stores only what was written to it, so a light
/// inserted from the Explorer stores nothing at all and still has to shine
/// the way the Properties sheet shows it.
fn property<'a>(
    database: &'a ReflectionDatabase,
    instance: &'a Instance,
    name: &str,
) -> Option<&'a Variant> {
    instance
        .properties()
        .get(name)
        .or_else(|| database.default_value(instance.class(), name))
}

fn face(value: Option<&Variant>) -> Option<NormalId> {
    match value? {
        &Variant::Enum(raw) => NormalId::from_ordinal(raw),
        _ => None,
    }
}

/// `Range`, clamped the way Studio's property sheet has it.
fn range(value: Option<&Variant>) -> f32 {
    number(value).unwrap_or_default().clamp(0.0, MAX_RANGE)
}

/// Half of a full `Angle` in degrees, in radians: the angle between a
/// cone's axis and its edge.
fn half_angle(angle: Option<&Variant>) -> f32 {
    number(angle)
        .unwrap_or_default()
        .clamp(0.0, MAX_ANGLE_DEGREES)
        .to_radians()
        * 0.5
}

/// `(cos_outer, cos_inner)` of a cone of this full `Angle` in degrees.
fn cone(angle: Option<&Variant>) -> (f32, f32) {
    let half = half_angle(angle);
    let cos_inner = (half * (1.0 - CONE_SOFTNESS)).cos();
    (half.cos().min(cos_inner - MIN_CONE_GAP), cos_inner.min(1.0))
}

fn frame_of(instance: &Instance) -> Option<Mat4> {
    match instance.properties().get("CFrame")? {
        Variant::CFrame(cframe) => Some(cframe_matrix(cframe)),
        _ => None,
    }
}

fn size_of(instance: &Instance) -> Option<Vec3> {
    match instance.properties().get("size")? {
        Variant::Vector3(size) => Some(Vec3::new(size.x, size.y, size.z)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "local/tests.rs"]
mod tests;
