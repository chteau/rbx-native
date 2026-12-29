//! Pictures of the look that is ours (`rbx_look`), to judge it by eye:
//! every material on a ball, a block and a floor in white, grey and a strong
//! colour; the sky all round; and an outdoor scene and a room.
//!
//! ```text
//! cargo run -p rbx_viewer --release --example own_look -- --out DIR \
//!     [--only sheet,sky,outdoors,indoors,terrain] [--look roblox|fallback|own] \
//!     [--size 1600x900]
//! cargo run -p rbx_viewer --release --example own_look -- --out DIR \
//!     --place FILE --eye X,Y,Z --at X,Y,Z [--fov 70] [--look …] [--size …]
//! cargo run -p rbx_viewer --release --example own_look -- --out DIR \
//!     --place FILE --views "NAME X,Y,Z X,Y,Z;NAME …" [--look …] [--size …]
//! ```
//!
//! `--look roblox` draws the same with Roblox's files, for this machine
//! only; `fallback` is the editor's, ours only where those can't be had.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use rbx_dom::{CFrameData, Color3Data, Ref, Variant, Vector3Data, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rbx_viewer::{fidelity, Headless, Look};

const WHITE: [u8; 3] = [242, 243, 243];
const GREY: [u8; 3] = [163, 162, 165];
const STRONG: [u8; 3] = [196, 60, 40];

/// Swatches to a sheet, across and down.
const SHEET: [usize; 2] = [4, 3];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| {
        let at = args.iter().position(|a| a == name)?;
        args.get(at + 1).cloned()
    };
    let out = PathBuf::from(flag("--out").expect("--out DIR"));
    let only = flag("--only");
    let wants = |what: &str| {
        only.as_ref()
            .is_none_or(|o| o.split(',').any(|o| o == what))
    };
    let size = flag("--size").map_or((1600, 900), |s| {
        let (w, h) = s.split_once('x').expect("--size WxH");
        (w.parse().expect("width"), h.parse().expect("height"))
    });
    rbx_viewer::set_look(match flag("--look").as_deref() {
        Some("roblox") => Look::Roblox,
        Some("fallback") => Look::RobloxOrOwn,
        _ => Look::Own,
    });
    let write = |name: &str, dom: &WeakDom, eye, at, fov| {
        let started = Instant::now();
        let pixels = draw(dom, eye, at, fov, size);
        fidelity::write_png(&out.join(format!("{name}.png")), size, &pixels).expect("write");
        println!("{name}: {} ms", started.elapsed().as_millis());
    };

    if let Some(place) = flag("--place") {
        let parse = |text: &str| {
            let all: Vec<f32> = text.split(',').map(|n| n.parse().expect("X")).collect();
            <[f32; 3]>::try_from(all).expect("X,Y,Z")
        };
        let point = |name: &str| parse(&flag(name).unwrap_or_else(|| panic!("{name} X,Y,Z")));
        let fov = flag("--fov").map_or(70., |fov| fov.parse().expect("--fov"));
        let dom = rbx_viewer::read_place(place.as_ref()).expect("a place");
        if let Some(views) = flag("--views") {
            let mut headless = landed(&dom, [0., 40., 0.], [0.01, 0., 0.], fov);
            for view in views.split(';') {
                let words: Vec<&str> = view.split_whitespace().collect();
                let [name, eye, at] = words[..] else {
                    panic!("--views \"NAME EYE AT;…\", not {view:?}");
                };
                headless.open_at(parse(eye), parse(at), fov);
                for _ in 0..24 {
                    headless.render_frame(size.0, size.1).expect("frame");
                }
                let frame = headless.take_frame().expect("frame").expect("a frame");
                let file = out.join(format!("{name}.png"));
                fidelity::write_png(&file, size, &frame.pixels).expect("write");
            }
            return;
        }
        write("place", &dom, point("--eye"), point("--at"), fov);
        return;
    }

    if wants("sheet") {
        let names: Vec<&str> = rbx_look::materials::all().map(|m| m.name).collect();
        for (page, names) in names.chunks(SHEET[0] * SHEET[1]).enumerate() {
            println!("sheet {}: {}", page + 1, names.join(", "));
            write(
                &format!("materials-{}", page + 1),
                &sheet(names),
                [0., 21., 21.],
                [0., 0., 1.6],
                50.,
            );
        }
    }
    if wants("sky") {
        let dom = Place::new(12.).dom;
        for (name, at) in [
            ("north", [0., 0.35, -1.]),
            ("east", [1., 0.35, 0.]),
            ("south", [0., 0.35, 1.]),
            ("west", [-1., 0.35, 0.]),
            ("up", [0.01, 1., 0.]),
            ("down", [0.01, -0.5, -1.]),
        ] {
            write(&format!("sky-{name}"), &dom, [0., 0., 0.], at, 75.);
        }
        let dom = Place::new(17.7).dom;
        write("sky-dusk", &dom, [0.; 3], [-1., 0.3, 0.], 75.);
        let dom = Place::new(0.).dom;
        write("sky-night", &dom, [0.; 3], [0.2, 1., -0.4], 75.);
    }
    if wants("outdoors") {
        let dom = outdoors();
        write("outdoors", &dom, [26., 13., 38.], [-2., 5., 0.], 60.);
        write("outdoors-ground", &dom, [6., 5.5, 30.], [-6., 3.5, 0.], 70.);
        write("outdoors-far", &dom, [70., 60., 130.], [0., 0., -10.], 60.);
    }
    if wants("terrain") {
        write("terrain", &terrain(), [0., 62., 118.], [0., 4., 10.], 60.);
    }
    if wants("indoors") {
        write(
            "indoors",
            &indoors(14.5),
            [0., 6., 13.],
            [0., 4.5, -8.],
            75.,
        );
        write(
            "indoors-low-sun",
            &indoors(7.2),
            [0., 6., 13.],
            [-6., 4.5, -8.],
            75.,
        );
    }
}

