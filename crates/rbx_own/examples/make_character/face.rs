//! The face: eyes, brows and a mouth laid on the front of the head, and the
//! small bones that move them as `FaceControls` asks.

use glam::{Vec2, Vec3};

use crate::body::{head, HEAD};
use crate::rig;
use crate::sdf::normal;
use crate::skin::PICTURE;

/// Pictures of an eye, the mouth's inside and a brow, in the shared one:
/// left, top, width, height.
pub const EYE: [u32; 4] = [204, 444, 64, 68];
pub const MOUTH: [u32; 4] = [272, 444, 64, 68];
pub const BROW: [u32; 4] = [340, 444, 32, 68];

/// Middle of the right eye, from the middle of the head.
const EYE_AT: Vec2 = Vec2::new(0.205, 0.015);
pub const EYE_HALF: Vec2 = Vec2::new(0.082, 0.125);
const BROW_AT: Vec2 = Vec2::new(0.215, 0.235);
const MOUTH_AT: Vec2 = Vec2::new(0., -0.235);
const MOUTH_HALF: f32 = 0.135;
/// How far the features stand off the skin.
const PROUD: f32 = 0.006;

pub struct Dot {
    pub at: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    /// Face bones and weights; the head carries what is left.
    pub bones: Vec<(String, f32)>,
}

pub struct Bone {
    pub name: String,
    pub parent: String,
    pub at: Vec3,
}

/// How a control moves a bone: studs, then degrees.
pub struct Pull {
    pub control: &'static str,
    pub bone: String,
    pub by: [f32; 3],
    pub turn: [f32; 3],
}

#[derive(Default)]
pub struct Face {
    pub dots: Vec<Dot>,
    pub faces: Vec<[u32; 3]>,
    pub bones: Vec<Bone>,
    pub pulls: Vec<Pull>,
}

/// The skin at `p`, seen from the front.
fn on_skin(p: Vec2) -> (Vec3, Vec3) {
    let mut at = Vec3::new(HEAD.x + p.x, HEAD.y + p.y, -1.);
    for _ in 0..80 {
        let d = head(at);
        if d < 1e-4 {
            break;
        }
        at.z += d * 0.7;
    }
    (at, normal(&head, at))
}

fn tile(place: [u32; 4], u: f32, v: f32) -> Vec2 {
    let [x, y, w, h] = place.map(|v| v as f32);
    Vec2::new(x + 2. + u * (w - 4.), y + 2. + v * (h - 4.)) / PICTURE as f32
}

impl Face {
    pub fn new() -> Face {
        let mut face = Face::default();
        for (side, letter) in [(1f32, 'R'), (-1., 'L')] {
            face.eye(side, letter);
            face.brow(side, letter);
        }
        face.mouth();
        face
    }

    fn bone(&mut self, name: &str, parent: &str, p: Vec2) -> String {
        self.bones.push(Bone {
            name: name.to_owned(),
            parent: parent.to_owned(),
            at: on_skin(p).0,
        });
        name.to_owned()
    }

    fn pull(&mut self, control: &'static str, bone: &str, by: [f32; 3], turn: [f32; 3]) {
        self.pulls.push(Pull {
            control,
            bone: bone.to_owned(),
            by,
            turn,
        });
    }

    fn dot(&mut self, p: Vec2, proud: f32, uv: Vec2, bones: Vec<(String, f32)>) -> u32 {
        let (at, normal) = on_skin(p);
        self.dots.push(Dot {
            at: at + normal * proud,
            normal,
            uv,
            bones,
        });
        self.dots.len() as u32 - 1
    }

