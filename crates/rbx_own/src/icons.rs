//! The interface's icons, drawn from a few strokes each on a 24 by 24 grid:
//! white, for whoever shows one to tint.

/// Pixels a side: twice the largest an icon is shown at.
const SIDE: u32 = 96;
const STROKE: f32 = 2.1;

enum Mark {
    /// A line through these points, round at its ends and corners.
    Line(&'static [(f32, f32)]),
    /// Centre, radius, and the part of the turn drawn: from and to, in
    /// degrees, clockwise from the right.
    Arc(f32, f32, f32, f32, f32),
    /// The same outline, filled.
    Fill(&'static [(f32, f32)]),
    Dot(f32, f32, f32),
}
use Mark::{Arc, Dot, Fill, Line};

const ICONS: &[(&str, &[Mark])] = &[
    (
        "menu",
        &[
            Line(&[(4., 6.5), (20., 6.5)]),
            Line(&[(4., 12.), (20., 12.)]),
            Line(&[(4., 17.5), (14., 17.5)]),
        ],
    ),
    (
        "play",
        &[
            Fill(&[(8., 5.), (19., 12.), (8., 19.)]),
            Line(&[(8., 5.), (19., 12.), (8., 19.), (8., 5.)]),
        ],
    ),
    // Three sliders, not a cogwheel.
    (
        "gear",
        &[
            Line(&[(4., 6.), (12., 6.)]),
            Line(&[(18., 6.), (20., 6.)]),
            Arc(15., 6., 2.4, 0., 360.),
            Line(&[(4., 12.), (6., 12.)]),
            Line(&[(12., 12.), (20., 12.)]),
            Arc(9., 12., 2.4, 0., 360.),
            Line(&[(4., 18.), (13., 18.)]),
            Line(&[(19., 18.), (20., 18.)]),
            Arc(16., 18., 2.4, 0., 360.),
        ],
    ),
    (
        "people",
        &[
            Arc(9., 8., 3.5, 0., 360.),
            Arc(9., 21., 6.5, 188., 352.),
            Arc(16.5, 8., 3.2, 280., 440.),
            Arc(15.5, 21., 6.2, 292., 352.),
        ],
    ),
    (
        "person",
        &[Arc(12., 7.8, 3.8, 0., 360.), Arc(12., 21.5, 7., 188., 352.)],
    ),
    (
        "reset",
        &[
            Arc(12., 12.5, 7.6, 320., 595.),
            Line(&[(4.2, 4.), (4.4, 9.), (9.4, 8.8)]),
        ],
    ),
    (
        "leave",
        &[
            Line(&[
                (13., 4.),
                (6.5, 4.),
                (5., 5.5),
                (5., 18.5),
                (6.5, 20.),
                (13., 20.),
            ]),
            Line(&[(10., 12.), (20., 12.)]),
            Line(&[(16., 8.), (20., 12.), (16., 16.)]),
        ],
    ),
    (
        "emote",
        &[
            Arc(12., 12., 8.8, 0., 360.),
            Dot(9., 9.8, 1.35),
            Dot(15., 9.8, 1.35),
            Arc(12., 12.6, 4.4, 20., 160.),
        ],
    ),
    (
        "keys",
        &[
            Line(&[
                (4., 6.),
                (20., 6.),
                (21.5, 7.5),
                (21.5, 16.5),
                (20., 18.),
                (4., 18.),
                (2.5, 16.5),
                (2.5, 7.5),
                (4., 6.),
            ]),
            Dot(7., 10., 1.1),
            Dot(12., 10., 1.1),
            Dot(17., 10., 1.1),
            Line(&[(8., 14.3), (16., 14.3)]),
        ],
    ),
    (
        "heart",
        &[
            Dot(8., 9., 4.4),
            Dot(16., 9., 4.4),
            Fill(&[(4.4, 11.4), (12., 7.), (19.6, 11.4), (12., 20.2)]),
        ],
    ),
    (
        "close",
        &[Line(&[(6., 6.), (18., 18.)]), Line(&[(18., 6.), (6., 18.)])],
    ),
    ("back", &[Line(&[(15., 5.), (8., 12.), (15., 19.)])]),
    ("check", &[Line(&[(4.5, 12.5), (10., 18.), (19.5, 7.)])]),
    (
        "bell",
        &[
            Line(&[
                (4.5, 17.),
                (6.5, 14.),
                (6.5, 10.),
                (8., 6.4),
                (12., 4.6),
                (16., 6.4),
                (17.5, 10.),
                (17.5, 14.),
                (19.5, 17.),
                (4.5, 17.),
            ]),
            Arc(12., 19., 2.2, 10., 170.),
        ],
    ),
    (
        "sound",
        &[
            Fill(&[
                (4., 9.),
                (7.5, 9.),
                (12., 5.),
                (12., 19.),
                (7.5, 15.),
                (4., 15.),
            ]),
            Line(&[
                (4., 9.),
                (7.5, 9.),
                (12., 5.),
                (12., 19.),
                (7.5, 15.),
                (4., 15.),
                (4., 9.),
            ]),
            Arc(12., 12., 4.5, 315., 405.),
            Arc(12., 12., 8.5, 315., 405.),
        ],
    ),
    (
        "screen",
        &[
            Line(&[(9., 4.5), (4.5, 4.5), (4.5, 9.)]),
            Line(&[(15., 4.5), (19.5, 4.5), (19.5, 9.)]),
            Line(&[(9., 19.5), (4.5, 19.5), (4.5, 15.)]),
            Line(&[(15., 19.5), (19.5, 19.5), (19.5, 15.)]),
        ],
    ),
    (
        "camera",
        &[
            Line(&[(4., 7.), (15., 7.), (15., 17.), (4., 17.), (4., 7.)]),
            Line(&[(15., 11.), (20.5, 8.), (20.5, 16.), (15., 13.)]),
        ],
    ),
    ("star", &[Fill(STAR), Line(STAR)]),
    (
        "chat",
        &[
            Line(&[
                (6., 4.5),
                (18., 4.5),
                (20.5, 7.),
                (20.5, 13.5),
                (18., 16.),
                (12.5, 16.),
                (8., 20.),
                (8., 16.),
                (6., 16.),
                (3.5, 13.5),
                (3.5, 7.),
                (6., 4.5),
            ]),
            Line(&[(8., 8.7), (16., 8.7)]),
            Line(&[(8., 12.), (13., 12.)]),
        ],
    ),
    (
        "copy",
        &[
            Line(&[
                (9., 8.),
                (19., 8.),
                (20., 9.),
                (20., 19.),
                (19., 20.),
                (9., 20.),
                (8., 19.),
                (8., 9.),
                (9., 8.),
            ]),
            Line(&[(4., 15.), (4., 5.), (5., 4.), (15., 4.)]),
        ],
    ),
    (
        "wifi",
        &[
            Dot(12., 18.5, 1.7),
            Arc(12., 18.5, 5.4, 225., 315.),
            Arc(12., 18.5, 9.6, 225., 315.),
            Arc(12., 18.5, 13.8, 225., 315.),
        ],
    ),
];

const STAR: &[(f32, f32)] = &[
    (12., 3.8),
    (14.5, 9.2),
    (20.4, 9.9),
    (16., 13.9),
    (17.2, 19.7),
    (12., 16.8),
    (6.8, 19.7),
    (8., 13.9),
    (3.6, 9.9),
    (9.5, 9.2),
    (12., 3.8),
];

/// The icon called `name`, as a PNG.
pub(super) fn png(name: &str) -> Option<Vec<u8>> {
    match name {
        "logo" => return logo(),
        // The logo's slant, over the whole picture.
        "shard" => return polygon(&[(9., 1.), (23., 1.), (15., 23.), (1., 23.)]),
        _ => {}
    }
    let (_, marks) = ICONS.iter().find(|(known, _)| *known == name)?;
    let scale = 24. / SIDE as f32;
    super::images::draw(SIDE, |x, y| {
        let at = ((x + 1.) * 12., (y + 1.) * 12.);
        // How far outside the nearest mark's edge.
        let edge = marks
            .iter()
            .map(|mark| distance(mark, at))
            .fold(f32::MAX, f32::min);
        [1., 1., 1., (0.5 - edge / scale).clamp(0., 1.)]
    })
}

/// RbxNative's logo as it is, white.
fn logo() -> Option<Vec<u8>> {
    const LOGO: &str = include_str!("../../../assets/icons/brand/rbxnative-logo.svg");
    // 23.8 by 17 there, in the middle of the square here and clear of its
    // edges, which bleed into one another when a picture is scaled.
    let place = |&(x, y): &(f32, f32)| (x * 0.92 + 1.05, y * 0.92 + 4.18);
    let halves: Vec<Vec<_>> = LOGO
        .split(" d=\"")
        .skip(1)
        .map(|path| {
            Some(
                corners(path.split('"').next()?)?
                    .iter()
                    .map(place)
                    .collect(),
            )
        })
        .collect::<Option<_>>()?;
    let scale = 24. / SIDE as f32;
    super::images::draw(SIDE, |x, y| {
        let at = ((x + 1.) * 12., (y + 1.) * 12.);
        let edge = halves.iter().map(|half| filled(half, at));
        let edge = edge.fold(f32::MAX, f32::min);
        [1., 1., 1., (0.5 - edge / scale).clamp(0., 1.)]
    })
}

/// The corners of a path of straight lines, all in absolute coordinates.
fn corners(path: &str) -> Option<Vec<(f32, f32)>> {
    let mut points: Vec<(f32, f32)> = Vec::new();
    let mut rest = path;
    while let Some(at) = rest.find(|c: char| c.is_ascii_alphabetic()) {
        let command = rest[at..].chars().next()?;
        let after = &rest[at + 1..];
        let end = after
            .find(|c: char| c.is_ascii_alphabetic())
            .unwrap_or(after.len());
        let numbers: Vec<f32> = after[..end]
            .split([' ', ','])
            .filter(|n| !n.is_empty())
            .map(|n| n.parse().ok())
            .collect::<Option<_>>()?;
        let (x, y) = points.last().copied().unwrap_or_default();
        match command {
            'M' | 'L' => points.extend(numbers.as_chunks::<2>().0.iter().map(|&[x, y]| (x, y))),
            'H' => points.push((*numbers.last()?, y)),
            'V' => points.push((x, *numbers.last()?)),
            'Z' => {}
            _ => return None,
        }
        rest = &after[end..];
    }
    Some(points)
}

fn polygon(points: &[(f32, f32)]) -> Option<Vec<u8>> {
    let scale = 24. / SIDE as f32;
    super::images::draw(SIDE, |x, y| {
        let edge = filled(points, ((x + 1.) * 12., (y + 1.) * 12.));
        [1., 1., 1., (0.5 - edge / scale).clamp(0., 1.)]
    })
}

/// How far `at` is outside the outline `points` close, negative inside.
fn filled(points: &[(f32, f32)], at: (f32, f32)) -> f32 {
    let inside = (0..points.len())
        .filter(|&i| {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            (a.1 > at.1) != (b.1 > at.1) && at.0 < (b.0 - a.0) * (at.1 - a.1) / (b.1 - a.1) + a.0
        })
        .count()
        % 2
        == 1;
    let closed = segment(points[points.len() - 1], points[0], at);
    let edge = outline(points, at).min(closed);
    if inside {
        -edge
    } else {
        edge
    }
}

fn distance(mark: &Mark, at: (f32, f32)) -> f32 {
    match *mark {
        Line(points) => outline(points, at) - STROKE / 2.,
        Arc(cx, cy, radius, from, to) => {
            let (x, y) = (at.0 - cx, at.1 - cy);
            let turn = (y.atan2(x).to_degrees() - from).rem_euclid(360.);
            let nearest = if turn <= to - from {
                (x.hypot(y) - radius).abs()
            } else {
                let end = |angle: f32| {
                    let (sin, cos) = angle.to_radians().sin_cos();
                    (x - radius * cos).hypot(y - radius * sin)
                };
                end(from).min(end(to))
            };
            nearest - STROKE / 2.
        }
        Fill(points) => filled(points, at),
        Dot(cx, cy, radius) => (at.0 - cx).hypot(at.1 - cy) - radius,
    }
}

fn outline(points: &[(f32, f32)], at: (f32, f32)) -> f32 {
    points
        .windows(2)
        .map(|pair| segment(pair[0], pair[1], at))
        .fold(f32::MAX, f32::min)
}

fn segment(a: (f32, f32), b: (f32, f32), at: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (px, py) = (at.0 - a.0, at.1 - a.1);
    let along = ((px * dx + py * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
    (px - dx * along).hypot(py - dy * along)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_icon_draws_something_and_no_other_name_does() {
        for (name, _) in super::ICONS {
            let png = crate::own_file(&format!("rbxnative/icons/{name}.png")).unwrap();
            let decoder = ::png::Decoder::new(std::io::Cursor::new(png));
            let mut reader = decoder.read_info().unwrap();
            let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
            reader.next_frame(&mut pixels).unwrap();
            let lit = pixels.iter().skip(3).step_by(4).filter(|a| **a > 128);
            let (lit, all) = (lit.count(), pixels.len() / 4);
            assert!((all / 40..all * 2 / 3).contains(&lit), "{name}: {lit}");
        }
        assert_eq!(crate::own_file("rbxnative/icons/oof.png"), None);
        for name in ["logo", "shard"] {
            assert!(super::png(name).is_some(), "{name}");
        }
    }
}
