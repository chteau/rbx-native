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
pub(crate) fn menus(templates: &[Template]) -> Vec<OwnedMenu> {
    menus_with(templates, Betas::current())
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

pub(super) fn menus_with(templates: &[Template], betas: Betas) -> Vec<OwnedMenu> {
    vec![
        Menu::new("File").items(file_menu(betas)).owned(),
        Menu::new("Edit").items(edit_menu(templates)).owned(),
        Menu::new("View").items(view_menu()).owned(),
        Menu::new("Plugins")
            .items(vec![
                MenuItem::action("Manage Plugins", MenuManagePlugins),
                MenuItem::action("Plugins Folder", MenuPluginsFolder),
                MenuItem::separator(),
                MenuItem::action("Popular Plugins\u{2026}", MenuPopularPlugins),
                MenuItem::action("Reload Plugins", MenuReloadPlugins),
            ])
            .owned(),
        Menu::new("Test").items(test_menu()).owned(),
        Menu::new("Window").items(window_menu()).owned(),
        help_menu(),
    ]
}

/// Help: also Home's only menu, since it works with no place open.
pub(super) fn help_menu() -> OwnedMenu {
    Menu::new("Help")
        .items(vec![
            MenuItem::action("Documentation", MenuDocumentation),
            MenuItem::action("Developer Forum", MenuDeveloperForum),
            MenuItem::separator(),
            // Where the session and crash logs are, for a bug report.
            MenuItem::action("Open Logs Folder", MenuOpenLogs),
            MenuItem::action("About RbxNative", MenuAbout),
        ])
        .owned()
}

/// `item` only when `on`, for a beta's entries.
fn gated(on: bool, item: MenuItem) -> Option<MenuItem> {
    on.then_some(item)
}

/// A nested dropdown, built from the items that survive their gates.
fn submenu(name: &str, items: Vec<Option<MenuItem>>) -> MenuItem {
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
        MenuItem::action("New", MenuNewPlace),
        MenuItem::action("Open from File\u{2026}", MenuOpenPlace),
        // Every place of a game in one window (`shell::game`).
        MenuItem::action("Open Game\u{2026}", MenuOpenGame),
        MenuItem::separator(),
        // Back to Home; asks first when there are unsaved changes
        // (`shell::close_place`).
        MenuItem::action("Close Place", MenuClosePlace),
        MenuItem::separator(),
        // Save to File writes back to the file being edited (Ctrl+S), Save
        // to File As… asks for a new one and switches to it (`shell::save`).
        MenuItem::action("Save to File", MenuSave),
        MenuItem::action("Save to File As\u{2026}", MenuSaveToFile),
        // Uploads, not local saves: see `shell::roblox_publish`. An
        // unlinked file asks for its place on first use.
        MenuItem::action("Save to Roblox", MenuSaveToRoblox),
        MenuItem::action("Publish", MenuPublishToRoblox),
        MenuItem::separator(),
        // Studio's Import is the 3D importer; the image and video uploads
        // and the local insert sit with it.
        submenu(
            "Import",
            vec![
                Some(MenuItem::action("Import 3D Model\u{2026}", MenuImportModel)),
                // A local .rbxm/.rbxmx, into the selection, nothing uploaded.
                Some(MenuItem::action(
                    "Insert from File\u{2026}",
                    MenuInsertFromFile,
                )),
                Some(MenuItem::action("Import Image\u{2026}", MenuImportImage)),
                crate::shell::video_upload_enabled()
                    .then(|| MenuItem::action("Import Video\u{2026}", MenuImportVideo)),
            ],
        ),
        submenu(
            "Export",
            vec![
                Some(MenuItem::action("Export as glTF\u{2026}", MenuExportGltf)),
                Some(MenuItem::action("Export as FBX\u{2026}", MenuExportFbx)),
                // A folder Argon or Rojo syncs from; Open from File reads one
                // back (a `*.project.json`).
                Some(MenuItem::action(
                    "Export as Project\u{2026}",
                    MenuExportProject,
                )),
                // A copy without layers and 3D notes (`crate::strip`).
                Some(MenuItem::action(
                    "Export Clean Copy\u{2026}",
                    MenuExportClean,
                )),
                Some(MenuItem::action(
                    "Save as Template\u{2026}",
                    MenuSaveAsTemplate,
                )),
            ],
        ),
        // The cloud place and whole-game commands: Studio keeps Version
        // History under Window, but it belongs with the uploads it browses.
        submenu(
            "Place",
            vec![
                Some(MenuItem::action(
                    "Link to Roblox Place\u{2026}",
                    MenuLinkRobloxPlace,
                )),
                Some(MenuItem::action("Join Team Create", MenuJoinTeamCreate)),
                Some(MenuItem::action("Leave Team Create", MenuLeaveTeamCreate)),
                Some(MenuItem::action(
                    "Version History\u{2026}",
                    MenuVersionHistory,
                )),
                Some(MenuItem::action("Merge Place\u{2026}", MenuMergePlace)),
                Some(MenuItem::separator()),
                // A game window's own: every place at once.
                Some(MenuItem::action("Find in Game\u{2026}", MenuFindInGame)),
                Some(MenuItem::action("Sync Shared\u{2026}", MenuSyncShared)),
                Some(MenuItem::action("Save All", MenuSaveAll)),
                Some(MenuItem::action("Publish All\u{2026}", MenuPublishAll)),
            ],
        ),
        submenu(
            "Experience",
            vec![
                Some(MenuItem::action(
                    "Experience Settings\u{2026}",
                    MenuGameSettings,
                )),
                Some(MenuItem::action(
                    "Avatar Settings",
                    MenuToggleAvatarSettings,
                )),
                // Experience-level, like Creator Hub keeps them.
                Some(MenuItem::action("Data Stores\u{2026}", MenuDataStores)),
                gated(
                    betas.update_planning,
                    MenuItem::action("Update Planning\u{2026}", MenuUpdatePlanning),
                ),
            ],
        ),
        MenuItem::separator(),
        MenuItem::action("Studio Settings\u{2026}", MenuStudioSettings),
        MenuItem::action("Beta Features\u{2026}", MenuBetaFeatures),
        MenuItem::action("Customize Shortcuts\u{2026}", MenuCustomizeShortcuts),
        MenuItem::action("Connect an AI Assistant\u{2026}", MenuConnectAi),
        MenuItem::action("Script Templates\u{2026}", MenuScriptTemplates),
        // Studio files this under File › Advanced.
        submenu(
            "Advanced",
            vec![Some(MenuItem::action("Open Auto Saves", MenuOpenAutoSaves))],
        ),
    ]
}

