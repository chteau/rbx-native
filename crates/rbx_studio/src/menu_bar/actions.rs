//! One `App::on_action` per wired menu command, registered once, by the
//! first `menu_bar::build`, against whichever editor [`retarget`] last
//! named: the newest editor window, or the place a game window shows.
//!
//! Global rather than an element-tree `on_action`, because
//! `Context::on_action` may only be registered during an entity's own paint
//! pass, `build` runs once, from `Shell::new`, well before `Shell` ever
//! renders.

use gpui_kit::{App, Context, Entity, Global, WeakEntity, Window};
use rbx_cloud::PublishMode;

use crate::shell::import3d::ImportKind;
use crate::shell::{BarPlace, Export, Panel, PresetView, Shell};
use crate::shortcuts::Command;

use super::*;

/// The editor the menu commands act on. Weak: the listeners are global and
/// outlive the window, and a strong handle would keep a closed place alive.
struct MenuTarget(WeakEntity<Shell>);

impl Global for MenuTarget {}

/// The handle every listener below holds: resolved on each command, so one
/// set of listeners serves every editor.
#[derive(Clone, Copy)]
struct Target;

impl Target {
    fn update<R>(
        self,
        cx: &mut App,
        f: impl FnOnce(&mut Shell, &mut Context<Shell>) -> R,
    ) -> anyhow::Result<R> {
        let shell = cx
            .try_global::<MenuTarget>()
            .map(|target| target.0.clone())
            .ok_or_else(|| anyhow::anyhow!("no editor"))?;
        shell.update(cx, f)
    }

    /// A game-wide command, on the game the targeted place belongs to.
    fn game(
        self,
        cx: &mut App,
        f: impl FnOnce(
                &mut crate::shell::game::GameWorkspace,
                &mut Window,
                &mut Context<crate::shell::game::GameWorkspace>,
            ) + 'static,
    ) {
        let Ok(found) = self.update(cx, |shell, cx| shell.game_of(cx)) else {
            return;
        };
        if let Some((game, handle)) = found {
            let _ = handle.update(cx, |_, window, cx| {
                game.update(cx, |game, cx| f(game, window, cx))
            });
        }
    }
}

/// A macOS menu item fired by its key equivalent: the editor's key handler
/// already ran (see `native::picked_by_key`). Never elsewhere.
fn by_key(command: Command) -> bool {
    #[cfg(target_os = "macos")]
    return super::native::picked_by_key(command);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = command;
        false
    }
}

/// `App::on_action`, with a session log line for each command run, from
/// its menu or its shortcut.
fn on<A: gpui_kit::Action>(cx: &mut App, listener: impl Fn(&A, &mut App) + 'static) {
    cx.on_action(move |action: &A, cx| {
        if crate::shortcuts::label_only(action).is_some_and(by_key) {
            return;
        }
        let name = action.name();
        let name = name.rsplit("::").next().unwrap_or(name);
        crate::activity::info(format_args!(
            "command: {}",
            name.strip_prefix("Menu").unwrap_or(name)
        ));
        listener(action, cx)
    });
}

/// Points the menu commands at `shell`.
pub(crate) fn retarget(shell: &Entity<Shell>, cx: &mut App) {
    cx.set_global(MenuTarget(shell.downgrade()));
}

/// Points them at no editor (Home's hidden Settings host).
pub(crate) fn untarget(cx: &mut App) {
    cx.set_global(MenuTarget(gpui_kit::WeakEntity::new_invalid()));
}

