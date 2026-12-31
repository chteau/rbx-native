//! A closed room of one-stud walls, the repro from a 74k-part city: a red
//! `PointLight` inside it has to light the floor at every quality level
//! (Studio shows it at level 1 too), and with the light off the floor in the
//! middle of the room is dark at 14:36 with `OutdoorAmbient` up, the sun and
//! the sky shut out by the roof the way Studio shuts them out. A box beside
//! the lamp takes its light on the faces turned away from it too, as the
//! voxel grid Studio keeps the lamp in lights them.
//!
//! Needs a GPU. Without one the test says so and passes, the same way
//! `isolation.rs` does.

use glam::Vec3;
use rbx_dom::{CFrameData, Color3Data, Instance, Ref, Variant, Vector3Data, WeakDom};
use rbx_viewer::{Headless, QualityLevel};

const SIZE: (u32, u32) = (320, 200);
const DRAIN: usize = 8;
const ROOM: [f32; 3] = [-142.0, 0.0, -330.0];
const NEON: u32 = 288;
const FOV: f32 = 70.0;

struct Place {
    dom: WeakDom,
    next: u32,
}

impl Place {
    fn new() -> Self {
        let mut dom = WeakDom::new();
        dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
        dom.set_parent(Ref::new(1), None);
        Place { dom, next: 2 }
    }

    /// A `class` under `parent` (the DataModel root for `None`).
    fn add(&mut self, class: &str, parent: Option<u32>, properties: rbx_dom::Properties) -> u32 {
        let id = self.next;
        self.next += 1;
        let mut instance = Instance::new(Ref::new(id), class, class);
        *instance.properties_mut() = properties;
        self.dom.insert(instance);
        self.dom.set_parent(Ref::new(id), parent.map(Ref::new));
        id
    }

    fn part(&mut self, at: [f32; 3], size: [f32; 3], color: [u8; 3], material: u32) -> u32 {
        let mut properties = rbx_dom::Properties::new();
        let vector = |[x, y, z]: [f32; 3]| Vector3Data { x, y, z };
        properties.insert("size".into(), Variant::Vector3(vector(size)));
        properties.insert(
            "CFrame".into(),
            Variant::CFrame(CFrameData {
                position: vector([ROOM[0] + at[0], ROOM[1] + at[1], ROOM[2] + at[2]]),
                rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            }),
        );
        let [r, g, b] = color;
        properties.insert("Color3uint8".into(), Variant::Color3uint8 { r, g, b });
        properties.insert("Material".into(), Variant::Enum(material));
        self.add("Part", Some(1), properties)
    }
}

/// The room, 40 by 15 by 40 inside one-stud walls on a big baseplate, a
/// red lamp hanging in its middle, and `Lighting` at 14:36 with shadows on.
fn room(lamp_on: bool, outdoor: f32) -> WeakDom {
    room_with(lamp_on, outdoor, |_| {})
}

/// [`room`], with `furnish` adding parts inside it.
fn room_with(lamp_on: bool, outdoor: f32, furnish: impl FnOnce(&mut Place)) -> WeakDom {
    const PLASTIC: u32 = 256;
    let grey = [163, 162, 165];
    let mut place = Place::new();
    place.part(
        [0.0, -8.0, 0.0],
        [2048.0, 16.0, 2048.0],
        [99, 95, 98],
        PLASTIC,
    );
    place.part([0.0, 0.5, 0.0], [40.0, 1.0, 40.0], [204, 204, 204], PLASTIC);
    place.part([0.0, 15.5, 0.0], [40.0, 1.0, 40.0], grey, PLASTIC);
    for (at, size) in [
        ([19.5, 8.0, 0.0], [1.0, 15.0, 40.0]),
        ([-19.5, 8.0, 0.0], [1.0, 15.0, 40.0]),
        ([0.0, 8.0, 19.5], [40.0, 15.0, 1.0]),
        ([0.0, 8.0, -19.5], [40.0, 15.0, 1.0]),
    ] {
        place.part(at, size, grey, PLASTIC);
    }
    furnish(&mut place);
    let lamp = place.part([0.0, 8.0, 0.0], [1.0, 1.0, 1.0], [255, 0, 0], NEON);
    let color = |r, g, b| Variant::Color3(Color3Data { r, g, b });
    let light = rbx_dom::Properties::from([
        ("Range".into(), Variant::Float32(40.0)),
        ("Brightness".into(), Variant::Float32(10.0)),
        ("Color".into(), color(1.0, 0.0, 0.0)),
        ("Enabled".into(), Variant::Bool(lamp_on)),
    ]);
    place.add("PointLight", Some(lamp), light);

    let lighting = rbx_dom::Properties::from([
        ("ClockTime".into(), Variant::Float32(14.6)),
        ("GlobalShadows".into(), Variant::Bool(true)),
        ("Technology".into(), Variant::Enum(3)),
        ("OutdoorAmbient".into(), color(outdoor, outdoor, outdoor)),
        ("Ambient".into(), color(0.0, 0.0, 0.0)),
        ("EnvironmentDiffuseScale".into(), Variant::Float32(1.0)),
        ("EnvironmentSpecularScale".into(), Variant::Float32(1.0)),
    ]);
    place.add("Lighting", None, lighting);
    place.dom.take_changes();
    place.dom
}

