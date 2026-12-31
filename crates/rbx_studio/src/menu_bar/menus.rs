//! What each menu holds, in Studio 0.748's order (measured in Studio, menu
//! by menu).

use gpui_kit::{Menu, MenuItem, OwnedMenu};

use super::*;
use crate::script_templates::Template;

/// The menu structure itself: Studio 0.748's bar, File / Edit / View /
/// Plugins / Test / Window / Help, each item where Studio files it and under
/// Studio's name, this editor's own commands beside their nearest Studio
/// neighbour. Long dropdowns fold into nested submenus the way Studio 0.748
/// does (File's Import / Export / Advanced, Window's category submenus),
/// so the File menu fits on a 1080p screen (`popup` draws them).
///
/// Studio has no Model menu; the inserts it held (Part, Folder, the three
/// script classes and the OOP `ModuleScript`, Mesh, Rig) close Edit, beside
/// Group/Ungroup, then the user's own script templates, named the way the
/// ribbon's Script menu names them; last because that list is the user's
/// and can run long. Imports are File's, as Studio's Import is, and Insert
/// Object is Window's. About stays in Help: on macOS the app menu already
/// carries it, and Studio's File copy would show it twice there.
///
/// Also the command palette's source (`shell::palette`): every enabled item
/// here is a palette row, so the two cannot list different commands.
pub(crate) fn menus(templates: &[Template], plugins: &[PluginMenu]) -> Vec<OwnedMenu> {
    menus_with(templates, plugins, Betas::current())
}

/// The beta switches that add menu items. Local Run, Pseudo-localization
/// and the Require Graph graduated out of Beta Features and are always on;
/// Update planning is still a beta.
#[derive(Clone, Copy, Default)]
pub(super) struct Betas {
    pub(super) update_planning: bool,
}

impl Betas {
    fn current() -> Self {
        Betas {
            update_planning: crate::beta::enabled(crate::update_planning::BETA_ID),
        }
    }
}

pub(super) fn menus_with(
    templates: &[Template],
    plugins: &[PluginMenu],
    betas: Betas,
) -> Vec<OwnedMenu> {
    vec![
        Menu::new(t!("menubar-file"))
            .items(file_menu(betas))
            .owned(),
        Menu::new(t!("menubar-edit"))
            .items(edit_menu(templates))
            .owned(),
        Menu::new(t!("menubar-view")).items(view_menu()).owned(),
        Menu::new(t!("menubar-plugins"))
            .items(plugins_menu(plugins))
            .owned(),
        Menu::new(t!("menubar-test")).items(test_menu()).owned(),
        Menu::new(t!("menubar-window")).items(window_menu()).owned(),
        help_menu(),
    ]
}

/// Help: also Home's only menu, since it works with no place open.
pub(super) fn help_menu() -> OwnedMenu {
    Menu::new(t!("menubar-help"))
        .items(vec![
            MenuItem::action(t!("menubar-documentation"), MenuDocumentation),
            MenuItem::action(t!("menubar-developer-forum"), MenuDeveloperForum),
            MenuItem::separator(),
            // Where the session and crash logs are, for a bug report.
            MenuItem::action(t!("menubar-open-logs"), MenuOpenLogs),
            MenuItem::action(t!("menubar-about"), MenuAbout),
        ])
        .owned()
}

/// `item` only when `on`, for a beta's entries.
fn gated(on: bool, item: MenuItem) -> Option<MenuItem> {
    on.then_some(item)
}

/// A nested dropdown, built from the items that survive their gates.
fn submenu(name: &'static str, items: Vec<Option<MenuItem>>) -> MenuItem {
    MenuItem::submenu(Menu::new(name).items(items.into_iter().flatten()))
}

