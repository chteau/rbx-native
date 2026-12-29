//! What each piece is unwrapped onto in the one picture they share, and
//! which joints carry it.

use glam::{Vec2, Vec3};

use crate::body;
use crate::rig;
use crate::sdf::smooth;

/// Side of the shared picture, in pixels.
pub const PICTURE: u32 = 512;
/// Extra turn painted past the back seam on either side, in radians, so a
/// triangle that crosses it has somewhere to go.
const OVERLAP: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Piece {
    Vest,
    Trousers,
    Shoe,
    Arm,
    Head,
    Hair,
}

impl Piece {
    pub const ALL: [Piece; 6] = [
        Piece::Vest,
        Piece::Trousers,
        Piece::Shoe,
        Piece::Arm,
        Piece::Head,
        Piece::Hair,
    ];

    pub fn shape(self) -> &'static dyn Fn(Vec3) -> f32 {
        match self {
            Piece::Vest => &body::vest,
            Piece::Trousers => &body::trousers,
            Piece::Shoe => &body::shoe,
            Piece::Arm => &body::arm,
            Piece::Head => &body::head,
            Piece::Hair => &body::hair,
        }
    }

    /// Its place in the picture: left, top, width, height in pixels.
    pub fn tile(self) -> [u32; 4] {
        match self {
            Piece::Vest => [0, 0, 512, 200],
            Piece::Head => [0, 204, 260, 236],
            Piece::Arm => [264, 204, 120, 236],
            Piece::Trousers => [388, 204, 124, 110],
            Piece::Shoe => [388, 318, 124, 122],
            Piece::Hair => [0, 444, 200, 68],
        }
    }

    /// The upright line it is wrapped around, at height `y`.
    fn axis(self, y: f32) -> Vec2 {
        let bone = |a: rig::V3, b: rig::V3| {
            let t = (y - a[1]) / (b[1] - a[1]);
            Vec2::new(a[0] + (b[0] - a[0]) * t, a[2] + (b[2] - a[2]) * t)
        };
        match self {
            Piece::Vest | Piece::Head | Piece::Hair => Vec2::ZERO,
            Piece::Trousers if y > rig::KNEE[1] => bone(rig::HIP, rig::KNEE),
            Piece::Trousers => bone(rig::KNEE, rig::ANKLE),
            Piece::Shoe => Vec2::new(rig::ANKLE[0], -0.05),
            Piece::Arm if y > rig::ELBOW[1] => bone(rig::SHOULDER, rig::ELBOW),
            Piece::Arm => bone(rig::ELBOW, rig::WRIST),
        }
    }

    /// Bottom and top of what is unwrapped by height.
    fn span(self) -> (f32, f32) {
        match self {
            Piece::Vest => (1.93, 4.25),
            Piece::Trousers => (0.28, 2.36),
            Piece::Shoe => (-0.01, 0.74),
            Piece::Arm => (1.78, 4.0),
            Piece::Head | Piece::Hair => (0., 0.),
        }
    }

    fn round(self) -> bool {
        matches!(self, Piece::Head | Piece::Hair)
    }

    /// The turn around the piece (0 in front) and how far down it, 0 to 1.
    pub fn unwrap(self, p: Vec3) -> (f32, f32) {
        if self.round() {
            let d = (p - body::HEAD).normalize_or(Vec3::Y);
            return (
                d.x.atan2(-d.z),
                d.y.clamp(-1., 1.).acos() / std::f32::consts::PI,
            );
        }
        let axis = self.axis(p.y);
        let (low, high) = self.span();
        let turn = (p.x - axis.x).atan2(-(p.z - axis.y));
        (turn, ((high - p.y) / (high - low)).clamp(0., 1.))
    }

    /// Where a ray to `(turn, down)` of [`Self::unwrap`] starts and which way
    /// it goes, coming in from outside.
    fn ray(self, turn: f32, down: f32) -> (Vec3, Vec3) {
        let out = Vec3::new(turn.sin(), 0., -turn.cos());
        if self.round() {
            let tilt = down * std::f32::consts::PI;
            let dir = out * tilt.sin() + Vec3::Y * tilt.cos();
            return (body::HEAD + dir * 1.3, -dir);
        }
        let (low, high) = self.span();
        let y = high - down * (high - low);
        let axis = self.axis(y);
        (Vec3::new(axis.x, y, axis.y) + out * 1.3, -out)
    }

    /// The point of the surface the picture shows at `(turn, down)`.
    pub fn seen(self, turn: f32, down: f32) -> Option<Vec3> {
        let shape = self.shape();
        let (from, dir) = self.ray(turn, down);
        let mut far = 0.;
        while far < 1.3 {
            let d = shape(from + dir * far);
            if d < 0.002 {
                return Some(from + dir * far);
            }
            far += (d * 0.6).max(0.004);
        }
        None
    }

    pub fn uv(self, turn: f32, down: f32) -> Vec2 {
        let [x, y, w, h] = self.tile().map(|v| v as f32);
        let whole = std::f32::consts::TAU + 2. * OVERLAP;
        let u = (turn + whole * 0.5) / whole;
        Vec2::new(x + 2. + u * (w - 4.), y + 2. + down * (h - 4.)) / PICTURE as f32
    }

    /// [`Self::uv`] the other way, for a pixel of the piece's tile.
    pub fn at_pixel(self, x: u32, y: u32) -> (f32, f32) {
        let [left, top, w, h] = self.tile().map(|v| v as f32);
        let whole = std::f32::consts::TAU + 2. * OVERLAP;
        let u = (x as f32 + 0.5 - left - 2.) / (w - 4.);
        let v = (y as f32 + 0.5 - top - 2.) / (h - 4.);
        (u * whole - whole * 0.5, v.clamp(0., 1.))
    }

    /// The joints that carry a point, by the part each one moves, for the
    /// right-hand limbs.
    pub fn weights(self, p: Vec3) -> Vec<(&'static str, f32)> {
        let two = |a, b, t: f32| vec![(a, 1. - t), (b, t)];
        match self {
            Piece::Vest => {
                let chest = smooth(2.2, 2.68, p.y);
                // The hem gives way to a thigh that comes up.
                let loose = 0.6 * smooth(2.22, 2.02, p.y);
                let right = smooth(-0.2, 0.2, p.x);
                vec![
                    ("LowerTorso", (1. - chest) * (1. - loose)),
                    ("UpperTorso", chest),
                    ("RightUpperLeg", loose * right),
                    ("LeftUpperLeg", loose * (1. - right)),
                ]
            }
            Piece::Trousers => {
                let shin = 1. - smooth(rig::KNEE[1] - 0.17, rig::KNEE[1] + 0.17, p.y);
                // The seat and the crotch stay with the body.
                let near = smooth(0.28, 0.02, p.x.abs()) * smooth(1.35, 1.75, p.y);
                let hips = smooth(1.72, 2.12, p.y).max(near * 0.5);
                vec![
                    ("LowerTorso", hips),
                    ("RightUpperLeg", (1. - hips) * (1. - shin)),
                    ("RightLowerLeg", (1. - hips) * shin),
                ]
            }
            Piece::Shoe => two("RightFoot", "RightLowerLeg", smooth(0.36, 0.5, p.y)),
            Piece::Arm => {
                let (elbow, wrist) = (rig::ELBOW[1], rig::WRIST[1]);
                let fore = 1. - smooth(elbow - 0.13, elbow + 0.13, p.y);
                let hand = 1. - smooth(wrist - 0.05, wrist + 0.09, p.y);
                vec![
                    ("RightUpperArm", 1. - fore),
                    ("RightLowerArm", fore * (1. - hand)),
                    ("RightHand", fore * hand),
                ]
            }
            Piece::Head => two("UpperTorso", "Head", smooth(3.86, 4.1, p.y)),
            Piece::Hair => vec![],
        }
    }
}
