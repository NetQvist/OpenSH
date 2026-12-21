//! What the interface reads of the game's camera: the camera mode, the optic looked
//! through and its zoom, the gun seat, the view's bearing. The game's camera state
//! (`opensh::view::View`) implements [`CameraView`]; the HUD model, the gun page, the
//! optics' notes and the text HUD take it as `&dyn CameraView`.

use opensh_present::station_eye::FlakEye;
use opensh_sim::Snapshot;

pub use opensh_player::view::ViewMode;

use crate::periscope::Optic;

/// The camera as the interface sees it (implemented by the game's view).
pub trait CameraView: std::fmt::Debug {
    /// Active camera.
    fn mode(&self) -> ViewMode;
    /// High magnification on.
    fn zoomed(&self) -> bool;
    /// First-person view direction relative to the bow (compass sense, radians).
    fn look(&self) -> f64;
    /// First-person view elevation (radians, positive = up).
    fn look_up(&self) -> f64;
    /// Periscope head height above the boat's reference point (metres).
    fn periscope_height(&self) -> f64;
    /// The optic looked through, if any.
    fn optic(&self) -> Option<&Optic>;
    /// Magnification of the active camera.
    fn magnification(&self) -> f32;
    /// Looking through the deck gun's sight.
    fn deck_sight(&self) -> bool;
    /// The flak gun looked from, if the boat has one.
    fn flak(&self) -> Option<&FlakEye>;
    /// The menu string of the camera's title label, for the cameras that have their own.
    fn title_string(&self) -> Option<u32>;
    /// The compass bearing the camera looks along over the snapshot's own poses
    /// (radians).
    fn bearing(&self, snap: &Snapshot) -> f64;
}

/// A camera for the unit tests: a mode, the zoom and the stock optics.
#[cfg(test)]
#[derive(Debug, Clone)]
pub(crate) struct TestView {
    pub mode: ViewMode,
    pub zoomed: bool,
    pub look: f64,
    pub look_up: f64,
    pub optics: crate::periscope::OpticSet,
}

#[cfg(test)]
impl Default for TestView {
    /// The external camera, as the game's view starts.
    fn default() -> Self {
        TestView {
            mode: ViewMode::External,
            zoomed: false,
            look: 0.0,
            look_up: 0.0,
            optics: crate::periscope::OpticSet::default(),
        }
    }
}

#[cfg(test)]
impl CameraView for TestView {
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
        self.look_up
    }
    fn periscope_height(&self) -> f64 {
        7.0
    }
    fn optic(&self) -> Option<&Optic> {
        crate::periscope::optic_of(&self.optics, self.mode, self.zoomed)
    }
    fn magnification(&self) -> f32 {
        self.optic().map_or(1.0, |o| o.magnification(self.zoomed))
    }
    fn deck_sight(&self) -> bool {
        false
    }
    fn flak(&self) -> Option<&FlakEye> {
        None
    }
    fn title_string(&self) -> Option<u32> {
        None
    }
    fn bearing(&self, _snap: &Snapshot) -> f64 {
        self.look
    }
}
