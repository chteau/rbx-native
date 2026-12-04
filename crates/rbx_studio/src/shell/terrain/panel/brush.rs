//! The brush tools' sections: Draw, Sculpt, Smooth, Paint and Flatten,
//! after `terrain-editor.md`'s per-tool option tables.

use gpui_kit::*;
use rbx_terrain::edit::brush::Shape;
use rbx_terrain::edit::stroke::FlattenMode;

use crate::terrain::{BrushMode, MaterialChoice, PaintMode, Pivot, PlaneLock, TerrainTool};

use super::super::super::Shell;
use super::super::fields::{Number, Rail};
use super::controls::{chips, number_row, rail_row, section, switch_row};

impl Shell {
    pub(super) fn brush_section(
        &mut self,
        tool: TerrainTool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fields = self.fields();
        let (size, height, strength, flatten_y) = (
            fields.rail(Rail::Size).clone(),
            fields.rail(Rail::Height).clone(),
            fields.rail(Rail::Strength).clone(),
            fields.number(Number::FlattenY).clone(),
        );
        let plane_origin: Vec<_> = (0..3)
            .map(|a| fields.number(Number::PlaneOrigin(a)).clone())
            .collect();
        let plane_tilt: Vec<_> = (0..2)
            .map(|a| fields.number(Number::PlaneTilt(a)).clone())
            .collect();
        let s = self.terrain.settings.clone();
        let mut rows = Vec::new();
        if matches!(tool, TerrainTool::Draw | TerrainTool::Sculpt) {
            rows.push(chips(
                "terrain-mode",
                &[
                    (BrushMode::Add, key!("terrain-add")),
                    (BrushMode::Subtract, key!("terrain-subtract")),
                ],
                s.mode,
                cx,
                |shell, mode, cx| {
                    shell.terrain.settings.mode = mode;
                    cx.notify();
                },
            ));
        }
        if tool == TerrainTool::Flatten {
            rows.push(chips(
                "terrain-flatten-mode",
                &[
                    (FlattenMode::Erode, key!("terrain-erode-flat")),
                    (FlattenMode::Grow, key!("terrain-grow-flat")),
                    (FlattenMode::Both, key!("terrain-flatten-all")),
                ],
                s.flatten_mode,
                cx,
                |shell, mode, cx| {
                    shell.terrain.settings.flatten_mode = mode;
                    cx.notify();
                },
            ));
        }
        rows.push(chips(
            "terrain-shape",
            &[
                (Shape::Sphere, key!("terrain-shape-sphere")),
                (Shape::Box, key!("terrain-shape-box")),
                (Shape::Cylinder, key!("terrain-shape-cylinder")),
            ],
            s.shape,
            cx,
            |shell, shape, cx| {
                shell.terrain.settings.shape = shape;
                shell.redraw_terrain_overlay(cx);
                cx.notify();
            },
        ));
        rows.push(rail_row(t!("terrain-brush-size"), &size, cx));
        if s.shape != Shape::Sphere {
            rows.push(rail_row(t!("terrain-height"), &height, cx));
            rows.push(switch_row(
                "terrain-height-link",
                t!("terrain-height-linked"),
                s.height_linked,
                cx,
                |shell, on, cx| {
                    shell.terrain.settings.height_linked = on;
                    if on {
                        let size = shell.terrain.settings.size;
                        shell.terrain.settings.set_size(size);
                    }
                    cx.notify();
                },
            ));
        }
        if matches!(
            tool,
            TerrainTool::Sculpt | TerrainTool::Smooth | TerrainTool::Flatten
        ) {
            rows.push(rail_row(t!("terrain-strength"), &strength, cx));
        }
        if tool != TerrainTool::Sculpt {
            rows.push(chips(
                "terrain-pivot",
                &[
                    (Pivot::Bottom, key!("terrain-pivot-bottom")),
                    (Pivot::Center, key!("terrain-pivot-center")),
                    (Pivot::Top, key!("terrain-pivot-top")),
                ],
                s.pivot,
                cx,
                |shell, pivot, cx| {
                    shell.terrain.settings.pivot = pivot;
                    cx.notify();
                },
            ));
            rows.push(switch_row(
                "terrain-brush-snap",
                t!("terrain-snap-voxels"),
                s.snap,
                cx,
                |shell, on, cx| {
                    shell.terrain.settings.snap = on;
                    cx.notify();
                },
            ));
        }
        if tool == TerrainTool::Flatten {
            rows.push(switch_row(
                "terrain-flatten-fixed",
                t!("terrain-fixed-plane"),
                s.flatten_fixed,
                cx,
                |shell, on, cx| {
                    shell.terrain.settings.flatten_fixed = on;
                    cx.notify();
                },
            ));
            if s.flatten_fixed {
                rows.push(number_row(t!("terrain-plane-y"), vec![flatten_y], cx));
            }
        } else {
            rows.push(chips(
                "terrain-plane-lock",
                &[
                    (PlaneLock::Off, key!("terrain-plane-off")),
                    (PlaneLock::Auto, key!("terrain-plane-auto")),
                    (PlaneLock::Manual, key!("terrain-plane-manual")),
                ],
                s.plane_lock,
                cx,
                |shell, lock, cx| {
                    shell.terrain.settings.plane_lock = lock;
                    cx.notify();
                },
            ));
            if s.plane_lock == PlaneLock::Manual {
                rows.push(number_row(t!("terrain-plane-position"), plane_origin, cx));
                rows.push(number_row(t!("terrain-plane-tilt"), plane_tilt, cx));
            }
        }
        rows.push(switch_row(
            "terrain-ignore-water",
            t!("terrain-ignore-water"),
            s.ignore_water,
            cx,
            |shell, on, cx| {
                shell.terrain.settings.ignore_water = on;
                cx.notify();
            },
        ));
        rows.push(switch_row(
            "terrain-ignore-parts",
            t!("terrain-ignore-parts"),
            s.ignore_parts,
            cx,
            |shell, on, cx| {
                shell.terrain.settings.ignore_parts = on;
                cx.notify();
            },
        ));
        section(t!("terrain-section-brush"), rows).into_any_element()
    }

