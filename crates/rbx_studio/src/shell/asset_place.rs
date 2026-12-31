//! The published place this editor loads assets for: the one its file is
//! linked to, named on every signed asset download (see
//! `rbx_cloud::asset_place`) so a restricted asset the game may use loads
//! as it does in Studio. An unlinked file names none.

use super::Shell;

impl Shell {
    pub(super) fn linked_asset_place(&self) -> Option<u64> {
        crate::home::link_of(&self.path).map(|link| link.place_id)
    }

    /// Makes this editor's place the one downloads that follow the editor
    /// in front (the renderer, the command bar, plugins) name: on coming to
    /// the front and when the file is linked.
    pub(super) fn front_asset_place(&self) {
        rbx_cloud::asset_place::set_current(self.linked_asset_place());
        // And its local only assets, the ones kept beside its file.
        rbx_assets::beside::open(Some(&self.path));
    }
}