/// File grew past a 1080p screen as a flat list, so its groups fold into
/// submenus the way Studio 0.748 does: the open/save commands stay at the
/// top, the import and export commands each gather under one entry, the
/// whole-game and cloud-place commands under Place, the experience-level
/// settings under Experience, and the auto-saves under Advanced, as Studio
/// files them.
fn file_menu(betas: Betas) -> Vec<MenuItem> {
    vec![
        MenuItem::action(t!("menubar-new"), MenuNewPlace),
        MenuItem::action(t!("menubar-open-file"), MenuOpenPlace),
        // Every place of a game in one window (`shell::game`).
        MenuItem::action(t!("menubar-open-game"), MenuOpenGame),
        MenuItem::separator(),
        // Back to Home; asks first when there are unsaved changes
        // (`shell::close_place`).
        MenuItem::action(t!("menubar-close-place"), MenuClosePlace),
        MenuItem::separator(),
        // Save to File writes back to the file being edited (Ctrl+S), Save
        // to File As… asks for a new one and switches to it (`shell::save`).
        MenuItem::action(t!("menubar-save-file"), MenuSave),
        MenuItem::action(t!("menubar-save-file-as"), MenuSaveToFile),
        // Uploads, not local saves: see `shell::roblox_publish`. An
        // unlinked file asks for its place on first use.
        MenuItem::action(t!("menubar-save-roblox"), MenuSaveToRoblox),
        MenuItem::action(t!("menubar-publish"), MenuPublishToRoblox),
        MenuItem::action(t!("menubar-publish-new"), MenuPublishAsNew),
        MenuItem::separator(),
        // Studio's Import is the 3D importer; the image and video uploads
        // and the local insert sit with it.
        submenu(
            t!("menubar-import"),
            vec![
                Some(MenuItem::action(
                    t!("menubar-import-model"),
                    MenuImportModel,
                )),
                // A local .rbxm/.rbxmx, into the selection, nothing uploaded.
                Some(MenuItem::action(
                    t!("menubar-insert-from-file"),
                    MenuInsertFromFile,
                )),
                Some(MenuItem::action(
                    t!("menubar-import-image"),
                    MenuImportImage,
                )),
                crate::shell::video_upload_enabled()
                    .then(|| MenuItem::action(t!("menubar-import-video"), MenuImportVideo)),
            ],
        ),
        submenu(
            t!("menubar-export"),
            vec![
                // A program of its own, without Roblox (`shell::app_window`).
                Some(MenuItem::action(t!("menubar-export-app"), MenuExportApp)),
                Some(MenuItem::action(t!("menubar-export-gltf"), MenuExportGltf)),
                Some(MenuItem::action(t!("menubar-export-fbx"), MenuExportFbx)),
                // A folder Argon or Rojo syncs from; Open from File reads one
                // back (a `*.project.json`).
                Some(MenuItem::action(
                    t!("menubar-export-project"),
                    MenuExportProject,
                )),
                // A copy without layers and 3D notes (`crate::strip`).
                Some(MenuItem::action(
                    t!("menubar-export-clean"),
                    MenuExportClean,
                )),
                Some(MenuItem::action(
                    t!("menubar-save-template"),
                    MenuSaveAsTemplate,
                )),
            ],
        ),
        // The cloud place and whole-game commands: Studio keeps Version
        // History under Window, but it belongs with the uploads it browses.
        submenu(
            t!("menubar-place"),
            vec![
                Some(MenuItem::action(
                    t!("menubar-link-place"),
                    MenuLinkRobloxPlace,
                )),
                Some(MenuItem::action(
                    t!("menubar-join-team-create"),
                    MenuJoinTeamCreate,
                )),
                Some(MenuItem::action(
                    t!("menubar-leave-team-create"),
                    MenuLeaveTeamCreate,
                )),
                Some(MenuItem::action(
                    t!("menubar-version-history"),
                    MenuVersionHistory,
                )),
                Some(MenuItem::action(t!("menubar-merge-place"), MenuMergePlace)),
                Some(MenuItem::separator()),
                // A game window's own: every place at once.
                Some(MenuItem::action(t!("menubar-find-in-game"), MenuFindInGame)),
                Some(MenuItem::action(t!("menubar-sync-shared"), MenuSyncShared)),
                Some(MenuItem::action(t!("menubar-save-all"), MenuSaveAll)),
                Some(MenuItem::action(t!("menubar-publish-all"), MenuPublishAll)),
            ],
        ),
        submenu(
            t!("menubar-experience"),
            vec![
                Some(MenuItem::action(
                    t!("menubar-experience-settings"),
                    MenuGameSettings,
                )),
                Some(MenuItem::action(
                    t!("menubar-avatar-settings"),
                    MenuToggleAvatarSettings,
                )),
                // Experience-level, like Creator Hub keeps them.
                Some(MenuItem::action(t!("menubar-data-stores"), MenuDataStores)),
                gated(
                    betas.update_planning,
                    MenuItem::action(t!("menubar-update-planning"), MenuUpdatePlanning),
                ),
            ],
        ),
        MenuItem::separator(),
        MenuItem::action(t!("menubar-studio-settings"), MenuStudioSettings),
        MenuItem::action(t!("menubar-beta-features"), MenuBetaFeatures),
        MenuItem::action(t!("menubar-customize-shortcuts"), MenuCustomizeShortcuts),
        MenuItem::action(t!("menubar-connect-ai"), MenuConnectAi),
        MenuItem::action(t!("menubar-script-templates"), MenuScriptTemplates),
        // Studio files this under File › Advanced.
        submenu(
            t!("menubar-advanced"),
            vec![Some(MenuItem::action(
                t!("menubar-open-auto-saves"),
                MenuOpenAutoSaves,
            ))],
        ),
    ]
}

