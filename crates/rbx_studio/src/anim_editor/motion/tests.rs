use super::*;
use crate::modeling::{create, Model};
use rbx_modeler::Recipe;
use rbx_reflection::ReflectionDatabase;

/// A body with a tail, made by `edit_model` as anybody's would be.
const PUP: &str = r#"[
  {"do":"box","name":"body","size":[2,2,4],"at":[0,3,0]},
  {"do":"box","name":"tail","size":[0.4,0.4,2],"at":[0,3.4,3]},
  {"do":"bone","name":"Body"},
  {"do":"bone","name":"Tail","at":[0,3.4,2],"faces":{"part":"tail"}}]"#;

const WAG: &str = r#"{"length":0.5,"loop":true,"poses":[
  {"at":0,"bones":{"Tail":[0,30,0]},"marker":"Left"},
  {"at":0.25,"bones":{"Tail":[0,-30,0]}}]}"#;

fn place() -> (WeakDom, Ref, Rig) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let db = ReflectionDatabase::embedded();
    let model = Model::make(Recipe::parse(PUP).unwrap()).unwrap();
    let pup = create(&mut dom, &db, workspace, "Pup", &model, None);
    let rig = Rig::read(&dom, pup);
    (dom, pup, rig)
}

fn saved_wag() -> (WeakDom, Ref, Rig, Ref) {
    let (mut dom, pup, rig) = place();
    let motion = Motion::parse(WAG).unwrap();
    let body = Body::new(&rig, sizes(&dom, &rig));
    let clip = motion.make("Wag", &body).unwrap().clip;
    let r = save(&mut dom, pup, &rig, &clip, &motion);
    (dom, pup, rig, r)
}

#[test]
fn it_is_kept_where_robloxs_own_editor_keeps_them_and_opens_as_the_same_poses() {
    let (dom, _, _, r) = saved_wag();
    let file = rbx_binary::serialize(&dom).unwrap();
    let dom = rbx_binary::deserialize(&file).unwrap();
    let pup = dom.get(dom.root_refs()[0]).unwrap().children()[0];
    let _ = r;
    let r = saved(&dom, pup, "Wag").unwrap();
    let folder = dom.parent(r).unwrap();
    assert_eq!(dom.get(folder).unwrap().name(), "Pup");
    let rig = Rig::read(&dom, pup);
    let body = Body::new(&rig, sizes(&dom, &rig));
    let (motion, own) = poses(&dom, r, &body);
    assert!(own);
    assert_eq!(motion, Motion::parse(WAG).unwrap());
}

#[test]
fn saving_again_replaces_it() {
    let (mut dom, pup, rig, r) = saved_wag();
    let motion = Motion::parse(&WAG.replace("30", "50")).unwrap();
    let body = Body::new(&rig, sizes(&dom, &rig));
    let clip = motion.make("Wag", &body).unwrap().clip;
    assert_eq!(save(&mut dom, pup, &rig, &clip, &motion), r);
    assert_eq!(poses(&dom, r, &body), (motion, true));
}

#[test]
fn keys_moved_by_hand_win_over_the_poses_it_came_from() {
    let (mut dom, _, rig, r) = saved_wag();
    let mut clip = sequence::read(&dom, r);
    let first = clip.keyframes[0].poses["Tail"].cframe;
    let key = rbx_animation::PoseKey::new(rbx_animation::Frame::new(
        first.position + Vec3::Y,
        first.rotation,
    ));
    clip.set_pose(0.0, "Tail", key);
    sequence::overwrite(&mut dom, r, &clip, Some(&rig));
    let body = Body::new(&rig, sizes(&dom, &rig));
    let (motion, own) = poses(&dom, r, &body);
    assert!(!own);
    assert!(motion.poses.len() > 2);
}

/// The player is a script games run: it has to work as it is.
#[test]
fn a_game_plays_it_with_nothing_uploaded() {
    let (mut dom, pup, rig, r) = saved_wag();
    let clip = sequence::read(&dom, r);
    let copy = playable(&mut dom, pup, &rig, &clip);
    assert_eq!(playable(&mut dom, pup, &rig, &clip), copy_again(&dom, pup));
    let _ = copy;
    let mut runtime = rbx_lua::Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
    runtime
        .run(
            r#"
            local home = game:GetService("ReplicatedStorage").Animations
            assert(#home:GetChildren() == 2 and #home.Pup:GetChildren() == 1)
            assert(type(require(home.Player).play) == "function")
            "#,
        )
        .unwrap();
}

fn copy_again(dom: &WeakDom, model: Ref) -> Ref {
    let storage = place::root_service(dom, "ReplicatedStorage").unwrap();
    let home = place::child(dom, storage, HOME).unwrap();
    let name = dom.get(model).unwrap().name().to_owned();
    let own = place::child(dom, home, &name).unwrap();
    place::child(dom, own, "Wag").unwrap()
}
