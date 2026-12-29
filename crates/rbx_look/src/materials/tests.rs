use super::*;

const SIDE: usize = 128;

#[test]
fn every_name_is_listed_once_and_found_in_any_case() {
    let mut names: Vec<&str> = MATERIALS.iter().map(|m| m.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), MATERIALS.len());
    assert_eq!(material_named("grass").map(|m| m.name), Some("Grass"));
    assert!(material_named("Neon").is_none());
    assert!(material_named("Plastic").is_none());
}

#[test]
fn a_material_stays_near_the_parts_own_colour() {
    for material in all() {
        let surface = (material.paint)(SIDE);
        let count = surface.color.len() as f32;
        let mean: [f32; 3] =
            std::array::from_fn(|c| surface.color.iter().map(|p| p[c]).sum::<f32>() / count);
        let light = mean.iter().sum::<f32>() / 3.;
        assert!((0.2..1.).contains(&light), "{}: {mean:?}", material.name);
        // Lava and rust have a colour of their own.
        if !matches!(material.name, "CrackedLava" | "CorrodedMetal") {
            let most = mean.iter().fold(0f32, |a, b| a.max(*b));
            let least = mean.iter().fold(1f32, |a, b| a.min(*b));
            assert!(least > most * 0.72, "{}: {mean:?}", material.name);
        }
    }
}

#[test]
fn every_map_repeats_without_a_seam() {
    for material in all() {
        for map in Map::ALL {
            let Some(picture) = draw(material, map, SIDE as u32) else {
                assert_eq!(map, Map::Metalness, "{}", material.name);
                continue;
            };
            let at = |x: usize, y: usize| f32::from(picture.rgba[(y * SIDE + x) * 4]);
            // The step over the seam against the steps between any two
            // columns, and the same for rows.
            let columns = |a: usize, b: usize| -> f32 {
                (0..SIDE).map(|y| (at(a, y) - at(b, y)).abs()).sum()
            };
            let rows = |a: usize, b: usize| -> f32 {
                (0..SIDE).map(|x| (at(x, a) - at(x, b)).abs()).sum()
            };
            let most = |step: &dyn Fn(usize, usize) -> f32| {
                (1..SIDE).map(|i| step(i - 1, i)).fold(0f32, f32::max)
            };
            let name = material.name;
            let (seam, inside) = (columns(SIDE - 1, 0), most(&columns));
            assert!(
                seam <= inside * 1.15 + 64.,
                "{name} {map:?}: {seam} {inside}"
            );
            let (seam, inside) = (rows(SIDE - 1, 0), most(&rows));
            assert!(
                seam <= inside * 1.15 + 64.,
                "{name} {map:?}: {seam} {inside}"
            );
        }
    }
}

#[test]
fn normals_point_out_of_the_surface() {
    let brick = material_named("Brick").unwrap();
    let normals = draw(brick, Map::Normal, SIDE as u32).unwrap();
    assert!(normals.rgba.as_chunks::<4>().0.iter().all(|p| p[2] > 127));
    // A slope that rises to the right leans left.
    let slope = Field::of(8, |x, _| if x < 0.9 { x } else { 0. });
    let map = normal_map(&slope, 1. / 8.);
    assert!(map.rgba[(4 * 8 + 3) * 4] < 100);
}

#[test]
fn a_set_is_let_go_once_every_map_is_handed_out() {
    let marble = material_named("Marble").unwrap();
    let first = draw(marble, Map::Color, 32).unwrap();
    let kept = draw(marble, Map::Color, 32).unwrap();
    assert!(Arc::ptr_eq(&first, &kept), "painted once");
    draw(marble, Map::Normal, 32).unwrap();
    draw(marble, Map::Roughness, 32).unwrap();
    let weak = Arc::downgrade(&first);
    drop((first, kept));
    assert!(weak.upgrade().is_none());
}