pub(super) fn install_app(cx: &mut App) {
    // From an editor, its Settings; from Home, a hidden one's.
    on(cx, |_: &MenuStudioSettings, cx| {
        if Target
            .update(cx, |shell, cx| shell.open_settings(cx))
            .is_err()
        {
            crate::open_settings_from_home(None, cx);
        }
    });
    // Help works with no place open, so About and the logs are reachable
    // from a fresh launch.
    on(cx, |_: &MenuAbout, cx| {
        if Target
            .update(cx, |shell, cx| shell.open_settings_on("about", cx))
            .is_err()
        {
            crate::open_settings_from_home(Some("about"), cx);
        }
    });
    on(cx, |_: &MenuOpenLogs, cx| crate::crash_log::open_folder(cx));
    on(cx, |_: &MenuDocumentation, cx| {
        cx.open_url(DOCUMENTATION_URL)
    });
    on(cx, |_: &MenuDeveloperForum, cx| {
        cx.open_url(DEVELOPER_FORUM_URL)
    });
    on(cx, |_: &MenuQuit, cx| {
        // No editor open (Home, the wizard) has nothing to ask.
        if Target
            .update(cx, |shell, cx| shell.request_exit(cx))
            .unwrap_or(true)
        {
            cx.quit();
        }
    });
}

