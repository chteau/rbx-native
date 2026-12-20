//! A new render thread for a viewport whose last one ended, so that
//! `screen_capture` can bring the view back instead of failing until the
//! editor restarts.

use rbx_dom::WeakDom;
use rbx_viewer::Headless;

use super::pump::Pump;
use super::WorkspaceView;

impl WorkspaceView {
    /// Whether the render thread is still there to draw.
    pub(crate) fn drawing(&self) -> bool {
        self.pump.alive()
    }

    /// Builds `dom` again on a new render thread, with the camera, selection
    /// and modes this view holds. What only the shell holds (calibration,
    /// camera feel) is its to send again.
    pub(crate) fn reopen(&mut self, dom: &WeakDom) -> Result<(), String> {
        let mut viewer = Headless::from_dom(dom, true)?;
        if let Some(pose) = self.view {
            let eye = pose.position.to_array();
            let look = crate::camera::free_flight_direction(pose.yaw, pose.pitch);
            let at = [eye[0] + look[0], eye[1] + look[1], eye[2] + look[2]];
            viewer.open_at(eye, at, pose.fov_degrees);
        }
        viewer.set_selection(&self.outlined);
        viewer.set_orthographic(self.orthographic);
        viewer.set_selection_occluded(self.selection_occluded);
        self.pump = Pump::spawn(viewer, dom.clone(), self.interval, self.quality);
        // Sent now rather than at the next `advance`, which only sends what
        // changed: the capture asked for next needs the size already.
        self.pump.resize(self.sized);
        self.pump.gui_scale(self.scale);
        self.pump.set_visible(self.visible);
        self.refresh_gizmo();
        self.send_lines();
        Ok(())
    }
}