    /// A tall round eye. The lids close it by drawing it together into a
    /// line; a raised cheek bends that line up, a smile's eyes.
    fn eye(&mut self, side: f32, letter: char) {
        let name = |part: &str| format!("{part}{letter}");
        let middle = EYE_AT * Vec2::new(side, 1.);
        let ball = self.bone(&name("Eye"), "Head", middle);
        let up = self.bone(&name("LidUp"), &ball, middle);
        let down = self.bone(&name("LidDown"), &ball, middle);
        let arc = self.bone(&name("Arc"), &ball, middle);
        const AROUND: usize = 20;
        const RINGS: [f32; 4] = [0.3, 0.62, 0.88, 1.];
        let mut make = |r: f32, turn: f32| {
            let on = Vec2::new(turn.sin(), turn.cos()) * r;
            // A little squarer than an ellipse.
            let p = middle + on * EYE_HALF;
            let lid = if on.y > 0. { &up } else { &down };
            let bend = 0.5 * (1. - on.x * on.x);
            let bones = vec![
                (lid.clone(), 0.5 * on.y.abs()),
                (arc.clone(), bend * (1. - 0.5 * on.y.abs()).min(1.)),
                (ball.clone(), 1.),
            ];
            let uv = tile(EYE, 0.5 + 0.5 * on.x, 0.5 - 0.5 * on.y);
            self.dot(p, PROUD + 0.012 * (1. - r * r), uv, bones)
        };
        let hub = make(0., 0.);
        let rings: Vec<Vec<u32>> = RINGS
            .iter()
            .map(|&r| {
                (0..AROUND)
                    .map(|i| make(r, i as f32 / AROUND as f32 * std::f32::consts::TAU))
                    .collect()
            })
            .collect();
        for i in 0..AROUND {
            let j = (i + 1) % AROUND;
            self.faces.push([hub, rings[0][i], rings[0][j]]);
            for pair in rings.windows(2) {
                let (a, b) = (&pair[0], &pair[1]);
                self.faces.push([a[i], b[i], b[j]]);
                self.faces.push([a[i], b[j], a[j]]);
            }
        }
        let shut = EYE_HALF.y * 2. * 0.86;
        let right = side > 0.;
        let pick = |r: &'static str, l: &'static str| if right { r } else { l };
        let close = pick("RightEyeClosed", "LeftEyeClosed");
        // Forward too: the skin is fullest where the lids meet.
        self.pull(close, &up, [0., -shut, -0.022], [0.; 3]);
        self.pull(close, &down, [0., shut, -0.022], [0.; 3]);
        let wide = pick("RightEyeUpperLidRaiser", "LeftEyeUpperLidRaiser");
        self.pull(wide, &up, [0., 0.045, 0.], [0.; 3]);
        self.pull(wide, &down, [0., -0.02, 0.], [0.; 3]);
        let cheek = pick("RightCheekRaiser", "LeftCheekRaiser");
        self.pull(cheek, &arc, [0., 0.13, -0.012], [0.; 3]);
        self.pull(cheek, &down, [0., 0.13, -0.016], [0.; 3]);
        self.pull(cheek, &up, [0., -0.05, -0.006], [0.; 3]);
        for (look, by) in [
            ("EyesLookLeft", [-0.045, 0., 0.]),
            ("EyesLookRight", [0.045, 0., 0.]),
            ("EyesLookUp", [0., 0.035, 0.]),
            ("EyesLookDown", [0., -0.035, 0.]),
        ] {
            self.pull(look, &ball, by, [0.; 3]);
        }
    }

    fn brow(&mut self, side: f32, letter: char) {
        let middle = BROW_AT * Vec2::new(side, 1.);
        let bone = self.bone(&format!("Brow{letter}"), "Head", middle);
        const ALONG: usize = 8;
        let mut rows = [[0u32; ALONG + 1]; 3];
        for (row, across) in [1f32, 0., -1.].into_iter().enumerate() {
            for (i, slot) in rows[row].iter_mut().enumerate() {
                let t = i as f32 / ALONG as f32 * 2. - 1.;
                let thick = 0.023 * (1. - t.powi(4) * 0.75) * (1. - 0.2 * t);
                let arch = -0.028 * t * t - 0.008 * t;
                let p = middle + Vec2::new(side * t * 0.093, arch + across * thick);
                let uv = tile(BROW, 0.5, 0.5);
                *slot = self.dot(
                    p,
                    PROUD + 0.012 * (1. - across.abs()),
                    uv,
                    vec![(bone.clone(), 1.)],
                );
            }
        }
        self.sheet(&rows.map(|r| r.to_vec()), side > 0.);
        let right = side > 0.;
        let pick = |r: &'static str, l: &'static str| if right { r } else { l };
        let out = -side;
        let raise = pick("RightInnerBrowRaiser", "LeftInnerBrowRaiser");
        self.pull(raise, &bone, [0., 0.035, 0.], [0., 0., 9. * out]);
        let raise = pick("RightOuterBrowRaiser", "LeftOuterBrowRaiser");
        self.pull(raise, &bone, [0., 0.05, 0.], [0., 0., -7. * out]);
        let lower = pick("RightBrowLowerer", "LeftBrowLowerer");
        self.pull(lower, &bone, [0., -0.055, -0.016], [0., 0., -17. * out]);
    }

