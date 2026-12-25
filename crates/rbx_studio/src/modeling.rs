//! A model made in the 3D Modeling tab, as it is kept in the place: an
//! ordinary union Studio draws and saves like any other, carrying the
//! recipe it was made from in an attribute, so it can be opened again. One
//! with bones is a rig of several, see [`rig`].

use glam::{DMat3, DMat4, DVec3};
use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};
use rbx_modeler::{Corners, Mesh, Piece, Recipe, MAX_TRIANGLES};
use rbx_reflection::ReflectionDatabase;

pub(crate) mod rig;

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
    /// One for each bone, none when it has no bones.
    pub pieces: Vec<Piece>,
    pub notes: Vec<String>,
}

impl Model {
    pub fn make(recipe: Recipe) -> Result<Model, String> {
        let mut model = Model::whole(recipe)?;
        model.corners.shade(model.recipe.shade);
        model.taken_apart()
    }

    /// The model without its baked shadows, for the steps of a drag.
    pub fn draft(recipe: Recipe) -> Result<Model, String> {
        Model::whole(recipe)?.taken_apart()
    }

    /// Shaded as one first, so no seam shows between two bones.
    fn taken_apart(mut self) -> Result<Model, String> {
        self.pieces = self.mesh.pieces(&self.corners);
        for piece in &self.pieces {
            let count = piece.corners.triangles.len();
            if count > MAX_TRIANGLES {
                return Err(format!(
                    "the bone {} has {count} triangles, and Roblox takes {MAX_TRIANGLES} in one \
                     piece",
                    piece.name
                ));
            }
        }
        Ok(self)
    }

    fn whole(recipe: Recipe) -> Result<Model, String> {
        let built = rbx_modeler::build(&recipe).map_err(|problem| problem.to_string())?;
        let corners = built.mesh.corners(recipe.smooth);
        let count = corners.triangles.len();
        if count == 0 {
            return Err("there is nothing left of the model".to_owned());
        }
        if count > MAX_TRIANGLES && built.mesh.bones.is_empty() {
            return Err(format!(
                "this makes {count} triangles, and Roblox takes {MAX_TRIANGLES} in one model"
            ));
        }
        Ok(Model {
            recipe,
            mesh: built.mesh,
            corners,
            pieces: Vec::new(),
            notes: built.notes,
        })
    }
}

