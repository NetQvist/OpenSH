//! Gunfire and air combat in the game (`documentation/game/rendering-effects.md`, "Gunfire and air
//! combat"):
//! what the simulation's guns and aircraft tables hold that the snapshot does not
//! ([`CombatView`], captured next to every snapshot), and the renderer's combat input built
//! from it and the events ([`CombatTracker`] → `Renderer::set_combat`,
//! `documentation/rendering/gunfire.md`, "Gunfire and air combat").
//!
//! Like the effects (`crate::effects`), everything is a function of simulation time: each
//! flash, burst and crash keeps the time it began and is dropped when the renderer's life for
//! it is over.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::{DVec2, DVec3, Vec3};
use opensh_core::angle::heading_vector;
use opensh_render::combat::{CRASH_LIFE, FLAK_LIFE, FLASH_LIFE, HIT_LIFE, SPLASH_LIFE};
use opensh_render::{
    Burst, BurstKind, CombatFrame, Crash, FallingStore, MuzzleFlash, PropDisc, SearchBeam,
    ShellVisual, SmokeTrail, StarShell, StoreKind,
};
use opensh_sim::air::{AirMode, AircraftView};
use opensh_sim::guns::{self, GunParams, GunRole, StationView};
use opensh_sim::snapshot::UnitView;
use opensh_sim::{SimEvent, SimEventKind, SimState, Snapshot, UnitId, UnitKind};

use opensh_app::sea::SeaGrids;
use opensh_sim::pose::UnitPose;
use opensh_sim::pose::pose_rotation;

mod build;
mod events;
mod flares;
mod mounts;
#[cfg(test)]
mod tests;
mod view;

pub use flares::*;
pub use mounts::*;
pub use view::*;

/// Bore of a gun whose name gives none: surface guns (m). *Guess* (a 4-inch).
const SURFACE_CALIBRE: f32 = 0.1;
/// Bore of an anti-aircraft gun whose name gives none (m). *Guess* (20 mm).
const AA_CALIBRE: f32 = 0.02;
/// A surface burst this high above the sea level is on land (a round beside a land site,
/// whose ground is above the sea; m): earth thrown up, not a splash. *Our choice*.
const GROUND_BURST_HEIGHT: f64 = 1.0;
/// Every n-th light flak round burns a tracer (*historical*: belts mixed one tracer in
/// two to five rounds).
const TRACER_EVERY: u64 = 3;
/// Bombs: body length and diameter (m). *Guess* (a 250 lb bomb).
const BOMB_SIZE: (f32, f32) = (1.4, 0.3);
/// Aerial depth charges: body length and diameter (m). *Guess* (a Mk VIII, 250 lb).
const AIR_CHARGE_SIZE: (f32, f32) = (1.3, 0.45);
/// Hedgehog bombs: body length and diameter (m). *Historical* (a 7.2-inch bomb about
/// 1.2 m long with its tail).
const HEDGEHOG_SIZE: (f32, f32) = (1.2, 0.18);
/// Radius of a hedgehog salvo's ring of splashes when the bombs are not in the snapshot
/// (m). *Historical* (the pattern was some 40 m across).
const HEDGEHOG_RING: f64 = 20.0;
/// Splash size of a hedgehog bomb (the bore the splash is sized by, m).
const HEDGEHOG_SPLASH: f32 = 0.18;
/// The bombs of a salvo land over this many seconds (first to last). *Guess.*
const HEDGEHOG_SPREAD_TIME: f64 = 1.5;
/// A star shell's height above the sea when it burns out (m) and its sink rate under the
/// parachute (m/s): it burns from about 350 m down to 50 m. *Guess* (historical star
/// shells burst some hundreds of metres up and fell slowly; observed: "slowly sinking").
const FLARE_LOW: f64 = 50.0;
const FLARE_SINK: f64 = 5.0;
/// The first seconds of a star shell's time: it rises as a small dot from this height (m)
/// to where it bursts, then takes [`FLARE_BURST`] seconds to light fully. *Guess* fitted
/// to the observed first dot rising above the horizon (64 s) and the glow by 76 s.
const FLARE_RISE: f64 = 5.0;
const FLARE_FROM: f64 = 20.0;
const FLARE_BURST: f64 = 1.5;
/// The ambient light (linear) a star shell gives the sea at full illumination, neutral
/// white (observed: the sea under it lit grey-blue). *Guess*, tuned on screenshots.
pub const FLARE_AMBIENT: f32 = 0.12;
const FLARE_COLOUR: Vec3 = Vec3::new(1.0, 1.0, 0.97);

