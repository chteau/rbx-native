//! What goes for the whole model: its colours, how soft its edges and
//! shadows are and what it's made of.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex, Icon, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_dom::Variant;
use rbx_modeler::{Select, Step};

use super::palette::heading;
use super::{Pick, Shell, ToastKind};
use crate::shell::chrome;
use crate::tokens;

/// The soft shadows a new model starts with.
pub(super) const SHADE: f64 = 0.6;

/// Colours to start from, light and dark of each; any other is typed.
const SWATCHES: [[u8; 3]; 22] = [
    [245, 245, 245],
    [163, 162, 165],
    [70, 72, 78],
    [27, 28, 32],
    [196, 40, 28],
    [120, 24, 30],
    [226, 125, 45],
    [245, 205, 48],
    [214, 164, 58],
    [75, 151, 75],
    [40, 90, 60],
    [150, 200, 90],
    [62, 140, 200],
    [38, 60, 140],
    [90, 210, 220],
    [122, 72, 160],
    [184, 174, 208],
    [230, 120, 170],
    [124, 82, 48],
    [80, 52, 34],
    [214, 180, 130],
    [240, 205, 175],
];

/// `Enum.Material`, the ones a model is likely to be made of.
fn materials() -> [(&'static str, u32); 10] {
    [
        (t!("modeling-material-plastic"), 272),
        (t!("modeling-material-wood"), 512),
        (t!("modeling-material-metal"), 1088),
        (t!("modeling-material-stone"), 800),
        (t!("modeling-material-rock"), 896),
        (t!("modeling-material-marble"), 784),
        (t!("modeling-material-fabric"), 1312),
        (t!("modeling-material-ice"), 1536),
        (t!("modeling-material-glass"), 1568),
        (t!("modeling-material-glow"), 288),
    ]
}

/// `#a1b2c3`, with or without the `#`, or `r, g, b`.
pub(super) fn color_of(text: &str) -> Option<[u8; 3]> {
    let text = text.trim();
    let hex = text.trim_start_matches('#');
    if hex.len() == 6 && hex.is_ascii() {
        if let Ok(all) = u32::from_str_radix(hex, 16) {
            return Some([(all >> 16) as u8, (all >> 8) as u8, all as u8]);
        }
    }
    let mut each = text.split([',', ' ']).filter(|part| !part.is_empty());
    let color = [each.next()?, each.next()?, each.next()?];
    let color = color.map(|part| part.parse().ok());
    each.next().is_none().then_some(())?;
    Some([color[0]?, color[1]?, color[2]?])
}

fn hex_of([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

impl Shell {
    pub(super) fn modeling_finish(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let recipe = &self.modeling.model.recipe;
        let (shade, smooth) = (recipe.shade, recipe.smooth);
        let shades = [
            (t!("modeling-shade-none"), 0.0),
            (t!("modeling-shade-soft"), 0.5),
            (t!("modeling-shade-strong"), 0.85),
        ];
        let edges = [
            (t!("modeling-edges-sharp"), 0.0),
            (t!("modeling-edges-soft"), 40.0),
            (t!("modeling-edges-round"), 180.0),
        ];
        let near = |of: &[(&'static str, f64)], v: f64| {
            let gap = |i: &usize| (of[*i].1 - v).abs();
            (0..of.len()).min_by(|a, b| gap(a).total_cmp(&gap(b)))
        };
        let shade_row = segments("modeling-shade", &shades, near(&shades, shade), cx, {
            move |shell, v, cx| shell.modeling_finished(None, Some(v), cx)
        });
        let edge_row = segments("modeling-edges", &edges, near(&edges, smooth), cx, {
            move |shell, v, cx| shell.modeling_finished(Some(v), None, cx)
        });
        // Folded away while one shape is worked on, whose settings need the
        // room, unless it was opened by hand.
        let open = self.modeling.finish.unwrap_or(self.modeling.step.is_none());
        let arrow = match open {
            true => IconName::ChevronDown,
            false => IconName::ChevronRight,
        };
        let fold = h_flex()
            .id("modeling-finish")
            .gap(px(4.))
            .items_center()
            .cursor_pointer()
            .text_color(tokens::text_muted())
            .child(Icon::new(arrow).size(px(12.)))
            .child(heading(t!("modeling-finish")))
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.modeling.finish = Some(!open);
                cx.notify();
            }));
        v_flex()
            .flex_none()
            .p(px(8.))
            .gap(px(6.))
            .border_b(px(1.))
            .border_color(tokens::border())
            .child(self.modeling_swatches(window, cx))
            .child(fold)
            .when(open, |this| {
                this.child(row(t!("modeling-shade"), shade_row))
                    .child(row(t!("modeling-edges"), edge_row))
                    .child(self.modeling_materials(cx))
            })
            .into_any_element()
    }

    fn modeling_swatches(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // That of the picked shape, when there is one.
        let own = self.modeling.shape_step();
        let own = own.and_then(|at| self.modeling.model.recipe.steps[at].look()?.color);
        let now = own.unwrap_or(self.modeling.color);
        if self.modeling.hex.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(hex_of(now)));
            let typed = cx.subscribe(&input, |shell, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    let text = input.read(cx).value().to_string();
                    match color_of(&text) {
                        Some(color) if color != shell.modeling.hex_of => {
                            shell.modeling_color(color, cx);
                        }
                        Some(_) => {}
                        None => shell
                            .modeling
                            .say(ToastKind::Warning, t!("modeling-color-wrong")),
                    }
                    cx.notify();
                }
            });
            self.modeling.hex = Some((input, typed));
            self.modeling.hex_of = now;
        }
        if self.modeling.hex_of != now {
            self.modeling.hex_of = now;
            if let Some((input, _)) = &self.modeling.hex {
                input.update(cx, |input, cx| input.set_value(hex_of(now), window, cx));
            }
        }
        let chip = |color: [u8; 3]| {
            let [r, g, b] = color.map(u32::from);
            div()
                .rounded(px(3.))
                .bg(rgb(r << 16 | g << 8 | b))
                .border(px(if color == now { 2. } else { 1. }))
                .border_color(match color == now {
                    true => tokens::check_on(),
                    false => tokens::border(),
                })
        };
        let swatch = |(n, color): (usize, [u8; 3])| {
            chip(color)
                .id(("modeling-color", n))
                .size(px(18.))
                .cursor_pointer()
                .on_click(cx.listener(move |shell, _, _, cx| shell.modeling_color(color, cx)))
        };
        let swatches = h_flex()
            .flex_wrap()
            .gap(px(4.))
            .children(SWATCHES.into_iter().enumerate().map(swatch));
        let field = self.modeling.hex.as_ref().map(|(input, _)| {
            h_flex()
                .gap(px(6.))
                .items_center()
                .child(chip(now).w(px(40.)).h(tokens::input_height()))
                .child(boxed(input).id("modeling-hex").tooltip(|window, cx| {
                    crate::shell::tooltip::text(t!("modeling-color-tip"), window, cx)
                }))
        });
        v_flex()
            .gap(px(6.))
            .child(heading(t!("modeling-colors")))
            .child(swatches)
            .children(field)
            .into_any_element()
    }

    /// A colour picked paints the picked faces, or the picked shape in the
    /// other modes; with none, it is what the next shape comes in.
    pub(super) fn modeling_color(&mut self, color: [u8; 3], cx: &mut Context<Self>) {
        self.modeling.color = color;
        cx.notify();
        if self.modeling.pick != Pick::Faces {
            let Some(at) = self.modeling.shape_step() else {
                return;
            };
            let mut recipe = self.modeling.model.recipe.clone();
            if let Some(look) = recipe.steps[at].look_mut() {
                look.color = Some(color);
                self.remodel(recipe, Some(at), cx);
            }
            return;
        }
        if !self.modeling.faces.is_empty() {
            let picked: Vec<usize> = self.modeling.faces.iter().copied().collect();
            let mesh = &self.modeling.model.mesh;
            let faces = super::edit::with_twins(mesh, &picked, self.modeling.symmetry);
            self.add_step(Step::paint(Select::ids(faces), color), cx);
        }
    }

    fn modeling_finished(
        &mut self,
        smooth: Option<f64>,
        shade: Option<f64>,
        cx: &mut Context<Self>,
    ) {
        let recipe = self.modeling.model.recipe.clone();
        if let Some(recipe) = recipe
            .finished(smooth, shade)
            .ok()
            .filter(|r| !r.steps.is_empty())
        {
            let picked = self.modeling.faces.clone();
            self.remodel(recipe, self.modeling.step, cx);
            self.modeling.faces = picked;
        }
    }

    fn modeling_materials(&self, cx: &mut Context<Self>) -> AnyElement {
        let made_of = self.modeling.target.and_then(|r| self.dom.get(r));
        let now = made_of.and_then(|i| match i.properties().get("Material") {
            Some(Variant::Enum(n)) => Some(*n),
            _ => None,
        });
        let chips = materials().map(|(name, material)| {
            chrome::button(
                ("modeling-material", material as usize),
                name,
                now == Some(material),
            )
            .text_size(tokens::text_sm())
            .on_click(cx.listener(move |shell, _, _, cx| shell.modeling_material(material, cx)))
        });
        v_flex()
            .gap(px(4.))
            .child(heading(t!("modeling-material")))
            .child(h_flex().flex_wrap().gap(px(4.)).children(chips))
            .into_any_element()
    }

    fn modeling_material(&mut self, material: u32, cx: &mut Context<Self>) {
        cx.notify();
        let Some(r) = self.modeling.target else {
            return self
                .modeling
                .say(ToastKind::Info, t!("modeling-need-shape"));
        };
        if self.live_shown() || self.local_run_shown() {
            return self
                .modeling
                .say(ToastKind::Warning, t!("modeling-running"));
        }
        self.push_history();
        let _ = self
            .dom
            .set_property(r, "Material", Variant::Enum(material));
        let changes = self.dom.take_changes();
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
    }
}