    /// A closed smile: a thin dark band whose lower edge the jaw takes down,
    /// opening onto what is painted inside.
    fn mouth(&mut self) {
        let jaw = self.bone("Jaw", "Head", MOUTH_AT);
        let corner = [
            self.bone("LipL", "Head", MOUTH_AT - Vec2::X * MOUTH_HALF),
            self.bone("LipR", "Head", MOUTH_AT + Vec2::X * MOUTH_HALF),
        ];
        const ALONG: usize = 16;
        const DOWN: [f32; 5] = [0., 0.2, 0.5, 0.8, 1.];
        let mut rows = Vec::new();
        for down in DOWN {
            let row = (0..=ALONG).map(|i| {
                let t = i as f32 / ALONG as f32 * 2. - 1.;
                let thick = 0.0165 * (1. - t.powi(6) * 0.8);
                let y = 0.052 * t * t - 0.026 + thick * (1. - 2. * down);
                let p = MOUTH_AT + Vec2::new(t * MOUTH_HALF, y);
                let drop = down * (1. - t * t).max(0.).powf(0.6);
                let side = &corner[usize::from(t > 0.)];
                let pulled = (1. - drop) * t.abs().powf(1.6);
                let uv = tile(MOUTH, 0.5 + 0.5 * t, down);
                let bones = vec![(jaw.clone(), drop), (side.clone(), pulled)];
                self.dot(p, PROUD + 0.004, uv, bones)
            });
            rows.push(row.collect::<Vec<u32>>());
        }
        self.sheet(&rows, true);
        self.pull("JawDrop", "Jaw", [0., -0.17, 0.03], [0.; 3]);
        for (i, side) in [-1f32, 1.].into_iter().enumerate() {
            let right = side > 0.;
            let pick = |r: &'static str, l: &'static str| if right { r } else { l };
            let bone = corner[i].clone();
            let puller = pick("RightLipCornerPuller", "LeftLipCornerPuller");
            self.pull(puller, &bone, [side * 0.045, 0.045, 0.012], [0.; 3]);
            let down = pick("RightLipCornerDown", "LeftLipCornerDown");
            self.pull(down, &bone, [0., -0.085, -0.014], [0.; 3]);
            let wide = pick("RightLipStretcher", "LeftLipStretcher");
            self.pull(wide, &bone, [side * 0.05, -0.02, 0.012], [0.; 3]);
            self.pull("Pucker", &bone, [-side * 0.075, -0.02, 0.], [0.; 3]);
            self.pull("Funneler", &bone, [-side * 0.055, -0.03, 0.], [0.; 3]);
        }
    }

    /// Joins rows of dots, the first the upper one, into a surface that
    /// faces front. `right` when they go toward +X.
    fn sheet(&mut self, rows: &[Vec<u32>], right: bool) {
        for pair in rows.windows(2) {
            for i in 0..pair[0].len() - 1 {
                let [a, b, c, d] = [pair[0][i], pair[0][i + 1], pair[1][i + 1], pair[1][i]];
                match right {
                    // Seen from the front, +X is on the left.
                    true => self.faces.extend([[a, c, d], [a, b, c]]),
                    false => self.faces.extend([[a, d, c], [a, c, b]]),
                }
            }
        }
    }
}

/// The bones a head is carried by, whatever its face does.
pub fn head_bones() -> [(&'static str, Option<&'static str>, Vec3); 2] {
    let neck = Vec3::from(rig::NECK);
    [
        ("UpperTorso", None, Vec3::from(rig::WAIST)),
        ("Head", Some("UpperTorso"), neck),
    ]
}