/// `dom` seen from `eye`, once all its files are in.
fn landed(dom: &WeakDom, eye: [f32; 3], look_at: [f32; 3], fov: f32) -> Headless {
    let mut headless = Headless::from_dom(dom, true).expect("a GPU");
    headless.open_at(eye, look_at, fov);
    let started = Instant::now();
    while headless.swap_assets() || headless.assets_in_flight() > 0 {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "assets never landed"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    headless
}

fn draw(
    dom: &WeakDom,
    eye: [f32; 3],
    look_at: [f32; 3],
    fov: f32,
    (width, height): (u32, u32),
) -> Vec<u8> {
    let mut headless = landed(dom, eye, look_at, fov);
    for _ in 0..24 {
        headless.render_frame(width, height).expect("frame");
    }
    const TIMED: u32 = 200;
    let started = Instant::now();
    for _ in 0..TIMED {
        headless.render_frame(width, height).expect("frame");
    }
    let each = started.elapsed().as_secs_f64() * 1e3 / f64::from(TIMED);
    println!("{each:.2} ms a frame, read back");
    for warning in headless.drain_warnings() {
        eprintln!("{warning}");
    }
    headless
        .take_frame()
        .expect("frame")
        .expect("a frame")
        .pixels
}

struct Place {
    dom: WeakDom,
    world: Ref,
}

impl Place {
    /// An empty place lit as Studio's template is.
    fn new(clock: f32) -> Place {
        let mut dom = WeakDom::new();
        let world = dom.new_instance("Workspace", "Workspace", None);
        let lighting = dom.new_instance("Lighting", "Lighting", None);
        let grey = |v: f32| Variant::Color3(Color3Data { r: v, g: v, b: v });
        for (key, value) in [
            ("Ambient", grey(70. / 255.)),
            ("OutdoorAmbient", grey(70. / 255.)),
            ("Brightness", Variant::Float32(3.)),
            ("ClockTime", Variant::Float32(clock)),
            ("GeographicLatitude", Variant::Float32(0.)),
            ("EnvironmentDiffuseScale", Variant::Float32(1.)),
            ("EnvironmentSpecularScale", Variant::Float32(1.)),
            ("GlobalShadows", Variant::Bool(true)),
            ("ShadowSoftness", Variant::Float32(0.2)),
            ("Technology", Variant::Enum(3)),
            ("LightingStyle", Variant::Enum(1)),
            ("PrioritizeLightingQuality", Variant::Bool(true)),
        ] {
            dom.set_property(lighting, key, value).expect("Lighting");
        }
        Place { dom, world }
    }

    fn part(
        &mut self,
        shape: u32,
        material: &str,
        [r, g, b]: [u8; 3],
        size: [f32; 3],
        [x, y, z]: [f32; 3],
    ) -> Ref {
        let material = ReflectionDatabase::shared()
            .enum_value("Material", material)
            .expect("a material");
        let part = self.dom.new_instance("Part", "Part", Some(self.world));
        let [sx, sy, sz] = size;
        for (key, value) in [
            ("Anchored", Variant::Bool(true)),
            ("shape", Variant::Enum(shape)),
            ("Material", Variant::Enum(material)),
            ("Color3uint8", Variant::Color3uint8 { r, g, b }),
            (
                "size",
                Variant::Vector3(Vector3Data {
                    x: sx,
                    y: sy,
                    z: sz,
                }),
            ),
            (
                "CFrame",
                Variant::CFrame(CFrameData {
                    position: Vector3Data { x, y, z },
                    rotation: [1., 0., 0., 0., 1., 0., 0., 0., 1.],
                }),
            ),
            ("TopSurface", Variant::Enum(0)),
            ("BottomSurface", Variant::Enum(0)),
        ] {
            self.dom.set_property(part, key, value).expect("a part");
        }
        part
    }

    fn block(&mut self, material: &str, color: [u8; 3], size: [f32; 3], at: [f32; 3]) {
        self.part(1, material, color, size, at);
    }
}

fn sheet(names: &[&str]) -> WeakDom {
    let mut place = Place::new(10.);
    for (i, name) in names.iter().enumerate() {
        let x = (i % SHEET[0]) as f32 * 8.4 - 12.6;
        let z = (i / SHEET[0]) as f32 * 8.4 - 8.;
        for (k, color) in [WHITE, GREY, STRONG].into_iter().enumerate() {
            place.block(
                name,
                color,
                [2.6, 1., 7.8],
                [x + (k as f32 - 1.) * 2.6, -0.5, z],
            );
        }
        place.part(0, name, WHITE, [2.4; 3], [x - 2.5, 1.2, z - 1.6]);
        place.part(0, name, STRONG, [2.4; 3], [x + 2.5, 1.2, z - 1.6]);
        place.block(name, GREY, [2.2, 2.2, 2.2], [x, 1.1, z - 1.6]);
    }
    place.dom
}

/// A small brick house by a road, on grass.
fn outdoors() -> WeakDom {
    let mut place = Place::new(14.5);
    place.block("Grass", [95, 142, 62], [400., 2., 400.], [0., -1., 0.]);
    place.block("Asphalt", [120, 120, 125], [400., 0.2, 16.], [0., 0.1, 24.]);
    place.block("Pavement", GREY, [400., 0.5, 6.], [0., 0.25, 13.]);
    place.block("Brick", [150, 85, 70], [20., 10., 1.], [-6., 5., 0.]);
    place.block("Brick", [150, 85, 70], [1., 10., 14.], [4.5, 5., -7.]);
    place.block("Brick", [150, 85, 70], [1., 10., 14.], [-16.5, 5., -7.]);
    place.block("Concrete", GREY, [23., 1., 17.], [-6., 10.5, -7.]);
    place.block("WoodPlanks", [160, 120, 80], [4., 7., 0.6], [-6., 3.5, 0.5]);
    place.block("Glass", [180, 210, 230], [4., 3., 0.8], [-12., 5.5, 0.3]);
    place.block("Wood", [130, 90, 60], [1.5, 9., 1.5], [14., 4.5, 2.]);
    place.part(0, "LeafyGrass", [75, 120, 55], [9., 9., 9.], [14., 12., 2.]);
    place.block("SmoothPlastic", GREY, [4., 4., 4.], [10., 2., 8.]);
    place.block("Plastic", STRONG, [4., 4., 4.], [16., 2., 9.]);
    place.block("DiamondPlate", GREY, [6., 3., 5.], [-20., 1.5, 7.]);
    place.block("Cobblestone", GREY, [10., 3., 1.5], [24., 1.5, -2.]);
    place.dom
}

/// A hill in strips, one for each material terrain can be painted with.
fn terrain() -> WeakDom {
    use rbx_terrain::{smooth_grid, Cell, Material, VoxelGrid};
    const STRIP: usize = 3;
    let solid: Vec<Material> = Material::paintable().filter(|m| m.is_solid()).collect();
    let names: Vec<&str> = solid.iter().map(|m| m.name()).collect();
    println!("terrain, left to right: {}", names.join(", "));
    let across = solid.len() * STRIP;
    let mut grid = VoxelGrid::new();
    for x in 0..across {
        for z in -20..20i32 {
            let hill = 5. + 3.5 * (x as f32 * 0.16).sin() - z as f32 * 0.12;
            for y in 0..12 {
                let fill = ((hill - y as f32).clamp(0., 1.) * 255.) as u8;
                if fill > 0 {
                    let at = [x as i32 - across as i32 / 2, y - 5, z];
                    grid.set(at, Cell::new(solid[x / STRIP], fill, 0));
                }
            }
        }
    }
    let mut place = Place::new(10.);
    let terrain = (place.dom).new_instance("Terrain", "Terrain", Some(place.world));
    let raw = smooth_grid::encode(&grid);
    let value = Variant::Unknown {
        type_id: 1,
        raw: raw.into(),
    };
    place
        .dom
        .set_property(terrain, "SmoothGrid", value)
        .expect("Terrain");
    place.dom
}

/// A closed room with one open side and a window.
fn indoors(clock: f32) -> WeakDom {
    let mut place = Place::new(clock);
    place.block("Grass", [95, 142, 62], [400., 1., 400.], [0., -1.5, 0.]);
    place.block("WoodPlanks", [165, 125, 85], [26., 1., 30.], [0., -0.5, 0.]);
    place.block("Plaster", WHITE, [26., 1., 30.], [0., 11.5, 0.]);
    place.block("Plaster", [225, 215, 200], [1., 11., 30.], [-13., 5.5, 0.]);
    place.block("Brick", [150, 85, 70], [26., 11., 1.], [0., 5.5, -15.]);
    place.block("Plaster", [225, 215, 200], [1., 11., 10.], [13., 5.5, -10.]);
    place.block("Plaster", [225, 215, 200], [1., 11., 10.], [13., 5.5, 10.]);
    place.block("Plaster", [225, 215, 200], [1., 3., 10.], [13., 1.5, 0.]);
    place.block("Carpet", [140, 50, 45], [12., 0.2, 10.], [0., 0.1, -5.]);
    place.block("Wood", [120, 80, 50], [6., 0.4, 3.5], [0., 3., -6.]);
    for (x, z) in [(-2.6, -7.4), (2.6, -7.4), (-2.6, -4.6), (2.6, -4.6)] {
        place.block("Wood", [120, 80, 50], [0.4, 2.8, 0.4], [x, 1.6, z]);
    }
    place.block("Fabric", [70, 90, 130], [7., 2., 3.], [-8., 1.2, -11.]);
    place.block("Fabric", [70, 90, 130], [7., 3., 1.], [-8., 3., -13.]);
    place.block("Metal", GREY, [2., 5., 2.], [9., 2.5, -12.]);
    place.block("Marble", WHITE, [3., 3., 3.], [9., 1.5, -4.]);
    place.dom
}