pub(super) fn install(shell: &Entity<Shell>, cx: &mut App) {
    let first = !cx.has_global::<MenuTarget>();
    retarget(shell, cx);
    if !first {
        return;
    }
    let shell = Target;
    on(cx, |_: &MenuOpenAutoSaves, cx| {
        crate::recovery::open_folder(cx)
    });
    on(cx, move |action: &MenuPluginButton, cx| {
        let id = action.id;
        let _ = shell.update(cx, |shell, cx| shell.menu_plugin_button(id, cx));
    });
    on(cx, {
        move |action: &MenuInsertTemplate, cx| {
            let index = action.index;
            let _ = shell.update(cx, |shell, cx| shell.insert_user_template(index, cx));
        }
    });
    on(cx, {
        move |_: &MenuNewPlace, cx| {
            let _ = shell.update(cx, |shell, cx| shell.request_new(cx));
        }
    });
    on(cx, {
        move |_: &MenuOpenPlace, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_place_dialog(cx));
        }
    });
    on(cx, move |_: &MenuOpenGame, cx| {
        let _ = shell.update(cx, |shell, cx| shell.open_game_dialog(cx));
    });
    on(cx, move |_: &MenuMarkShared, cx| {
        let _ = shell.update(cx, |shell, cx| shell.mark_shared(cx));
    });
    on(cx, move |_: &MenuUnmarkShared, cx| {
        let _ = shell.update(cx, |shell, cx| shell.unmark_shared(cx));
    });
    on(cx, move |_: &MenuFindInGame, cx| {
        shell.game(cx, |game, window, cx| game.open_find(window, cx));
    });
    on(cx, move |_: &MenuSyncShared, cx| {
        shell.game(cx, |game, window, cx| game.open_sync(window, cx));
    });
    on(cx, move |_: &MenuSaveAll, cx| {
        shell.game(cx, |game, _, cx| game.save_all(cx));
    });
    on(cx, move |_: &MenuPublishAll, cx| {
        shell.game(cx, |game, _, cx| game.ask_publish_all(cx));
    });
    on(cx, {
        move |_: &MenuInsertObject, cx| {
            let _ = shell.update(cx, |shell, cx| shell.insert_object_from_menu(cx));
        }
    });
    on(cx, {
        move |_: &MenuToggleCommandBar, cx| {
            let _ = shell.update(cx, |shell, cx| shell.toggle_command_bar(cx));
        }
    });
    on(cx, {
        move |_: &MenuSave, cx| {
            let _ = shell.update(cx, |shell, cx| shell.save(cx));
        }
    });
    on(cx, {
        move |_: &MenuClosePlace, cx| {
            let _ = shell.update(cx, |shell, cx| shell.close_place(cx));
        }
    });
    on(cx, {
        move |_: &MenuSaveToFile, cx| {
            let _ = shell.update(cx, |shell, cx| shell.export_place(Export::Place, cx));
        }
    });
    on(cx, {
        move |_: &MenuExportApp, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_app_export(cx));
        }
    });
    on(cx, {
        move |_: &MenuExportGltf, cx| {
            let _ = shell.update(cx, |shell, cx| shell.export_place(Export::Gltf, cx));
        }
    });
    on(cx, {
        move |_: &MenuExportFbx, cx| {
            let _ = shell.update(cx, |shell, cx| shell.export_place(Export::Fbx, cx));
        }
    });
    on(cx, {
        move |_: &MenuExportProject, cx| {
            let _ = shell.update(cx, |shell, cx| shell.export_place(Export::Project, cx));
        }
    });
    on(cx, {
        move |_: &MenuExportClean, cx| {
            let _ = shell.update(cx, |shell, cx| shell.export_place(Export::CleanPlace, cx));
        }
    });
    on(cx, {
        move |_: &MenuSaveAsTemplate, cx| {
            let _ = shell.update(cx, |shell, cx| shell.request_save_template(cx));
        }
    });
    on(cx, {
        move |_: &MenuSaveToRoblox, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.upload_to_roblox(PublishMode::Saved, cx)
            });
        }
    });
    on(cx, {
        move |_: &MenuPublishToRoblox, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.upload_to_roblox(PublishMode::Published, cx)
            });
        }
    });
    on(cx, {
        move |_: &MenuPublishAsNew, cx| {
            let _ = shell.update(cx, |shell, cx| shell.publish_as_new_experience(cx));
        }
    });
    on(cx, {
        move |_: &MenuLinkRobloxPlace, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_roblox_link(None, cx));
        }
    });
    on(cx, {
        move |_: &MenuJoinTeamCreate, cx| {
            let _ = shell.update(cx, |shell, cx| shell.join_team_create(cx));
        }
    });
    on(cx, {
        move |_: &MenuLeaveTeamCreate, cx| {
            let _ = shell.update(cx, |shell, cx| shell.leave_team_create(cx));
        }
    });
    on(cx, {
        move |_: &MenuVersionHistory, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_version_history(cx));
        }
    });
    on(cx, {
        move |_: &MenuMergePlace, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_merge_place(cx));
        }
    });
    on(cx, {
        move |_: &MenuGameSettings, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_game_settings(cx));
        }
    });
    on(cx, {
        move |_: &MenuDataStores, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_data_stores(cx));
        }
    });
    on(cx, {
        move |_: &MenuUpdatePlanning, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_update_planning(cx));
        }
    });
    on(cx, {
        move |_: &MenuCustomizeShortcuts, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_shortcuts(cx));
        }
    });
    on(cx, {
        move |_: &MenuBetaFeatures, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_settings_on("beta", cx));
        }
    });
    on(cx, {
        move |_: &MenuConnectAi, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_settings_on("ai", cx));
        }
    });
    on(cx, {
        move |_: &MenuRequireGraph, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_require_graph(cx));
        }
    });
    on(cx, {
        move |_: &MenuRunLocal, cx| {
            let _ = shell.update(cx, |shell, cx| shell.run_local(cx));
        }
    });
    on(cx, {
        move |_: &MenuScriptTemplates, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_script_templates(cx));
        }
    });
    on(cx, {
        move |_: &MenuReduceMotion, cx| {
            let _ = shell.update(cx, |shell, cx| shell.toggle_reduce_motion(cx));
        }
    });
    on(cx, {
        move |_: &MenuLargeTargets, cx| {
            let _ = shell.update(cx, |shell, cx| shell.toggle_large_targets(cx));
        }
    });
    on(cx, {
        move |_: &MenuTopView, cx| {
            let _ = shell.update(cx, |shell, cx| shell.preset_view(PresetView::Top, cx));
        }
    });
    on(cx, {
        move |_: &MenuFrontView, cx| {
            let _ = shell.update(cx, |shell, cx| shell.preset_view(PresetView::Front, cx));
        }
    });
    on(cx, {
        move |_: &MenuRightView, cx| {
            let _ = shell.update(cx, |shell, cx| shell.preset_view(PresetView::Right, cx));
        }
    });
    on(cx, {
        move |_: &MenuResetLayout, cx| {
            let _ = shell.update(cx, |shell, cx| shell.reset_layout(cx));
        }
    });
    on(cx, {
        move |_: &MenuRibbonTop, cx| {
            let _ = shell.update(cx, |shell, cx| shell.place_ribbon(BarPlace::Top, cx));
        }
    });
    on(cx, {
        move |_: &MenuRibbonBottom, cx| {
            let _ = shell.update(cx, |shell, cx| shell.place_ribbon(BarPlace::Bottom, cx));
        }
    });
    on(cx, {
        move |_: &MenuRibbonLeft, cx| {
            let _ = shell.update(cx, |shell, cx| shell.place_ribbon(BarPlace::Left, cx));
        }
    });
    on(cx, {
        move |_: &MenuRibbonRight, cx| {
            let _ = shell.update(cx, |shell, cx| shell.place_ribbon(BarPlace::Right, cx));
        }
    });
    on(cx, {
        move |_: &MenuRibbonFloat, cx| {
            let _ = shell.update(cx, |shell, cx| shell.place_ribbon(BarPlace::Floating, cx));
        }
    });
    on(cx, {
        move |_: &MenuNewToolbar, cx| {
            let _ = shell.update(cx, |shell, cx| shell.new_toolbar(None, cx));
        }
    });
    on(cx, {
        move |_: &MenuCustomizeToolbars, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_toolbar_editor(None, cx));
        }
    });
    // A dock closed from its own tab has no tab left to reopen it with, so
    // these are the way back, the same toggles the ribbon's Home tab
    // carries, going through the same call.
    for (panel, toggle) in [
        (Panel::Explorer, &MenuToggleExplorer as &dyn PanelToggle),
        (Panel::Properties, &MenuToggleProperties),
        (Panel::Output, &MenuToggleOutput),
        (Panel::Viewport, &MenuToggleViewport),
        (Panel::Collaborators, &MenuToggleCollaborators),
        (Panel::Toolbox, &MenuToggleToolbox),
        (Panel::InputActions, &MenuToggleInputActions),
        (Panel::SecurityAudit, &MenuToggleSecurityAudit),
        (Panel::PrePublish, &MenuTogglePrePublish),
        (Panel::Playtests, &MenuTogglePlaytests),
        (Panel::Layers, &MenuToggleLayers),
        (Panel::Loren, &MenuToggleLoren),
        (Panel::AvatarSettings, &MenuToggleAvatarSettings),
        (Panel::CallStack, &MenuToggleCallStack),
        (Panel::Watch, &MenuToggleWatch),
        (Panel::Localization, &MenuToggleLocalization),
        (Panel::MicroProfiler, &MenuToggleMicroProfiler),
        (Panel::FindInPlace, &MenuToggleFindInPlace),
        (Panel::ScriptAnalysis, &MenuToggleScriptAnalysis),
        (Panel::RemoteInspector, &MenuToggleRemoteInspector),
        (Panel::LeakFinder, &MenuToggleLeakFinder),
        (Panel::LoadTest, &MenuToggleLoadTest),
        (Panel::AssetManager, &MenuToggleAssetManager),
    ] {
        toggle.install(panel, shell, cx);
    }
    on(cx, {
        move |_: &MenuUndo, cx| {
            if !by_key(Command::Undo) {
                let _ = shell.update(cx, |shell, cx| shell.undo(cx));
            }
        }
    });
    on(cx, {
        move |_: &MenuRedo, cx| {
            if !by_key(Command::Redo) {
                let _ = shell.update(cx, |shell, cx| shell.redo(cx));
            }
        }
    });
    on(cx, {
        move |_: &MenuInsertPart, cx| {
            let _ = shell.update(cx, |shell, cx| shell.insert_part_in_view("Part", None, cx));
        }
    });
    on(cx, {
        move |_: &MenuInsertFolder, cx| {
            let _ = shell.update(cx, |shell, cx| shell.insert_instance("Folder", cx));
        }
    });
    on(cx, {
        move |_: &MenuImportModel, cx| {
            let _ = shell.update(cx, |shell, cx| shell.choose_import(ImportKind::Model, cx));
        }
    });
    on(cx, {
        move |_: &MenuInsertMesh, cx| {
            let _ = shell.update(cx, |shell, cx| shell.choose_import(ImportKind::Mesh, cx));
        }
    });
    on(cx, {
        move |_: &MenuInsertRig, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_rig_dialog(cx));
        }
    });
    on(cx, {
        move |_: &MenuInsertFromFile, cx| {
            let _ = shell.update(cx, |shell, cx| {
                let parent = shell.selected();
                shell.insert_from_file(parent, cx)
            });
        }
    });
    on(cx, {
        move |_: &MenuImportImage, cx| {
            let _ = shell.update(cx, |shell, cx| shell.choose_import(ImportKind::Image, cx));
        }
    });
    on(cx, {
        move |_: &MenuImportVideo, cx| {
            let _ = shell.update(cx, |shell, cx| shell.choose_import(ImportKind::Video, cx));
        }
    });
    on(cx, {
        move |_: &MenuInsertScript, cx| {
            let _ = shell.update(cx, |shell, cx| shell.insert_instance("Script", cx));
        }
    });
    on(cx, {
        move |_: &MenuInsertLocalScript, cx| {
            let _ = shell.update(cx, |shell, cx| shell.insert_instance("LocalScript", cx));
        }
    });
    on(cx, {
        move |_: &MenuInsertModuleScript, cx| {
            let _ = shell.update(cx, |shell, cx| shell.insert_instance("ModuleScript", cx));
        }
    });
    on(cx, {
        move |_: &MenuInsertModuleScriptClass, cx| {
            let _ = shell.update(cx, |shell, cx| shell.insert_class_module(cx));
        }
    });
    on(cx, {
        move |_: &MenuDeleteInstance, cx| {
            if !by_key(Command::Delete) {
                let _ = shell.update(cx, |shell, cx| shell.delete_selected(cx));
            }
        }
    });
    on(cx, {
        move |_: &MenuPasteAtOriginal, cx| {
            let _ = shell.update(cx, |shell, cx| shell.paste_at_original(cx));
        }
    });
    on(cx, {
        move |_: &MenuPasteIntoAtOriginal, cx| {
            let _ = shell.update(cx, |shell, cx| shell.paste_into_at_original(cx));
        }
    });
    on(cx, {
        move |_: &MenuCutInstance, cx| {
            if !by_key(Command::Cut) {
                let _ = shell.update(cx, |shell, cx| shell.cut_selected(cx));
            }
        }
    });
    on(cx, {
        move |_: &MenuCopyInstance, cx| {
            if !by_key(Command::Copy) {
                let _ = shell.update(cx, |shell, cx| shell.copy_selected(cx));
            }
        }
    });
    on(cx, {
        move |_: &MenuPasteInstance, cx| {
            if !by_key(Command::Paste) {
                let _ = shell.update(cx, |shell, cx| shell.paste_clipboard(cx));
            }
        }
    });
    on(cx, {
        move |_: &MenuPasteIntoInstance, cx| {
            if !by_key(Command::PasteInto) {
                let _ = shell.update(cx, |shell, cx| shell.paste_into_selected(cx));
            }
        }
    });
    on(cx, {
        move |_: &MenuDuplicateInstance, cx| {
            if !by_key(Command::Duplicate) {
                let _ = shell.update(cx, |shell, cx| shell.duplicate_selected(cx));
            }
        }
    });
    on(cx, {
        move |_: &MenuGroup, cx| {
            let _ = shell.update(cx, |shell, cx| shell.group_selected(cx));
        }
    });
    on(cx, {
        move |_: &MenuUngroup, cx| {
            let _ = shell.update(cx, |shell, cx| shell.ungroup_selected(cx));
        }
    });
    // Straight to the shell like every other item: raising the document
    // needs no `Window`. Going through `App::active_window` instead did
    // nothing at all wherever no window manager marks the window active
    // (a bare X server), since that is `None` there.
    on(cx, {
        move |_: &MenuStyleEditor, cx| {
            let _ = shell.update(cx, |shell, cx| shell.reveal_style_editor(cx));
        }
    });
    on(cx, {
        move |_: &MenuCommandPalette, cx| {
            let _ = shell.update(cx, |shell, cx| shell.request_palette(true, cx));
        }
    });
    on(cx, {
        move |_: &MenuQuickOpen, cx| {
            let _ = shell.update(cx, |shell, cx| shell.request_palette(false, cx));
        }
    });
    install_studio_menus(shell, cx);
    on(cx, move |_: &MenuPlaceholder, _cx| {});
}

