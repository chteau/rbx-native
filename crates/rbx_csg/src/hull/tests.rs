use glam::DVec3;

use super::Hull;

#[test]
fn a_cube_with_points_inside_and_on_its_faces_keeps_its_corners() {
    let mut points = Vec::new();
    for x in [-1.0, 0.0, 1.0] {
        for y in [-1.0, 0.0, 1.0] {
            for z in [-1.0, 0.5, 1.0] {
                points.push(DVec3::new(x, y, z));
            }
        }
    }
    let hull = Hull::new(&points).unwrap();
    assert_eq!(hull.points.len(), 8);
    assert_eq!(hull.triangles.len(), 12);
    assert!((hull.volume() - 8.0).abs() < 1e-9);
}

#[test]
fn flat_or_too_few_points_have_no_hull() {
    assert!(Hull::new(&[DVec3::ZERO, DVec3::X, DVec3::Y]).is_none());
    let flat: Vec<DVec3> = (0..10)
        .map(|i| DVec3::new(f64::from(i), f64::from(i * i % 7), 0.0))
        .collect();
    assert!(Hull::new(&flat).is_none());
}

#[test]
fn a_sphere_of_points_is_closed_and_outward() {
    let points: Vec<DVec3> = (0..200)
        .map(|i| {
            let t = f64::from(i) * 2.399_963;
            let y = 1.0 - 2.0 * (f64::from(i) + 0.5) / 200.0;
            let r = (1.0 - y * y).sqrt();
            DVec3::new(r * t.cos(), y, r * t.sin())
        })
        .collect();
    let hull = Hull::new(&points).unwrap();
    assert_eq!(hull.points.len(), 200);
    assert_eq!(hull.triangles.len(), 2 * 200 - 4);
    let volume = hull.volume();
    assert!(volume > 4.0 && volume < 4.0 * std::f64::consts::PI / 3.0);
}

/// Thin, nearly flat slivers, like the convex pieces of a feathered model:
/// rounding there once left a face the walk round the horizon met twice.
#[test]
fn slivers_have_closed_hulls_too() {
    let mut seed = 7u64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut made = 0;
    for round in 0..20_000 {
        let thin = 10f64.powf(-3.0 - random() * 3.0);
        let points: Vec<DVec3> = (0..6 + round % 20)
            .map(|_| {
                let (x, y) = ((random() * 4.0).round() / 4.0, random());
                DVec3::new(x, y, x * 0.37 - y * 0.21 + (random() - 0.5) * thin)
            })
            .collect();
        let Some(hull) = Hull::new(&points) else {
            continue;
        };
        made += 1;
        let mut edges = std::collections::HashSet::new();
        for &[a, b, c] in &hull.triangles {
            for edge in [(a, b), (b, c), (c, a)] {
                assert!(edges.insert(edge), "round {round}: an edge twice");
            }
        }
        assert!(edges.iter().all(|&(a, b)| edges.contains(&(b, a))));
        assert_eq!(hull.triangles.len(), 2 * hull.points.len() - 4);
    }
    assert!(made > 19_990, "{made}");
}
