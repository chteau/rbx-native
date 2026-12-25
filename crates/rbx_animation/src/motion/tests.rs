use std::collections::HashMap;

use rbx_dom::{Ref, Variant, WeakDom};
use serde_json::json;

use super::body::Transforms;
use super::*;
use crate::sample::sample;
use crate::{Frame, Rig};

/// A dog of boxes standing on the ground: a leg of three bones each side,
/// and a tail. Its joints are turned every which way, as real rigs' are.
struct Dog {
    rig: Rig,
    sizes: HashMap<Ref, Vec3>,
}

impl Dog {
    fn new() -> Dog {
        let mut dom = WeakDom::new();
        let model = dom.new_instance("Model", "Dog", None);
        let mut parts: BTreeMap<String, (Ref, Vec3)> = BTreeMap::new();
        let mut sizes = HashMap::new();
        let mut add = |name: &str, over: &str, joint: Vec3, at: Vec3, size: Vec3| {
            let part = dom.new_instance("Part", name, Some(model));
            let place = Variant::CFrame(Frame::at(at).to_data());
            dom.set_property(part, "CFrame", place).unwrap();
            sizes.insert(part, size);
            if let Some(&(above, from)) = parts.get(over) {
                let motor = dom.new_instance("Motor6D", name, Some(part));
                let turned = Frame::angles(0.4, 1.1, -0.7).rotation;
                for (key, value) in [("Part0", above), ("Part1", part)] {
                    dom.set_property(motor, key, Variant::Ref(value)).unwrap();
                }
                for (key, value) in [("C0", joint - from), ("C1", joint - at)] {
                    let frame = Frame::new(value, turned).to_data();
                    dom.set_property(motor, key, Variant::CFrame(frame))
                        .unwrap();
                }
            }
            parts.insert(name.to_owned(), (part, at));
        };
        let v = Vec3::new;
        let body = v(0., 3., 0.);
        add("HumanoidRootPart", "", body, body, v(1., 1., 1.));
        add("Body", "HumanoidRootPart", body, body, v(1., 1., 4.));
        add(
            "Tail",
            "Body",
            v(0., 3., 2.),
            v(0., 3., 3.),
            v(0.3, 0.3, 2.),
        );
        for (side, x) in [("Left", -0.5), ("Right", 0.5)] {
            let name = |part: &str| format!("{side}{part}");
            let (hip, knee, ankle) = (v(x, 2.8, 0.), v(x, 1.6, -0.2), v(x, 0.4, 0.));
            let small = v(0.3, 1.2, 0.3);
            add(&name("Thigh"), "Body", hip, (hip + knee) / 2., small);
            add(
                &name("Shin"),
                &name("Thigh"),
                knee,
                (knee + ankle) / 2.,
                small,
            );
            add(
                &name("Paw"),
                &name("Shin"),
                ankle,
                v(x, 0.2, -0.1),
                v(0.4, 0.4, 0.6),
            );
        }
        Dog {
            rig: Rig::read(&dom, model),
            sizes,
        }
    }

    fn body(&self) -> Body<'_> {
        Body::new(&self.rig, self.sizes.clone())
    }

    fn pose(&self, clip: &crate::Clip, time: f32) -> Transforms {
        let sampled = sample(clip, time);
        sampled.into_iter().map(|(k, v)| (k, v.transform)).collect()
    }
}

fn motion(value: Value) -> Motion {
    Motion::from_value(value).unwrap()
}

/// The turn of `bone` in the model's axes, in degrees about X.
fn pitch(dog: &Dog, clip: &crate::Clip, bone: &str, time: f32) -> f32 {
    let body = dog.body();
    let joint = body.joint(bone).unwrap();
    let (turn, _) = body.read(joint, &dog.pose(clip, time)[bone]);
    let (axis, angle) = turn.to_axis_angle();
    angle.to_degrees() * axis.x.signum()
}

#[test]
fn a_turn_is_about_the_models_axes_whatever_way_the_joint_stands() {
    let dog = Dog::new();
    let made =
        motion(json!({ "length": 1, "poses": [{ "at": 0, "bones": { "Tail": [30, 0, 0] } }] }));
    let made = made.make("Up", &dog.body()).unwrap();
    let body = dog.body();
    let world = body.world(&dog.pose(&made.clip, 0.5));
    let tail = dog.rig.joints[body.joint("Tail").unwrap()].part1;
    // A tail points back, so up is a turn about X the other way.
    let end = world[&tail].position - Vec3::new(0., 0., 2.);
    assert!(end.distance(Vec3::new(0., -0.5, 0.866)) < 0.01, "{end}");
}

