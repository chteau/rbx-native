//! Writes a synthetic city of about 107 000 anchored parts for profiling the
//! many-parts case: city blocks of stacked-floor buildings (blocks, glass
//! bands, wedge roofs, cylinder tanks), street lamps and one `MeshPart` tree
//! per block, all under one `City` folder, the way a big map is built. Next
//! to the city, a few parts a `Script` spins every frame and a few loose ones
//! that fall, so Local Run has something moving. The tree mesh goes straight
//! into an asset cache next to the place, so it opens with no network:
//!
//! ```sh
//! cargo run --release --example city_place -p rbx_viewer -- target/city
//! XDG_CACHE_HOME=target/city/cache cargo run --release -p rbx_sim \
//!     --example bench_view -- target/city/city.rbxl
//! ```
//!
//! The asset id is made up, far past any real one.

use std::path::PathBuf;

use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};

const BLOCKS_PER_SIDE: u32 = 22;
const BLOCK: f32 = 80.0;
const STREET: f32 = 20.0;
const FLOOR: f32 = 10.0;
const TREE_ID: u64 = 900_000_000_000_100;

const PLASTIC: u32 = 256;
const SMOOTH: u32 = 272;
const WOOD: u32 = 512;
const CONCRETE: u32 = 816;
const BRICK: u32 = 848;
const METAL: u32 = 1088;
const GLASS: u32 = 1568;

#[derive(Clone, Copy)]
enum Kind {
    Block,
    Wedge,
    Cylinder,
}

struct Writer {
    dom: WeakDom,
    count: u32,
}

impl Writer {
    #[allow(clippy::too_many_arguments)]
    fn part(
        &mut self,
        parent: Ref,
        kind: Kind,
        size: [f32; 3],
        at: [f32; 3],
        rotation: [f32; 9],
        material: u32,
        [r, g, b]: [u8; 3],
        anchored: bool,
    ) -> Ref {
        self.count += 1;
        let class = if matches!(kind, Kind::Wedge) {
            "WedgePart"
        } else {
            "Part"
        };
        let part = self.dom.new_instance(class, "Part", Some(parent));
        let mut properties = vec![
            ("Anchored", Variant::Bool(anchored)),
            ("size", vector(size)),
            ("CFrame", cframe(at, rotation)),
            ("Color3uint8", Variant::Color3uint8 { r, g, b }),
            ("Material", Variant::Enum(material)),
        ];
        // `Enum.PartType`; a `Part` without one reads as a ball.
        if !matches!(kind, Kind::Wedge) {
            let shape = if matches!(kind, Kind::Cylinder) { 2 } else { 1 };
            properties.push(("shape", Variant::Enum(shape)));
        }
        for (name, value) in properties {
            self.dom.set_property(part, name, value).expect("just made");
        }
        part
    }
}

const UPRIGHT: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
/// A cylinder's axis is its X; this stands it up.
const STANDING: [f32; 9] = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
/// Half a turn about Y, for the back slope of a roof.
const TURNED: [f32; 9] = [-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -1.0];

