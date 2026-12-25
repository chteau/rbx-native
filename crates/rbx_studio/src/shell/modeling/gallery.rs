//! What an empty tab shows: models to start from, each a recipe like any
//! other, so opening one is also how the steps are learnt.

use std::sync::{Arc, LazyLock};

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use rbx_modeler::Recipe;

use super::tools::Tool;
use super::Shell;
use crate::shell::chrome;
use crate::tokens;

struct Starter {
    id: &'static str,
    recipe: &'static str,
    picture: Arc<Image>,
}

macro_rules! starter {
    ($id:literal) => {
        Starter {
            id: $id,
            recipe: include_str!(concat!("starters/", $id, ".json")),
            picture: Arc::new(Image::from_bytes(
                ImageFormat::Jpeg,
                include_bytes!(concat!("starters/", $id, ".jpg")).to_vec(),
            )),
        }
    };
}

static STARTERS: LazyLock<[Starter; 10]> = LazyLock::new(|| {
    [
        starter!("dragon"),
        starter!("chest"),
        starter!("fox"),
        starter!("cottage"),
        starter!("tree"),
        starter!("sword"),
        starter!("crystal"),
        starter!("barrel"),
        starter!("mug"),
        starter!("rock"),
    ]
});

fn name(id: &str) -> &'static str {
    match id {
        "dragon" => t!("modeling-starter-dragon"),
        "fox" => t!("modeling-starter-fox"),
        "chest" => t!("modeling-starter-chest"),
        "cottage" => t!("modeling-starter-cottage"),
        "tree" => t!("modeling-starter-tree"),
        "sword" => t!("modeling-starter-sword"),
        "crystal" => t!("modeling-starter-crystal"),
        "barrel" => t!("modeling-starter-barrel"),
        "mug" => t!("modeling-starter-mug"),
        _ => t!("modeling-starter-rock"),
    }
}

impl Shell {
    pub(super) fn modeling_gallery(&self, cx: &mut Context<Self>) -> AnyElement {
        let card = |starter: &'static Starter| {
            v_flex()
                .id(starter.id)
                .debug_selector(move || format!("modeling-starter-{}", starter.id))
                .w(px(148.))
                .rounded(px(8.))
                .overflow_hidden()
                .bg(tokens::chrome())
                .border(px(1.))
                .border_color(tokens::border())
                .cursor_pointer()
                .hover(|this| tokens::hover_fx(this).border_color(tokens::check_on()))
                .child(img(starter.picture.clone()).w(px(148.)).h(px(104.)))
                .child(
                    div()
                        .px(px(8.))
                        .py(px(5.))
                        .text_size(tokens::text_sm())
                        .text_color(tokens::text_strong())
                        .child(name(starter.id)),
                )
                .on_click(cx.listener(move |shell, _, window, cx| {
                    window.focus(&shell.modeling.focus, cx);
                    shell.start_from(starter.recipe, name(starter.id), cx);
                }))
        };
        let blank = chrome::button("modeling-blank", t!("modeling-blank"), false)
            .on_click(cx.listener(|shell, _, _, cx| shell.modeling_tool(Tool::Box, cx)));
        div()
            .id("modeling-gallery")
            .absolute()
            .inset_0()
            .overflow_y_scroll()
            .occlude()
            .bg(tokens::dock())
            .child(
                v_flex()
                    .p(px(20.))
                    .gap(px(14.))
                    .child(
                        div()
                            .text_size(tokens::text_md())
                            .text_color(tokens::text_strong())
                            .child(t!("modeling-gallery")),
                    )
                    .child(
                        div()
                            .text_size(tokens::text_sm())
                            .text_color(tokens::text_label())
                            .child(t!("modeling-gallery-hint")),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(12.))
                            .children(STARTERS.iter().map(card)),
                    )
                    .child(h_flex().child(blank)),
            )
            .into_any_element()
    }

    fn start_from(&mut self, recipe: &str, name: &str, cx: &mut Context<Self>) {
        match Recipe::parse(recipe) {
            Ok(recipe) => {
                self.modeling.clear();
                self.remodel_as(name, recipe, None, cx);
            }
            Err(err) => self.modeling.say(super::ToastKind::Error, err),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use rbx_modeler::Recipe;

    use super::STARTERS;

    #[test]
    fn every_starter_builds_and_fits_in_one_model() {
        for starter in STARTERS.iter() {
            let recipe =
                Recipe::parse(starter.recipe).unwrap_or_else(|err| panic!("{}: {err}", starter.id));
            let model = crate::modeling::Model::draft(recipe)
                .unwrap_or_else(|err| panic!("{}: {err}", starter.id));
            assert!(model.mesh.closed(), "{}", starter.id);
            assert_eq!(model.notes, Vec::<String>::new(), "{}", starter.id);
        }
    }

    /// A model saved in the place gets its collision made: hundreds of thin
    /// pieces in a coat of fur, one of which once took the editor down. Only
    /// the fox, the thinnest: all ten take minutes without optimisation, and
    /// `rbx_csg` tests slivers by the thousand.
    #[test]
    fn a_coat_of_fur_can_be_collided_with() {
        let fox = STARTERS.iter().find(|starter| starter.id == "fox").unwrap();
        let model = crate::modeling::Model::draft(Recipe::parse(fox.recipe).unwrap()).unwrap();
        for (bone, blob) in crate::modeling::collision(&model.corners, &model.pieces) {
            assert!(!blob.is_empty() && !blob.ends_with(b"BLOCK"), "{bone}");
        }
    }
}
