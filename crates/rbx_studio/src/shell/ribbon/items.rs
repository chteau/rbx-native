//! One ribbon control per [`Item`]. The tiles that belong to a feature
//! (Terrain, Pivot, Sun, the solid modeling tools) are built in that
//! feature's module; this is the rest, and the dispatch.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::commands::{RibbonCommand, EFFECT_INSERTS, PART_INSERTS};
use super::layout::{shown, Gates, Item};
use super::toggles::dock_face;
use super::{
    cloud_tile, insert_item, model_tiles, script_items, selected, tile, tool_accent, tool_icon,
    unavailable_tile,
};
use crate::shell::chrome::Trigger;
use crate::shell::menu::{self, MenuId};
use crate::shell::{tooltip, Shell};
use crate::tokens;
use crate::transform::Tool;

impl Shell {
    pub(super) fn ribbon_item(&mut self, item: Item, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let one = match item {
            Item::Tools => return self.tool_tiles(cx),
            Item::Dragger => self.dragger_tile(cx),
            Item::Joints => return self.constraint_tiles(cx),
            Item::Texture => self.texture_tile(cx),
            Item::Snap => self.snap_stack(cx).into_any_element(),
            Item::Part => self.part_menu(cx),
            Item::Terrain => return self.terrain_tiles(cx),
            Item::Character => return self.rig_tiles(cx),
            Item::Gui => self.insert_gui(cx).into_any_element(),
            Item::Script => self.script_menu(cx),
            Item::Import => return self.import_tiles(cx),
            Item::Material => self.material_tile(cx),
            Item::Color => self.color_tile(cx),
            Item::Group => self.group_tile(cx),
            Item::Ungroup => self.ungroup_tile(cx),
            Item::Lock => self.flag_tile(model_tiles::Flag::Locked, cx),
            Item::Anchor => self.flag_tile(model_tiles::Flag::Anchored, cx),
            Item::More(items) => self.more_tile(items, cx),
            Item::Dock(panel) => self.dock_tile(panel, cx),
            Item::DataStores => cloud_tile(
                &self.ribbon_nav,
                "ribbon-data-stores",
                IconName::Database,
                "Data Stores",
                t!("ribbon3-data-stores-tooltip"),
                |shell, cx| RibbonCommand::DataStores.run(shell, cx),
                cx,
            ),
            Item::UpdatePlanning => self.labelled(
                "ribbon-update-planning",
                IconName::CalendarClock,
                t!("ribbon3-update-planning"),
                t!("ribbon3-update-planning-tooltip"),
                |shell, _, cx| RibbonCommand::UpdatePlanning.run(shell, cx),
                cx,
            ),
            Item::AvatarSettings => self.avatar_settings_tile(cx),
            Item::Setup => self.avatar_setup_tile(cx),
            Item::Accessory => self.labelled(
                "ribbon-accessory",
                IconName::Package,
                t!("ribbon3-accessory"),
                t!("ribbon3-accessory-tooltip"),
                |shell, _, cx| shell.open_ugc_fitting(None, None, cx),
                cx,
            ),
            Item::UgcValidation => self.labelled(
                "ribbon-check-item",
                IconName::ShieldCheck,
                t!("ribbon3-ugc-validation"),
                t!("ribbon3-ugc-validation-tooltip"),
                |shell, _, cx| shell.open_ugc_validator(None, None, cx),
                cx,
            ),
            Item::Upload => cloud_tile(
                &self.ribbon_nav,
                "ribbon-upload-item",
                IconName::CloudUpload,
                t!("ribbon3-upload-item"),
                t!("ribbon3-upload-item-tooltip"),
                |shell, cx| shell.open_ugc_upload(None, None, cx),
                cx,
            ),
            Item::FacePreview => self.labelled(
                "ribbon-face-preview",
                IconName::ScanFace,
                t!("ribbon3-face-preview"),
                t!("ribbon3-face-preview-tooltip"),
                |shell, _, cx| shell.open_face_preview(cx),
                cx,
            ),
            Item::ClipEditor => self.animation_tile(cx),
            Item::StyleEditor => self.style_editor_tile(cx),
            Item::PseudoLoc => self.pseudo_loc_tile(cx),
            Item::Format => self.format_tile(cx),
            Item::Find => self.find_menu(cx),
            Item::CommandBar => self.command_bar_tile(cx),
            Item::Pivot => return self.pivot_tiles(cx),
            Item::Effect => menu::dropdown_in_group(
                self,
                MenuId::InsertEffect,
                Trigger::new(tile(
                    &self.ribbon_nav,
                    "ribbon-insert-effect",
                    IconName::WandSparkles,
                    t!("ribbon3-effect"),
                    cx,
                )),
                EFFECT_INSERTS.iter().map(insert_item).collect(),
                cx,
            )
            .into_any_element(),
            Item::Align => self
                .align_popover(
                    Trigger::new(tile(
                        &self.ribbon_nav,
                        "tool-align",
                        IconName::AlignStartVertical,
                        t!("ribbon3-align"),
                        cx,
                    ))
                    .tooltip(t!("ribbon3-align-tooltip"))
                    .accent(tokens::tool_align()),
                    cx,
                )
                .into_any_element(),
            Item::SolidModeling => return self.solid_modeling_tiles(cx),
            Item::Sun => return self.sun_tiles(cx),
            Item::Test => return self.test_tiles(cx),
            Item::ViewportSettings => self.labelled(
                "ribbon-viewport-settings",
                IconName::Settings,
                t!("ribbon3-settings"),
                t!("ribbon3-settings-tooltip"),
                |shell, _, cx| shell.open_settings_on("viewport", cx),
                cx,
            ),
            Item::ShowUi => self.show_ui_tile(cx),
            Item::Fullbright => self.fullbright_tile(cx),
            Item::PluginToolbars => {
                return self
                    .plugin_toolbar_groups(cx)
                    .into_iter()
                    .flatten()
                    .collect()
            }
            Item::PluginTools => return self.plugin_tools(cx),
        };
        vec![one]
    }