fn main() -> Result<(), String> {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: city_place <out dir>")?,
    );
    let ids = out.join("cache/rbx-native/assets/ids");
    std::fs::create_dir_all(&ids).map_err(|e| e.to_string())?;
    std::fs::write(ids.join(TREE_ID.to_string()), tree_mesh()).map_err(|e| e.to_string())?;

    let mut w = Writer {
        dom: WeakDom::new(),
        count: 0,
    };
    let workspace = w.dom.new_instance("Workspace", "Workspace", None);
    // A fresh Studio place's lighting: `Future`, shadows on, early afternoon.
    let lighting = w.dom.new_instance("Lighting", "Lighting", None);
    for (name, value) in [
        ("GlobalShadows", Variant::Bool(true)),
        ("Technology", Variant::Enum(3)),
        ("ClockTime", Variant::Float32(14.5)),
    ] {
        w.dom
            .set_property(lighting, name, value)
            .expect("just made");
    }
    let span = BLOCKS_PER_SIDE as f32 * (BLOCK + STREET);
    let spawn = w
        .dom
        .new_instance("SpawnLocation", "SpawnLocation", Some(workspace));
    for (name, value) in [
        ("Anchored", Variant::Bool(true)),
        ("size", vector([12.0, 1.0, 12.0])),
        ("CFrame", cframe([STREET / 2.0, 0.5, STREET / 2.0], UPRIGHT)),
    ] {
        w.dom.set_property(spawn, name, value).expect("just made");
    }
    // Four tiles: a part is at most 2048 studs on a side.
    for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        w.part(
            workspace,
            Kind::Block,
            [span / 2.0, 2.0, span / 2.0],
            [x * span / 4.0, -1.0, z * span / 4.0],
            UPRIGHT,
            SMOOTH,
            [70, 72, 76],
            true,
        );
    }
    // Ahead of the city, so what moves sits at the start of every instance
    // buffer and the static parts after it.
    moving(&mut w, workspace);
    let city = w.dom.new_instance("Folder", "City", Some(workspace));
    let mut seed = 1u32;
    for bz in 0..BLOCKS_PER_SIDE {
        for bx in 0..BLOCKS_PER_SIDE {
            let block = w.dom.new_instance("Model", "Block", Some(city));
            let corner = [
                bx as f32 * (BLOCK + STREET) - span / 2.0 + STREET,
                bz as f32 * (BLOCK + STREET) - span / 2.0 + STREET,
            ];
            city_block(&mut w, block, corner, &mut seed);
        }
    }

    let place = out.join("city.rbxl");
    let bytes = rbx_binary::serialize(&w.dom).map_err(|e| e.to_string())?;
    std::fs::write(&place, bytes).map_err(|e| e.to_string())?;
    println!("wrote {} ({} parts)", place.display(), w.count);
    Ok(())
}

fn next(seed: &mut u32) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed
}

fn city_block(w: &mut Writer, block: Ref, [x0, z0]: [f32; 2], seed: &mut u32) {
    let centre = [x0 + BLOCK / 2.0, z0 + BLOCK / 2.0];
    w.part(
        block,
        Kind::Block,
        [BLOCK, 1.0, BLOCK],
        [centre[0], 0.5, centre[1]],
        UPRIGHT,
        CONCRETE,
        [160, 160, 155],
        true,
    );
    const WALLS: [[u8; 3]; 4] = [
        [150, 90, 70],
        [200, 190, 170],
        [110, 110, 120],
        [90, 120, 140],
    ];
    for (qx, qz) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let width = 30.0;
        let (cx, cz) = (
            x0 + 5.0 + qx * 40.0 + width / 2.0,
            z0 + 5.0 + qz * 40.0 + width / 2.0,
        );
        let floors = 6 + next(seed) % 9;
        let wall = WALLS[(next(seed) % 4) as usize];
        let material = if next(seed).is_multiple_of(2) {
            BRICK
        } else {
            CONCRETE
        };
        for floor in 0..floors {
            let y = 1.0 + floor as f32 * FLOOR;
            w.part(
                block,
                Kind::Block,
                [width, 2.0, width],
                [cx, y + 1.0, cz],
                UPRIGHT,
                material,
                wall,
                true,
            );
            // Glass bands on the four sides.
            let band = y + 2.0 + (FLOOR - 2.0) / 2.0;
            let half = width / 2.0 - 0.5;
            for (dx, dz, sx, sz) in [
                (half, 0.0, 1.0, width),
                (-half, 0.0, 1.0, width),
                (0.0, half, width - 2.0, 1.0),
                (0.0, -half, width - 2.0, 1.0),
            ] {
                w.part(
                    block,
                    Kind::Block,
                    [sx, FLOOR - 2.0, sz],
                    [cx + dx, band, cz + dz],
                    UPRIGHT,
                    GLASS,
                    [80, 130, 170],
                    true,
                );
            }
        }
        let top = 1.0 + floors as f32 * FLOOR;
        for (dz, rotation) in [(-width / 4.0, UPRIGHT), (width / 4.0, TURNED)] {
            w.part(
                block,
                Kind::Wedge,
                [width, 6.0, width / 2.0],
                [cx, top + 3.0, cz + dz],
                rotation,
                WOOD,
                [120, 60, 50],
                true,
            );
        }
        w.part(
            block,
            Kind::Cylinder,
            [6.0, 5.0, 5.0],
            [cx + 8.0, top + 3.0, cz + 8.0],
            STANDING,
            METAL,
            [130, 130, 135],
            true,
        );
    }
    for (lx, lz) in [(0.0, 0.0), (BLOCK, 0.0), (0.0, BLOCK), (BLOCK, BLOCK)] {
        let (px, pz) = (x0 + lx, z0 + lz);
        w.part(
            block,
            Kind::Cylinder,
            [12.0, 0.6, 0.6],
            [px, 7.0, pz],
            STANDING,
            METAL,
            [40, 40, 45],
            true,
        );
        w.part(
            block,
            Kind::Block,
            [1.6, 0.8, 1.6],
            [px, 13.4, pz],
            UPRIGHT,
            PLASTIC,
            [250, 240, 200],
            true,
        );
    }
    let tree = w.dom.new_instance("MeshPart", "Tree", Some(block));
    for (name, value) in [
        ("Anchored", Variant::Bool(true)),
        ("MeshId", Variant::String(format!("rbxassetid://{TREE_ID}"))),
        ("size", vector([8.0, 14.0, 8.0])),
        ("CFrame", cframe([centre[0], 8.0, centre[1]], UPRIGHT)),
        (
            "Color3uint8",
            Variant::Color3uint8 {
                r: 60,
                g: 120,
                b: 50,
            },
        ),
    ] {
        w.dom.set_property(tree, name, value).expect("just made");
    }
    w.count += 1;
}

