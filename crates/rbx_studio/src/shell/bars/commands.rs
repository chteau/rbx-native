//! What a toolbar button shows for a registry command: its icon, or none
//! (a text button), and which command a ribbon tile stands for, so a tile
//! can be added to a toolbar.

use gpui_kit::assets::IconName;
use gpui_kit::Action;

use crate::menu_bar::*;
use crate::shell::palette::{Command, Run};
use crate::shell::ribbon::{self, RibbonCommand};
use crate::sun::Mode;

/// The icon a toolbar draws for `run`, the same glyph its ribbon tile or
/// dock tile wears where it has one. `None` draws the command's name.
pub(super) fn icon(run: &Run) -> Option<IconName> {
    match run {
        Run::Action(action) => action_icon(action.as_ref()),
        Run::Tool(tool) => Some(ribbon::tool_icon(*tool)),
        Run::Ribbon(command) => Some(ribbon_icon(*command)),
        Run::Focus(panel) => Some(ribbon::dock_face(*panel).0),
        Run::Document(document) => Some(document.icon()),
        Run::Instance(_) => None,
    }
}

fn ribbon_icon(command: RibbonCommand) -> IconName {
    match command {
        RibbonCommand::Insert(item) => item.icon,
        RibbonCommand::Local => IconName::Compass,
        RibbonCommand::Align => IconName::AlignStartVertical,
        RibbonCommand::Snap(_) => IconName::Magnet,
        RibbonCommand::EditPivot | RibbonCommand::PivotSnap => IconName::LocateFixed,
        RibbonCommand::PivotReset => IconName::RotateCcw,
        RibbonCommand::SunBody(_) => IconName::Sun,
        RibbonCommand::SunMode(Mode::Sky) => IconName::Sunrise,
        RibbonCommand::SunMode(_) => IconName::SunMedium,
        RibbonCommand::TerrainEditor => IconName::Mountain,
        RibbonCommand::RigBuilder => IconName::PersonStanding,
        RibbonCommand::AnimationEditor => IconName::Film,
        RibbonCommand::DataStores => IconName::Database,
        RibbonCommand::UpdatePlanning => IconName::CalendarClock,
    }
}

/// The menu bar's commands that have an obvious glyph. The rest draw as a
/// text button: a made-up icon for "Merge Place" would only be a riddle.
fn action_icon(action: &dyn Action) -> Option<IconName> {
    let any = action.as_any();
    let table: &[(bool, IconName)] = &[
        (any.is::<MenuNewPlace>(), IconName::FilePlus),
        (any.is::<MenuOpenPlace>(), IconName::FolderOpen),
        (any.is::<MenuSave>(), IconName::Save),
        (any.is::<MenuSaveAll>(), IconName::SaveAll),
        (any.is::<MenuSaveToFile>(), IconName::Download),
        (any.is::<MenuSaveToRoblox>(), IconName::CloudUpload),
        (any.is::<MenuPublishToRoblox>(), IconName::CloudUpload),
        (any.is::<MenuPublishAsNew>(), IconName::CloudUpload),
        (any.is::<MenuUndo>(), IconName::Undo2),
        (any.is::<MenuRedo>(), IconName::Redo2),
        (any.is::<MenuCutInstance>(), IconName::Scissors),
        (any.is::<MenuCopyInstance>(), IconName::Copy),
        (any.is::<MenuPasteInstance>(), IconName::ClipboardPaste),
        (any.is::<MenuPasteIntoInstance>(), IconName::ClipboardPaste),
        (any.is::<MenuDuplicateInstance>(), IconName::CopyPlus),
        (any.is::<MenuDeleteInstance>(), IconName::Trash),
        (any.is::<MenuGroup>(), IconName::Group),
        (any.is::<MenuUngroup>(), IconName::Ungroup),
        (any.is::<MenuInsertPart>(), IconName::Box),
        (any.is::<MenuInsertFolder>(), IconName::Folder),
        (any.is::<MenuInsertScript>(), IconName::FileCode),
        (any.is::<MenuInsertLocalScript>(), IconName::FileCode),
        (any.is::<MenuInsertModuleScript>(), IconName::FileCode),
        (any.is::<MenuInsertObject>(), IconName::SquarePlus),
        (any.is::<MenuImportModel>(), IconName::Import),
        (any.is::<MenuImportImage>(), IconName::ImagePlus),
        (any.is::<MenuZoomIn>(), IconName::ZoomIn),
        (any.is::<MenuZoomOut>(), IconName::ZoomOut),
        (any.is::<MenuShowUi>(), IconName::Eye),
        (any.is::<MenuFullbright>(), IconName::Lightbulb),
        (any.is::<MenuTopView>(), IconName::PanelTop),
        (any.is::<MenuFrontView>(), IconName::Square),
        (any.is::<MenuRightView>(), IconName::PanelRight),
        (any.is::<MenuPlay>(), IconName::Play),
        (any.is::<MenuPlayHere>(), IconName::PersonStanding),
        (any.is::<MenuRunLocal>(), IconName::SquarePlay),
        (any.is::<MenuServerClients>(), IconName::Users),
        (any.is::<MenuStop>(), IconName::Square),
        (any.is::<MenuGameSettings>(), IconName::Settings2),
        (any.is::<MenuStudioSettings>(), IconName::Settings),
        (any.is::<MenuCustomizeShortcuts>(), IconName::Keyboard),
        (any.is::<MenuManagePlugins>(), IconName::Puzzle),
        (any.is::<MenuReloadPlugins>(), IconName::RefreshCw),
        (any.is::<MenuToggleExplorer>(), IconName::ListTree),
        (
            any.is::<MenuToggleProperties>(),
            IconName::SlidersHorizontal,
        ),
        (any.is::<MenuToggleToolbox>(), IconName::Package),
        (any.is::<MenuToggleOutput>(), IconName::Terminal),
        (any.is::<MenuToggleCommandBar>(), IconName::SquareTerminal),
        (any.is::<MenuToggleTerrainEditor>(), IconName::Mountain),
        (any.is::<MenuToggleFindInPlace>(), IconName::Search),
        (any.is::<MenuDataStores>(), IconName::Database),
        (any.is::<MenuVersionHistory>(), IconName::Clock),
        (any.is::<MenuDocumentation>(), IconName::BookOpen),
        (any.is::<MenuOpenLogs>(), IconName::FolderSearch),
        (any.is::<MenuControllerEmulator>(), IconName::Gamepad2),
    ];
    table.iter().find(|(hit, _)| *hit).map(|(_, icon)| *icon)
}

/// The registry command `label` names, if this place has it right now.
pub(super) fn find<'a>(commands: &'a [Command], label: &str) -> Option<&'a Command> {
    commands.iter().find(|command| command.label == label)
}

/// The command a ribbon tile labelled `tile` runs: the registry row with
/// that name (case aside), a menu command before a ribbon one, as the
/// palette orders them. `None` for a tile that is a menu or a readout
/// rather than one command.
pub(super) fn for_tile<'a>(commands: &'a [Command], tile: &str) -> Option<&'a Command> {
    let tile = tile.trim();
    commands.iter().find(|command| {
        !matches!(command.run, Run::Instance(_)) && command.name.eq_ignore_ascii_case(tile)
    })
}
