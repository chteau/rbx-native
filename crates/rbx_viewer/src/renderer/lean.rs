//! The shaders of the lowest quality levels (`QualityProfile::lean`): the
//! same picture for about a third of the work a fragment, for GPUs that
//! cannot hold a frame rate on the full ones.
//!
//! They are separate source rather than branches in the full shaders, whose
//! every level would otherwise carry them, and what a pipeline never runs an
//! old GPU still pays registers for.

use super::pipeline::Target;

/// How the light falls on a surface, for every one of them.
const SHADE: &str = include_str!("lean/shade.wgsl");
/// What it replaces: the full `shade`, renamed out of its way. Nothing calls
/// it then, so no driver is handed it.
const FULL_SHADE: &str = "fn shade(surface: Surface)";
const RENAMED_SHADE: &str = "fn full_shade(surface: Surface)";
/// Turned off for a place with nothing cut out, see `material.wgsl`.
const CUTOUTS: &str = "const CUTOUTS: bool = true;";
const NO_CUTOUTS: &str = "const CUTOUTS: bool = false;";
/// Off the frame colours are written in light, see `lighting.wgsl`'s
/// `framed`.
const GAMMA_FRAME: &str = "const GAMMA_FRAME: bool = true;";
const NO_GAMMA_FRAME: &str = "const GAMMA_FRAME: bool = false;";

/// Which of its shaders a surface pipeline is built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Look {
    /// See `QualityProfile::lean`.
    pub(super) lean: bool,
    /// Whether the shader can cut a surface out by its colour map's alpha
    /// (`scene::VariantAlpha::Transparency`).
    pub(super) cutouts: bool,
}

impl Look {
    /// For a level that is `lean` or not, over a scene that `cuts_out`
    /// something or not. The other levels keep the `discard` whatever the
    /// scene holds: without it their rounding comes out a hair different, and
    /// their pictures are pinned.
    pub(super) fn new(lean: bool, cuts_out: bool) -> Self {
        Look {
            lean,
            cutouts: cuts_out || !lean,
        }
    }

    /// What anything outside the main view is drawn with.
    pub(super) const FULL: Look = Look {
        lean: false,
        cutouts: true,
    };
}

/// A surface's own lean entry points, where shading alone is not all it can
/// save on.
#[derive(Clone, Copy)]
pub(super) struct Lean {
    pub(super) source: &'static str,
    /// `vs_lean` where the vertices hand over something else too.
    pub(super) vertex: &'static str,
}

pub(super) const PARTS: Lean = Lean {
    source: concat!(
        include_str!("lean/material.wgsl"),
        include_str!("lean/parts.wgsl")
    ),
    vertex: "vs_lean",
};
pub(super) const FILEMESH: Lean = Lean {
    source: concat!(
        include_str!("lean/material.wgsl"),
        include_str!("lean/filemesh.wgsl")
    ),
    vertex: "vs_main",
};
pub(super) const TERRAIN: Lean = Lean {
    source: include_str!("lean/terrain.wgsl"),
    vertex: "vs_main",
};
pub(super) const DECALS: Lean = Lean {
    source: include_str!("lean/decal.wgsl"),
    vertex: "vs_main",
};

/// `shader` as `target` wants it, with its vertex and fragment entry points.
pub(super) fn source(
    shader: &str,
    lean: Option<Lean>,
    target: Target,
) -> (String, &'static str, &'static str) {
    let mut source = shader.to_owned();
    if !target.look.cutouts {
        source = source.replace(CUTOUTS, NO_CUTOUTS);
    }
    if target.format != super::post::HDR_FORMAT {
        source = source.replace(GAMMA_FRAME, NO_GAMMA_FRAME);
    }
    if !target.look.lean || !shader.contains(FULL_SHADE) {
        return (source, "vs_main", "fs_main");
    }
    source = source.replace(FULL_SHADE, RENAMED_SHADE);
    source.push_str(SHADE);
    match lean {
        Some(lean) => {
            source.push_str(lean.source);
            (source, lean.vertex, "fs_lean")
        }
        None => (source, "vs_main", "fs_main"),
    }
}

#[cfg(test)]
mod tests {
    use super::super::pipeline::{
        APPEARANCE_SHADER, BOX_SHADER, DECAL_SHADER, FILEMESH_SHADER, TERRAIN_SHADER,
    };
    use super::*;

    fn target(lean: bool, cutouts: bool) -> Target {
        Target {
            format: super::super::post::HDR_FORMAT,
            samples: 1,
            look: Look { lean, cutouts },
        }
    }

    // The replacements go by the exact text of the shaders: a reworded line
    // would quietly leave every level on the full ones.
    #[test]
    fn every_surface_shader_has_what_the_lean_levels_replace() {
        for shader in [
            BOX_SHADER,
            FILEMESH_SHADER,
            APPEARANCE_SHADER,
            TERRAIN_SHADER,
        ] {
            assert_eq!(shader.matches(CUTOUTS).count(), 1);
            assert_eq!(shader.matches(GAMMA_FRAME).count(), 1);
        }
        for (shader, lean) in [
            (BOX_SHADER, Some(PARTS)),
            (FILEMESH_SHADER, Some(FILEMESH)),
            (APPEARANCE_SHADER, None),
            (TERRAIN_SHADER, Some(TERRAIN)),
            (DECAL_SHADER, Some(DECALS)),
        ] {
            let (source, vertex, fragment) = source(shader, lean, target(true, false));
            assert_eq!(source.matches(FULL_SHADE).count(), 1);
            assert_eq!(source.matches(RENAMED_SHADE).count(), 1);
            for entry in [vertex, fragment] {
                assert_eq!(source.matches(&format!("fn {entry}(")).count(), 1);
            }
        }
    }

    #[test]
    fn only_a_lean_level_drops_the_discard() {
        assert_eq!(Look::new(false, false), Look::FULL);
        assert_eq!(Look::new(false, true), Look::FULL);
        assert!(!Look::new(true, false).cutouts);
        assert!(Look::new(true, true).cutouts);
    }

    #[test]
    fn the_full_look_is_the_shader_as_written() {
        let (source, vertex, fragment) = source(BOX_SHADER, Some(PARTS), target(false, true));
        assert_eq!(source, BOX_SHADER);
        assert_eq!((vertex, fragment), ("vs_main", "fs_main"));
    }
}