#[test]
fn it_goes_on_through_a_pose_but_never_past_one() {
    let dog = Dog::new();
    let at = |t: f32, turn: f32| json!({ "at": t, "bones": { "Tail": [turn, 0, 0] } });
    let made = motion(json!({ "poses": [at(0., 0.), at(0.5, 20.), at(1., 60.), at(1.5, 60.)] }));
    let clip = made.make("Swing", &dog.body()).unwrap().clip;
    let speed =
        |t: f32| pitch(&dog, &clip, "Tail", t + 0.03) - pitch(&dog, &clip, "Tail", t - 0.03);
    assert!(speed(0.5) > 2., "it stopped at a pose on its way");
    for i in 0..=90 {
        let turn = pitch(&dog, &clip, "Tail", i as f32 / 60.);
        assert!((-0.5..60.5).contains(&turn), "{turn}");
    }
    assert!((pitch(&dog, &clip, "Tail", 1.25) - 60.).abs() < 0.5);
}

#[test]
fn a_foot_stays_where_it_is_told_while_the_body_moves() {
    let dog = Dog::new();
    let pose = |t: f32, down: f32, over: f32| {
        json!({ "at": t, "bones": { "Body": { "move": [over, down, 0] } },
                "reach": { "LeftPaw": [0, 0, 0], "RightPaw": [0, 0, 0] } })
    };
    let made =
        motion(json!({ "poses": [pose(0., -0.1, 0.), pose(0.4, -0.9, 0.4), pose(1., -0.2, 0.)] }));
    let made = made.make("Crouch", &dog.body()).unwrap();
    assert_eq!(made.notes, Vec::<String>::new());
    let body = dog.body();
    for i in 0..=100 {
        let world = body.world(&dog.pose(&made.clip, i as f32 / 100.));
        for paw in ["LeftPaw", "RightPaw"] {
            let part = dog.rig.joints[body.joint(paw).unwrap()].part1;
            let off = world[&part].position.distance(body.rest[&part].position);
            assert!(off < 0.03, "{paw} moved {off} at {i}");
            assert!(body.turned(part, &world).to_axis_angle().1 < 0.04);
        }
    }
}

#[test]
fn a_leg_that_is_too_short_says_so() {
    let dog = Dog::new();
    let made = motion(json!({ "length": 1, "poses": [
        { "at": 0, "bones": { "Body": { "move": [0, 2, 0] } }, "reach": { "LeftPaw": [0, 0, 0] } }] }));
    let notes = made.make("High", &dog.body()).unwrap().notes;
    assert!(
        notes[0].starts_with("LeftPaw can't get as far"),
        "{notes:?}"
    );
}

fn walk() -> Value {
    json!({ "length": 1, "loop": true, "priority": "Movement", "mirror_half": true, "poses": [
        { "at": 0, "bones": { "Body": { "move": [0, -0.25, 0] } },
          "reach": { "LeftPaw": [0, 0, -0.6], "RightPaw": [0, 0, 0.6] } },
        { "at": 0.25, "bones": { "Body": { "move": [0, -0.15, 0] } }, "reach": { "RightPaw": [0, 0.4, 0] } }] })
}

#[test]
fn half_a_walk_makes_a_whole_one_that_does_not_slide() {
    let dog = Dog::new();
    let made = motion(walk()).make("Walk", &dog.body()).unwrap();
    // A paw goes back 1.2 studs in half a second.
    assert_eq!(made.notes.len(), 1, "{:?}", made.notes);
    assert!(
        made.notes[0].contains("planted when it travels at 2.4"),
        "{:?}",
        made.notes
    );
    let (a, b) = (dog.pose(&made.clip, 0.1), dog.pose(&made.clip, 0.6));
    let body = dog.body();
    let (a, b) = (body.world(&a), body.world(&b));
    let paw = |name: &str| dog.rig.joints[body.joint(name).unwrap()].part1;
    let (left, right) = (a[&paw("LeftPaw")].position, b[&paw("RightPaw")].position);
    assert!(left.distance(right * Vec3::new(-1., 1., 1.)) < 0.02);
    // The loop closes.
    let (first, last) = (
        dog.pose(&made.clip, 0.),
        made.clip.keyframes.last().unwrap(),
    );
    for (bone, key) in &last.poses {
        assert!(first[bone].rotation.angle_between(key.cframe.rotation) < 0.01);
    }
}