/// One View-menu entry per dock, registered the same way every other
/// action here is.
///
/// A trait only because `on_action` is generic over the action type and
/// three near-identical blocks read worse than one.
trait PanelToggle {
    fn install(&self, panel: Panel, shell: Target, cx: &mut App);
}

macro_rules! panel_toggle {
    ($action:ty) => {
        impl PanelToggle for $action {
            fn install(&self, panel: Panel, shell: Target, cx: &mut App) {
                on(cx, move |_: &$action, cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        let showing = shell.is_panel_showing(panel);
                        shell.set_panel_open(panel, !showing, cx);
                    });
                });
            }
        }
    };
}

panel_toggle!(MenuToggleExplorer);
panel_toggle!(MenuToggleProperties);
panel_toggle!(MenuToggleOutput);
panel_toggle!(MenuToggleViewport);
panel_toggle!(MenuToggleCollaborators);
panel_toggle!(MenuToggleToolbox);
panel_toggle!(MenuToggleInputActions);
panel_toggle!(MenuToggleSecurityAudit);
panel_toggle!(MenuTogglePrePublish);
panel_toggle!(MenuTogglePlaytests);
panel_toggle!(MenuToggleLayers);
panel_toggle!(MenuToggleLoren);
panel_toggle!(MenuToggleAvatarSettings);
panel_toggle!(MenuToggleCallStack);
panel_toggle!(MenuToggleWatch);
panel_toggle!(MenuToggleLocalization);
panel_toggle!(MenuToggleMicroProfiler);
panel_toggle!(MenuToggleFindInPlace);
panel_toggle!(MenuToggleScriptAnalysis);
panel_toggle!(MenuToggleRemoteInspector);
panel_toggle!(MenuToggleLeakFinder);
panel_toggle!(MenuToggleLoadTest);
panel_toggle!(MenuToggleAssetManager);

