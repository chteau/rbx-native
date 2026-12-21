//! How many texels each baked canvas gets.
//!
//! A canvas' `CanvasSize` is the pixel space its tree is laid out in, not a
//! promise of that many texels: Roblox rasterises a `SurfaceGui` at a
//! density tied to how big it can show up, and a place full of 800x600
//! street signs baked at full size asks for well over a gigabyte. So each
//! texture is cut to what its face can show ([`wanted`]), and the whole set
//! to [`BUDGET`] ([`fit`]), the tree still laid out at its own size and
//! painted scaled into the smaller texture. Canvases that paint the very
//! same thing share one texture ([`shared`]).

use std::collections::BinaryHeap;
use std::ops::Deref;

use rbx_dom::Ref;

use crate::scene::{GuiAnchor, GuiElement, SpaceGui};

/// A canvas' layout size and the (no bigger) texture size it is baked at.
pub(super) type Sizes = ((u32, u32), (u32, u32));

/// The densest a `SurfaceGui` is baked at, in texels per stud: twice
/// `PixelsPerStud`'s default, and about what one stud covers on a 1080p
/// screen with the eye a few studs away, so up close a sign still has a
/// texel per screen pixel.
const MAX_PIXELS_PER_STUD: f32 = 100.0;

/// What every canvas together may hold, in bytes, on a GPU that has not had
/// to step down (see [`budget`]).
const BUDGET: u64 = 256 << 20;

/// No axis is cut below this many texels to fit the budget.
const MIN_SIDE: u32 = 32;

/// The textures a scene's canvases are baked into.
pub(super) struct Plan {
    /// Each canvas' layout size, its `CanvasSize` in whole pixels.
    pub(super) layouts: Vec<(u32, u32)>,
    /// Each canvas' texture: the canvas it shares one with, see [`shared`].
    pub(super) shared: Vec<usize>,
    /// The canvases that bake a texture, and its size.
    pub(super) textures: Vec<(usize, (u32, u32))>,
}

/// Sizes every texture `spaces` (laid out as `laid`) need, shared where
/// they can be and cut to `budget` bytes at `texel` bytes a texel.
pub(super) fn plan<L: Deref<Target = [GuiElement]>>(
    spaces: &[SpaceGui],
    laid: &[L],
    texel: u64,
    budget: u64,
) -> Plan {
    let sizes: Vec<Sizes> = spaces
        .iter()
        .map(|gui| {
            let layout = (gui.canvas[0].max(1.0) as u32, gui.canvas[1].max(1.0) as u32);
            (layout, wanted(layout, &gui.anchor))
        })
        .collect();
    let shared = shared(laid, &sizes);
    let firsts: Vec<usize> = (0..spaces.len())
        .filter(|&index| shared[index] == index)
        .collect();
    let mut cut: Vec<(u32, u32)> = firsts.iter().map(|&first| sizes[first].1).collect();
    fit(&mut cut, texel, budget);
    let megabytes = |sizes: &mut dyn Iterator<Item = (u32, u32)>| {
        sizes
            .map(|(w, h)| u64::from(w) * u64::from(h) * texel)
            .sum::<u64>()
            >> 20
    };
    let asked = megabytes(&mut firsts.iter().map(|&first| sizes[first].1));
    if megabytes(&mut cut.iter().copied()) < asked {
        eprintln!(
            "rbxview: {} in-world GUI canvases want {asked} MB, cut to the {} MB budget",
            spaces.len(),
            budget >> 20
        );
    }
    Plan {
        layouts: sizes.iter().map(|size| size.0).collect(),
        shared,
        textures: firsts.into_iter().zip(cut).collect(),
    }
}

/// The texture side `canvas` (its layout size in pixels) is baked at: a
/// `SurfaceGui` no denser than [`MAX_PIXELS_PER_STUD`] over its face, never
/// above its own size. A `BillboardGui` keeps its canvas, which is already
/// sized in screen pixels.
fn wanted(canvas: (u32, u32), anchor: &GuiAnchor) -> (u32, u32) {
    let GuiAnchor::Surface { corners } = anchor else {
        return canvas;
    };
    let studs = [
        corners[0].distance(corners[1]),
        corners[0].distance(corners[3]),
    ];
    let cap = |pixels: u32, studs: f32| {
        let most = (studs * MAX_PIXELS_PER_STUD).ceil();
        match most.is_finite() {
            true => pixels.min((most as u32).max(1)),
            false => pixels,
        }
    };
    (cap(canvas.0, studs[0]), cap(canvas.1, studs[1]))
}