fn edit_menu(templates: &[Template]) -> Vec<MenuItem> {
    let mut edit = vec![
        MenuItem::action("Undo", MenuUndo),
        MenuItem::action("Redo", MenuRedo),
        MenuItem::separator(),
        MenuItem::action("Cut", MenuCutInstance),
        MenuItem::action("Copy", MenuCopyInstance),
        MenuItem::action("Paste", MenuPasteInstance),
        MenuItem::action("Paste Into", MenuPasteIntoInstance),
        // The same pastes without lifting the copy off whatever it lands
        // inside.
        MenuItem::action("Paste at Original Location", MenuPasteAtOriginal),
        MenuItem::action("Paste into at Original Location", MenuPasteIntoAtOriginal),
        MenuItem::action("Duplicate", MenuDuplicateInstance),
        MenuItem::action("Delete", MenuDeleteInstance),
        MenuItem::separator(),
        MenuItem::action("Group", MenuGroup),
        MenuItem::action("Ungroup", MenuUngroup),
        MenuItem::separator(),
        // The id Sync Shared matches across a game's places.
        MenuItem::action("Mark as Shared", MenuMarkShared),
        MenuItem::action("Unmark Shared", MenuUnmarkShared),
    ];
    // The inserts the old Model menu held, and the user's own script
    // templates, under one entry so Edit does not run long.
    let mut insert = vec![
        MenuItem::action("Insert Part", MenuInsertPart),
        MenuItem::action("Insert Folder", MenuInsertFolder),
        MenuItem::action("Insert Script", MenuInsertScript),
        MenuItem::action("Insert LocalScript", MenuInsertLocalScript),
        MenuItem::action("Insert ModuleScript", MenuInsertModuleScript),
        MenuItem::action("Insert ModuleScript (Class)", MenuInsertModuleScriptClass),
        MenuItem::action("Insert Mesh\u{2026}", MenuInsertMesh),
        MenuItem::action("Insert Rig\u{2026}", MenuInsertRig),
    ];
    if !templates.is_empty() {
        insert.push(MenuItem::separator());
    }
    insert.extend(templates.iter().enumerate().map(|(index, template)| {
        MenuItem::action(
            format!("Insert {} ({})", template.name, template.class),
            MenuInsertTemplate { index },
        )
    }));
    edit.push(MenuItem::separator());
    edit.push(MenuItem::submenu(Menu::new("Insert").items(insert)));
    edit
}

