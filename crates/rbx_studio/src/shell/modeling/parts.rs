//! Ordinary parts made into a model: everybody knows how to build with
//! those, and one box a step is where the tab takes over.

use glam::{DMat3, DMat4, DVec3, EulerRot};
use rbx_dom::{Instance, Ref, Variant, WeakDom};
use rbx_modeler::Recipe;
use rbx_reflection::ReflectionDatabase;
use serde_json::{json, Value};

/// More parts than this is a build, not a model.
const MOST: usize = 400;
/// Studs between the parts and the model made after them.
const GAP: f64 = 2.0;

/// `Enum.PartType`.
const BALL: u32 = 0;
const CYLINDER: u32 = 2;
const WEDGE: u32 = 3;
const CORNER_WEDGE: u32 = 4;

/// The parts under `roots` as a recipe, one step each, and where its 0, 0, 0
/// goes to stand beside them. `None` with no part among them.
pub(super) fn recipe_of(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    roots: &[Ref],
) -> Option<(Recipe, [f32; 3])> {
    let mut parts = Vec::new();
    let mut next: Vec<Ref> = roots.iter().rev().copied().collect();
    while let Some(part) = next.pop().and_then(|r| dom.get(r)) {
        if let Some(found) = Part::read(db, part) {
            parts.push(found);
        }
        next.extend(part.children().iter().rev());
    }
    if parts.is_empty() || parts.len() > MOST {
        return None;
    }
    let corners = parts.iter().flat_map(Part::corners);
    let (low, high) = corners.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(low, high), p| {
        (low.min(p), high.max(p))
    });
    let middle = DVec3::new((low.x + high.x) / 2.0, low.y, (low.z + high.z) / 2.0);
    let steps: Vec<Value> = parts.iter().map(|part| part.step(middle)).collect();
    let recipe = Recipe::parse(&json!({ "steps": steps }).to_string()).ok()?;
    let beside = middle + DVec3::X * (high.x - low.x + GAP);
    Some((recipe, beside.as_vec3().to_array()))
}

struct Part {
    name: String,
    shape: u32,
    size: DVec3,
    stands: DMat4,
    color: [u8; 3],
}

impl Part {
    fn read(db: &ReflectionDatabase, part: &Instance) -> Option<Part> {
        let has = |name: &str| part.properties().get(name);
        let shape = match part.class() {
            "WedgePart" => WEDGE,
            "CornerWedgePart" => CORNER_WEDGE,
            class if db.is_subclass_of(class, "BasePart") && class != "Terrain" => {
                match has("shape") {
                    Some(Variant::Enum(shape)) => *shape,
                    _ => 1,
                }
            }
            _ => return None,
        };
        let Some(Variant::Vector3(size)) = has("size").or_else(|| has("Size")) else {
            return None;
        };
        let Some(Variant::CFrame(at)) = has("CFrame") else {
            return None;
        };
        let color = match has("Color") {
            Some(Variant::Color3(c)) => {
                [c.r, c.g, c.b].map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8)
            }
            _ => [163, 162, 165],
        };
        Some(Part {
            name: part.name().to_owned(),
            shape,
            size: DVec3::new(size.x.into(), size.y.into(), size.z.into()),
            stands: crate::modeling::matrix(*at),
            color,
        })
    }

    fn corners(&self) -> impl Iterator<Item = DVec3> + '_ {
        (0..8).map(|i| {
            let way = DVec3::from_array([1, 2, 4].map(|bit| if i & bit == 0 { -0.5 } else { 0.5 }));
            self.stands.transform_point3(way * self.size)
        })
    }

    fn step(&self, middle: DVec3) -> Value {
        let round = |v: f64| (v * 1e4).round() / 1e4;
        let list = |v: DVec3| v.to_array().map(round);
        let (size, mut turn) = (self.size, DMat3::from_mat4(self.stands));
        let hull = |tops: &[[f64; 3]]| {
            let base = [
                [-1.0, -1.0, -1.0],
                [1.0, -1.0, -1.0],
                [1.0, -1.0, 1.0],
                [-1.0, -1.0, 1.0],
            ];
            let all = base.iter().chain(tops);
            let points: Vec<_> = all.map(|p| list(DVec3::from(*p) * size / 2.0)).collect();
            json!({ "do": "hull", "points": points })
        };
        let mut step = match self.shape {
            BALL => json!({ "do": "ball", "size": list(DVec3::splat(size.min_element())) }),
            CYLINDER => {
                // A part's lies along X, a recipe's stands.
                turn *= DMat3::from_rotation_z(std::f64::consts::FRAC_PI_2);
                json!({
                    "do": "cylinder",
                    "radius": round(size.y.min(size.z) / 2.0),
                    "height": round(size.x),
                })
            }
            WEDGE => hull(&[[-1.0, 1.0, 1.0], [1.0, 1.0, 1.0]]),
            CORNER_WEDGE => hull(&[[1.0, 1.0, -1.0]]),
            _ => json!({ "do": "box", "size": list(size) }),
        };
        let (y, x, z) = turn.to_euler(EulerRot::YXZ);
        step["name"] = json!(self.name);
        step["at"] = json!(list(self.stands.w_axis.truncate() - middle));
        step["turn"] = json!([x, y, z].map(|a| round(a.to_degrees())));
        step["color"] = json!(self.color);
        step
    }
}

