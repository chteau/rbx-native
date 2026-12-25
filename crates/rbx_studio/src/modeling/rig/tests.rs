use super::*;
use crate::modeling::{create, made_of, owner, text_of, unions, write as put, Model};
use rbx_modeler::Recipe;

const DOG: &str = r#"[
  {"do":"box","name":"body","size":[2,2,4],"at":[0,3,0]},
  {"do":"box","name":"head","size":[1,1,1],"at":[0,4.4,-2]},
  {"do":"box","name":"leg","size":[0.5,2,0.5],"at":[0.7,1,-1],"mirror":"x"},
  {"do":"bone","name":"Body"},
  {"do":"bone","name":"Head","at":[0,4,-1.8],"faces":{"part":"head"}},
  {"do":"bone","name":"RightLeg","at":[0.7,2,-1],"faces":{"part":"leg"},"mirror":"x"}]"#;

fn model(text: &str) -> Model {
    Model::make(Recipe::parse(text).unwrap()).unwrap()
}

fn boneless() -> Model {
    let mut recipe = Recipe::parse(DOG).unwrap();
    recipe.steps.truncate(3);
    Model::make(recipe).unwrap()
}

fn place() -> (WeakDom, ReflectionDatabase, Ref) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    (dom, ReflectionDatabase::embedded(), workspace)
}

fn at(dom: &WeakDom, r: Ref) -> DVec3 {
    matrix(super::super::cframe(dom, r).unwrap())
        .w_axis
        .truncate()
}

fn piece(dom: &WeakDom, rig: Ref, name: &str) -> Ref {
    let all = pieces(dom, rig);
    all.iter().find(|(n, _)| n == name).unwrap().1
}

#[test]
fn bones_make_a_rig_the_animation_editor_reads() {
    let (mut dom, db, workspace) = place();
    let r = create(&mut dom, &db, workspace, "Dog", &model(DOG), None);
    let saved = rbx_binary::serialize(&dom).unwrap();
    let dom = rbx_binary::deserialize(&saved).unwrap();
    let r2 = dom.get(dom.root_refs()[0]).unwrap().children()[0];
    assert_eq!(dom.get(r2).unwrap().name(), "Dog");
    let _ = r;
    let rig = rbx_animation::Rig::read(&dom, r2);
    assert_eq!(rig.joints.len(), 4);
    assert_eq!(rig.parent_name("LeftLeg"), Some("Body"));
    assert_eq!(rig.parent_name("Body"), Some(ROOT));
    // At rest every joint leaves its piece where the whole model has it.
    let root = rig.root.unwrap();
    let stands = rbx_animation::Frame::from_data(&super::super::cframe(&dom, root).unwrap());
    let world = rig.layout(stands, &|_| None);
    for joint in &rig.joints {
        let here = at(&dom, joint.part1).as_vec3();
        assert!((world[&joint.part1].position - here).length() < 1e-4);
    }
    let head = at(&dom, piece(&dom, r2, "Head"));
    assert!(
        (head - DVec3::new(0.0, 4.4, -2.0)).length() < 1e-4,
        "{head}"
    );
}

#[test]
fn a_first_bone_makes_a_rig_of_a_union_where_it_stands() {
    let (mut dom, db, workspace) = place();
    let plain = boneless();
    let r = create(
        &mut dom,
        &db,
        workspace,
        "Dog",
        &plain,
        Some([10.0, 0.0, 0.0]),
    );
    let script = dom.new_instance("Script", "Bark", Some(r));
    dom.set_property(r, "Material", Variant::Enum(512)).unwrap();
    let rigged = model(DOG);
    let rig = put(&mut dom, &db, r, &rigged, plain.corners.middle);
    assert_eq!(dom.get(rig).unwrap().class(), "Model");
    assert!(dom.get(r).is_none());
    assert_eq!(dom.parent(script), Some(rig));
    assert_eq!(made_of(&dom, rig), Some(512));
    assert_eq!(at(&dom, piece(&dom, rig, "Body")).x, 10.0);
    // A piece picked in the view opens the whole.
    assert_eq!(owner(&dom, piece(&dom, rig, "Head")), Some(rig));
    // And back, with nothing of the rig left.
    let r = put(&mut dom, &db, rig, &plain, rigged.corners.middle);
    let union = dom.get(r).unwrap();
    assert_eq!(union.class(), CLASS);
    assert_eq!(made_of(&dom, r), Some(512));
    assert_eq!(at(&dom, r).x, 10.0);
    assert!(text_of(&dom, r).is_some() && dom.parent(script) == Some(r));
    assert_eq!(unions(&dom, r).len(), 1);
}

#[test]
fn a_rig_moved_and_scaled_keeps_that_and_what_was_put_in_it() {
    let (mut dom, db, workspace) = place();
    let first = model(DOG);
    let r = create(&mut dom, &db, workspace, "Dog", &first, None);
    let hat = dom.new_instance("Part", "Hat", Some(r));
    let light = dom.new_instance("PointLight", "Eye", Some(piece(&dom, r, "Head")));
    let root = root(&dom, r).unwrap();
    set(&mut dom, &db, root, "Size", vector(DVec3::splat(2.0)));
    let turn = DMat3::from_rotation_y(std::f64::consts::FRAC_PI_2);
    set(
        &mut dom,
        &db,
        root,
        "CFrame",
        placed(DVec3::new(5.0, 9.0, 0.0), turn),
    );
    let foot = |dom: &WeakDom, model: &Model| {
        let to = frame(dom, &db, r, model.corners.middle).unwrap();
        to.transform_point3(DVec3::new(0.7, 0.0, -1.0))
    };
    let was = foot(&dom, &first);
    let second = model(&DOG.replace("[0,4.4,-2]", "[0,5.4,-2]"));
    assert_eq!(put(&mut dom, &db, r, &second, first.corners.middle), r);
    let is = foot(&dom, &second);
    assert!((was - is).length() < 1e-4, "{was} {is}");
    let body = piece(&dom, r, "Body");
    let size = rbx_lua::csg::stretch(&db, dom.get(body).unwrap());
    assert!((size - DVec3::splat(2.0)).length() < 1e-4, "{size}");
    assert!(dom.get(hat).is_some());
    assert_eq!(dom.parent(light), Some(piece(&dom, r, "Head")));
    // A bone taken out takes its piece along.
    let mut fewer = Recipe::parse(DOG).unwrap();
    fewer.steps.truncate(5);
    let fewer = Model::make(fewer).unwrap();
    let _ = put(&mut dom, &db, r, &fewer, second.corners.middle);
    let left: Vec<_> = pieces(&dom, r).into_iter().map(|(name, _)| name).collect();
    assert_eq!(left, ["Body", "Head"]);
    assert_eq!(rbx_animation::Rig::read(&dom, r).joints.len(), 2);
}