fn view_menu() -> Vec<MenuItem> {
    let mut view = vec![
        // The UI scale, Studio's Zoom In / Zoom Out.
        MenuItem::action("Zoom In", MenuZoomIn),
        MenuItem::action("Zoom Out", MenuZoomOut),
        MenuItem::separator(),
        MenuItem::action("Show UI", MenuShowUi),
        MenuItem::action("Fullbright", MenuFullbright),
        MenuItem::separator(),
        // Fixed camera views, the same snap a click on the orientation
        // indicator's cube does.
        MenuItem::action("Top View", MenuTopView),
        MenuItem::action("Front View", MenuFrontView),
        MenuItem::action("Right View", MenuRightView),
        MenuItem::separator(),
        // The accessibility settings the reference guidance calls for a
        // native app to expose itself rather than inherit silently.
        MenuItem::action("Reduce Motion", MenuReduceMotion),
        MenuItem::action("Large Click Targets", MenuLargeTargets),
        MenuItem::separator(),
        // Where the ribbon sits, and the user's own toolbars (`shell::bars`).
        submenu(
            "Ribbon",
            vec![
                Some(MenuItem::action("Dock at Top", MenuRibbonTop)),
                Some(MenuItem::action("Dock at Bottom", MenuRibbonBottom)),
                Some(MenuItem::action("Dock on Left", MenuRibbonLeft)),
                Some(MenuItem::action("Dock on Right", MenuRibbonRight)),
                Some(MenuItem::action("Float", MenuRibbonFloat)),
            ],
        ),
        submenu(
            "Toolbars",
            vec![
                Some(MenuItem::action("New Toolbar", MenuNewToolbar)),
                Some(MenuItem::action(
                    "Customize Toolbars\u{2026}",
                    MenuCustomizeToolbars,
                )),
            ],
        ),
        MenuItem::separator(),
        // The palette is a keyboard tool, but a shortcut nobody can find is
        // recall, not recognition: the menu is where its name and its keys
        // are on show.
        MenuItem::action("Quick Open\u{2026}", MenuQuickOpen),
        MenuItem::action("Command Palette\u{2026}", MenuCommandPalette),
    ];
    // Studio's View tab holds these debugging tools; they stay in Window
    // too, with every other dock. Local Run's, always on since it graduated.
    view.extend([
        MenuItem::separator(),
        MenuItem::action("Remote Inspector", MenuToggleRemoteInspector),
        MenuItem::action("Leak Finder", MenuToggleLeakFinder),
        MenuItem::action("MicroProfiler", MenuToggleMicroProfiler),
    ]);
    view
}

fn test_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::action("Play", MenuPlay),
        MenuItem::action("Run (local)", MenuRunLocal),
        MenuItem::action("Stop", MenuStop),
        MenuItem::separator(),
        MenuItem::action("Controller Emulator", MenuControllerEmulator),
    ]
}

/// Studio's Window menu: the everyday docks first, then one submenu per
/// Studio category (3D, Collaboration, Debug, Input, Localization,
/// Performance, Script) the way Studio 0.748 groups them, then this
/// editor's own docks, then Reset Layout. Flat it ran to thirty rows.
fn window_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::action("Toolbox", MenuToggleToolbox),
        MenuItem::action("Properties", MenuToggleProperties),
        MenuItem::action("Explorer", MenuToggleExplorer),
        MenuItem::action("Output", MenuToggleOutput),
        MenuItem::action("Insert Object\u{2026}", MenuInsertObject),
        MenuItem::separator(),
        submenu(
            "3D",
            vec![
                Some(MenuItem::action("Terrain Editor", MenuToggleTerrainEditor)),
                Some(MenuItem::action("Viewport", MenuToggleViewport)),
            ],
        ),
        submenu(
            "Collaboration",
            vec![
                Some(MenuItem::action("Collaborators", MenuToggleCollaborators)),
                Some(MenuItem::action("Playtests", MenuTogglePlaytests)),
            ],
        ),
        submenu(
            "Debug",
            vec![
                Some(MenuItem::action("Call Stack", MenuToggleCallStack)),
                Some(MenuItem::action("Watch", MenuToggleWatch)),
                Some(MenuItem::action(
                    "Remote Inspector",
                    MenuToggleRemoteInspector,
                )),
                Some(MenuItem::action("Leak Finder", MenuToggleLeakFinder)),
                Some(MenuItem::action("Load Test", MenuToggleLoadTest)),
                Some(MenuItem::action("Asset Manager", MenuToggleAssetManager)),
            ],
        ),
        submenu(
            "Input",
            vec![Some(MenuItem::action(
                "Input Actions",
                MenuToggleInputActions,
            ))],
        ),
        submenu(
            "Localization",
            vec![Some(MenuItem::action(
                "Localization",
                MenuToggleLocalization,
            ))],
        ),
        submenu(
            "Performance",
            vec![Some(MenuItem::action(
                "MicroProfiler",
                MenuToggleMicroProfiler,
            ))],
        ),
        submenu(
            "Script",
            vec![
                Some(MenuItem::action("Command Bar", MenuToggleCommandBar)),
                Some(MenuItem::action("Find in Place", MenuToggleFindInPlace)),
                Some(MenuItem::action(
                    "Script Analysis",
                    MenuToggleScriptAnalysis,
                )),
                // A window rather than a dock, listed with the docks that
                // read the place's scripts.
                Some(MenuItem::action("Require Graph", MenuRequireGraph)),
            ],
        ),
        MenuItem::separator(),
        // This editor's own docks, the ones Studio has no home for.
        // Roblox lists Style Editor under UI in its overview docs.
        MenuItem::action("Style Editor", MenuStyleEditor),
        MenuItem::action("Layers", MenuToggleLayers),
        MenuItem::action("Loren", MenuToggleLoren),
        MenuItem::action("Security Audit", MenuToggleSecurityAudit),
        MenuItem::action("Pre-publish Check", MenuTogglePrePublish),
        MenuItem::separator(),
        MenuItem::action("Reset Layout", MenuResetLayout),
    ]
}