/// The frame from inside the room, looking down at the floor across the
/// lamp, at `level`; `None` without a GPU.
fn render(dom: &WeakDom, level: u8) -> Option<Vec<u8>> {
    render_from(dom, level, [-14.0, 12.0, -14.0], [4.0, 1.0, 4.0])
}

/// The frame from `eye` toward `look_at`, both from the room's centre.
fn render_from(dom: &WeakDom, level: u8, eye: [f32; 3], look_at: [f32; 3]) -> Option<Vec<u8>> {
    let mut headless = match Headless::from_dom(dom, false) {
        Ok(headless) => headless,
        Err(why) => {
            println!("skipped: no GPU to render with ({why})");
            return None;
        }
    };
    let world = |[x, y, z]: [f32; 3]| [ROOM[0] + x, ROOM[1] + y, ROOM[2] + z];
    headless.open_at(world(eye), world(look_at), FOV);
    headless.set_quality(QualityLevel::Level(level));
    let (width, height) = SIZE;
    for _ in 0..DRAIN {
        headless.render_frame(width, height).expect("a frame");
    }
    headless.take_frame().expect("the last frame");
    headless.render_frame(width, height).expect("a frame");
    Some(
        headless
            .take_frame()
            .expect("the compared frame")
            .expect("one frame in flight")
            .pixels,
    )
}

/// The mean colour of the bottom fifth of the frame: the floor between the
/// camera and the lamp.
fn floor(pixels: &[u8]) -> [f32; 3] {
    let rows = SIZE.1 * 4 / 5..SIZE.1;
    let mut sum = [0.0f32; 3];
    let mut count = 0.0;
    for y in rows {
        for x in SIZE.0 / 4..SIZE.0 * 3 / 4 {
            let at = ((y * SIZE.0 + x) * 4) as usize;
            for (channel, total) in sum.iter_mut().enumerate() {
                *total += f32::from(pixels[at + channel]);
            }
            count += 1.0;
        }
    }
    sum.map(|total| total / count)
}

#[test]
fn the_lamp_lights_the_floor_red_at_every_level() {
    let place = room(true, 0.0);
    for level in [1, 4, 21] {
        let Some(pixels) = render(&place, level) else {
            return;
        };
        let [r, g, b] = floor(&pixels);
        assert!(
            r > 60.0 && r > 2.0 * g && r > 2.0 * b,
            "level {level}: {r} {g} {b}"
        );
    }
}

#[test]
fn the_middle_of_a_closed_room_is_dark_with_the_lamp_off() {
    let place = room(false, 0.5);
    for level in [1, 21] {
        let Some(pixels) = render(&place, level) else {
            return;
        };
        let [r, g, b] = floor(&pixels);
        assert!(r.max(g).max(b) < 40.0, "level {level}: {r} {g} {b}");
    }
}

/// The light grid's layers are four studs apart. A ceiling right on the line
/// between two of them reads the room's air whichever way rounding goes: it
/// used to read the daylight on top of the roof for some pixels, in stripes.
#[test]
fn a_ceiling_on_a_line_of_the_light_grid_is_lit_from_its_own_side() {
    let hall = |ceiling: f32| {
        room_with(false, 0.8, |place| {
            let mut wall = |at: [f32; 3], size| {
                place.part([at[0] + 100.0, at[1], at[2]], size, [204, 204, 204], 272);
            };
            wall([0.0, ceiling + 0.5, 0.0], [40.0, 1.0, 40.0]);
            for side in [-19.5, 19.5] {
                wall([side, ceiling / 2.0, 0.0], [1.0, ceiling, 40.0]);
                wall([0.0, ceiling / 2.0, side], [40.0, ceiling, 1.0]);
            }
        })
    };
    let (eye, look_at) = ([90.0, 4.0, -10.0], [102.0, 12.0, 4.0]);
    for level in [1, 4, 21] {
        let mut seen = Vec::new();
        for ceiling in [11.999, 12.001] {
            let Some(pixels) = render_from(&hall(ceiling), level, eye, look_at) else {
                return;
            };
            seen.push(patch(&pixels, project(eye, look_at, look_at))[0]);
        }
        assert!((seen[0] - seen[1]).abs() < 2.0, "level {level}: {seen:?}");
    }
}