fn edit_menu(templates: &[Template]) -> Vec<MenuItem> {
    let mut edit = vec![
        MenuItem::action(t!("menubar-undo"), MenuUndo),
        MenuItem::action(t!("menubar-redo"), MenuRedo),
        MenuItem::separator(),
        MenuItem::action(t!("menubar-cut"), MenuCutInstance),
        MenuItem::action(t!("menubar-copy"), MenuCopyInstance),
        MenuItem::action(t!("menubar-paste"), MenuPasteInstance),
        MenuItem::action(t!("menubar-paste-into"), MenuPasteIntoInstance),
        // The same pastes without lifting the copy off whatever it lands
        // inside.
        MenuItem::action(t!("menubar-paste-original"), MenuPasteAtOriginal),
        MenuItem::action(t!("menubar-paste-into-original"), MenuPasteIntoAtOriginal),
        MenuItem::action(t!("menubar-duplicate"), MenuDuplicateInstance),
        MenuItem::action(t!("menubar-delete"), MenuDeleteInstance),
        MenuItem::separator(),
        MenuItem::action(t!("menubar-group"), MenuGroup),
        MenuItem::action(t!("menubar-ungroup"), MenuUngroup),
        MenuItem::separator(),
        // The id Sync Shared matches across a game's places.
        MenuItem::action(t!("menubar-mark-shared"), MenuMarkShared),
        MenuItem::action(t!("menubar-unmark-shared"), MenuUnmarkShared),
    ];
    // The inserts the old Model menu held, and the user's own script
    // templates, under one entry so Edit does not run long.
    let mut insert = vec![
        MenuItem::action(t!("menubar-insert-part"), MenuInsertPart),
        MenuItem::action(t!("menubar-insert-folder"), MenuInsertFolder),
        MenuItem::action(t!("menubar-insert-script"), MenuInsertScript),
        MenuItem::action(t!("menubar-insert-local-script"), MenuInsertLocalScript),
        MenuItem::action(t!("menubar-insert-module-script"), MenuInsertModuleScript),
        MenuItem::action(
            t!("menubar-insert-module-class"),
            MenuInsertModuleScriptClass,
        ),
        MenuItem::action(t!("menubar-insert-mesh"), MenuInsertMesh),
        MenuItem::action(t!("menubar-insert-rig"), MenuInsertRig),
    ];
    if !templates.is_empty() {
        insert.push(MenuItem::separator());
    }
    insert.extend(templates.iter().enumerate().map(|(index, template)| {
        MenuItem::action(
            t!(
                "menubar-insert-template",
                name = template.name,
                class = template.class
            ),
            MenuInsertTemplate { index },
        )
    }));
    edit.push(MenuItem::separator());
    edit.push(MenuItem::submenu(
        Menu::new(t!("menubar-insert")).items(insert),
    ));
    edit
}

