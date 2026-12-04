//! `pick::parts_along` from the view the place opens at, what the editor
//! runs on the UI thread for every cursor move over the viewport (the hover
//! outline), every drag step (where the dragged parts land) and every click,
//! and the first of those after the place has finished loading, which used
//! to pay for every hit-test tree its ray reached.

use std::path::Path;
use std::time::Instant;

use glam::Vec2;
use rbx_dom::WeakDom;
use rbx_reflection::ReflectionDatabase;
use rbx_viewer::pick::{parts_along, ray_through};
use rbx_viewer::Headless;

use super::{settle, Phase};
use crate::args::Args;
use crate::stats::Samples;

/// The rays cross the view on a grid this many points wide and high, so the
/// number is the frame's mix of sky, ground and dense meshes rather than
/// whatever one pixel happens to sit on.
const GRID: (u32, u32) = (10, 6);

/// One hit test per iteration, walking the grid; nothing is drawn, so the
/// call and the frame columns are one and the same.
pub(super) fn hover(path: &Path, dom: &WeakDom, args: &Args) -> Result<Phase, String> {
    let mut headless = Headless::load(path, args.textures)?;
    // Against the meshes as they finished loading, not the boxes that stand
    // in for them while they stream.
    settle(&mut headless, args)?;
    let meshes = headless.pick_meshes();
    let database = ReflectionDatabase::embedded();
    let aspect = args.size.0 as f32 / args.size.1 as f32;
    let view_projection = headless
        .view_pose()
        .view_projection(headless.orthographic(), aspect);

    let mut taken = Vec::with_capacity(args.patch_iters);
    for step in 0..args.patch_iters as u32 {
        let (column, row) = (step % GRID.0, step / GRID.0 % GRID.1);
        let ndc = Vec2::new(
            (column as f32 + 0.5) / GRID.0 as f32 * 2.0 - 1.0,
            (row as f32 + 0.5) / GRID.1 as f32 * 2.0 - 1.0,
        );
        let ray = ray_through(view_projection, ndc);
        let started = Instant::now();
        std::hint::black_box(parts_along(dom, &database, &meshes, ray));
        taken.push(started.elapsed());
    }
    Ok(Phase {
        name: "hover pick",
        call: Samples::new(&taken),
        frame: Samples::new(&taken),
    })
}

/// The first hit test against a freshly loaded place's meshes, through the
/// middle of the view, once per load: what the first hover after opening
/// (or after a mesh streams in) costs on the UI thread.
pub(super) fn first_hover(path: &Path, dom: &WeakDom, args: &Args) -> Result<Phase, String> {
    let database = ReflectionDatabase::embedded();
    let aspect = args.size.0 as f32 / args.size.1 as f32;
    let mut taken = Vec::with_capacity(args.load_iters);
    for _ in 0..args.load_iters {
        let mut headless = Headless::load(path, args.textures)?;
        settle(&mut headless, args)?;
        let meshes = headless.pick_meshes();
        let view_projection = headless
            .view_pose()
            .view_projection(headless.orthographic(), aspect);
        let ray = ray_through(view_projection, Vec2::ZERO);
        let started = Instant::now();
        std::hint::black_box(parts_along(dom, &database, &meshes, ray));
        taken.push(started.elapsed());
    }
    Ok(Phase {
        name: "first hover",
        call: Samples::new(&taken),
        frame: Samples::new(&taken),
    })
}
