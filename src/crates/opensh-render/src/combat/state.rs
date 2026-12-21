use super::*;

/// An owned, sanitised copy of a [`CombatFrame`].
#[derive(Debug, Clone, Default)]
pub(crate) struct CombatState {
    pub time: f64,
    pub wind: Vec3,
    pub flashes: Vec<MuzzleFlash>,
    pub shells: Vec<ShellVisual>,
    pub bursts: Vec<Burst>,
    pub stores: Vec<FallingStore>,
    pub props: Vec<PropDisc>,
    pub trails: Vec<SmokeTrail>,
    pub crashes: Vec<Crash>,
    pub beams: Vec<SearchBeam>,
    pub star_shells: Vec<StarShell>,
}

fn fin(vs: &[Vec3]) -> bool {
    vs.iter().all(|v| v.is_finite())
}

fn pos_f(xs: &[f32]) -> bool {
    xs.iter().all(|x| x.is_finite() && *x > 0.0)
}

impl CombatState {
    /// Copies the frame, dropping entries with non-finite or meaningless values.
    #[cfg(test)]
    pub fn from_frame(f: &CombatFrame<'_>) -> Self {
        let mut s = Self::default();
        s.refill(Some(f));
        s
    }

    /// Replaces this copy with `frame` (`None`: nothing), dropping entries with
    /// non-finite or meaningless values; the buffers are reused.
    pub fn refill(&mut self, frame: Option<&CombatFrame<'_>>) {
        let f = frame.copied().unwrap_or_default();
        self.time = if f.time.is_finite() { f.time } else { 0.0 };
        self.wind = if f.wind.is_finite() {
            f.wind
        } else {
            Vec3::ZERO
        };
        refill::copy_filtered(&mut self.flashes, f.flashes, |m| {
            fin(&[m.position, m.direction])
                && m.fired.is_finite()
                && pos_f(&[m.calibre])
                && m.direction.length_squared() > 0.0
        });
        refill::copy_filtered(&mut self.shells, f.shells, |s| {
            fin(&[s.origin, s.end])
                && s.fired.is_finite()
                && s.impact.is_finite()
                && s.impact > s.fired
                && pos_f(&[s.calibre])
        });
        refill::copy_filtered(&mut self.bursts, f.bursts, |b| {
            fin(&[b.position]) && b.time.is_finite() && pos_f(&[b.size])
        });
        refill::copy_filtered(&mut self.stores, f.stores, |s| {
            fin(&[s.position, s.velocity]) && pos_f(&[s.length, s.diameter])
        });
        refill::copy_filtered(&mut self.props, f.props, |p| {
            fin(&[p.hub, p.axis])
                && p.axis.length_squared() > 0.0
                && pos_f(&[p.radius])
                && p.strength.is_finite()
                && p.strength > 0.0
        });
        refill::copy_filtered(&mut self.trails, f.trails, |t| {
            fin(&[t.position, t.velocity])
                && pos_f(&[t.size])
                && t.density.is_finite()
                && t.density > 0.0
        });
        refill::copy_filtered(&mut self.crashes, f.crashes, |c| {
            fin(&[c.position]) && c.time.is_finite() && pos_f(&[c.size])
        });
        refill::copy_filtered(&mut self.beams, f.beams, |b| {
            fin(&[b.origin, b.direction]) && b.direction.length_squared() > 0.0 && pos_f(&[b.reach])
        });
        refill::copy_filtered(&mut self.star_shells, f.star_shells, |s| {
            fin(&[s.position]) && s.burn.is_finite()
        });
    }

    pub fn is_empty(&self) -> bool {
        self.flashes.is_empty()
            && self.shells.is_empty()
            && self.bursts.is_empty()
            && self.stores.is_empty()
            && self.props.is_empty()
            && self.trails.is_empty()
            && self.crashes.is_empty()
            && self.beams.is_empty()
            && self.star_shells.is_empty()
    }
}

/// The camera as the effects need it.
#[derive(Debug, Clone)]
pub(crate) struct View {
    pub camera: Vec3,
    /// Metres per pixel per metre of distance (`2 tan(fov/2) / height`): streaks and flashes
    /// never get thinner than about two pixels.
    pub per_px: f32,
    /// How the splashes' water columns look.
    pub splash: crate::effects::SplashLook,
    /// The data's effects (bursts and flashes that name one).
    pub data: std::sync::Arc<crate::effects::data_effect::DataEffects>,
    /// The mean sea level (render frame y; 0 where no sea is set): the data effects'
    /// choices measure their height from it.
    pub sea_level: f32,
}

impl View {
    pub(super) fn px(&self, at: Vec3, pixels: f32) -> f32 {
        at.distance(self.camera) * self.per_px * pixels
    }
}

/// What the combat state adds to a frame.
#[derive(Debug, Clone, Default)]
pub(crate) struct Derived {
    /// Particle groups, each shaded as one unit.
    pub groups: Vec<Vec<Particle>>,
    /// Point lights (flashes, bursts, fires).
    pub lights: Vec<FireLight>,
}