/// Eight blades a `Script` spins every frame and ten loose blocks that drop
/// near the spawn.
fn moving(w: &mut Writer, workspace: Ref) {
    let fan = w.dom.new_instance("Model", "Fan", Some(workspace));
    for blade in 0..8 {
        w.part(
            fan,
            Kind::Block,
            [16.0, 1.0, 2.0],
            [STREET / 2.0, 20.0 + blade as f32 * 3.0, STREET / 2.0],
            UPRIGHT,
            PLASTIC,
            [200, 60, 60],
            true,
        );
    }
    let script = w.dom.new_instance("Script", "Spin", Some(fan));
    let source = "local blades = {}\n\
        for _, p in script.Parent:GetChildren() do if p:IsA(\"BasePart\") then table.insert(blades, p) end end\n\
        game:GetService(\"RunService\").Heartbeat:Connect(function(dt)\n\
        \tfor i, p in blades do p.CFrame = p.CFrame * CFrame.Angles(0, dt * i, 0) end\n\
        end)\n";
    w.dom
        .set_property(script, "Source", Variant::String(source.into()))
        .expect("just made");
    for n in 0..10 {
        w.part(
            workspace,
            Kind::Block,
            [2.0, 2.0, 2.0],
            [
                STREET / 2.0 - 8.0 + n as f32 * 1.6,
                30.0 + n as f32 * 4.0,
                STREET / 2.0 + 6.0,
            ],
            UPRIGHT,
            PLASTIC,
            [60, 60, 200],
            false,
        );
    }
}

fn vector([x, y, z]: [f32; 3]) -> Variant {
    Variant::Vector3(Vector3Data { x, y, z })
}

fn cframe([x, y, z]: [f32; 3], rotation: [f32; 9]) -> Variant {
    Variant::CFrame(CFrameData {
        position: Vector3Data { x, y, z },
        rotation,
    })
}

/// A cone over a stub, as a `version 2.00` mesh: a stand-in tree.
fn tree_mesh() -> Vec<u8> {
    const SIDES: u32 = 12;
    let mut points = vec![[0.0, 0.5, 0.0], [0.0, -0.5, 0.0]];
    for side in 0..SIDES {
        let a = side as f32 / SIDES as f32 * std::f32::consts::TAU;
        points.push([a.cos() * 0.5, -0.2, a.sin() * 0.5]);
    }
    let mut indices = Vec::new();
    for side in 0..SIDES {
        let (a, b) = (2 + side, 2 + (side + 1) % SIDES);
        indices.extend([0, b, a, 1, a, b]);
    }
    let mut bytes = b"version 2.00\n".to_vec();
    bytes.extend_from_slice(&12u16.to_le_bytes());
    bytes.extend_from_slice(&[36, 12]);
    bytes.extend_from_slice(&(points.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(indices.len() as u32 / 3).to_le_bytes());
    for point in &points {
        let normal = glam::Vec3::from(*point).normalize_or(glam::Vec3::Y);
        for value in point.iter().chain(&normal.to_array()).chain(&[0.0; 3]) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    for index in indices {
        bytes.extend_from_slice(&index.to_le_bytes());
    }
    bytes
}
