//! The camera as the interface reads it (`opensh_hud::camera::CameraView`): the HUD model,
//! the gun page, the optics' notes and the text HUD take the view through it.

use opensh_hud::camera::CameraView;
use opensh_sim::Snapshot;

use super::*;

impl CameraView for View {
    fn mode(&self) -> ViewMode {
        self.mode
    }

    fn zoomed(&self) -> bool {
        self.zoomed
    }

    fn look(&self) -> f64 {
        self.look
    }

    fn look_up(&self) -> f64 {
        self.look_pitch
    }

    fn periscope_height(&self) -> f64 {
        self.periscope_height
    }

    fn optic(&self) -> Option<&Optic> {
        View::optic(self)
    }

    fn magnification(&self) -> f32 {
        View::magnification(self)
    }

    fn deck_sight(&self) -> bool {
        View::deck_sight(self)
    }

    fn flak(&self) -> Option<&station_eye::FlakEye> {
        View::flak(self)
    }

    fn title_string(&self) -> Option<u32> {
        View::title_string(self)
    }

    fn bearing(&self, snap: &Snapshot) -> f64 {
        crate::headless::view_bearing(self, snap)
    }
}