#[test]
fn what_is_wrong_with_it_is_said() {
    let dog = Dog::new();
    let notes = |value| {
        motion(value)
            .make("X", &dog.body())
            .unwrap()
            .notes
            .join("\n")
    };
    let sunk = notes(
        json!({ "length": 1, "poses": [{ "at": 0, "bones": { "Body": { "move": [0, -1, 0] } } }] }),
    );
    assert!(
        sunk.contains("LeftPaw goes 1.00 studs into the ground"),
        "{sunk}"
    );
    let jump = notes(json!({ "loop": true, "length": 1, "poses": [
        { "at": 0, "ease": "linear", "bones": { "Tail": [0, 0, 0] } },
        { "at": 1, "bones": { "Tail": [0, 40, 0] } }] }));
    assert!(jump.contains("loop jumps") || jump.is_empty(), "{jump}");
    let over = notes(
        json!({ "length": 1, "poses": [{ "at": 0, "bones": { "LeftShin": [20, 0, 0] },
        "reach": { "LeftPaw": [0, 0, 0] } }] }),
    );
    assert!(
        over.contains("LeftShin follows where LeftPaw reaches"),
        "{over}"
    );
}

#[test]
fn a_loose_tail_drags_behind_and_catches_up() {
    let dog = Dog::new();
    let of = |loose: f32| {
        let made = motion(json!({ "loose": { "Tail": loose }, "poses": [
            { "at": 0, "bones": { "Body": [0, 0, 0] } },
            { "at": 0.2, "bones": { "Body": [0, 60, 0] } },
            { "at": 3, "bones": { "Body": [0, 60, 0] } }] }));
        made.make("Turn", &dog.body()).unwrap().clip
    };
    let body = dog.body();
    let tail = |clip: &crate::Clip, time: f32| {
        let joint = body.joint("Tail").unwrap();
        let pose = dog.pose(clip, time);
        let turn = pose.get("Tail").map(|t| body.read(joint, t).0);
        turn.map_or(0., |t| t.to_axis_angle().1.to_degrees())
    };
    let clip = of(0.8);
    assert!(tail(&clip, 0.2) > 15., "{}", tail(&clip, 0.2));
    assert!(tail(&clip, 3.) < 2., "{}", tail(&clip, 3.));
    assert!(tail(&of(0.), 0.2) < 0.1);
}

#[test]
fn few_keys_are_kept_and_markers_are_there() {
    let dog = Dog::new();
    let mut value = walk();
    value["poses"][1]["marker"] = json!("Step");
    let clip = motion(value).make("Walk", &dog.body()).unwrap().clip;
    let tail = clip
        .keyframes
        .iter()
        .filter(|k| k.poses.contains_key("Body"))
        .count();
    assert!((5..30).contains(&tail), "{tail}");
    let marked = clip.keyframes.iter().filter(|k| !k.markers.is_empty());
    assert_eq!(marked.map(|k| k.time).collect::<Vec<_>>(), [0.25, 0.75]);
}

#[test]
fn changes_are_laid_over_the_poses_they_name() {
    let motion = motion(walk());
    let changed = motion
        .changed(
            Some(&json!({ "loose": { "Tail": 0.5 } })),
            &[
                json!({ "at": 0.25, "bones": { "Tail": [5, 0, 0], "Body": null }, "ease": "out" }),
                json!({ "at": 0.1, "bones": { "Tail": [0, 5, 0] } }),
            ],
        )
        .unwrap();
    assert_eq!(changed.poses.len(), 3);
    assert_eq!(changed.poses[1].at, 0.1);
    let last = &changed.poses[2];
    assert_eq!(last.ease, Ease::Out);
    assert_eq!(last.bones.keys().collect::<Vec<_>>(), ["Tail"]);
    assert_eq!(last.reach.len(), 1);
    let gone = changed.changed(None, &[json!({ "at": 0.1, "remove": true })]);
    assert_eq!(gone.unwrap().poses.len(), 2);
    assert!(motion
        .changed(None, &[json!({ "at": 0.7, "remove": true })])
        .is_err());
    assert_eq!(Motion::parse(&motion.to_json()).unwrap(), motion);
}