fn view_menu() -> Vec<MenuItem> {
    let mut view = vec![
        // The UI scale, Studio's Zoom In / Zoom Out.
        MenuItem::action(t!("menubar-zoom-in"), MenuZoomIn),
        MenuItem::action(t!("menubar-zoom-out"), MenuZoomOut),
        MenuItem::separator(),
        MenuItem::action(t!("menubar-show-ui"), MenuShowUi),
        MenuItem::action(t!("menubar-fullbright"), MenuFullbright),
        MenuItem::separator(),
        // Fixed camera views, the same snap a click on the orientation
        // indicator's cube does.
        MenuItem::action(t!("menubar-top-view"), MenuTopView),
        MenuItem::action(t!("menubar-front-view"), MenuFrontView),
        MenuItem::action(t!("menubar-right-view"), MenuRightView),
        MenuItem::separator(),
        // The accessibility settings the reference guidance calls for a
        // native app to expose itself rather than inherit silently.
        MenuItem::action(t!("menubar-reduce-motion"), MenuReduceMotion),
        MenuItem::action(t!("menubar-large-targets"), MenuLargeTargets),
        MenuItem::separator(),
        // Where the ribbon sits, and the user's own toolbars (`shell::bars`).
        submenu(
            t!("menubar-ribbon"),
            vec![
                Some(MenuItem::action(t!("menubar-ribbon-top"), MenuRibbonTop)),
                Some(MenuItem::action(
                    t!("menubar-ribbon-bottom"),
                    MenuRibbonBottom,
                )),
                Some(MenuItem::action(t!("menubar-ribbon-left"), MenuRibbonLeft)),
                Some(MenuItem::action(
                    t!("menubar-ribbon-right"),
                    MenuRibbonRight,
                )),
                Some(MenuItem::action(
                    t!("menubar-ribbon-float"),
                    MenuRibbonFloat,
                )),
            ],
        ),
        submenu(
            t!("menubar-toolbars"),
            vec![
                Some(MenuItem::action(t!("menubar-new-toolbar"), MenuNewToolbar)),
                Some(MenuItem::action(
                    t!("menubar-customize-toolbars"),
                    MenuCustomizeToolbars,
                )),
            ],
        ),
        MenuItem::separator(),
        // The palette is a keyboard tool, but a shortcut nobody can find is
        // recall, not recognition: the menu is where its name and its keys
        // are on show.
        MenuItem::action(t!("menubar-quick-open"), MenuQuickOpen),
        MenuItem::action(t!("menubar-command-palette"), MenuCommandPalette),
    ];
    // Studio's View tab holds these debugging tools; they stay in Window
    // too, with every other dock. Local Run's, always on since it graduated.
    view.extend([
        MenuItem::separator(),
        MenuItem::action(t!("menubar-remote-inspector"), MenuToggleRemoteInspector),
        MenuItem::action(t!("menubar-leak-finder"), MenuToggleLeakFinder),
        MenuItem::action("MicroProfiler", MenuToggleMicroProfiler),
    ]);
    view
}

/// Studio 0.750's Plugins menu: its own commands, then one submenu per
/// plugin toolbar, in the order the toolbars were made, holding the
/// toolbar's buttons by their text. A button runs as its ribbon tile does,
/// greyed while the plugin has it disabled, and with no check mark, since
/// Studio shows none for an active button either.
fn plugins_menu(plugins: &[PluginMenu]) -> Vec<MenuItem> {
    let mut items = vec![
        MenuItem::action(t!("menubar-manage-plugins"), MenuManagePlugins),
        MenuItem::action(t!("menubar-plugins-folder"), MenuPluginsFolder),
        MenuItem::separator(),
        MenuItem::action(t!("menubar-popular-plugins"), MenuPopularPlugins),
        MenuItem::action(t!("menubar-reload-plugins"), MenuReloadPlugins),
    ];
    let toolbars = plugins.iter().filter(|toolbar| !toolbar.buttons.is_empty());
    for (index, toolbar) in toolbars.enumerate() {
        if index == 0 {
            items.push(MenuItem::separator());
        }
        let buttons = toolbar.buttons.iter().map(|(id, text, enabled)| {
            MenuItem::action(text.clone(), MenuPluginButton { id: *id }).disabled(!enabled)
        });
        items.push(MenuItem::submenu(
            Menu::new(toolbar.toolbar.clone()).items(buttons),
        ));
    }
    items
}

