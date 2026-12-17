//! A closed room of one-stud walls, the repro from a 74k-part city: a red
//! `PointLight` inside it has to light the floor at every quality level
//! (Studio shows it at level 1 too), and with the light off the floor in the
//! middle of the room is dark at 14:36 with `OutdoorAmbient` up, the sun and
//! the sky shut out by the roof the way Studio shuts them out.
//!
//! Needs a GPU. Without one the test says so and passes, the same way
//! `isolation.rs` does.

use std::collections::BTreeMap;

use rbx_dom::{CFrameData, Color3Data, Instance, Ref, Variant, Vector3Data, WeakDom};
use rbx_viewer::{Headless, QualityLevel};

const SIZE: (u32, u32) = (320, 200);
const DRAIN: usize = 8;
const ROOM: [f32; 3] = [-142.0, 0.0, -330.0];
const NEON: u32 = 288;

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
    fn add(
        &mut self,
        class: &str,
        parent: Option<u32>,
        properties: BTreeMap<String, Variant>,
    ) -> u32 {
        let id = self.next;
        self.next += 1;
        let mut instance = Instance::new(Ref::new(id), class, class);
        *instance.properties_mut() = properties;
        self.dom.insert(instance);
        self.dom.set_parent(Ref::new(id), parent.map(Ref::new));
        id
    }

    fn part(&mut self, at: [f32; 3], size: [f32; 3], color: [u8; 3], material: u32) -> u32 {
        let mut properties = BTreeMap::new();
        let vector = |[x, y, z]: [f32; 3]| Vector3Data { x, y, z };
        properties.insert("size".to_string(), Variant::Vector3(vector(size)));
        properties.insert(
            "CFrame".to_string(),
            Variant::CFrame(CFrameData {
                position: vector([ROOM[0] + at[0], ROOM[1] + at[1], ROOM[2] + at[2]]),
                rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            }),
        );
        let [r, g, b] = color;
        properties.insert("Color3uint8".to_string(), Variant::Color3uint8 { r, g, b });
        properties.insert("Material".to_string(), Variant::Enum(material));
        self.add("Part", Some(1), properties)
    }
}

/// The room, 40 by 15 by 40 inside one-stud walls on a big baseplate, a
/// red lamp hanging in its middle, and `Lighting` at 14:36 with shadows on.
fn room(lamp_on: bool, outdoor: f32) -> WeakDom {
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
    let lamp = place.part([0.0, 8.0, 0.0], [1.0, 1.0, 1.0], [255, 0, 0], NEON);
    let color = |r, g, b| Variant::Color3(Color3Data { r, g, b });
    let light = BTreeMap::from([
        ("Range".to_string(), Variant::Float32(40.0)),
        ("Brightness".to_string(), Variant::Float32(10.0)),
        ("Color".to_string(), color(1.0, 0.0, 0.0)),
        ("Enabled".to_string(), Variant::Bool(lamp_on)),
    ]);
    place.add("PointLight", Some(lamp), light);

    let lighting = BTreeMap::from([
        ("ClockTime".to_string(), Variant::Float32(14.6)),
        ("GlobalShadows".to_string(), Variant::Bool(true)),
        ("Technology".to_string(), Variant::Enum(3)),
        (
            "OutdoorAmbient".to_string(),
            color(outdoor, outdoor, outdoor),
        ),
        ("Ambient".to_string(), color(0.0, 0.0, 0.0)),
        ("EnvironmentDiffuseScale".to_string(), Variant::Float32(1.0)),
        (
            "EnvironmentSpecularScale".to_string(),
            Variant::Float32(1.0),
        ),
    ]);
    place.add("Lighting", None, lighting);
    place.dom.take_changes();
    place.dom
}

/// The frame from inside the room, looking down at the floor across the
/// lamp, at `level`; `None` without a GPU.
fn render(dom: &WeakDom, level: u8) -> Option<Vec<u8>> {
    let mut headless = match Headless::from_dom(dom, false) {
        Ok(headless) => headless,
        Err(why) => {
            println!("skipped: no GPU to render with ({why})");
            return None;
        }
    };
    let eye = [ROOM[0] - 14.0, 12.0, ROOM[2] - 14.0];
    let look_at = [ROOM[0] + 4.0, 1.0, ROOM[2] + 4.0];
    headless.open_at(eye, look_at, 70.0);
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
