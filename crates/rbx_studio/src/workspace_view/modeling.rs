//! The view while the 3D Modeling tab has it: a press or a drag goes to
//! `Shell` as the cursor's ray instead of picking or moving a part, and
//! nothing of the selection's own (its box, the move arrows) is drawn over
//! the faces being worked on.

use gpui_kit::{Context, Modifiers};
use rbx_viewer::pick::Ray;
use rbx_viewer::{Fill, Segment};

use super::{ViewportAction, WorkspaceView};

/// The line layer of the model's edges and picked faces.
const MODELING: usize = 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModelPhase {
    Press,
    Drag,
    Release,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ModelInput {
    /// `None` on a release, which happens where the last step was.
    pub ray: Option<Ray>,
    pub phase: ModelPhase,
    pub shift: bool,
}

impl WorkspaceView {
    pub(super) fn model_input(
        &mut self,
        ray: Ray,
        phase: ModelPhase,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        cx.emit(ViewportAction::Model(ModelInput {
            ray: Some(ray),
            phase,
            shift: modifiers.shift,
        }));
    }

    pub(crate) fn set_modeling(&mut self, on: bool) {
        if self.modeling == on {
            return;
        }
        self.modeling = on;
        self.show_outline();
        self.refresh_gizmo();
        if !on {
            self.set_model_lines(Vec::new(), Vec::new());
        }
    }

    pub(super) fn show_outline(&self) {
        let outlined = match self.modeling {
            true => Vec::new(),
            false => self.outlined.clone(),
        };
        self.pump.select(outlined);
    }

    /// The model's edges, and the faces picked or under the cursor.
    pub(crate) fn set_model_lines(&mut self, edges: Vec<Segment>, faces: Vec<Fill>) {
        self.pump.lines(MODELING, edges);
        self.pump.fills(MODELING, faces);
    }
}
