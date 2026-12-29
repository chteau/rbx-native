//! Makes our character's meshes and the picture they share, from shapes
//! described in code. Nothing is read from a file, and running it again gives
//! the same bytes:
//!
//! ```sh
//! cargo run --release -p rbx_own --example make_character
//! ```

mod body;
mod dress;
mod face;
mod file;
mod mesh;
mod paint;
#[path = "../../src/character/rig.rs"]
#[allow(dead_code)]
mod rig;
mod sdf;
mod skin;

use std::path::PathBuf;

use glam::Vec3;

use dress::{dress, join, mirrored, wear};
use face::Face;
use file::Model;
use mesh::Mesh;
use skin::Piece;

fn main() {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/character");
    std::fs::create_dir_all(&out).unwrap();
    let save = |name: &str, bytes: Vec<u8>| {
        println!("{name}: {} bytes", bytes.len());
        std::fs::write(out.join(name), bytes).unwrap();
    };

    let vest = sculpt(Piece::Vest, 1500);
    let trousers = sculpt(Piece::Trousers, 860);
    let shoe = sculpt(Piece::Shoe, 480);
    let arm = sculpt(Piece::Arm, 900);
    let head = sculpt(Piece::Head, 860);
    let hair = sculpt(Piece::Hair, 1150);
    let (_, leg) = trousers.split(&|p| p.x);

    let (hips, chest) = vest.split(&|p| p.y - rig::WAIST[1]);
    let (shin, thigh) = leg.split(&|p| p.y - rig::KNEE[1]);
    let (lower, upper) = arm.split(&|p| p.y - rig::ELBOW[1]);
    let (hand, fore) = lower.split(&|p| p.y - rig::WRIST[1]);
    let mut triangles = 0;
    let mut part = |name: &str, model: Model| {
        triangles += model.faces.len();
        let at = place(&rig::R15, name);
        save(&format!("{name}.mesh"), file::write(&model, at, &[]));
    };
    part("LowerTorso", dress(Piece::Vest, &hips));
    part("UpperTorso", dress(Piece::Vest, &chest));
    for (kind, piece, mesh) in [
        ("UpperArm", Piece::Arm, &upper),
        ("LowerArm", Piece::Arm, &fore),
        ("Hand", Piece::Arm, &hand),
        ("UpperLeg", Piece::Trousers, &thigh),
        ("LowerLeg", Piece::Trousers, &shin),
        ("Foot", Piece::Shoe, &shoe),
    ] {
        let right = dress(piece, mesh);
        part(&format!("Left{kind}"), mirrored(&right));
        part(&format!("Right{kind}"), right);
    }

    let face = Face::new();
    let mut whole = dress(Piece::Head, &head);
    wear(&mut whole, &face);
    triangles += whole.faces.len();
    for (name, parts) in [("Head", &rig::R15[..]), ("R6Head", &rig::R6[..])] {
        let bytes = file::write(&whole, place(parts, "Head"), &face.pulls);
        save(&format!("{name}.mesh"), bytes);
    }

    let hair = dress(Piece::Hair, &hair);
    triangles += hair.faces.len();
    save("Hair.mesh", file::write(&hair, rig::HAIR.at.into(), &[]));

    // An R6 limb is one stiff piece, without a cut inside.
    let stiff = |name: &str, mut model: Model| {
        model.bones.clear();
        let bytes = file::write(&model, place(&rig::R6, name), &[]);
        save(&format!("R6{}.mesh", name.replace(' ', "")), bytes);
    };
    stiff("Torso", dress(Piece::Vest, &vest));
    let arm = dress(Piece::Arm, &arm);
    let mut leg = dress(Piece::Trousers, &leg);
    join(&mut leg, &dress(Piece::Shoe, &shoe));
    stiff("Left Arm", mirrored(&arm));
    stiff("Right Arm", arm);
    stiff("Left Leg", mirrored(&leg));
    stiff("Right Leg", leg);

    save("Character.png", png_of(&paint::picture()));
    println!("an R15 character is {triangles} triangles");
}

fn place(parts: &[rig::Part], name: &str) -> Vec3 {
    let part = parts.iter().find(|p| p.name == name);
    part.expect("a part of the rig").at.into()
}

fn png_of(pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, skin::PICTURE, skin::PICTURE);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
    writer.finish().unwrap();
    out
}

fn sculpt(piece: Piece, target: usize) -> Mesh {
    let shape = piece.shape();
    let (low, high, cell) = match piece {
        Piece::Vest => ([-1.1, 1.8, -0.8], [1.1, 4.4, 0.9], 0.04),
        Piece::Trousers => ([-1., 0.2, -0.6], [1., 2.5, 0.6], 0.036),
        Piece::Shoe => ([0.1, -0.1, -0.8], [0.9, 0.8, 0.5], 0.026),
        Piece::Arm => ([0.5, 1.7, -0.45], [1.7, 4.1, 0.45], 0.022),
        Piece::Head => ([-0.8, 3.4, -0.75], [0.8, 5.3, 0.75], 0.032),
        Piece::Hair => ([-0.9, 4., -0.9], [0.9, 5.6, 0.9], 0.026),
    };
    let mut mesh = mesh::net(shape, low.into(), high.into(), cell);
    let from = mesh.faces.len();
    let near = |p: Vec3, at: rig::V3, reach: f32| sdf::smooth(reach, 0., (p.y - at[1]).abs());
    let fine = |p: Vec3| match piece {
        Piece::Arm => {
            let joints = near(p, rig::ELBOW, 0.25).max(near(p, rig::WRIST, 0.12));
            1. + 14. * joints + 3. * sdf::smooth(2.4, 2.2, p.y)
        }
        Piece::Trousers => {
            let hips = sdf::smooth(1.4, 1.8, p.y) * sdf::smooth(2.25, 2.1, p.y);
            1. + 14. * near(p, rig::KNEE, 0.3) + 8. * hips
        }
        Piece::Vest => 1. + 8. * near(p, rig::WAIST, 0.35),
        // The face is looked at the most.
        Piece::Head => 1. + 4. * sdf::smooth(0., -0.4, p.z),
        _ => 1.,
    };
    mesh.thin(target, &fine);
    mesh.settle(shape, 0.02);
    assert!(mesh.open_edges().is_empty(), "{piece:?} has a hole");
    println!("{piece:?}: {from} faces thinned to {}", mesh.faces.len());
    mesh
}
