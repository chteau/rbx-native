//! Seamless noise, worked out a whole image at a time: a row's lattice is
//! looked up once and its pixels only blend, which is several times faster
//! than asking a noise function for every pixel.

/// A square of values that repeats in both directions.
#[derive(Clone)]
pub(crate) struct Field {
    pub(crate) side: usize,
    pub(crate) values: Vec<f32>,
}

impl Field {
    pub(crate) fn flat(side: usize, value: f32) -> Field {
        Field {
            side,
            values: vec![value; side * side],
        }
    }

    /// `f` of every point, `x` and `y` running from 0 to 1.
    pub(crate) fn of(side: usize, f: impl Fn(f32, f32) -> f32) -> Field {
        let mut values = Vec::with_capacity(side * side);
        let at = |i: usize| (i as f32 + 0.5) / side as f32;
        for y in 0..side {
            values.extend((0..side).map(|x| f(at(x), at(y))));
        }
        Field { side, values }
    }

    pub(crate) fn map(mut self, f: impl Fn(f32) -> f32) -> Field {
        self.values.iter_mut().for_each(|v| *v = f(*v));
        self
    }

    pub(crate) fn with(mut self, other: &Field, f: impl Fn(f32, f32) -> f32) -> Field {
        for (v, o) in self.values.iter_mut().zip(&other.values) {
            *v = f(*v, *o);
        }
        self
    }

    /// The value between pixels, `x` and `y` in tiles and wrapping.
    pub(crate) fn at(&self, x: f32, y: f32) -> f32 {
        let side = self.side as f32;
        let (x, y) = (x * side - 0.5, y * side - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (tx, ty) = (x - x0, y - y0);
        let wrap = |i: f32| (i as i32).rem_euclid(self.side as i32) as usize;
        let (xa, xb) = (wrap(x0), wrap(x0 + 1.));
        let (ya, yb) = (wrap(y0) * self.side, wrap(y0 + 1.) * self.side);
        let v = &self.values;
        let top = v[ya + xa] + (v[ya + xb] - v[ya + xa]) * tx;
        let low = v[yb + xa] + (v[yb + xb] - v[yb + xa]) * tx;
        top + (low - top) * ty
    }

    /// The picture bent: every point reads the one `dx`, `dy` away, `by`
    /// tiles for a value of 1.
    pub(crate) fn bent(&self, dx: &Field, dy: &Field, by: f32) -> Field {
        let side = self.side;
        let at = |i: usize| (i as f32 + 0.5) / side as f32;
        let mut values = Vec::with_capacity(side * side);
        for y in 0..side {
            for x in 0..side {
                let i = y * side + x;
                values.push(self.at(at(x) + dx.values[i] * by, at(y) + dy.values[i] * by));
            }
        }
        Field { side, values }
    }

    /// Averaged over `reach` pixels each way, twice, which is close to a
    /// round blur.
    pub(crate) fn blurred(&self, reach: usize) -> Field {
        let mut out = self.clone();
        for _ in 0..2 {
            out = out.blurred_across(reach).turned();
            out = out.blurred_across(reach).turned();
        }
        out
    }

    fn blurred_across(&self, reach: usize) -> Field {
        let (side, share) = (self.side, 1. / (2 * reach + 1) as f32);
        let mut values = Vec::with_capacity(side * side);
        for row in self.values.chunks_exact(side) {
            let mut sum: f32 = (0..=2 * reach)
                .map(|i| row[(i + side - reach % side) % side])
                .sum();
            for x in 0..side {
                values.push(sum * share);
                sum += row[(x + reach + 1) % side] - row[(x + side - reach % side) % side];
            }
        }
        Field { side, values }
    }

    fn turned(&self) -> Field {
        let side = self.side;
        let mut values = vec![0.; side * side];
        for (y, row) in self.values.chunks_exact(side).enumerate() {
            for (x, v) in row.iter().enumerate() {
                values[x * side + y] = *v;
            }
        }
        Field { side, values }
    }
}

pub(crate) fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h =
        seed.wrapping_mul(0x9e37_79b9) ^ x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

/// A hash as a number from 0 to 1.
pub(crate) fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_215.
}