#[cfg(test)]
mod tests {
    use rbx_dom::{CFrameData, Color3Data, Vector3Data};

    use super::*;

    fn part(dom: &mut WeakDom, class: &str, shape: u32, at: DVec3, turn: [f64; 3]) -> Ref {
        let r = dom.new_instance(class, "Block", None);
        let m = rbx_modeler::turned(turn).transpose().to_cols_array();
        let size = Vector3Data {
            x: 2.0,
            y: 3.0,
            z: 4.0,
        };
        let position = Vector3Data {
            x: at.x as f32,
            y: at.y as f32,
            z: at.z as f32,
        };
        let rotation = m.map(|v| v as f32);
        for (name, value) in [
            ("shape", Variant::Enum(shape)),
            ("size", Variant::Vector3(size)),
            ("CFrame", Variant::CFrame(CFrameData { position, rotation })),
            (
                "Color",
                Variant::Color3(Color3Data {
                    r: 1.0,
                    g: 0.5,
                    b: 0.0,
                }),
            ),
        ] {
            dom.set_property(r, name, value).unwrap();
        }
        r
    }

    /// Every point of the model made is on its part, as big as it and as it
    /// was turned.
    #[test]
    fn a_model_made_from_a_part_is_that_part() {
        let db = ReflectionDatabase::embedded();
        for (class, shape, points) in [
            ("Part", 1, 8),
            ("Part", CYLINDER, 0),
            ("WedgePart", 1, 6),
            ("CornerWedgePart", 1, 5),
        ] {
            let mut dom = WeakDom::new();
            let r = part(
                &mut dom,
                class,
                shape,
                DVec3::new(9.0, 7.0, -4.0),
                [20.0, 50.0, 70.0],
            );
            let (recipe, _) = recipe_of(&dom, &db, &[r]).unwrap();
            let built = rbx_modeler::build(&recipe).unwrap();
            if points > 0 {
                assert_eq!(built.mesh.points.len(), points, "{class}");
            }
            let read = Part::read(&db, dom.get(r).unwrap()).unwrap();
            let corners: Vec<_> = read.corners().collect();
            let low = corners.iter().fold(f64::INFINITY, |low, p| low.min(p.y));
            let sum = corners.iter().fold(DVec3::ZERO, |sum, p| sum + *p) / 8.0;
            let back =
                read.stands.inverse() * DMat4::from_translation(DVec3::new(sum.x, low, sum.z));
            let mut reach = DVec3::ZERO;
            for p in &built.mesh.points {
                reach = reach.max(back.transform_point3(*p).abs());
            }
            let half = match shape {
                CYLINDER => DVec3::new(1.0, 1.5, 1.5),
                _ => DVec3::new(1.0, 1.5, 2.0),
            };
            assert!(
                (reach - half).abs().max_element() < 0.02,
                "{class} {shape}: {reach}"
            );
        }
    }

    #[test]
    fn a_folder_of_parts_is_one_model_beside_them() {
        let db = ReflectionDatabase::embedded();
        let mut dom = WeakDom::new();
        let folder = dom.new_instance("Model", "Table", None);
        for x in [-3.0, 3.0] {
            let r = part(&mut dom, "Part", 1, DVec3::new(x, 1.5, 0.0), [0.0; 3]);
            dom.set_parent(r, Some(folder));
        }
        let (recipe, at) = recipe_of(&dom, &db, &[folder]).unwrap();
        assert_eq!(recipe.steps.len(), 2);
        assert_eq!(recipe.steps[0].look().unwrap().color, Some([255, 128, 0]));
        assert_eq!(at, [10.0, 0.0, 0.0]);
        let light = dom.new_instance("PointLight", "Light", None);
        assert!(recipe_of(&dom, &db, &[light]).is_none());
    }
}
