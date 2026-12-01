//! Model's Attachment, Constraint and Weld tiles: Studio's split buttons.
//! The tile starts its last-picked kind; the arrow beside it opens the
//! menu of kinds, and picking one starts that.

use gpui_kit::assets::IconName;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Family, Kind, CONSTRAINTS};
use crate::shell::chrome::Trigger;
use crate::shell::menu::{self, MenuId};
use crate::shell::ribbon;
use crate::shell::{tooltip, Shell};
use crate::tokens;
use crate::transform::Tool;

fn icon(kind: Kind) -> IconName {
    match kind {
        Kind::Attachment => IconName::MapPin,
        Kind::Bone => IconName::Bone,
        Kind::Constraint(_) => IconName::Link2,
        Kind::Weld => IconName::Link,
        Kind::NoCollision => IconName::Ban,
    }
}

/// The class a kind makes, for its menu row's icon.
fn class(kind: Kind) -> &'static str {
    match kind {
        Kind::Attachment => "Attachment",
        Kind::Bone => "Bone",
        Kind::Constraint(index) => CONSTRAINTS[index].class,
        Kind::Weld => "WeldConstraint",
        Kind::NoCollision => "NoCollisionConstraint",
    }
}

impl Shell {
    /// The three tiles, each with its menu.
    pub(in crate::shell) fn constraint_tiles(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let tool = &self.constraint_tool;
        [
            (Family::Attachment, tool.attachment, "Attachment"),
            (
                Family::Constraint,
                Kind::Constraint(tool.constraint),
                "Constraint",
            ),
            (Family::Weld, tool.weld, "Weld"),
        ]
        .into_iter()
        .map(|(family, current, label)| self.constraint_tile(family, current, label, cx))
        .collect()
    }

    fn constraint_tile(
        &self,
        family: Family,
        current: Kind,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, arrow_id, menu_id) = match family {
            Family::Attachment => (
                "ribbon-attachment",
                "ribbon-attachment-menu",
                MenuId::RibbonAttachment,
            ),
            Family::Constraint => (
                "ribbon-constraint",
                "ribbon-constraint-menu",
                MenuId::RibbonConstraint,
            ),
            Family::Weld => ("ribbon-weld", "ribbon-weld-menu", MenuId::RibbonWeld),
        };
        let active =
            self.transform.tool == Tool::Constraint && self.constraint_tool.kind.family() == family;
        let tip = match (active, family) {
            (true, _) => format!(
                "{} \u{2014} {}{}. Esc to stop",
                self.constraint_tool.kind.label(),
                self.constraint_prompt(),
                if self.constraint_tool.multiple {
                    " (Multiple Constraint Mode, M)"
                } else {
                    ""
                }
            ),
            (false, Family::Attachment) => {
                format!("{} \u{2014} click a part to place one", current.label())
            }
            (false, Family::Constraint) => format!(
                "{} \u{2014} join two parts or attachments with it",
                current.label()
            ),
            (false, Family::Weld) => format!(
                "{} \u{2014} join two parts, or the selected parts that touch",
                current.label()
            ),
        };
        let main = ribbon::tile(&self.ribbon_nav, id, icon(current), label, cx)
            .when(active, |this| ribbon::selected(this, tokens::tool_pivot()))
            .tooltip(move |window, cx| tooltip::text(tip.clone(), window, cx))
            .on_click(cx.listener(move |shell, _, _, cx| {
                if active {
                    shell.transform_action(crate::transform::Action::Use(Tool::Select), cx);
                } else {
                    shell.use_constraint_tool(current, cx);
                }
            }));
        let pack = self.icon_pack;
        let kinds: Vec<Kind> = match family {
            Family::Attachment => vec![Kind::Attachment, Kind::Bone],
            Family::Constraint => (0..CONSTRAINTS.len()).map(Kind::Constraint).collect(),
            Family::Weld => vec![Kind::Weld, Kind::NoCollision],
        };
        let rows = kinds
            .into_iter()
            .map(|kind| {
                menu::item(kind.label())
                    .class_icon(class(kind), pack)
                    .checked(kind == current)
                    .on_click(move |shell, cx| shell.use_constraint_tool(kind, cx))
            })
            .collect();
        let arrow = ribbon::arrow_strip(&self.ribbon_nav, arrow_id, cx)
            .tooltip(move |window, cx| tooltip::text(format!("{label} kinds"), window, cx));
        let dropdown = menu::dropdown_in_group(self, menu_id, Trigger::new(arrow), rows, cx)
            .into_any_element();
        h_flex()
            .flex_none()
            .h_full()
            .items_stretch()
            .child(main)
            .child(dropdown)
            .into_any_element()
    }
}