    /// A plain live tile with its hover text.
    fn labelled(
        &self,
        id: &'static str,
        icon: IconName,
        label: &'static str,
        tip: &'static str,
        on_click: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        tile(&self.ribbon_nav, id, icon, label, cx)
            .tooltip(move |window, cx| tooltip::text(tip, window, cx))
            .on_click(cx.listener(move |shell, _, window, cx| on_click(shell, window, cx)))
            .into_any_element()
    }

    /// The five transform tools, a labelled tile each as in Studio 0.748,
    /// then the Local toggle. A tool that can't be used now is greyed with
    /// its reason on hover.
    fn tool_tiles(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let active = self.transform.effective();
        Tool::TRANSFORM
            .map(|tool| {
                let refusal = self.transform.refusal(tool);
                let id = ("tool", tool as usize);
                match refusal {
                    Some(_) => super::base_tile(id, tool_icon(tool), tool.label(), false),
                    None => tile(&self.ribbon_nav, id, tool_icon(tool), tool.label(), cx),
                }
                .when(active == tool, |this| selected(this, tool_accent(tool)))
                .tooltip(move |window, cx| {
                    let text = match (refusal, tool.shortcut()) {
                        (Some(reason), _) => {
                            t!("ribbon3-tool-refused", tool = tool.label(), reason = reason)
                        }
                        (None, Some(key)) => format!("{} ({key})", tool.label()),
                        (None, None) => tool.label().to_owned(),
                    };
                    tooltip::text(text, window, cx)
                })
                .when(refusal.is_none(), |this| {
                    this.on_click(cx.listener(move |shell, _, _, cx| {
                        shell.transform_action(crate::transform::Action::Use(tool), cx);
                    }))
                })
                .into_any_element()
            })
            .into_iter()
            .chain([self.local_tile(cx).into_any_element()])
            .collect()
    }

