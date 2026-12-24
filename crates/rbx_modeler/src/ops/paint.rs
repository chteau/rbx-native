//! Colours: one, a run from one to another, and a little uneven, which is
//! what keeps a low-poly model from looking like plastic.

use super::cover::chance;
use super::Note;
use crate::mesh::Mesh;
use crate::step::Axis;

pub(super) fn paint(
    mesh: &mut Mesh,
    faces: &[usize],
    color: Option<[u8; 3]>,
    to: Option<[u8; 3]>,
    along: Axis,
    vary: f64,
    seed: u32,
) -> Result<Note, String> {
    if color.is_none() && to.is_none() && vary == 0.0 {
        return Err("give a `color`, a `to` or `vary`".into());
    }
    if !(0.0..=1.0).contains(&vary) {
        return Err("`vary` goes from 0 to 1".into());
    }
    let along = along.index();
    let far: Vec<f64> = faces.iter().map(|&f| mesh.center(f)[along]).collect();
    let low = far.iter().copied().fold(f64::MAX, f64::min);
    let high = far.iter().copied().fold(f64::MIN, f64::max);
    let mut seed = u64::from(seed).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    for (&f, far) in faces.iter().zip(far) {
        let face = &mut mesh.faces[f];
        let from = color.unwrap_or(face.color);
        let part = (far - low) / (high - low).max(1e-9);
        let lit = 1.0 + (chance(&mut seed) * 2.0 - 1.0) * vary;
        face.color = std::array::from_fn(|i| {
            let from = f64::from(from[i]);
            let mixed = to.map_or(from, |to| from + (f64::from(to[i]) - from) * part);
            (mixed * lit).round().clamp(0.0, 255.0) as u8
        });
    }
    Ok(None)
}
