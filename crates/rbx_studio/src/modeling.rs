//! A model made in the 3D Modeling tab, as it is kept in the place: an
//! ordinary union Studio draws and saves like any other, carrying the
//! recipe it was made from in an attribute, so it can be opened again.

use glam::{DMat4, DVec3};
use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};
use rbx_modeler::{Corners, Mesh, Recipe, MAX_TRIANGLES};
use rbx_reflection::ReflectionDatabase;

pub(crate) const ATTRIBUTE: &str = "RbxnModel";
const ATTRIBUTES: &str = "AttributesSerialize";
const CLASS: &str = "UnionOperation";
/// `Enum.Material.SmoothPlastic`: studs-free, so the colours show as picked.
const SMOOTH_PLASTIC: u32 = 272;

/// A recipe and what it makes.
#[derive(Debug, Clone, Default)]
pub(crate) struct Model {
    pub recipe: Recipe,
    pub mesh: Mesh,
    pub corners: Corners,
    pub notes: Vec<String>,
}

impl Model {
    pub fn make(recipe: Recipe) -> Result<Model, String> {
        let mut model = Model::draft(recipe)?;
        model.corners.shade(model.recipe.shade);
        Ok(model)
    }

    /// The model without its baked shadows, for the steps of a drag.
    pub fn draft(recipe: Recipe) -> Result<Model, String> {
        let built = rbx_modeler::build(&recipe).map_err(|problem| problem.to_string())?;
        let corners = built.mesh.corners(recipe.smooth);
        let count = corners.triangles.len();
        if count == 0 {
            return Err("there is nothing left of the model".to_owned());
        }
        if count > MAX_TRIANGLES {
            return Err(format!(
                "this makes {count} triangles, and Roblox takes {MAX_TRIANGLES} in one model"
            ));
        }
        Ok(Model {
            recipe,
            mesh: built.mesh,
            corners,
            notes: built.notes,
        })
    }
}

/// The recipe `r` carries, as it is written there.
pub(crate) fn text_of(dom: &WeakDom, r: Ref) -> Option<String> {
    let instance = dom.get(r).filter(|i| i.class() == CLASS)?;
    match instance.attributes().remove(ATTRIBUTE)? {
        Variant::String(text) => Some(text),
        _ => None,
    }
}

/// From the recipe's own numbers to the world: where the model stands,
/// however it was moved, turned or stretched since it was made. `middle` is
/// its [`Corners::middle`].
pub(crate) fn frame(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    r: Ref,
    middle: [f64; 3],
) -> Option<DMat4> {
    let instance = dom.get(r)?;
    let by = rbx_lua::csg::stretch(db, instance);
    Some(
        matrix(cframe(dom, r)?)
            * DMat4::from_scale(by)
            * DMat4::from_translation(-DVec3::from(middle)),
    )
}

fn cframe(dom: &WeakDom, r: Ref) -> Option<CFrameData> {
    match dom.get(r)?.properties().get("CFrame") {
        Some(Variant::CFrame(at)) => Some(*at),
        _ => None,
    }
}

pub(crate) fn matrix(at: CFrameData) -> DMat4 {
    let r = at.rotation.map(f64::from);
    let p = at.position;
    DMat4::from_cols_array(&[
        r[0],
        r[3],
        r[6],
        0.0,
        r[1],
        r[4],
        r[7],
        0.0,
        r[2],
        r[5],
        r[8],
        0.0,
        p.x.into(),
        p.y.into(),
        p.z.into(),
        1.0,
    ])
}

/// Puts `model` into the union `r`, which stays where it is: a step that
/// grows one side must not shift the rest. `before` is the middle of what
/// it holds now.
pub(crate) fn write(
    dom: &mut WeakDom,
    db: &ReflectionDatabase,
    r: Ref,
    model: &Model,
    before: [f64; 3],
) {
    let stands = frame(dom, db, r, before);
    rbx_lua::csg::put_mesh(dom, db, r, &model.corners.triangles());
    if let (Some(stands), Some(mut at)) = (stands, cframe(dom, r)) {
        let to = stands.transform_point3(DVec3::from(model.corners.middle));
        at.position = Vector3Data {
            x: to.x as f32,
            y: to.y as f32,
            z: to.z as f32,
        };
        let _ = dom.set_property(r, "CFrame", Variant::CFrame(at));
    }
    let text = Variant::String(model.recipe.to_json());
    let held = dom.get(r).and_then(|i| i.properties().get(ATTRIBUTES));
    let blob = rbx_dom::attributes::set_attribute(held, ATTRIBUTE, Some(&text), None);
    if let Some(blob) = blob {
        let _ = dom.set_property(r, ATTRIBUTES, blob);
    }
}

/// What `model` really collides as, for [`settle`]: seconds of work for a
/// detailed one, so never on the window's thread.
pub(crate) fn collision(model: &Corners) -> Vec<u8> {
    rbx_lua::csg::collision(&model.triangles())
}