    pub(super) fn brush_material_section(
        &mut self,
        tool: TerrainTool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = self.terrain.settings.clone();
        let mut rows = Vec::new();
        match tool {
            TerrainTool::Paint => {
                rows.push(chips(
                    "terrain-paint-mode",
                    &[
                        (PaintMode::Paint, key!("terrain-paint")),
                        (PaintMode::Replace, key!("terrain-replace")),
                    ],
                    s.paint_mode,
                    cx,
                    |shell, mode, cx| {
                        shell.terrain.settings.paint_mode = mode;
                        cx.notify();
                    },
                ));
                if s.paint_mode == PaintMode::Replace {
                    rows.push(self.material_picker(
                        key!("terrain-replace"),
                        MaterialChoice::PaintSource,
                        false,
                        cx,
                    ));
                    rows.push(self.material_picker(
                        key!("terrain-with"),
                        MaterialChoice::PaintTarget,
                        false,
                        cx,
                    ));
                } else {
                    rows.push(self.material_picker(
                        key!("terrain-paint"),
                        MaterialChoice::PaintTarget,
                        false,
                        cx,
                    ));
                }
            }
            TerrainTool::Smooth => return div().into_any_element(),
            _ => {
                rows.push(switch_row(
                    "terrain-auto-material",
                    t!("terrain-auto-material"),
                    s.auto_material,
                    cx,
                    |shell, on, cx| {
                        shell.terrain.settings.auto_material = on;
                        cx.notify();
                    },
                ));
                if !s.auto_material {
                    rows.push(self.material_picker(
                        key!("terrain-source-material"),
                        MaterialChoice::Brush,
                        false,
                        cx,
                    ));
                }
            }
        }
        section(t!("terrain-section-material"), rows).into_any_element()
    }
}