/// Where `point` (from the room's centre) lands in a frame from `eye` toward
/// `look_at`, in pixels.
fn project(eye: [f32; 3], look_at: [f32; 3], point: [f32; 3]) -> (u32, u32) {
    let eye = Vec3::from(eye);
    let forward = (Vec3::from(look_at) - eye).normalize();
    let right = forward.cross(Vec3::Y).normalize();
    let up = right.cross(forward);
    let d = Vec3::from(point) - eye;
    let depth = d.dot(forward);
    let half = (FOV.to_radians() / 2.0).tan();
    let aspect = SIZE.0 as f32 / SIZE.1 as f32;
    let x = 0.5 + d.dot(right) / (depth * half * aspect) / 2.0;
    let y = 0.5 - d.dot(up) / (depth * half) / 2.0;
    ((x * SIZE.0 as f32) as u32, (y * SIZE.1 as f32) as u32)
}

/// The mean colour of a 5 by 5 patch round `at`.
fn patch(pixels: &[u8], (cx, cy): (u32, u32)) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    for y in cy - 2..=cy + 2 {
        for x in cx - 2..=cx + 2 {
            let at = ((y * SIZE.0 + x) * 4) as usize;
            for (channel, total) in sum.iter_mut().enumerate() {
                *total += f32::from(pixels[at + channel]);
            }
        }
    }
    sum.map(|total| total / 25.0)
}

/// Under ShadowMap the lamp lives in the voxel grid, which lights every face
/// round it, the ones turned away from it too: a white box beside the lamp
/// shows its far faces red, as in Studio, not black. Under Future it does
/// too up to level 12, and from 13 those faces go dark.
#[test]
fn the_faces_of_a_box_turned_away_from_the_lamp_still_take_its_light() {
    let furnish = |place: &mut Place| {
        place.part([6.0, 3.0, 6.0], [4.0, 4.0, 4.0], [248, 248, 248], 272);
    };
    let shadow_map = room_with(true, 0.0, furnish);
    let mut future = room_with(true, 0.0, furnish);
    let lighting = future.root_refs().iter().copied().find(|&id| {
        future
            .get(id)
            .is_some_and(|instance| instance.class() == "Lighting")
    });
    future
        .set_property(lighting.unwrap(), "Technology", Variant::Enum(4))
        .unwrap();
    future.take_changes();

    let (eye, look_at) = ([16.0, 9.0, 16.0], [2.0, 4.0, 2.0]);
    for (dom, level, lit) in [
        (&shadow_map, 1, true),
        (&shadow_map, 4, true),
        (&shadow_map, 21, true),
        (&future, 4, true),
        (&future, 12, true),
        (&future, 21, false),
    ] {
        let Some(pixels) = render_from(dom, level, eye, look_at) else {
            return;
        };
        for face in [[6.0, 3.0, 8.0], [8.0, 3.0, 6.0]] {
            let [r, g, b] = patch(&pixels, project(eye, look_at, face));
            assert_eq!(
                r > 80.0 && r > 2.0 * g && r > 2.0 * b,
                lit,
                "level {level}, face at {face:?}: {r} {g} {b}"
            );
        }
    }
}

/// A street lamp at night lights the ground as much with the lean shaders of
/// the lowest levels as with the full ones, under it and to the side.
#[test]
fn a_spot_light_lights_the_ground_the_same_at_the_lowest_levels() {
    let mut dom = room_with(false, 0.0, |place| {
        let lamp = place.part([100.0, 28.0, 0.0], [1.0, 1.0, 1.0], [255, 255, 255], 272);
        let light = rbx_dom::Properties::from([
            ("Range".into(), Variant::Float32(60.0)),
            ("Angle".into(), Variant::Float32(90.0)),
            ("Brightness".into(), Variant::Float32(10.0)),
            (
                "Color".into(),
                Variant::Color3(Color3Data {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                }),
            ),
            // Bottom.
            ("Face".into(), Variant::Enum(4)),
        ]);
        place.add("SpotLight", Some(lamp), light);
    });
    let lighting = dom.root_refs().iter().copied().find(|&id| {
        dom.get(id)
            .is_some_and(|instance| instance.class() == "Lighting")
    });
    dom.set_property(lighting.unwrap(), "ClockTime", Variant::Float32(0.0))
        .unwrap();
    dom.take_changes();

    let (eye, look_at) = ([100.0, 20.0, 30.0], [100.0, 0.0, 0.0]);
    let grounds = [[100.0, 0.0, 0.0], [110.0, 0.0, 0.0], [160.0, 0.0, -20.0]];
    let mut seen = Vec::new();
    for level in [1, 3, 4] {
        let Some(pixels) = render_from(&dom, level, eye, look_at) else {
            return;
        };
        seen.push(grounds.map(|at| patch(&pixels, project(eye, look_at, at))[0]));
    }
    let full = seen[2];
    assert!(full[0] > 60.0 && full[0] > full[2] + 40.0, "{full:?}");
    // Level 1 draws at half size, which smears the lamp's own shadow.
    for (lean, slack) in seen.iter().zip([12.0, 3.0]) {
        for (lean, full) in lean.iter().zip(full) {
            assert!((lean - full).abs() < slack, "{seen:?}");
        }
    }
}