/// Aircraft below this health trail smoke (0..1). *Guess.*
const SMOKE_HEALTH: f64 = 0.6;
/// Aircraft below this health burn. *Guess.*
const BURN_HEALTH: f64 = 0.3;

/// What fired a gun: a unit, or a land site (`opensh_sim::land`; index in
/// `LandState::sites`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shooter {
    /// A ship, boat or aircraft.
    Unit(UnitId),
    /// A shore battery or flak site.
    Site(u32),
}

impl Shooter {
    fn key(self) -> u64 {
        match self {
            Shooter::Unit(u) => u64::from(u.0),
            Shooter::Site(s) => (1 << 40) | u64::from(s),
        }
    }
}

/// A round in flight as the game draws it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellView {
    /// What fired it.
    pub shooter: Shooter,
    /// Its mount (a site's: its gun) that fired.
    pub mount: u8,
    /// The simulation's firing point (mission frame; the drawn round starts at the
    /// muzzle flash of its shot when there is one, [`CombatTracker::place_flashes`]).
    pub origin: DVec3,
    /// Where it ends (mission frame).
    pub end: DVec3,
    /// Fired (simulation seconds).
    pub fired: f64,
    /// Arrives (simulation seconds).
    pub impact: f64,
    /// Bore (m).
    pub calibre: f32,
    /// Burns a tracer.
    pub tracer: bool,
}

/// A bomb or depth charge falling.
#[derive(Debug, Clone, PartialEq)]
pub struct StoreView {
    /// Position (mission frame).
    pub position: DVec3,
    /// Velocity (m/s).
    pub velocity: DVec3,
    /// A contact-fused bomb (else a depth charge).
    pub bomb: bool,
    /// Library node name (its model).
    pub name: String,
}

/// What the game needs of the simulation's guns and aircraft (the snapshot carries none of
/// it), captured with every snapshot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CombatView {
    /// The player's gun stations.
    pub stations: Vec<StationView>,
    /// The sea is too rough for the player's crew to man the guns
    /// (`opensh_sim::guns::guns_too_rough`; the contact dialog does not open then).
    pub guns_too_rough: bool,
    /// The crews' range rules (the officers' recommended targets).
    pub crew: opensh_sim::guns::CrewGunnery,
    /// Rounds in flight.
    pub shells: Vec<ShellView>,
    /// Stores falling.
    pub stores: Vec<StoreView>,
    /// Every aircraft.
    pub aircraft: Vec<AircraftView>,
    /// Bore of the mounts that fired in the events captured with this view.
    pub calibres: Vec<((Shooter, u8), f32)>,
    /// Muzzle effect and bore of the mounts that fired in those events (the sound picks
    /// each gun's report by them, `opensh_gamesound::audio::GameAudio::observe_guns`).
    pub gun_reports: Vec<((UnitId, u8), opensh_player::guns::GunReport)>,
    /// The attack map's plot of the player's shots and running torpedoes
    /// (`opensh_sim::tdc::plot`; needs the simulation state, so it is captured here).
    pub attack: Option<opensh_sim::tdc::plot::AttackPlot>,
    /// Star shells burning (`opensh_sim::asw::AswState::flares`).
    pub flares: Vec<FlareView>,
    /// Every unit's gun mounts and their targets (the models' guns train on them).
    pub mount_targets: Vec<MountTarget>,
    /// Every land site's guns and their targets.
    pub site_mounts: Vec<SiteMount>,
    /// Searchlights burning, ships' and shore (`opensh_sim::searchlight::beams`).
    pub searchlights: Vec<opensh_sim::searchlight::BeamView>,
}

/// A star shell burning over the sea.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlareView {
    /// Sea-level point under it (mission frame).
    pub position: DVec3,
    /// Seconds it still burns.
    pub left: f64,
}

fn mix(a: u64, b: u64) -> u64 {
    opensh_core::rng::finalize(a ^ b.wrapping_mul(opensh_core::rng::GOLDEN))
}