/// The View, Plugins, Test, Window and Help items Studio's bar has and the
/// old File/Edit/Model/View bar didn't.
fn install_studio_menus(shell: Target, cx: &mut App) {
    use crate::scale::Scale;
    on(cx, move |_: &MenuZoomIn, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_zoom(Scale::In, cx));
    });
    on(cx, move |_: &MenuZoomOut, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_zoom(Scale::Out, cx));
    });
    on(cx, move |_: &MenuShowUi, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_toggle_show_ui(cx));
    });
    on(cx, move |_: &MenuFullbright, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_toggle_fullbright(cx));
    });
    on(cx, move |_: &MenuManagePlugins, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_manage_plugins(cx));
    });
    on(cx, move |_: &MenuPluginsFolder, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_plugins_folder(cx));
    });
    on(cx, move |_: &MenuPopularPlugins, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_popular_plugins(cx));
    });
    on(cx, move |_: &MenuReloadPlugins, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_reload_plugins(cx));
    });
    on(cx, move |_: &MenuPlay, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_play(cx));
    });
    on(cx, move |_: &MenuPlayHere, cx| {
        let _ = shell.update(cx, |shell, cx| shell.play_here(cx));
    });
    on(cx, move |_: &MenuServerClients, cx| {
        let _ = shell.update(cx, |shell, cx| shell.server_and_clients(cx));
    });
    on(cx, move |_: &MenuStop, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_stop(cx));
    });
    on(cx, move |_: &MenuControllerEmulator, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_controller_emulator(cx));
    });
    on(cx, move |_: &MenuToggleTerrainEditor, cx| {
        let _ = shell.update(cx, |shell, cx| shell.menu_toggle_terrain_editor(cx));
    });
}

/// Where Studio's Help › Documentation and Developer Forum go.
pub(super) const DOCUMENTATION_URL: &str = "https://create.roblox.com/docs";
pub(super) const DEVELOPER_FORUM_URL: &str = "https://devforum.roblox.com";