/// [`BUDGET`] halved for every rung the GPU has stepped down its material
/// textures (see `gpu::lean`), so running out of memory drops canvas
/// texels along with everything else.
pub(super) fn budget(lean: u8) -> u64 {
    BUDGET >> lean
}

/// Halves the biggest of `sizes` until they all fit in `budget` bytes at
/// `texel` bytes each, or none can be cut further. Biggest first: one huge
/// canvas loses detail before a crowd of small ones does, and halving keeps
/// a canvas' aspect.
fn fit(sizes: &mut [(u32, u32)], texel: u64, budget: u64) {
    let bytes = |(w, h): (u32, u32)| u64::from(w) * u64::from(h) * texel;
    let mut total: u64 = sizes.iter().map(|&size| bytes(size)).sum();
    let mut heap: BinaryHeap<(u64, usize)> = sizes
        .iter()
        .enumerate()
        .map(|(index, &size)| (bytes(size), index))
        .collect();
    while total > budget {
        let Some((_, index)) = heap.pop() else {
            return;
        };
        let (w, h) = sizes[index];
        let cut = (halve(w), halve(h));
        if cut == (w, h) {
            continue;
        }
        total -= bytes((w, h)) - bytes(cut);
        sizes[index] = cut;
        heap.push((bytes(cut), index));
    }
}

/// For each canvas, the first one that paints exactly what it does at the
/// same layout and texture size (itself where none does), so a place's
/// hundred copies of one sign bake one texture. A canvas with a
/// `ViewportFrame` or particles is never shared: those are painted per
/// canvas.
fn shared<L: Deref<Target = [GuiElement]>>(canvases: &[L], sizes: &[Sizes]) -> Vec<usize> {
    // Which instance an element was read from is the one thing two copies
    // of a tree never share, and nothing a bake paints.
    let keys: Vec<Option<Vec<GuiElement>>> = canvases
        .iter()
        .map(|elements| {
            let own = elements
                .iter()
                .any(|element| element.viewport.is_some() || !element.particles.is_empty());
            (!own).then(|| {
                elements
                    .iter()
                    .map(|element| GuiElement {
                        referent: Ref::new(0),
                        ..element.clone()
                    })
                    .collect()
            })
        })
        .collect();
    let mut firsts: Vec<usize> = Vec::new();
    (0..canvases.len())
        .map(|index| {
            let Some(key) = &keys[index] else {
                return index;
            };
            let same = firsts
                .iter()
                .find(|&&first| sizes[first] == sizes[index] && keys[first].as_ref() == Some(key));
            match same {
                Some(&first) => first,
                None => {
                    firsts.push(index);
                    index
                }
            }
        })
        .collect()
}