/// A burst with its start (mission frame).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pending {
    kind: BurstKind,
    position: DVec3,
    on_surface: bool,
    time: f64,
    size: f32,
    seed: u32,
    /// The data effect it shows when not its kind's (an aircraft's splinter burst).
    effect: Option<opensh_render::DataEffectId>,
}

/// A gun that fired (mission frame).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Flash {
    shooter: Shooter,
    mount: u8,
    /// The mount's shot count (picks the barrel of a multi-barrel mount).
    shot: u32,
    /// The simulation's firing point until [`CombatTracker::place_flashes`] moves it to the
    /// muzzle.
    position: DVec3,
    direction: DVec3,
    /// At the muzzle of the posed barrel (placed once: the smoke stays where it was fired).
    placed: bool,
    fired: f64,
    calibre: f32,
    seed: u32,
}

/// A crash (mission frame).
#[derive(Debug, Clone, PartialEq)]
struct Crashed {
    position: DVec3,
    time: f64,
    size: f32,
    seed: u32,
    /// The aircraft's model path (its own crash effect), empty when unknown.
    model: std::sync::Arc<str>,
}

/// The running flashes, bursts and crashes, and the aircraft falling.
#[derive(Debug, Clone, Default)]
pub struct CombatTracker {
    flashes: Vec<Flash>,
    bursts: Vec<Pending>,
    crashes: Vec<Crashed>,
    falling: HashSet<UnitId>,
    /// The aircraft's health of their last damage event (the data's splinter burst starts
    /// when it falls past its share).
    health: HashMap<UnitId, f64>,
    calibres: HashMap<(Shooter, u8), f32>,
    /// Shots seen per mount (the barrel of each flash).
    shots: HashMap<(Shooter, u8), u32>,
    /// Muzzles of the placed shots whose rounds may still fly (shooter, mount, fired):
    /// the drawn rounds start there.
    muzzles: Vec<((Shooter, u8, f64), DVec3)>,
    /// Ends and bores of the rounds of the last view (sizes of their splashes).
    ends: Vec<(DVec3, f32)>,
    count: u32,
    /// The guns' and shells' effects from the data and each registered effect's duration
    /// ([`CombatTracker::set_data_effects`]; `None`: OpenSH's own flashes and bursts).
    data: Option<(opensh_fxdata::data_effects::WeaponEffects, Vec<f32>)>,
}

/// Everything [`CombatTracker::build`] needs of a frame.
#[derive(Clone, Copy)]
pub struct CombatInput<'a> {
    /// Simulation time of the frame (seconds).
    pub time: f64,
    /// Units of the newest snapshot.
    pub units: &'a [UnitView],
    /// Their poses at `time`.
    pub poses: &'a [UnitPose],
    /// Render origin (mission frame).
    pub origin: DVec3,
    /// The sea for surface heights (flat sea level without).
    pub sea: Option<&'a SeaGrids>,
    /// Wind (m/s, mission frame `(x, z)`).
    pub wind: DVec2,
    /// The newest combat view.
    pub view: &'a CombatView,
    /// Running propellers (render frame).
    pub props: &'a [PropDisc],
    /// Charges in the water (the snapshot's): hedgehog bombs without a model are drawn
    /// here, the drums by the world.
    pub charges: &'a [opensh_sim::asw::DepthChargeView],
    /// True for a store or charge name the world draws with its model
    /// (`World::weapon_modelled`): those get no streak here.
    pub modelled: &'a dyn Fn(&str) -> bool,
}

impl std::fmt::Debug for CombatInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CombatInput")
            .field("time", &self.time)
            .field("units", &self.units.len())
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}

/// One frame's combat effects, owned (the renderer's frame borrows from it).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CombatBuffers {
    /// Simulation time.
    pub time: f64,
    /// Wind (render frame).
    pub wind: Vec3,
    /// Muzzle flashes.
    pub flashes: Vec<MuzzleFlash>,
    /// Rounds in flight.
    pub shells: Vec<ShellVisual>,
    /// Splashes, flak bursts, hits.
    pub bursts: Vec<Burst>,
    /// Falling stores.
    pub stores: Vec<FallingStore>,
    /// Propeller discs.
    pub props: Vec<PropDisc>,
    /// Smoking and falling aircraft.
    pub trails: Vec<SmokeTrail>,
    /// Crashes.
    pub crashes: Vec<Crash>,
    /// Searchlight beams.
    pub beams: Vec<SearchBeam>,
    /// Star shells.
    pub star_shells: Vec<StarShell>,
}

