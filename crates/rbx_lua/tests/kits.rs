//! `rbxnative.build` and `rbxnative.check` in the Command Bar runtime.

use rbx_dom::{Instance, Ref, WeakDom};
use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;

fn printed(source: &str) -> String {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
    let mut runtime =
        Runtime::new(dom, ReflectionDatabase::embedded()).expect("runtime must start");
    runtime
        .run(source)
        .unwrap_or_else(|err| panic!("{source} failed: {err}"))
        .text()
}

const FLOOR: &str = r##"
local B, C = rbxnative.build, rbxnative.check
local floor = B.part{ size = Vector3.new(40, 1, 40), at = Vector3.new(0, -0.5, 0), name = "Floor", color = "#7a7a7a" }
"##;

#[test]
fn a_wall_with_a_door_is_clean() {
    let out = printed(&format!(
        "{FLOOR}
        local wall = B.wall{{ from = Vector3.new(-10, 0, 0), to = Vector3.new(10, 0, 0), height = 10,
            openings = {{ {{ at = 10 }} }} }}
        local r = C.build(workspace)
        print(r.summary, #wall:GetChildren())"
    ));
    assert_eq!(out, "clean: 4 parts, no issues 3");
}

#[test]
fn a_low_door_is_reported() {
    let out = printed(&format!(
        "{FLOOR}
        B.wall{{ from = Vector3.new(-10, 0, 0), to = Vector3.new(10, 0, 0), height = 10,
            openings = {{ {{ at = 10, height = 5 }} }} }}
        print(C.build(workspace).counts.door)"
    ));
    assert_eq!(out, "1");
}

#[test]
fn coplanar_faces_gaps_and_floating_parts_are_caught() {
    let out = printed(&format!(
        "{FLOOR}
        -- z-fight: two boxes sharing their top face, different colours
        B.part{{ size = Vector3.new(4, 2, 4), at = Vector3.new(0, 1, 0), color = '#ff0000' }}
        B.part{{ size = Vector3.new(2, 2, 2), at = Vector3.new(1, 1, 1), color = '#00ff00' }}
        -- gap: a box 0.02 off the floor... resting on nothing
        B.part{{ size = Vector3.new(2, 2, 2), at = Vector3.new(10, 1.02, 10), grid = false }}
        -- floating
        B.part{{ size = Vector3.new(2, 2, 2), at = Vector3.new(-10, 8, -10) }}
        local r = C.build(workspace)
        print(r.counts.zfight ~= nil, r.counts.gap, r.counts.floating)"
    ));
    assert_eq!(out, "true 1 1");
}

#[test]
fn place_on_puts_a_part_flush_on_a_face() {
    let out = printed(&format!(
        "{FLOOR}
        local table_ = B.part{{ size = Vector3.new(6, 3, 4), at = Vector3.new(0, 1.5, 0) }}
        local lamp = B.part{{ size = Vector3.new(1, 2, 1) }}
        B.placeOn(lamp, table_)
        local side = B.part{{ size = Vector3.new(1, 1, 1) }}
        B.placeOn(side, table_, {{ face = 'Right', align = Vector2.new(0, -1) }})
        print(lamp.Position, side.Position, C.build(workspace).ok)"
    ));
    assert_eq!(out, "0, 4, 0 3.5, 0.5, 0 true");
}

#[test]
fn stairs_climb_in_humanoid_steps() {
    let out = printed(&format!(
        "{FLOOR}
        local s = B.stairs{{ from = Vector3.new(0, 0, 0), to = Vector3.new(0, 6, -12), width = 4 }}
        print(#s:GetChildren(), C.build(workspace).counts.floating)"
    ));
    assert_eq!(out, "6 nil");
}

#[test]
fn views_give_five_cameras_for_screen_capture() {
    let out = printed(
        "local B = rbxnative.build
        local p = B.part{ size = Vector3.new(4, 4, 4), at = Vector3.new(0, 2, 0) }
        local v = B.views(p)
        print(#v, v[1].name, #v[1].camera_position)",
    );
    assert_eq!(out, "5 three_quarter 3");
}

#[test]
fn a_gable_roof_sits_on_its_walls() {
    let out = printed(&format!(
        "{FLOOR}
        local box = B.part{{ size = Vector3.new(16, 10, 12), at = Vector3.new(0, 5, 0) }}
        local roof = B.roof{{ over = box, pitch = 30 }}
        print(#roof:GetChildren(), C.build(workspace).counts.floating)"
    ));
    assert_eq!(out, "7 nil");
}

#[test]
fn a_model_resting_on_the_floor_outside_it_is_supported() {
    let out = printed(&format!(
        "{FLOOR}
        local top = B.part{{ size = Vector3.new(6, 1, 4), at = Vector3.new(0, 3.5, 0) }}
        local leg = B.part{{ size = Vector3.new(1, 3, 1), at = Vector3.new(0, 1.5, 0) }}
        local m = B.group('Table', {{ top, leg }})
        local r = C.build(m)
        print(r.summary)"
    ));
    assert_eq!(out, "clean: 2 parts, no issues");
}

#[test]
fn a_table_on_two_legs_along_one_edge_is_unbalanced() {
    let out = printed(&format!(
        "{FLOOR}
        local top = B.part{{ size = Vector3.new(6, 0.5, 4), at = Vector3.new(0, 3.25, 0) }}
        local leg = B.part{{ size = Vector3.new(0.5, 3, 0.5) }}
        B.placeOn(leg, top, {{ face = 'Bottom', align = Vector2.new(-1, -1) }})
        B.array(leg, 2, Vector3.new(5.5, 0, 0))
        print(C.build(workspace).counts.unbalanced)
        local far = B.part{{ size = Vector3.new(0.5, 3, 0.5) }}
        B.placeOn(far, top, {{ face = 'Bottom', align = Vector2.new(1, 1) }})
        print(C.build(workspace).counts.unbalanced)"
    ));
    assert_eq!(out, "1\nnil");
}

#[test]
fn a_room_with_a_table_and_a_fence_is_clean() {
    let out = printed(&format!(
        "{FLOOR}
        B.room{{ at = Vector3.new(0, 0, 0), size = Vector3.new(16, 10, 12),
            doors = {{ {{ side = 'Front' }} }}, windows = {{ {{ side = 'Left' }}, {{ side = 'Right', at = 2 }} }} }}
        local top = B.part{{ size = Vector3.new(4, 0.4, 2), at = Vector3.new(2, 3.3, 2) }}
        print(#B.legs(top))
        B.fence({{ Vector3.new(-14, 0, -14), Vector3.new(14, 0, -14), Vector3.new(14, 0, 14) }})
        print(C.build(workspace).summary)"
    ));
    let mut lines = out.lines();
    assert_eq!(lines.next(), Some("4"));
    assert!(lines.next().unwrap().starts_with("clean:"), "{out}");
}

#[test]
fn a_bare_wall_is_plain_but_a_slab_edge_is_not() {
    let out = printed(&format!(
        "{FLOOR}
        B.part{{ size = Vector3.new(20, 10, 1), at = Vector3.new(0, 5, 0), name = 'Bare' }}
        local r = C.build(workspace)
        local flagged = {{}}
        for _, i in r.issues do if i.kind == 'plain' then table.insert(flagged, i.path) end end
        print(table.concat(flagged, ' '))"
    ));
    assert_eq!(out, "Workspace.Bare");
}