/// The recipe `r` carries, as it is written there.
pub(crate) fn text_of(dom: &WeakDom, r: Ref) -> Option<String> {
    let instance = dom
        .get(r)
        .filter(|i| [CLASS, "Model"].contains(&i.class()))?;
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
    if instance.class() == "Model" {
        return rig::frame(dom, db, r, middle);
    }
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

/// Puts `model` into what `r` is, which stays where it is: a step that
/// grows one side must not shift the rest. `before` is the middle of what
/// it holds now. The answer is where the model is now: a first bone makes a
/// rig of a union, and taking the last one out a union again.
#[must_use]
pub(crate) fn write(
    dom: &mut WeakDom,
    db: &ReflectionDatabase,
    r: Ref,
    model: &Model,
    before: [f64; 3],
) -> Ref {
    let stands = frame(dom, db, r, before).unwrap_or(DMat4::IDENTITY);
    let class = match model.pieces.is_empty() {
        true => CLASS,
        false => "Model",
    };
    let mut material = None;
    let r = match dom.get(r) {
        Some(held) if held.class() != class => {
            material = made_of(dom, r).map(Variant::Enum);
            let name = held.name().to_owned();
            let new = dom.new_instance(class, &name, dom.parent(r));
            // Its pieces go with the old rig, what else was in it stays.
            for (_, piece) in rig::pieces(dom, r) {
                dom.remove(piece);
            }
            if let Some(root) = rig::root(dom, r) {
                dom.remove(root);
            }
            adopt(dom, r, new);
            dom.remove(r);
            if class == CLASS {
                set(dom, db, new, "Anchored", Variant::Bool(true));
                set(dom, db, new, "UsePartColor", Variant::Bool(false));
                let made_of = material.clone().unwrap_or(Variant::Enum(SMOOTH_PLASTIC));
                set(dom, db, new, "Material", made_of);
            }
            new
        }
        _ => r,
    };
    if class == CLASS {
        rbx_lua::csg::put_mesh(dom, db, r, &model.corners.triangles());
        let (_, turn, _) = stands.to_scale_rotation_translation();
        let to = stands.transform_point3(DVec3::from(model.corners.middle));
        set(dom, db, r, "CFrame", placed(to, DMat3::from_quat(turn)));
    } else {
        rig::write(dom, db, r, model, stands, material);
    }
    let text = Variant::String(model.recipe.to_json());
    mark(dom, r, ATTRIBUTE, &text);
    r
}

fn mark(dom: &mut WeakDom, r: Ref, name: &str, value: &Variant) {
    let held = dom.get(r).and_then(|i| i.properties().get(ATTRIBUTES));
    let blob = rbx_dom::attributes::set_attribute(held, name, Some(value), None);
    if let Some(blob) = blob {
        let _ = dom.set_property(r, ATTRIBUTES, blob);
    }
}

/// Hands what is inside `from` to `to`.
fn adopt(dom: &mut WeakDom, from: Ref, to: Ref) {
    let children = dom.get(from).map(|i| i.children().to_vec());
    for child in children.unwrap_or_default() {
        dom.set_parent(child, Some(to));
    }
}

/// Sets a property under the name files keep it by.
fn set(dom: &mut WeakDom, db: &ReflectionDatabase, r: Ref, name: &str, value: Variant) {
    let class = dom.get(r).map_or(String::new(), |i| i.class().to_owned());
    let key = db
        .stored_names(&class, name)
        .first()
        .map(|k| (*k).to_owned());
    let _ = dom.set_property(r, key.as_deref().unwrap_or(name), value);
}

fn vector(v: DVec3) -> Variant {
    Variant::Vector3(vector3(v))
}

fn vector3(v: DVec3) -> Vector3Data {
    let [x, y, z] = v.as_vec3().to_array();
    Vector3Data { x, y, z }
}

fn placed(at: DVec3, turn: DMat3) -> Variant {
    let rows = turn.transpose().to_cols_array();
    Variant::CFrame(CFrameData {
        position: vector3(at),
        rotation: rows.map(|v| v as f32),
    })
}

fn at_rest() -> Variant {
    placed(DVec3::ZERO, DMat3::IDENTITY)
}

/// The `Enum.Material` of the model, or of a rig's pieces.
pub(crate) fn made_of(dom: &WeakDom, r: Ref) -> Option<u32> {
    unions(dom, r)
        .into_iter()
        .find_map(|(_, r)| match dom.get(r)?.properties().get("Material") {
            Some(Variant::Enum(n)) => Some(*n),
            _ => None,
        })
}

/// What a model is drawn with: itself, or each bone's piece by name.
pub(crate) fn unions(dom: &WeakDom, r: Ref) -> Vec<(String, Ref)> {
    match dom.get(r).is_some_and(|i| i.class() == "Model") {
        true => rig::pieces(dom, r),
        false => vec![(String::new(), r)],
    }
}

/// The model `r` is, or is a piece of.
pub(crate) fn owner(dom: &WeakDom, r: Ref) -> Option<Ref> {
    let own = |r: &Ref| text_of(dom, *r).is_some();
    let up = || {
        let up = dom.parent(r)?;
        rig::pieces(dom, up)
            .iter()
            .any(|(_, p)| *p == r)
            .then_some(up)
    };
    Some(r).filter(own).or_else(|| up().filter(own))
}

/// A union's collision, by the name of its bone, or none.
pub(crate) type Collision = (String, Vec<u8>);

/// What `model` really collides as, for [`settle`]: seconds of work for a
/// detailed one, so never on the window's thread.
pub(crate) fn collision(model: &Corners, pieces: &[Piece]) -> Vec<Collision> {
    if pieces.is_empty() {
        let own = rbx_lua::csg::collision(&model.triangles());
        return vec![(String::new(), own)];
    }
    let pieces = pieces.iter().filter(|p| !p.corners.triangles.is_empty());
    let own = |p: &Piece| rbx_lua::csg::collision(&p.corners.triangles());
    pieces.map(|p| (p.name.clone(), own(p))).collect()
}

/// Gives the model `r` its worked out [`collision`], unless it has become
/// another one since: `text` is the recipe it was worked out for.
pub(crate) fn settle(
    dom: &mut WeakDom,
    db: &ReflectionDatabase,
    r: Ref,
    text: &str,
    collision: Vec<Collision>,
) -> bool {
    let same = text_of(dom, r).is_some_and(|now| now == text);
    if same {
        let unions = unions(dom, r);
        for (name, own) in collision {
            if let Some((_, r)) = unions.iter().find(|(held, _)| *held == name) {
                rbx_lua::csg::settle(dom, db, *r, own);
            }
        }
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

/// A new union, or rig, holding `model`, the recipe's own middle at `at`, or with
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
    write(dom, db, r, model, [0.0; 3])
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
        let r = write(&mut dom, &db, r, &second, first.corners.middle);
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