impl CombatBuffers {
    /// Calls `f` with the renderer's frame view of these buffers.
    pub fn with_frame<R>(&self, f: impl FnOnce(&CombatFrame<'_>) -> R) -> R {
        f(&CombatFrame {
            time: self.time,
            wind: self.wind,
            flashes: &self.flashes,
            shells: &self.shells,
            bursts: &self.bursts,
            stores: &self.stores,
            props: &self.props,
            trails: &self.trails,
            crashes: &self.crashes,
            beams: &self.beams,
            star_shells: &self.star_shells,
        })
    }

    /// Nothing to draw.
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

fn surface(sea: Option<&SeaGrids>, p: DVec3) -> f64 {
    sea.map_or(0.0, |s| s.height(DVec2::new(p.x, p.z)))
}

fn unit_of(snap: &Snapshot, id: UnitId) -> Option<&UnitView> {
    snap.unit(id)
}

/// Forward unit vector of a pose (mission frame, with pitch).
pub fn pose_forward(pose: &UnitPose) -> DVec3 {
    (pose_rotation(pose.heading, pose.pitch, pose.roll) * Vec3::NEG_Z).as_dvec3()
}

fn life(kind: BurstKind) -> f64 {
    f64::from(match kind {
        BurstKind::Splash => SPLASH_LIFE,
        BurstKind::Flak => FLAK_LIFE,
        BurstKind::Hit => HIT_LIFE,
    })
}

impl CombatTracker {
    /// Takes the weapons' effects of the data (`opensh_fxdata::data_effects`, registered with
    /// the renderer) and the registered effects' durations (s, by id): the guns' flashes
    /// show their fire effect, the shells' splashes and hits their `splash` and
    /// `explosion` (the shell nearest the round's bore), flak its round's `Detonation`
    /// effect; the aircraft their zones' trails and splinter bursts and their crash effect
    /// (`opensh_fxdata::air_effects`).
    pub fn set_data_effects(
        &mut self,
        roles: opensh_fxdata::data_effects::WeaponEffects,
        durations: Vec<f32>,
    ) {
        self.data = Some((roles, durations));
    }

    /// The data effect of a burst of `kind` and `size` (m), if any.
    fn burst_effect(&self, kind: BurstKind, size: f32) -> Option<opensh_render::DataEffectId> {
        let (roles, _) = self.data.as_ref()?;
        match kind {
            BurstKind::Splash => roles.shell(size)?.splash,
            BurstKind::Hit => roles.shell(size)?.explosion,
            BurstKind::Flak => roles.flak_burst(size),
        }
    }

    /// The data effect a pending burst shows: its own, else its kind's.
    fn pending_effect(&self, b: &Pending) -> Option<opensh_render::DataEffectId> {
        b.effect.or_else(|| self.burst_effect(b.kind, b.size))
    }

    /// How long a burst lasts: its data effect's duration, else its kind's life.
    fn burst_life(&self, b: &Pending) -> f64 {
        self.pending_effect(b)
            .and_then(|id| self.data.as_ref()?.1.get(usize::from(id.0)).copied())
            .map_or(life(b.kind), f64::from)
    }

    /// The aircraft's data effects, if any.
    fn air(&self) -> Option<&opensh_fxdata::air_effects::AircraftEffects> {
        self.data.as_ref().map(|(roles, _)| &roles.aircraft)
    }

    /// A splinter burst at aircraft `unit` when its health falls from its last to `after`
    /// past the data's share (`opensh_fxdata::air_effects`).
    fn splinter(&mut self, unit: UnitId, after: f64, time: f64, snap: &Snapshot) {
        let before = self.health.insert(unit, after).unwrap_or(1.0);
        let Some(effect) = self
            .air()
            .and_then(|a| a.splinter_between(before as f32, after as f32))
        else {
            return;
        };
        let Some(u) = unit_of(snap, unit) else {
            return;
        };
        let (position, size) = (u.position, u.beam.max(u.length).max(5.0) as f32);
        let seed = self.seed();
        self.bursts.push(Pending {
            kind: BurstKind::Flak,
            position,
            on_surface: false,
            time,
            size,
            seed,
            effect: Some(effect),
        });
    }
}

impl CombatTracker {
    fn seed(&mut self) -> u32 {
        self.count = self.count.wrapping_add(1);
        self.count.wrapping_mul(0x9E37_79B9)
    }

    /// Takes a new view (bores of the guns that fired, the rounds' ends).
    #[expect(
        clippy::float_cmp,
        reason = "a shell is known by its exact firing time"
    )]
    pub fn observe(&mut self, view: &CombatView, now: f64) {
        self.calibres.extend(view.calibres.iter().copied());
        self.ends = view.shells.iter().map(|s| (s.end, s.calibre)).collect();
        self.muzzles.retain(|((u, m, t), _)| {
            view.shells
                .iter()
                .any(|s| s.shooter == *u && s.mount == *m && s.fired == *t)
        });
        self.flashes
            .retain(|f| now - f.fired <= f64::from(FLASH_LIFE));
        let lives: Vec<f64> = self.bursts.iter().map(|b| self.burst_life(b)).collect();
        let mut k = 0;
        self.bursts.retain(|b| {
            k += 1;
            now - b.time <= lives[k - 1]
        });
        self.crashes
            .retain(|c| now - c.time <= f64::from(CRASH_LIFE));
    }