fn halve(side: u32) -> u32 {
    match side > MIN_SIDE {
        true => (side / 2).max(MIN_SIDE),
        false => side,
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;

    fn surface(width: f32, height: f32) -> GuiAnchor {
        GuiAnchor::Surface {
            corners: [
                Vec3::ZERO,
                Vec3::new(width, 0.0, 0.0),
                Vec3::new(width, -height, 0.0),
                Vec3::new(0.0, -height, 0.0),
            ],
        }
    }

    #[test]
    fn a_surface_canvas_is_capped_by_its_face_in_studs() {
        assert_eq!(wanted((800, 600), &surface(4.0, 3.0)), (400, 300));
    }

    #[test]
    fn a_surface_canvas_is_never_baked_above_its_own_size() {
        assert_eq!(wanted((200, 50), &surface(40.0, 10.0)), (200, 50));
    }

    #[test]
    fn a_billboard_keeps_its_canvas() {
        let billboard = GuiAnchor::Billboard {
            origin: Vec3::ZERO,
            size: [1.0, 1.0],
            pixels: [0.0, 0.0],
            view_offset: Vec3::ZERO,
            world_offset: Vec3::ZERO,
            size_offset: [0.0, 0.0],
        };
        assert_eq!(wanted((800, 600), &billboard), (800, 600));
    }

    #[test]
    fn hundreds_of_full_size_canvases_fit_under_the_budget() {
        let mut sizes = vec![(800, 600); 765];
        fit(&mut sizes, 4, budget(0));
        let total: u64 = sizes.iter().map(|&(w, h)| u64::from(w * h) * 4).sum();
        assert!(total <= budget(0), "{total} bytes");
        // All halved once before any is halved twice.
        assert!(
            sizes
                .iter()
                .all(|&size| size == (400, 300) || size == (200, 150)),
            "{sizes:?}"
        );
    }

    #[test]
    fn the_biggest_canvas_is_cut_first() {
        let mut sizes = vec![(2048, 2048), (512, 512)];
        fit(&mut sizes, 4, 8 << 20);
        assert_eq!(sizes, vec![(1024, 1024), (512, 512)]);
    }

    #[test]
    fn canvases_already_under_the_budget_are_left_alone() {
        let mut sizes = vec![(800, 600); 10];
        fit(&mut sizes, 4, budget(0));
        assert!(sizes.iter().all(|&size| size == (800, 600)));
    }

    #[test]
    fn an_unreachable_budget_stops_at_the_smallest_side() {
        let mut sizes = vec![(800, 600); 4];
        fit(&mut sizes, 4, 0);
        assert!(sizes.iter().all(|&size| size == (32, 32)), "{sizes:?}");
    }

    fn element(referent: u32, background: [f32; 3]) -> GuiElement {
        GuiElement {
            referent: Ref::new(referent),
            editable: Default::default(),
            rect: crate::scene::GuiRect {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 50.0,
            },
            clip: None,
            rotation: 0.0,
            background,
            background_alpha: 1.0,
            border: None,
            border_inset: 0.0,
            z_index: 1,
            image: None,
            corner_radii: [0.0; 4],
            strokes: Vec::new(),
            shadows: Vec::new(),
            blur: None,
            gradient: None,
            text: None,
            viewport: None,
            group: None,
            scroll: None,
            particles: Vec::new(),
        }
    }

    const SIGN: ((u32, u32), (u32, u32)) = ((800, 600), (800, 280));

    #[test]
    fn copies_of_one_tree_share_a_texture_whatever_instances_they_were_read_from() {
        let canvases = vec![
            vec![element(1, [0.0, 0.5, 0.0])],
            vec![element(2, [0.5, 0.0, 0.0])],
            vec![element(3, [0.0, 0.5, 0.0])],
        ];
        assert_eq!(shared(&canvases, &[SIGN; 3]), vec![0, 1, 0]);
    }

    #[test]
    fn the_same_tree_at_another_size_is_baked_on_its_own() {
        let canvases = vec![
            vec![element(1, [0.0, 0.5, 0.0])],
            vec![element(2, [0.0, 0.5, 0.0])],
        ];
        let sizes = [SIGN, ((800, 600), (400, 280))];
        assert_eq!(shared(&canvases, &sizes), vec![0, 1]);
    }

    #[test]
    fn a_canvas_with_particles_is_never_shared() {
        let mut live = element(2, [0.0, 0.5, 0.0]);
        live.particles = vec![crate::scene::GuiParticles {
            emitter: crate::scene::read_gui_emitter(&Default::default(), Ref::new(2)),
            frame: crate::scene::FlatFrame {
                center: [50.0, 50.0],
                size: [100.0, 100.0],
                rotation: 0.0,
                scale: 1.0,
            },
            clip: None,
        }];
        let canvases = vec![vec![live.clone()], vec![live]];
        assert_eq!(shared(&canvases, &[SIGN; 2]), vec![0, 1]);
    }

    #[test]
    fn a_stepped_down_gpu_gets_a_smaller_budget() {
        assert_eq!(budget(1), budget(0) / 2);
    }
}