/// Gives the union `r` its worked out [`collision`], unless it has become
/// another model since: `text` is the recipe it was worked out for.
pub(crate) fn settle(
    dom: &mut WeakDom,
    db: &ReflectionDatabase,
    r: Ref,
    text: &str,
    collision: Vec<u8>,
) -> bool {
    let same = text_of(dom, r).is_some_and(|now| now == text);
    if same {
        rbx_lua::csg::settle(dom, db, r, collision);
    }
    same
}

/// The place's `Workspace`, made when it has none.
pub(crate) fn workspace(dom: &mut WeakDom) -> Ref {
    let mut roots = dom.root_refs().iter().copied();
    roots
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
        .unwrap_or_else(|| dom.new_instance("Workspace", "Workspace", None))
}

/// A new union holding `model`, the recipe's own middle at `at`, or with
/// nothing given, resting on the ground at the middle of the place.
pub(crate) fn create(
    dom: &mut WeakDom,
    db: &ReflectionDatabase,
    parent: Ref,
    name: &str,
    model: &Model,
    at: Option<[f32; 3]>,
) -> Ref {
    let r = dom.new_instance(CLASS, name, Some(parent));
    let middle = DVec3::from(model.corners.middle);
    let low = middle.y - model.corners.size[1] / 2.0;
    let origin = at.map_or(DVec3::new(0.0, -low, 0.0), |at| {
        DVec3::from(at.map(f64::from))
    });
    // `write` measures from where the middle of nothing is: the origin.
    let stands = CFrameData {
        position: Vector3Data {
            x: origin.x as f32,
            y: origin.y as f32,
            z: origin.z as f32,
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };
    for (name, value) in [
        ("Anchored", Variant::Bool(true)),
        ("CFrame", Variant::CFrame(stands)),
        ("UsePartColor", Variant::Bool(false)),
        ("Material", Variant::Enum(SMOOTH_PLASTIC)),
    ] {
        let _ = dom.set_property(r, name, value);
    }
    write(dom, db, r, model, [0.0; 3]);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(text: &str) -> Model {
        Model::make(Recipe::parse(text).unwrap()).unwrap()
    }

    fn place() -> (WeakDom, ReflectionDatabase, Ref) {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        (dom, ReflectionDatabase::embedded(), workspace)
    }

    #[test]
    fn a_model_opens_again_from_a_saved_place() {
        let (mut dom, db, workspace) = place();
        let made = model(r#"[{"do":"box","size":[4,2,4]}]"#);
        create(&mut dom, &db, workspace, "Crate", &made, None);
        let saved = rbx_binary::serialize(&dom).unwrap();
        let dom = rbx_binary::deserialize(&saved).unwrap();
        let r = dom.get(dom.root_refs()[0]).unwrap().children()[0];
        let text = text_of(&dom, r).unwrap();
        assert_eq!(Recipe::parse(&text).unwrap(), made.recipe);
        let (points, triangles) = rbx_lua::csg::local_mesh(dom.get(r).unwrap()).unwrap();
        assert_eq!((points.len(), triangles.len()), (8, 36));
        let by = rbx_lua::csg::stretch(&db, dom.get(r).unwrap());
        assert_eq!(by, DVec3::ONE);
        // On the ground.
        assert_eq!(cframe(&dom, r).unwrap().position.y, 1.0);
    }

    #[test]
    fn a_push_leaves_the_rest_where_it_stood() {
        let (mut dom, db, workspace) = place();
        let first = model(r#"[{"do":"box","size":[4,2,4]}]"#);
        let r = create(
            &mut dom,
            &db,
            workspace,
            "Crate",
            &first,
            Some([10.0, 5.0, 0.0]),
        );
        // Turned a quarter about Y and made twice as tall in the place.
        let mut at = cframe(&dom, r).unwrap();
        at.rotation = [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0];
        dom.set_property(r, "CFrame", Variant::CFrame(at)).unwrap();
        let tall = Vector3Data {
            x: 4.0,
            y: 4.0,
            z: 4.0,
        };
        let key = db.stored_names(CLASS, "Size")[0].to_owned();
        dom.set_property(r, &key, Variant::Vector3(tall)).unwrap();
        let corner = |dom: &WeakDom, middle| {
            frame(dom, &db, r, middle)
                .unwrap()
                .transform_point3(DVec3::new(2.0, -1.0, 2.0))
        };
        let was = corner(&dom, first.corners.middle);
        let second = model(
            r#"[{"do":"box","size":[4,2,4]},{"do":"push","faces":{"facing":[0,1,0]},"by":2}]"#,
        );
        write(&mut dom, &db, r, &second, first.corners.middle);
        let is = corner(&dom, second.corners.middle);
        assert!((was - is).length() < 1e-5, "{was} {is}");
        let by = rbx_lua::csg::stretch(&db, dom.get(r).unwrap());
        assert!((by - DVec3::new(1.0, 2.0, 1.0)).length() < 1e-5, "{by}");
    }

    #[test]
    fn too_many_triangles_are_refused() {
        let recipe = Recipe::parse(
            r#"[{"do":"ball","size":[4,4,4],"detail":16},{"do":"smooth","times":2}]"#,
        );
        assert!(Model::make(recipe.unwrap()).unwrap_err().contains("20000"));
    }
}
