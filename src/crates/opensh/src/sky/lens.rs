//! The water and blur on the view's lens (`documentation/rendering/storm.md`, "Lens
//! droplets"): the rain's wetness in the views through a lens in the open, and the drops and
//! dip blur of a camera whose library chain carries `CameraEffects`
//! (`station_eye::CameraEffects`), from the lens's height over the sea under it.

use crate::station_eye::CameraEffects;
use crate::view::{View, ViewMode};

/// The camera a lens belongs to this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LensCamera {
    /// The view shown.
    pub mode: ViewMode,
    /// Rain wets its lens ([`wet_lens_view`]).
    pub rain: bool,
    /// Its library camera's lens effects (`None`: no drops or dip blur of its own).
    pub effects: Option<CameraEffects>,
}

impl LensCamera {
    /// The lens of the frame's view `mode` (a first-person view without a boat falls back to
    /// another mode, which then takes no lens effects of `view`'s camera).
    pub fn of(view: &View, mode: ViewMode) -> Self {
        Self {
            mode,
            rain: wet_lens_view(mode),
            effects: (mode == view.mode).then(|| view.lens_effects()).flatten(),
        }
    }
}

/// The drops' and the dip blur's time left (seconds) of a camera with `CameraEffects`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DipTimers {
    /// The drops' time left.
    pub drops: f32,
    /// The blur's time left.
    pub blur: f32,
}

impl DipTimers {
    /// Advances by `dt` seconds with the lens `depth` metres above the sea under it (below
    /// zero: under it) after `prev` (`None`: the camera's first frame), by `fx` (*data*
    /// durations and radius; the rule *reference*):
    /// - coming out after being under: the drops at full strength (`DropsDuration`);
    /// - above with the previous height within `Radius`: at least `(1 − depth / Radius)` of
    ///   them;
    /// - going under after being above: the blur at full strength (`BlurDuration`);
    /// - below with the previous depth within `Radius`: at least `(1 + depth / Radius)` of it.
    pub fn step(&mut self, fx: &CameraEffects, prev: Option<f32>, depth: f32, dt: f32) {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        self.drops = (self.drops - dt).max(0.0);
        self.blur = (self.blur - dt).max(0.0);
        let (Some(prev), true) = (prev, depth.is_finite()) else {
            return;
        };
        let r = fx.radius_m;
        if depth >= 0.0 {
            if prev < 0.0 {
                self.drops = fx.drops_s;
            } else if r > 0.0 && prev < r {
                self.drops = self.drops.max((1.0 - depth / r).max(0.0) * fx.drops_s);
            }
        } else if prev >= 0.0 {
            self.blur = fx.blur_s;
        } else if r > 0.0 && prev > -r {
            self.blur = self.blur.max((1.0 + depth / r).max(0.0) * fx.blur_s);
        }
    }

    /// The drops' strength (0..1): time left / `DropsDuration`.
    pub fn drops_strength(&self, fx: &CameraEffects) -> f32 {
        share(self.drops, fx.drops_s)
    }

    /// The blur's strength (0..1): time left / `BlurDuration`.
    pub fn blur_strength(&self, fx: &CameraEffects) -> f32 {
        share(self.blur, fx.blur_s)
    }
}

fn share(left: f32, of: f32) -> f32 {
    if of > 0.0 {
        (left / of).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// What the lens shows this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LensFrame {
    /// The lens's wetness for the drops (0..1); `None`: no drops drawn (a dry outside camera,
    /// a lens under the sea).
    pub wet: Option<f32>,
    /// The dip blur's strength (0..1 of the main blur effect's full radius,
    /// `station_eye::StationCameras::blur_px`).
    pub blur: f32,
}

/// The water on the view's lens: the rain's wetness while the view looks through a lens in
/// the open ([`wet_lens_view`]), and a camera's `CameraEffects` drops and dip blur
/// ([`DipTimers`]). Another camera starts with a dry, sharp lens. Runs on the wall clock: the
/// drops run off at their own pace whatever the time compression. Spray reaching the eye adds
/// its water in the renderer.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LensWater {
    /// Wall clock (s) since the mission's start, the drops' clock.
    pub clock: f64,
    timers: DipTimers,
    /// The lens's height over the sea last frame.
    depth: Option<f32>,
    /// The camera of last frame.
    camera: Option<LensCamera>,
}

impl LensWater {
    /// Advances by `dt` (s, wall clock) for `camera`, its lens `depth` metres above the sea
    /// under it (below zero: under the sea, where no drops are drawn), `rain` the rain's
    /// wetness: the rain's wetness or the drops, whichever is more, in a view rain wets; the
    /// drops alone, while there are any, in another view with lens effects.
    pub fn update(&mut self, dt: f32, camera: LensCamera, depth: f32, rain: f32) -> LensFrame {
        self.clock += f64::from(if dt.is_finite() { dt.max(0.0) } else { 0.0 });
        if self.camera != Some(camera) {
            self.camera = Some(camera);
            self.timers = DipTimers::default();
            self.depth = None;
        }
        let (drops, blur) = match &camera.effects {
            Some(fx) => {
                self.timers.step(fx, self.depth, depth, dt);
                (
                    self.timers.drops_strength(fx),
                    self.timers.blur_strength(fx),
                )
            }
            None => (0.0, 0.0),
        };
        self.depth = depth.is_finite().then_some(depth);
        let wet = if depth < 0.0 {
            None
        } else if camera.rain {
            Some(rain.max(drops).clamp(0.0, 1.0))
        } else {
            (drops > 0.0).then_some(drops)
        };
        LensFrame { wet, blur }
    }
}

/// Whether a view looks through a lens that rain wets: the periscopes, the bridge (its
/// camera and binoculars), the UZO and the guns' sights. *Our choice*: the outside cameras
/// (external, free, ship, remote) stay dry in rain, as the observer's rain shots from the
/// external camera show no drops.
pub fn wet_lens_view(mode: ViewMode) -> bool {
    use ViewMode as M;
    matches!(
        mode,
        M::Periscope | M::ObsPeriscope | M::Bridge | M::Uzo | M::DeckGun | M::Flak
    )
}
