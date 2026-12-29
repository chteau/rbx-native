//! Parts that come in while a game draws are put in over a few frames, and
//! the picture ends up the one a scene built from the same place has.

use rbx_dom::{Ref, Variant, WeakDom};
use web_time::Instant;

use super::posed_tests::{decal, drawn, opened, part, set, standing, tag};
use super::tests::settle;
use super::*;

struct Playing {
    dom: WeakDom,
    workspace: Ref,
    /// There from the start.
    ground: Ref,
    headless: Headless,
}

impl Playing {
    fn start() -> Self {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let ground = part(&mut dom, "Part", workspace, 0.0);
        dom.take_changes();
        let headless = opened(&dom);
        Playing {
            dom,
            workspace,
            ground,
            headless,
        }
    }

    /// Takes in what the game did, with no time left for what is new.
    fn hurried(&mut self) {
        let changes = self.dom.take_changes();
        (self.headless)
            .apply_changes_until(&self.dom, &changes, Instant::now())
            .expect("patches");
    }

    /// One picture's turn, with time for a single part.
    fn put_in(&mut self) -> bool {
        (self.headless)
            .put_in_waiting(&self.dom, Instant::now())
            .expect("puts in")
    }

    fn stands(&self, part: Ref) -> bool {
        self.headless.loaded.scene().stands(part)
    }

    fn check(&mut self) {
        while self.put_in() {}
        assert_eq!(self.headless.parts_waiting(), 0);
        settle(&mut self.headless);
        assert_eq!(drawn(&mut self.headless), drawn(&mut opened(&self.dom)));
    }
}

#[test]
fn a_map_streamed_in_comes_part_by_part_in_order_and_ends_up_whole() {
    let mut game = Playing::start();
    let dom = &mut game.dom;
    let model = dom.new_instance("Model", "Map", Some(game.workspace));
    let inner = dom.new_instance("Folder", "Inner", Some(model));
    let parts = [
        part(dom, "Part", model, 10.0),
        part(dom, "MeshPart", inner, 20.0),
        part(dom, "Part", inner, 30.0),
        part(dom, "Part", model, 40.0),
    ];
    for on in parts {
        decal(dom, on);
        tag(dom, on);
    }
    // Hangs off a part that isn't there when it is planned.
    let far = tag(dom, game.workspace);
    set(dom, far, "Adornee", Variant::Ref(parts[3]));
    game.hurried();

    assert_eq!(game.headless.parts_waiting(), 4);
    let mut in_picture = 0;
    while game.put_in() {
        in_picture += 1;
        let there = parts.iter().filter(|&&part| game.stands(part)).count();
        assert_eq!(there, in_picture, "one more each time");
        assert_eq!(game.headless.parts_waiting(), 4 - in_picture);
    }
    assert_eq!(in_picture, 4);
    game.check();
}

#[test]
fn what_is_shown_and_who_is_playing_never_waits() {
    let mut game = Playing::start();
    let dom = &mut game.dom;
    let map = part(dom, "Part", game.workspace, 10.0);
    let player = dom.new_instance("Model", "Player", Some(game.workspace));
    dom.new_instance("Humanoid", "Humanoid", Some(player));
    let limb = part(dom, "Part", player, 20.0);
    let tool = dom.new_instance("Tool", "Tool", Some(player));
    let handle = part(dom, "Part", tool, 21.0);
    let camera = dom.new_instance("Camera", "Camera", Some(game.workspace));
    let arms = part(dom, "Part", camera, 22.0);
    let blast = part(dom, "Part", game.workspace, 23.0);
    dom.new_instance("ParticleEmitter", "Sparks", Some(blast));
    let moved = Variant::CFrame(standing(5.0));
    set(dom, game.ground, "CFrame", moved);
    game.hurried();

    for now in [limb, handle, arms, blast] {
        assert!(game.stands(now));
    }
    assert!(!game.stands(map));
    let ground = game.headless.loaded.scene().placement_of(game.ground);
    assert_eq!(ground.expect("stands").model.w_axis.x, 5.0);
    game.check();
}

#[test]
fn a_part_that_changes_while_it_waits_comes_in_as_it_is_by_then() {
    let mut game = Playing::start();
    let dom = &mut game.dom;
    let model = dom.new_instance("Model", "Map", Some(game.workspace));
    let [written, gone, stored, first] =
        [10.0, 20.0, 30.0, 40.0].map(|x| part(dom, "Part", model, x));
    let storage = dom.new_instance("ReplicatedStorage", "ReplicatedStorage", None);
    game.hurried();
    assert_eq!(game.headless.parts_waiting(), 4);

    let dom = &mut game.dom;
    set(dom, written, "CFrame", Variant::CFrame(standing(15.0)));
    decal(dom, written);
    dom.remove(gone);
    dom.set_parent(stored, Some(storage));
    game.hurried();
    assert_eq!(game.headless.parts_waiting(), 2);
    assert!(![written, gone, stored, first]
        .iter()
        .any(|&p| game.stands(p)));

    // Taken away with all that is in it, and put back.
    game.dom.set_parent(model, Some(storage));
    game.hurried();
    assert_eq!(game.headless.parts_waiting(), 0);
    game.dom.set_parent(model, Some(game.workspace));
    game.hurried();
    assert_eq!(game.headless.parts_waiting(), 2);
    game.check();
    assert!(game.stands(written) && game.stands(first));
    assert!(!game.stands(gone) && !game.stands(stored));
}

#[test]
fn whoever_asks_for_the_whole_picture_gets_it_at_once() {
    let mut game = Playing::start();
    let parts = [10.0, 20.0].map(|x| part(&mut game.dom, "Part", game.workspace, x));
    game.hurried();
    assert_eq!(game.headless.parts_waiting(), 2);
    (game.headless)
        .apply_changes(&game.dom, &[])
        .expect("patches");
    assert!(parts.iter().all(|&part| game.stands(part)));
    assert!(!game.put_in(), "nothing is left");

    part(&mut game.dom, "Part", game.workspace, 30.0);
    game.hurried();
    game.headless.reload(&game.dom).expect("reloads");
    assert_eq!(game.headless.parts_waiting(), 0);
    game.check();
}

#[test]
fn a_part_posed_while_it_waits_is_put_in_where_it_went() {
    let mut game = Playing::start();
    let late = part(&mut game.dom, "Part", game.workspace, 10.0);
    game.hurried();
    let to = standing(12.0);
    set(&mut game.dom, late, "CFrame", Variant::CFrame(to));
    game.dom.take_changes();
    let mut rest = Vec::new();
    (game.headless)
        .pose_parts(&game.dom, &[(late, to)], &mut rest)
        .expect("poses");
    assert_eq!(rest, vec![]);
    assert!(!game.stands(late));
    game.check();
}
