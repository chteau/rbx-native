//! The material picker: a tile per terrain material, swatched in the
//! colour the place draws it with (`Terrain.MaterialColors`, or
//! `WaterColor` for water), so what is picked is what will appear. The
//! place's own slots (`Terrain:SetMaterialSlot`) follow the 23 it always has.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_dom::Variant;
use rbx_terrain::{Material, Palette};

use crate::terrain::{find_terrain, MaterialChoice};
use crate::tokens;

use super::super::super::Shell;

/// What a slot goes by: its variant's name, or its material's.
fn slot_name(palette: &Palette, slot: Material) -> SharedString {
    let name = match palette.look(slot) {
        Some(look) if !look.variant.is_empty() => look.variant.clone(),
        _ => palette.base(slot).name().to_owned(),
    };
    match slot.is_custom() {
        true => format!("{name} ({})", slot.slot()).into(),
        false => name.into(),
    }
}

impl Shell {
    /// `with_air` adds Air (Fill's "replace with nothing" and "fill the
    /// empty space"); water is offered everywhere but Paint, which keeps
    /// shape and so has no water to give.
    pub(super) fn material_picker(
        &self,
        title: &'static str,
        choice: MaterialChoice,
        with_air: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (palette, water) = self.terrain_colors();
        let current = self.terrain.settings.material(choice);
        let paint = matches!(
            choice,
            MaterialChoice::PaintSource | MaterialChoice::PaintTarget
        );
        let materials: Vec<Material> = Material::slots()
            .filter(|m| match *m {
                Material::Air => with_air,
                Material::Water => !paint,
                _ => palette.look(*m).is_some(),
            })
            .collect();
        v_flex()
            .gap(px(4.))
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_color(tokens::text2())
                            .child(crate::i18n::text(title)),
                    )
                    .child(
                        div()
                            .text_color(tokens::text3())
                            .text_size(tokens::text_sm())
                            .child(slot_name(&palette, current)),
                    ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .children(materials.into_iter().map(|material| {
                        let on = material == current;
                        let swatch = match material {
                            Material::Water => water,
                            Material::Air => [0, 0, 0],
                            other => palette.look(other).map_or([0; 3], |look| look.color),
                        };
                        let name = slot_name(&palette, material);
                        div()
                            .id(SharedString::from(format!(
                                "terrain-material-{title}-{}",
                                material.slot()
                            )))
                            .size(px(30.))
                            .rounded(tokens::radius_tiny())
                            .cursor_pointer()
                            .border_2()
                            .border_color(if on {
                                tokens::accent_line()
                            } else {
                                tokens::border()
                            })
                            .when(material == Material::Air, |this| {
                                this.bg(tokens::field_select())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(tokens::text_xxs())
                                    .text_color(tokens::text3())
                                    .child("Air")
                            })
                            .when(material != Material::Air, |this| {
                                this.bg(rgb(u32::from_be_bytes([
                                    0, swatch[0], swatch[1], swatch[2],
                                ])))
                            })
                            .hover(|this| this.border_color(tokens::accent_hover()))
                            .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::dock())))
                            .tooltip(move |window, cx| {
                                super::super::super::tooltip::text(name.clone(), window, cx)
                            })
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.terrain.settings.set_material(choice, material);
                                // One pick is the whole of the Alt-click
                                // picker's job.
                                shell.terrain.picker_at = None;
                                cx.notify();
                            }))
                    })),
            )
            .into_any_element()
    }

    /// The `Alt`-click picker: the active brush's material swatches at the
    /// cursor, closed by a pick or a click elsewhere.
    pub(in crate::shell) fn terrain_picker_popup(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let at = self.terrain.picker_at?;
        let choice = match self.terrain.tool {
            Some(crate::terrain::TerrainTool::Paint) => MaterialChoice::PaintTarget,
            _ => MaterialChoice::Brush,
        };
        let grid = self.material_picker(key!("terrain-material"), choice, false, cx);
        let surface = super::super::super::menu::surface()
            .id("terrain-material-picker")
            .w(px(260.))
            .p(px(10.))
            .occlude()
            .relative()
            .on_mouse_down_out(cx.listener(|shell, _: &MouseDownEvent, _, cx| {
                shell.terrain.picker_at = None;
                cx.notify();
            }))
            .child(grid)
            .child(gpui_base::occlusion::probe());
        Some(
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(surface),
            )
            .into_any_element(),
        )
    }

    /// What the place's terrain slots are, and its water colour, as sRGB
    /// bytes.
    fn terrain_colors(&self) -> (Palette, [u8; 3]) {
        let Some(instance) = find_terrain(&self.dom).and_then(|r| self.dom.get(r)) else {
            return (Palette::default(), [12, 84, 92]);
        };
        let props = instance.properties();
        let palette = crate::properties::terrain_palette(props);
        let water = match props.get("WaterColor") {
            Some(Variant::Color3(c)) => {
                [c.r, c.g, c.b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
            }
            _ => [12, 84, 92],
        };
        (palette, water)
    }
}