fn test_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::action(t!("menubar-play"), MenuPlay),
        MenuItem::action(t!("menubar-play-here"), MenuPlayHere),
        MenuItem::action(t!("menubar-run-local"), MenuRunLocal),
        MenuItem::action(t!("menubar-server-clients"), MenuServerClients),
        MenuItem::action(t!("menubar-stop"), MenuStop),
        MenuItem::separator(),
        MenuItem::action(t!("menubar-controller-emulator"), MenuControllerEmulator),
    ]
}

/// Studio's Window menu: the everyday docks first, then one submenu per
/// Studio category (3D, Collaboration, Debug, Input, Localization,
/// Performance, Script) the way Studio 0.748 groups them, then this
/// editor's own docks, then Reset Layout. Flat it ran to thirty rows.
fn window_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::action(t!("menubar-toolbox"), MenuToggleToolbox),
        MenuItem::action(t!("menubar-properties"), MenuToggleProperties),
        MenuItem::action(t!("menubar-explorer"), MenuToggleExplorer),
        MenuItem::action(t!("menubar-output"), MenuToggleOutput),
        MenuItem::action(t!("menubar-insert-object"), MenuInsertObject),
        MenuItem::separator(),
        submenu(
            "3D",
            vec![
                Some(MenuItem::action(
                    t!("menubar-terrain-editor"),
                    MenuToggleTerrainEditor,
                )),
                Some(MenuItem::action(t!("menubar-viewport"), MenuToggleViewport)),
            ],
        ),
        submenu(
            t!("menubar-collaboration"),
            vec![
                Some(MenuItem::action(
                    t!("menubar-collaborators"),
                    MenuToggleCollaborators,
                )),
                Some(MenuItem::action(
                    t!("menubar-playtests"),
                    MenuTogglePlaytests,
                )),
            ],
        ),
        submenu(
            t!("menubar-debug"),
            vec![
                Some(MenuItem::action(
                    t!("menubar-call-stack"),
                    MenuToggleCallStack,
                )),
                Some(MenuItem::action(t!("menubar-watch"), MenuToggleWatch)),
                Some(MenuItem::action(
                    t!("menubar-remote-inspector"),
                    MenuToggleRemoteInspector,
                )),
                Some(MenuItem::action(
                    t!("menubar-leak-finder"),
                    MenuToggleLeakFinder,
                )),
                Some(MenuItem::action(
                    t!("menubar-load-test"),
                    MenuToggleLoadTest,
                )),
                Some(MenuItem::action(
                    t!("menubar-asset-manager"),
                    MenuToggleAssetManager,
                )),
            ],
        ),
        submenu(
            t!("menubar-input"),
            vec![Some(MenuItem::action(
                t!("menubar-input-actions"),
                MenuToggleInputActions,
            ))],
        ),
        submenu(
            t!("menubar-localization"),
            vec![Some(MenuItem::action(
                t!("menubar-localization"),
                MenuToggleLocalization,
            ))],
        ),
        submenu(
            t!("menubar-performance"),
            vec![Some(MenuItem::action(
                "MicroProfiler",
                MenuToggleMicroProfiler,
            ))],
        ),
        submenu(
            t!("menubar-script"),
            vec![
                Some(MenuItem::action(
                    t!("menubar-command-bar"),
                    MenuToggleCommandBar,
                )),
                Some(MenuItem::action(
                    t!("menubar-find-in-place"),
                    MenuToggleFindInPlace,
                )),
                Some(MenuItem::action(
                    t!("menubar-script-analysis"),
                    MenuToggleScriptAnalysis,
                )),
                // A window rather than a dock, listed with the docks that
                // read the place's scripts.
                Some(MenuItem::action(
                    t!("menubar-require-graph"),
                    MenuRequireGraph,
                )),
            ],
        ),
        MenuItem::separator(),
        // This editor's own docks, the ones Studio has no home for.
        // Roblox lists Style Editor under UI in its overview docs.
        MenuItem::action(t!("menubar-style-editor"), MenuStyleEditor),
        MenuItem::action(t!("menubar-layers"), MenuToggleLayers),
        MenuItem::action("Loren", MenuToggleLoren),
        MenuItem::action(t!("menubar-security-audit"), MenuToggleSecurityAudit),
        MenuItem::action(t!("menubar-pre-publish"), MenuTogglePrePublish),
        MenuItem::separator(),
        MenuItem::action(t!("menubar-reset-layout"), MenuResetLayout),
    ]
}