#[test]
fn mistakes_are_told_plainly() {
    let dog = Dog::new();
    let bad = |value: Value| match Motion::from_value(value) {
        Ok(motion) => motion.make("X", &dog.body()).err().unwrap(),
        Err(why) => why,
    };
    let at = |t: f32| json!({ "at": t, "bones": { "Tail": [0, 0, 0] } });
    assert!(bad(json!({ "poses": [at(0.)] })).contains("give `length`"));
    assert!(bad(json!({ "length": 1, "poses": [at(2.)] })).contains("after the end"));
    assert!(bad(json!({ "poses": [at(1.), at(1.)] })).contains("two poses are at 1"));
    assert!(
        bad(json!({ "length": 1, "mirror_half": true, "poses": [at(0.8)] })).contains("middle")
    );
    let bone = bad(json!({ "poses": [{ "at": 1, "bones": { "Wing": [0, 0, 0] } }] }));
    assert!(
        bone.contains("no bone \"Wing\"") && bone.contains("LeftPaw"),
        "{bone}"
    );
    let shape = bad(json!({ "poses": [at(0.), { "at": 1, "bones": { "Tail": 4 } }] }));
    assert!(shape.starts_with("pose 2: a bone is [x, y, z]"), "{shape}");
    let reach = bad(json!({ "poses": [{ "at": 1, "reach": { "Tail": [0, 0, 0] } }] }));
    assert!(reach.contains("Tail can't `reach`"), "{reach}");
    assert!(
        bad(json!({ "length": 1, "priority": "Loud", "poses": [at(0.)] })).contains("Movement")
    );
}

#[test]
fn a_clip_made_by_hand_reads_as_poses_that_play_the_same() {
    let dog = Dog::new();
    let body = dog.body();
    let clip = motion(walk()).make("Walk", &body).unwrap().clip;
    let again = Motion::of(&clip, &body).make("Walk", &body).unwrap().clip;
    for i in 0..=20 {
        let (a, b) = (
            dog.pose(&clip, i as f32 / 20.),
            dog.pose(&again, i as f32 / 20.),
        );
        for (bone, a) in &a {
            assert!(
                a.rotation.angle_between(b[bone].rotation) < 0.03,
                "{bone} at {i}"
            );
        }
    }
}

#[test]
fn a_bent_leg_ends_where_it_was_sent() {
    let dog = Dog::new();
    let body = dog.body();
    let limb = super::limb::Limb::new(&body, body.joint("LeftPaw").unwrap()).unwrap();
    for off in [[0., 0.8, -0.5], [0.3, 0.2, 0.6], [0., 1.4, 0.]] {
        let mut frame = Transforms::new();
        limb.solve(&body, &mut frame, off.into(), glam::Quat::IDENTITY);
        let miss = limb.miss(&body, &frame, off.into());
        assert!(miss < 0.01, "{off:?} missed by {miss}");
    }
}

#[test]
fn a_rig_is_told_bone_by_bone() {
    let dog = Dog::new();
    let said = dog.body().told();
    assert!(
        said.starts_with("It stands 3.50 studs tall, its ground at Y -3.00"),
        "{said}"
    );
    assert!(said.contains("- LeftPaw, on LeftShin, turns about [-0.50, -2.60, 0.00], 0.40 x 0.40 x 0.60, can `reach`"), "{said}");
    assert!(said.contains("- Tail, on Body") && !said.contains("0.30 x 0.30 x 2.00, can"));
}

#[test]
fn a_turned_foot_rolls_on_the_ground() {
    let dog = Dog::new();
    let made = motion(json!({ "length": 1, "poses": [{ "at": 0,
        "bones": { "Body": { "move": [0, -0.6, 0] }, "LeftPaw": [-40, 0, 0] }, "reach": { "LeftPaw": [0, 0, 0] } }] }));
    let made = made.make("Tiptoe", &dog.body()).unwrap();
    let body = dog.body();
    let world = body.world(&dog.pose(&made.clip, 0.));
    let paw = dog.rig.joints[body.joint("LeftPaw").unwrap()].part1;
    let low = body
        .corners(paw, &world)
        .iter()
        .map(|p| p.y)
        .fold(f32::MAX, f32::min);
    assert!((low - body.ground).abs() < 0.01, "{low}");
}
