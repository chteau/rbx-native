//! Which view settings the Camera, Overlays and Dragging & snapping
//! sections list, in their order, each with the shell state it reads and
//! the setter its row calls.

use crate::settings::DraggerSettings;

use super::super::Shell;
use super::Toggle;

impl Shell {
    /// The Camera, Overlays and Dragging & snapping switches, in the
    /// order their sections list them. A new setting is one more entry
    /// here and nothing else.
    pub(super) fn viewport_toggles(&self) -> [Vec<Toggle>; 3] {
        let camera: Vec<Toggle> = vec![
            (
                key!("viewportdock-orthographic"),
                self.orthographic,
                Shell::set_orthographic,
            ),
            (
                key!("viewportdock-fullbright"),
                self.fullbright,
                Shell::set_fullbright,
            ),
            (
                key!("viewportdock-orientation-indicator"),
                self.axis_indicator,
                Shell::set_axis_indicator,
            ),
        ];
        // Studio's dragger settings, under Studio's own names (see
        // `settings::DraggerSettings`).
        let overlays: Vec<Toggle> = vec![
            (
                key!("viewportdock-light-guides"),
                self.light_guides_shown(),
                // A flip, and the row only ever asks for the opposite of
                // what it shows, so the value it passes is already implied.
                |shell, _, cx| shell.toggle_light_guides(cx),
            ),
            (
                key!("viewportdock-hover-ruler"),
                self.dragger().show_hover_ruler,
                |shell, show_hover_ruler, cx| {
                    let settings = DraggerSettings {
                        show_hover_ruler,
                        ..shell.dragger()
                    };
                    shell.set_dragger(settings, cx)
                },
            ),
            (
                key!("viewportdock-measurement"),
                self.dragger().show_measurement,
                |shell, show_measurement, cx| {
                    let settings = DraggerSettings {
                        show_measurement,
                        ..shell.dragger()
                    };
                    shell.set_dragger(settings, cx)
                },
            ),
            (
                key!("viewportdock-selection-occluded"),
                self.selection_occluded,
                Shell::set_selection_occluded,
            ),
        ];
        let dragging: Vec<Toggle> = vec![
            (
                key!("viewportdock-snap-to-parts"),
                self.dragger().snap_to_parts,
                |shell, snap_to_parts, cx| {
                    let settings = DraggerSettings {
                        snap_to_parts,
                        ..shell.dragger()
                    };
                    shell.set_dragger(settings, cx)
                },
            ),
            (
                key!("viewportdock-align-dragged"),
                self.dragger().align_dragged_objects,
                |shell, align_dragged_objects, cx| {
                    let settings = DraggerSettings {
                        align_dragged_objects,
                        ..shell.dragger()
                    };
                    shell.set_dragger(settings, cx)
                },
            ),
            (
                key!("viewportdock-target-snap"),
                self.dragger().show_target_snap,
                |shell, show_target_snap, cx| {
                    let settings = DraggerSettings {
                        show_target_snap,
                        ..shell.dragger()
                    };
                    shell.set_dragger(settings, cx)
                },
            ),
            (
                key!("viewportdock-dragged-point"),
                self.dragger().show_dragged_point,
                |shell, show_dragged_point, cx| {
                    let settings = DraggerSettings {
                        show_dragged_point,
                        ..shell.dragger()
                    };
                    shell.set_dragger(settings, cx)
                },
            ),
        ];
        [camera, overlays, dragging]
    }
}