pub(super) fn boxed(input: &Entity<InputState>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .h(tokens::input_height())
        .px(tokens::input_padding())
        .bg(tokens::field_select())
        .rounded(px(4.))
        .flex()
        .items_center()
        .child(
            Input::new(input)
                .appearance(false)
                .with_size(tokens::field_size())
                .h_full(),
        )
}

fn row(name: &'static str, buttons: Div) -> Div {
    h_flex()
        .items_center()
        .gap(px(6.))
        .child(heading(name).w(px(84.)).flex_none())
        .child(buttons)
}

fn segments(
    id: &'static str,
    of: &[(&'static str, f64)],
    now: Option<usize>,
    cx: &mut Context<Shell>,
    set: impl Fn(&mut Shell, f64, &mut Context<Shell>) + Clone + 'static,
) -> Div {
    h_flex()
        .gap(px(2.))
        .children(of.iter().enumerate().map(|(n, &(name, value))| {
            let set = set.clone();
            chrome::button((id, n), name, now == Some(n))
                .text_size(tokens::text_sm())
                .on_click(cx.listener(move |shell, _, _, cx| set(shell, value, cx)))
        }))
}

#[cfg(test)]
mod tests {
    use super::{color_of, hex_of};

    #[test]
    fn a_colour_is_typed_either_way() {
        assert_eq!(color_of("#a1B2c3"), Some([0xa1, 0xb2, 0xc3]));
        assert_eq!(color_of("102030"), Some([16, 32, 48]));
        assert_eq!(color_of("12, 200, 7"), Some([12, 200, 7]));
        assert_eq!(color_of("12 200 7"), Some([12, 200, 7]));
        for wrong in ["", "#12", "300, 0, 0", "1, 2", "1, 2, 3, 4", "purple"] {
            assert_eq!(color_of(wrong), None, "{wrong}");
        }
        assert_eq!(color_of(&hex_of([184, 174, 208])), Some([184, 174, 208]));
    }
}
