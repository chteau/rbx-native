//! Viewport › Performance on the view: the frame-rate cap and the render
//! scale, stepped down further while the device is hot.

use std::time::Duration;

use crate::settings::{Effective, Performance};

use super::WorkspaceView;

/// What the view was last paced and sized to.
#[derive(Debug, Default)]
pub(super) struct Paced {
    performance: Performance,
    thermal: crate::settings::Thermal,
    effective: Option<Effective>,
}

impl Paced {
    pub(super) fn cap(&self) -> Option<Duration> {
        self.effective.and_then(Effective::interval)
    }
}

impl WorkspaceView {
    pub(crate) fn set_performance(&mut self, performance: Performance) {
        self.performance.performance = performance;
        self.apply_performance();
    }

    /// Android's thermal status arrives on the Java side; this picks it up
    /// on the next tick.
    pub(super) fn follow_thermal(&mut self) {
        let thermal = crate::mobile::thermal_status();
        if thermal != self.performance.thermal {
            self.performance.thermal = thermal;
            self.apply_performance();
        }
    }

    fn apply_performance(&mut self) {
        let paced = &mut self.performance;
        let effective = paced.performance.effective(paced.thermal);
        if paced.effective == Some(effective) {
            return;
        }
        let rescaled = paced
            .effective
            .is_none_or(|before| before.render_scale != effective.render_scale);
        paced.effective = Some(effective);
        if rescaled {
            self.pump.render_scale(effective.render_scale);
        }
        self.retarget_pacing();
    }
}

/// What the frame-time overlay shows about the 3D view.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ViewNumbers {
    pub(crate) fps: f32,
    pub(crate) resting: bool,
    /// Render, readback and upload, the last second's averages.
    pub(crate) costs: [Duration; 3],
    pub(crate) effective: Option<Effective>,
    pub(crate) level: u8,
    pub(crate) thermal: crate::settings::Thermal,
}

impl WorkspaceView {
    pub(crate) fn overlay_numbers(&self) -> ViewNumbers {
        let stats = self.pump.stats();
        ViewNumbers {
            fps: stats.latest_fps(),
            resting: self.pump.resting(),
            costs: stats.latest_costs(),
            effective: self.performance.effective,
            level: self.level,
            thermal: self.performance.thermal,
        }
    }
}