    /// Part's menu. Every item routes through `RibbonCommand::Insert`, the
    /// same path the command palette lists it under.
    fn part_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        menu::dropdown_in_group(
            self,
            MenuId::InsertPart,
            Trigger::new(tile(
                &self.ribbon_nav,
                "ribbon-insert-part",
                IconName::Box,
                t!("ribbon3-part"),
                cx,
            )),
            PART_INSERTS.iter().map(insert_item).collect(),
            cx,
        )
        .into_any_element()
    }

    fn script_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        menu::dropdown_in_group(
            self,
            MenuId::InsertScript,
            Trigger::new(tile(
                &self.ribbon_nav,
                "ribbon-insert-script",
                IconName::FileCode,
                t!("ribbon3-script"),
                cx,
            )),
            script_items(&self.script_templates),
            cx,
        )
        .into_any_element()
    }

    /// Group and Ungroup grey exactly while their handlers would return
    /// early: `group::has_groupable` and `has_ungroupable` are the guards
    /// `group_selected` and `ungroup_selected` check, so a live tile always
    /// has work to do.
    fn group_tile(&self, cx: &mut Context<Self>) -> AnyElement {
        if super::super::group::has_groupable(&self.dom, &self.database, self.selected_all()) {
            tile(
                &self.ribbon_nav,
                "ribbon-group",
                IconName::Group,
                t!("ribbon3-group"),
                cx,
            )
            .on_click(cx.listener(|shell, _, _, cx| shell.group_selected(cx)))
        } else {
            unavailable_tile(
                "ribbon-group",
                IconName::Group,
                t!("ribbon3-group"),
                t!("ribbon3-group-none"),
            )
            // See `solid_modeling_tiles`: the selection may have changed
            // since this was drawn.
            .on_click(cx.listener(|shell, _, _, cx| {
                if super::super::group::has_groupable(
                    &shell.dom,
                    &shell.database,
                    shell.selected_all(),
                ) {
                    shell.group_selected(cx);
                }
            }))
        }
        .into_any_element()
    }

    fn ungroup_tile(&self, cx: &mut Context<Self>) -> AnyElement {
        if super::super::group::has_ungroupable(&self.dom, &self.database, self.selected_all()) {
            tile(
                &self.ribbon_nav,
                "ribbon-ungroup",
                IconName::Ungroup,
                t!("ribbon3-ungroup"),
                cx,
            )
            .on_click(cx.listener(|shell, _, _, cx| {
                if super::super::group::has_ungroupable(
                    &shell.dom,
                    &shell.database,
                    shell.selected_all(),
                ) {
                    shell.ungroup_selected(cx);
                }
            }))
        } else {
            unavailable_tile(
                "ribbon-ungroup",
                IconName::Ungroup,
                t!("ribbon3-ungroup"),
                t!("ribbon3-ungroup-none"),
            )
            .on_click(cx.listener(|shell, _, _, cx| {
                if super::super::group::has_ungroupable(
                    &shell.dom,
                    &shell.database,
                    shell.selected_all(),
                ) {
                    shell.ungroup_selected(cx);
                }
            }))
        }
        .into_any_element()
    }

    /// [`Item::More`]: the folded commands as one dropdown, a dock's row
    /// ticked while it shows.
    fn more_tile(&self, items: &'static [Item], cx: &mut Context<Self>) -> AnyElement {
        let gates = Gates::current();
        let rows = items
            .iter()
            .copied()
            .filter(|&item| shown(item, gates))
            .flat_map(|item| match item {
                Item::Dock(panel) => {
                    let (icon, label) = dock_face(panel);
                    let showing = self.is_panel_showing(panel);
                    vec![menu::item(label)
                        .icon(icon)
                        .checked(showing)
                        .on_click(move |shell, cx| shell.set_panel_open(panel, !showing, cx))]
                }
                Item::DataStores if crate::offline::blocked() => vec![menu::item("Data Stores")
                    .icon(IconName::Database)
                    .hint(crate::offline::TIP)
                    .disabled()],
                Item::DataStores => vec![menu::item("Data Stores")
                    .icon(IconName::Database)
                    .on_click(|shell, cx| RibbonCommand::DataStores.run(shell, cx))],
                Item::UpdatePlanning => vec![menu::item(t!("ribbon3-update-planning"))
                    .icon(IconName::CalendarClock)
                    .on_click(|shell, cx| RibbonCommand::UpdatePlanning.run(shell, cx))],
                Item::Sun => self.sun_rows(),
                _ => Vec::new(),
            })
            .collect();
        let tip = if items.contains(&Item::Sun) {
            t!("ribbon3-more-sun-tooltip")
        } else {
            t!("ribbon3-more-tooltip")
        };
        let trigger = tile(
            &self.ribbon_nav,
            "ribbon-more",
            IconName::Ellipsis,
            t!("ribbon3-more"),
            cx,
        )
        .tooltip(move |window, cx| tooltip::text(tip, window, cx));
        menu::dropdown_in_group(self, MenuId::RibbonMore, Trigger::new(trigger), rows, cx)
            .into_any_element()
    }

    /// Runs `f` with this editor's window, once the current update is done:
    /// for the commands a menu row or a menu-bar item starts that need the
    /// window (focus, a field to type in) but only get the `Shell`.
    pub(in crate::shell) fn with_window(
        &self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let handle = self.window_handle;
        let shell = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = shell.update(cx, |shell, cx| f(shell, window, cx));
            });
        });
    }
}