    /// Bore of the round that ended at `p` (the last view's), else `fallback`.
    fn size_at(&self, p: DVec3, fallback: f32) -> f32 {
        self.ends
            .iter()
            .filter(|(e, _)| e.distance_squared(p) < 25.0)
            .map(|(_, c)| *c)
            .next()
            .unwrap_or(fallback)
    }

    /// Starts a flash of `shooter`'s mount `mount` fired at `time` (the simulation's firing
    /// point and aim until [`CombatTracker::place_flashes`] moves it to the muzzle).
    fn flash(&mut self, shooter: Shooter, mount: u8, position: DVec3, aim: DVec3, time: f64) {
        let calibre = self
            .calibres
            .get(&(shooter, mount))
            .copied()
            .unwrap_or(AA_CALIBRE);
        let seed = self.seed();
        let count = self.shots.entry((shooter, mount)).or_insert(0);
        let shot = *count;
        *count = count.wrapping_add(1);
        self.flashes.push(Flash {
            shooter,
            mount,
            shot,
            position,
            direction: aim,
            placed: false,
            fired: time,
            calibre,
            seed,
        });
    }

    /// Moves the flashes not yet placed to the muzzle of their gun's posed barrel:
    /// `muzzle(shooter, mount, shot)` gives the muzzle and the bore's direction (mission frame;
    /// `World::muzzle`). Each flash is placed once, so its smoke stays where the shot was
    /// fired; one `muzzle` finds nothing for (no model, an aircraft) keeps the simulation's
    /// firing point and is tried again next frame.
    pub fn place_flashes(&mut self, muzzle: impl Fn(Shooter, u8, u32) -> Option<(DVec3, DVec3)>) {
        for f in self.flashes.iter_mut().filter(|f| !f.placed) {
            if let Some((p, d)) = muzzle(f.shooter, f.mount, f.shot) {
                f.position = p;
                if d.length_squared() > 1e-12 {
                    f.direction = d;
                }
                f.placed = true;
                self.muzzles.push(((f.shooter, f.mount, f.fired), p));
            }
        }
    }

    /// The muzzle a drawn round starts at: its shot's placed flash, else the simulation's
    /// firing point.
    #[expect(
        clippy::float_cmp,
        reason = "a shell is known by its exact firing time"
    )]
    fn round_origin(&self, s: &ShellView) -> DVec3 {
        self.muzzles
            .iter()
            .find(|((u, m, t), _)| *u == s.shooter && *m == s.mount && *t == s.fired)
            .map_or(s.origin, |(_, p)| *p)
    }

    /// Flashes, bursts and crashes running (tests, the log).
    pub fn running(&self) -> usize {
        self.flashes.len() + self.bursts.len() + self.crashes.len()
    }
}