pub(crate) fn smooth(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(crate) fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Adds `weight` of gradient noise with `nx` by `ny` cells to a tile.
fn add_octave(field: &mut Field, nx: u32, ny: u32, weight: f32, seed: u32) {
    let side = field.side;
    // Finer than the pixels, it would only be noise of another kind.
    if nx.max(ny) as usize * 2 > side {
        return;
    }
    // Where each column falls in the lattice, the same for every row.
    let columns: Vec<(usize, f32, f32)> = (0..side)
        .map(|x| {
            let at = (x as f32 + 0.5) / side as f32 * nx as f32;
            let cell = at.floor();
            let t = at - cell;
            (cell as usize, t, t * t * t * (t * (t * 6. - 15.) + 10.))
        })
        .collect();
    let slope = |cx: u32, cy: u32| {
        let turn = unit(hash(cx % nx, cy % ny, seed)) * std::f32::consts::TAU;
        let (y, x) = turn.sin_cos();
        [x * 1.5 * weight, y * 1.5 * weight]
    };
    for (y, row) in field.values.chunks_exact_mut(side).enumerate() {
        let at = (y as f32 + 0.5) / side as f32 * ny as f32;
        let cell = at.floor();
        let (t, cy) = (at - cell, cell as u32);
        let v = t * t * t * (t * (t * 6. - 15.) + 10.);
        // Each lattice column's part, blended down the row: a value and how
        // fast it grows along the row.
        let line: Vec<[f32; 2]> = (0..=nx)
            .map(|cx| {
                let (a, b) = (slope(cx, cy), slope(cx, cy + 1));
                let (top, low) = (a[1] * t, b[1] * (t - 1.));
                [top + (low - top) * v, a[0] + (b[0] - a[0]) * v]
            })
            .collect();
        for (value, &(cell, t, u)) in row.iter_mut().zip(&columns) {
            let (a, b) = (line[cell], line[cell + 1]);
            let (left, right) = (a[0] + a[1] * t, b[0] + b[1] * (t - 1.));
            *value += left + (right - left) * u;
        }
    }
}

/// Noise of `octaves` sizes, the largest `nx` by `ny` cells to a tile and
/// each next one half the size at `gain` of the strength. About -1 to 1.
pub(crate) fn fbm(side: usize, [nx, ny]: [u32; 2], octaves: u32, gain: f32, seed: u32) -> Field {
    let mut field = Field::flat(side, 0.);
    let total: f32 = (0..octaves).map(|i| gain.powi(i as i32)).sum();
    for i in 0..octaves {
        let weight = gain.powi(i as i32) / total;
        add_octave(&mut field, nx << i, ny << i, weight, seed + i * 101);
    }
    field
}

/// The same with every octave folded at zero: creases and veins, 0 at a
/// crease.
pub(crate) fn ridges(side: usize, cells: [u32; 2], octaves: u32, gain: f32, seed: u32) -> Field {
    let mut field = Field::flat(side, 0.);
    let total: f32 = (0..octaves).map(|i| gain.powi(i as i32)).sum();
    for i in 0..octaves {
        let mut one = Field::flat(side, 0.);
        add_octave(&mut one, cells[0] << i, cells[1] << i, 1., seed + i * 101);
        let weight = gain.powi(i as i32) / total;
        for (sum, v) in field.values.iter_mut().zip(&one.values) {
            *sum += weight * v.abs();
        }
    }
    field
}

/// Small hollows of every shape, 0 on the flat and 1 in the deepest, about
/// `share` of the ground, thicker in some places than in others.
pub(crate) fn pocks(side: usize, n: u32, share: f32, seed: u32) -> Field {
    let some = fbm(side, [5, 5], 3, 0.5, seed + 7);
    let low = 0.62 - share;
    fbm(side, [n, n], 2, 0.45, seed).with(&some, |v, s| {
        smooth(low - 0.16 * s, low + 0.16 - 0.16 * s, v)
    })
}

/// 1 along the lines where `field` crosses zero, `width` tiles wide however
/// steeply it does.
pub(crate) fn contours(field: &Field, width: f32) -> Field {
    let side = field.side;
    let v = &field.values;
    let mut out = Field::flat(side, 0.);
    for y in 0..side {
        let (row, next) = (y * side, ((y + 1) % side) * side);
        for x in 0..side {
            let here = v[row + x];
            let (dx, dy) = (v[row + (x + 1) % side] - here, v[next + x] - here);
            let slope = ((dx * dx + dy * dy).sqrt() * side as f32).max(0.6);
            out.values[row + x] = 1. - smooth(0., width, here.abs() / slope);
        }
    }
    out
}

/// A tile broken into cells round scattered points.
pub(crate) struct Cells {
    /// How far the nearest point is, in cells.
    pub(crate) near: Field,
    /// How far the border to the next cell is, in cells: 0 on it.
    pub(crate) edge: Field,
    /// A number from 0 to 1 for each cell.
    pub(crate) id: Field,
}

/// How far from a border, in cells, the next one still rounds the corner.
const ROUND: f32 = 0.55;

/// `jitter` 0 is a grid, 1 as scattered as it gets.
pub(crate) fn cells(side: usize, count: [u32; 2], jitter: f32, seed: u32) -> Cells {
    scatter(side, count, jitter, seed, |from| {
        from.iter().fold(f32::MAX, |a, b| a.min(*b)).max(0.)
    })
}

/// Cells with their corners rounded off, for things worn smooth.
pub(crate) fn worn_cells(side: usize, count: [u32; 2], jitter: f32, seed: u32) -> Cells {
    // On one border this is the distance to it; near two at once, less.
    scatter(side, count, jitter, seed, |from| {
        let close = from.map(|f| (1. - f / ROUND).max(0.));
        let sum: f32 = close.iter().map(|c| c * c * c).sum();
        (ROUND * (1. - sum.cbrt())).max(0.)
    })
}

/// Cells without their borders, which are most of the work.
pub(crate) fn specks(side: usize, count: [u32; 2], jitter: f32, seed: u32) -> Cells {
    scatter(side, count, jitter, seed, |_| 0.)
}

/// Points a pixel may be nearest to or border on.
const AROUND: usize = 25;

/// `border` makes a cell's edge of how far each other cell's border is.
// Whole arrays at a time, which the compiler turns into vector code.
#[inline(always)]
fn scatter(
    side: usize,
    [nx, ny]: [u32; 2],
    jitter: f32,
    seed: u32,
    border: impl Fn([f32; AROUND]) -> f32,
) -> Cells {
    let mut out = Cells {
        near: Field::flat(side, 0.),
        edge: Field::flat(side, 0.),
        id: Field::flat(side, 0.),
    };
    let point = |cx: i32, cy: i32| {
        let h = hash(
            cx.rem_euclid(nx as i32) as u32,
            cy.rem_euclid(ny as i32) as u32,
            seed,
        );
        let off = |h: u32| 0.5 + (unit(h) - 0.5) * jitter;
        [
            cx as f32 + off(h),
            cy as f32 + off(h.wrapping_mul(0x27d4_eb2f)),
            unit(h.wrapping_mul(0x1656_67b1)),
        ]
    };
    let scale = |n: u32| n as f32 / side as f32;
    let (mut ax, mut ay, mut ids) = ([0f32; AROUND], [0f32; AROUND], [0f32; AROUND]);
    for y in 0..side {
        let py = (y as f32 + 0.5) * scale(ny);
        let cy = py.floor() as i32;
        let mut last = i32::MIN;
        for x in 0..side {
            let px = (x as f32 + 0.5) * scale(nx);
            let cx = px.floor() as i32;
            if cx != last {
                last = cx;
                for i in 0..AROUND {
                    let (dx, dy) = (i as i32 % 5 - 2, i as i32 / 5 - 2);
                    [ax[i], ay[i], ids[i]] = point(cx + dx, cy + dy);
                }
            }
            let mut d = [0f32; AROUND];
            for i in 0..AROUND {
                d[i] = (ax[i] - px) * (ax[i] - px) + (ay[i] - py) * (ay[i] - py);
            }
            let mut who = 0;
            for i in 1..AROUND {
                if d[i] < d[who] {
                    who = i;
                }
            }
            // To the line halfway between the two points.
            let (hx, hy) = (ax[who], ay[who]);
            let mut from = [0f32; AROUND];
            for i in 0..AROUND {
                let (dx, dy) = (ax[i] - hx, ay[i] - hy);
                let length = (dx * dx + dy * dy).sqrt().max(1e-4);
                from[i] = ((hx + ax[i]) / 2. - px) * dx + ((hy + ay[i]) / 2. - py) * dy;
                from[i] /= length;
            }
            from[who] = f32::MAX;
            let i = y * side + x;
            out.near.values[i] = d[who].sqrt();
            out.edge.values[i] = border(from);
            out.id.values[i] = ids[who];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seam(field: &Field) -> (f32, f32) {
        let side = field.side;
        let v = &field.values;
        let mean = |f: &dyn Fn(usize) -> f32| (0..side).map(f).sum::<f32>() / side as f32;
        let across = mean(&|i| (v[i * side] - v[i * side + side - 1]).abs());
        let inside = mean(&|i| (v[i * side + side / 2] - v[i * side + side / 2 - 1]).abs());
        (across, inside)
    }

    #[test]
    fn noise_and_cells_repeat_without_a_seam() {
        for field in [
            fbm(128, [4, 4], 4, 0.5, 3),
            ridges(128, [3, 5], 3, 0.5, 4),
            cells(128, [6, 6], 1., 5).near,
        ] {
            let (across, inside) = seam(&field);
            assert!(across < inside * 2. + 0.02, "{across} against {inside}");
        }
    }

    #[test]
    fn noise_stays_near_its_range_and_centre() {
        let field = fbm(256, [5, 5], 5, 0.5, 9);
        let mean = field.values.iter().sum::<f32>() / field.values.len() as f32;
        assert!(mean.abs() < 0.08, "{mean}");
        assert!(field.values.iter().all(|v| v.abs() < 1.2));
    }

    #[test]
    fn a_blur_keeps_the_mean() {
        let field = Field::of(64, |x, y| if x > 0.5 && y > 0.5 { 1. } else { 0. });
        let blurred = field.blurred(5);
        let mean = |f: &Field| f.values.iter().sum::<f32>() / f.values.len() as f32;
        assert!((mean(&field) - mean(&blurred)).abs() < 1e-3);
        assert!(blurred.values.iter().any(|v| *v > 0.1 && *v < 0.9));
    }
}
