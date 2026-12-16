//! Gunfire and air combat in the game (`documentation/game/README.md`, "Gunfire and aircraft"):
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

/// The bore of a gun (m) from its library name (`88mm…`, `20mm…`, `4inch…`, `2cm…`), else by
/// role.
pub fn calibre_of(gun: &GunParams) -> f32 {
    let name = gun.name.to_ascii_lowercase();
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let value: f32 = name[start..i].parse().unwrap_or(0.0);
            let rest = &name[i..];
            let metres = if rest.starts_with("mm") {
                value / 1000.0
            } else if rest.starts_with("cm") {
                value / 100.0
            } else if rest.starts_with("in") {
                value * 0.0254
            } else {
                0.0
            };
            if (0.005..0.5).contains(&metres) {
                return metres;
            }
        }
        i += 1;
    }
    match gun.role {
        GunRole::Surface => SURFACE_CALIBRE,
        GunRole::AntiAircraft => AA_CALIBRE,
    }
}

/// The bore of a land site's gun (m): its own, else as [`calibre_of`] by its name and role.
fn site_calibre(gun: &opensh_sim::land::SiteGun) -> f32 {
    gun.calibre.map_or_else(
        || {
            calibre_of(&GunParams {
                name: gun.name.clone(),
                role: if gun.anti_aircraft {
                    GunRole::AntiAircraft
                } else {
                    GunRole::Surface
                },
                ..GunParams::stand_in_flak()
            })
        },
        |c| c as f32,
    )
}

fn mix(a: u64, b: u64) -> u64 {
    opensh_core::rng::finalize(a ^ b.wrapping_mul(opensh_core::rng::GOLDEN))
}

impl CombatView {
    /// Captures the tables of `state`; `events` are the events published with it (the bore
    /// of each gun that fired).
    pub fn capture(state: &SimState, events: &[SimEvent]) -> Self {
        let player = state.player();
        let mount = |id: UnitId, m: u8| state.guns.mounts(id).get(usize::from(m));
        let shells = state.guns.shells.iter().map(|s| {
            let gun = mount(s.shooter, s.mount).map(|m| m.gun.clone());
            let light = gun
                .as_ref()
                .is_some_and(|g| g.role == GunRole::AntiAircraft);
            let seed = mix(u64::from(s.shooter.0) << 8 | u64::from(s.mount), s.fired.0);
            ShellView {
                shooter: Shooter::Unit(s.shooter),
                mount: s.mount,
                origin: s.origin,
                end: s.end,
                fired: s.fired.seconds(),
                impact: s.impact.seconds(),
                calibre: gun.as_deref().map_or(AA_CALIBRE, calibre_of),
                tracer: light && seed.is_multiple_of(TRACER_EVERY),
            }
        });
        // The land sites' rounds: from the site's guns to where they fall.
        let site_gun = |site: u32, gun: u8| {
            state
                .land
                .sites
                .get(site as usize)
                .and_then(|s| s.guns.get(usize::from(gun)))
        };
        let land_shells = state.land.shells.iter().map(|s| {
            let gun = site_gun(s.site, s.gun);
            let light = gun.is_some_and(|g| g.anti_aircraft);
            let seed = mix(
                (1 << 40 | u64::from(s.site)) << 8 | u64::from(s.gun),
                s.fired.0,
            );
            let origin = state
                .land
                .sites
                .get(s.site as usize)
                .map_or(s.end, |site| site.position);
            ShellView {
                shooter: Shooter::Site(s.site),
                mount: s.gun,
                origin,
                end: s.end,
                fired: s.fired.seconds(),
                impact: s.impact.seconds(),
                calibre: gun.map_or(SURFACE_CALIBRE, site_calibre),
                tracer: light && seed.is_multiple_of(TRACER_EVERY),
            }
        });
        let shells = shells.chain(land_shells).collect();
        let stores = state
            .air
            .stores_in_air()
            .iter()
            .map(|s| StoreView {
                position: s.position,
                velocity: s.velocity,
                bomb: s.params.contact_fuse,
                name: s.params.name.clone(),
            })
            .collect();
        let calibres = events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::GunFired { unit, mount: m, .. } => {
                    mount(unit, m).map(|g| ((Shooter::Unit(unit), m), calibre_of(&g.gun)))
                }
                SimEventKind::LandGunFired { site, gun, .. } => {
                    site_gun(site, gun).map(|g| ((Shooter::Site(site), gun), site_calibre(g)))
                }
                _ => None,
            })
            .collect();
        let mut gun_reports: Vec<((UnitId, u8), opensh_player::guns::GunReport)> = Vec::new();
        for e in events {
            if let SimEventKind::GunFired { unit, mount: m, .. } = e.kind
                && !gun_reports.iter().any(|(k, _)| *k == (unit, m))
                && let Some(g) = mount(unit, m)
            {
                gun_reports.push((
                    (unit, m),
                    opensh_player::guns::GunReport {
                        effect: g.gun.muzzle_effect.clone(),
                        calibre: calibre_of(&g.gun),
                    },
                ));
            }
        }
        Self {
            stations: player.map_or_else(Vec::new, |p| guns::station_views(state, p)),
            guns_too_rough: player.is_some_and(|p| guns::guns_too_rough(state, p)),
            shells,
            stores,
            aircraft: state.air.views(),
            mount_targets: mount_targets(state),
            site_mounts: site_mounts(state),
            searchlights: opensh_sim::searchlight::beams(state),
            calibres,
            gun_reports,
            attack: player.and_then(|p| opensh_sim::tdc::plot::attack_plot(state, p)),
            flares: state
                .asw
                .flares()
                .iter()
                .filter(|f| f.until > state.tick)
                .map(|f| FlareView {
                    position: f.position,
                    left: f.until.seconds() - state.tick.seconds(),
                })
                .collect(),
        }
    }

    /// The view of an aircraft.
    pub fn aircraft(&self, id: UnitId) -> Option<&AircraftView> {
        self.aircraft.iter().find(|a| a.id == id)
    }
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
#[derive(Debug, Clone, Copy, PartialEq)]
struct Crashed {
    position: DVec3,
    time: f64,
    size: f32,
    seed: u32,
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
    data: Option<(opensh_app::data_effects::WeaponEffects, Vec<f32>)>,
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
    snap.units.get(id.index()).filter(|u| u.id == id)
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
    /// Takes the weapons' effects of the data (`opensh_app::data_effects`, registered with
    /// the renderer) and the registered effects' durations (s, by id): the guns' flashes
    /// show their fire effect, the shells' splashes and hits their `splash` and
    /// `explosion` (the shell nearest the round's bore), flak its round's `Detonation`
    /// effect; the aircraft their zones' trails and splinter bursts and their crash effect
    /// (`opensh_app::air_effects`).
    pub fn set_data_effects(
        &mut self,
        roles: opensh_app::data_effects::WeaponEffects,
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
    fn air(&self) -> Option<&opensh_app::air_effects::AircraftEffects> {
        self.data.as_ref().map(|(roles, _)| &roles.aircraft)
    }

    /// A splinter burst at aircraft `unit` when its health falls from its last to `after`
    /// past the data's share (`opensh_app::air_effects`).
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

    /// Starts the flashes, bursts and crashes of `events` (`snap`: the state they belong
    /// to, for aim directions and sizes).
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        for e in events {
            let t = e.tick.seconds();
            match e.kind {
                SimEventKind::GunFired {
                    unit,
                    mount,
                    position,
                    target,
                    ..
                } => {
                    let aim = target
                        .and_then(|t| unit_of(snap, t))
                        .map(|t| t.position - position)
                        .filter(|d| d.length_squared() > 1.0)
                        .or_else(|| {
                            unit_of(snap, unit)
                                .map(|u| DVec3::new(u.heading.sin(), 0.05, -u.heading.cos()))
                        })
                        .unwrap_or(DVec3::NEG_Z);
                    self.flash(Shooter::Unit(unit), mount, position, aim, t);
                }
                // A shore battery or flak site: towards the boat it fires at.
                SimEventKind::LandGunFired {
                    site,
                    gun,
                    position,
                    target,
                } => {
                    let aim = unit_of(snap, target)
                        .map(|t| t.position - position)
                        .filter(|d| d.length_squared() > 1.0)
                        .unwrap_or(DVec3::NEG_Z);
                    self.flash(Shooter::Site(site), gun, position, aim, t);
                }
                SimEventKind::ShellBurst { position, air } => {
                    let size = self.size_at(position, AA_CALIBRE);
                    let seed = self.seed();
                    // A round bursting on land (beside a site, `y` its ground) throws up
                    // earth, not water: a hit's burst where it falls.
                    let ground = !air && position.y > GROUND_BURST_HEIGHT;
                    self.bursts.push(Pending {
                        kind: if air {
                            BurstKind::Flak
                        } else if ground {
                            BurstKind::Hit
                        } else {
                            BurstKind::Splash
                        },
                        position,
                        on_surface: !air && !ground,
                        time: t,
                        size,
                        seed,
                        effect: None,
                    });
                }
                SimEventKind::ShellHit { position, .. }
                | SimEventKind::LandSiteHit { position, .. } => {
                    let size = self.size_at(position, AA_CALIBRE);
                    let seed = self.seed();
                    self.bursts.push(Pending {
                        kind: BurstKind::Hit,
                        position,
                        on_surface: false,
                        time: t,
                        size,
                        seed,
                        effect: None,
                    });
                }
                SimEventKind::AircraftDamaged { unit, health } => {
                    self.splinter(unit, health, t, snap);
                }
                SimEventKind::AircraftDestroyed { unit, .. } => {
                    self.falling.insert(unit);
                    self.splinter(unit, 0.0, t, snap);
                }
                SimEventKind::AircraftCrashed { unit, position } => {
                    self.falling.remove(&unit);
                    self.health.remove(&unit);
                    let size =
                        unit_of(snap, unit).map_or(20.0, |u| u.beam.max(u.length).max(5.0) as f32);
                    let seed = self.seed();
                    self.crashes.push(Crashed {
                        position,
                        time: t,
                        size,
                        seed,
                    });
                }
                SimEventKind::AircraftLanded { unit, .. } => {
                    self.falling.remove(&unit);
                    self.health.remove(&unit);
                }
                // A hedgehog salvo: a ring of small splashes where its bombs went in (the
                // snapshot's contact bombs near the aim point, else a ring of the usual size).
                SimEventKind::HedgehogFired {
                    position, count, ..
                } => {
                    let reach = (HEDGEHOG_RING * 4.0).powi(2);
                    let mut points: Vec<DVec3> = snap
                        .depth_charges
                        .iter()
                        .filter(|c| c.contact)
                        .map(|c| c.position)
                        .filter(|p| {
                            (p.x - position.x).powi(2) + (p.z - position.z).powi(2) <= reach
                        })
                        .collect();
                    if points.is_empty() {
                        points = (0..count)
                            .map(|k| {
                                let a =
                                    std::f64::consts::TAU * f64::from(k) / f64::from(count.max(1));
                                position + heading_vector(a) * HEDGEHOG_RING
                            })
                            .collect();
                    }
                    let n = points.len().max(1) as f64;
                    for (k, p) in points.into_iter().enumerate() {
                        let seed = self.seed();
                        self.bursts.push(Pending {
                            kind: BurstKind::Splash,
                            position: DVec3::new(p.x, 0.0, p.z),
                            on_surface: true,
                            time: t + HEDGEHOG_SPREAD_TIME * k as f64 / n,
                            size: HEDGEHOG_SPLASH,
                            seed,
                            effect: None,
                        });
                    }
                }
                _ => {}
            }
        }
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

    /// The combat effects of a frame.
    pub fn build(&self, input: &CombatInput<'_>) -> CombatBuffers {
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        let now = input.time;
        let mut out = CombatBuffers {
            time: now,
            wind: Vec3::new(input.wind.x as f32, 0.0, input.wind.y as f32),
            props: input.props.to_vec(),
            ..CombatBuffers::default()
        };
        out.flashes = self
            .flashes
            .iter()
            .filter(|f| f.fired <= now && now - f.fired <= f64::from(FLASH_LIFE))
            .map(|f| MuzzleFlash {
                position: rel(f.position),
                direction: f.direction.as_vec3(),
                fired: f.fired,
                calibre: f.calibre,
                seed: f.seed,
                effect: self
                    .data
                    .as_ref()
                    .and_then(|(roles, _)| roles.gun_fire(f.calibre)),
            })
            .collect();
        // Star shells: a small dot rising, then a soft white glow slowly sinking (no smoke).
        out.star_shells = input
            .view
            .flares
            .iter()
            .map(|f| {
                let (height, burn) = flare_height(f.left);
                StarShell {
                    position: rel(DVec3::new(f.position.x, height, f.position.z)),
                    burn,
                }
            })
            .collect();
        out.beams = input
            .view
            .searchlights
            .iter()
            .map(|b| SearchBeam {
                origin: rel(b.origin),
                direction: b.direction.as_vec3(),
                reach: b.reach as f32,
            })
            .collect();
        out.shells = input
            .view
            .shells
            .iter()
            .filter(|s| s.fired <= now && now < s.impact)
            .map(|s| ShellVisual {
                origin: rel(self.round_origin(s)),
                end: rel(s.end),
                fired: s.fired,
                impact: s.impact,
                calibre: s.calibre,
                tracer: s.tracer,
                seed: (mix(s.shooter.key(), s.fired.to_bits()) & 0xFFFF_FFFF) as u32,
                trace: self
                    .data
                    .as_ref()
                    .and_then(|(roles, _)| roles.shell(s.calibre))
                    .and_then(|e| e.trace),
            })
            .collect();
        out.bursts = self
            .bursts
            .iter()
            .filter(|b| b.time <= now && now - b.time <= self.burst_life(b))
            .map(|b| {
                let mut p = b.position;
                if b.on_surface {
                    p.y = surface(input.sea, p);
                }
                Burst {
                    kind: b.kind,
                    position: rel(p),
                    time: b.time,
                    size: b.size,
                    seed: b.seed,
                    effect: self.pending_effect(b),
                }
            })
            .collect();
        out.stores = input
            .view
            .stores
            .iter()
            .filter(|s| !(input.modelled)(&s.name))
            .map(|s| {
                let (length, diameter) = if s.bomb { BOMB_SIZE } else { AIR_CHARGE_SIZE };
                FallingStore {
                    kind: if s.bomb {
                        StoreKind::Bomb
                    } else {
                        StoreKind::DepthCharge
                    },
                    position: rel(s.position),
                    velocity: s.velocity.as_vec3(),
                    length,
                    diameter,
                }
            })
            .collect();
        // Hedgehog bombs sinking (the world draws the drums, and the bombs it has a model for).
        out.stores.extend(
            input
                .charges
                .iter()
                .filter(|c| c.contact && !(input.modelled)(&c.name))
                .map(|c| FallingStore {
                    kind: StoreKind::Bomb,
                    position: rel(c.position),
                    velocity: Vec3::new(0.0, -c.fall_speed as f32, 0.0),
                    length: HEDGEHOG_SIZE.0,
                    diameter: HEDGEHOG_SIZE.1,
                }),
        );
        for pose in input.poses {
            let Some(u) = input
                .units
                .get(pose.id.index())
                .filter(|u| u.id == pose.id && u.kind == UnitKind::Aircraft && !u.removed)
            else {
                continue;
            };
            let falling = self.falling.contains(&u.id)
                || input
                    .view
                    .aircraft(u.id)
                    .is_some_and(|a| a.mode == AirMode::Down);
            let health = if falling { 0.0 } else { u.integrity };
            if falling && pose.position.y <= 0.0 {
                continue;
            }
            // The data's trail for the damage (its zones' starts), else OpenSH's smoke.
            let data = self
                .air()
                .filter(|a| !a.trails.is_empty())
                .map(|a| a.trail((1.0 - health) as f32));
            let (effect, burning) = match data {
                Some(Some(t)) => (Some(t.effect), t.burning || falling),
                Some(None) => continue,
                None if falling || health < SMOKE_HEALTH => (None, falling || health < BURN_HEALTH),
                None => continue,
            };
            out.trails.push(SmokeTrail {
                position: rel(pose.position),
                velocity: (pose_forward(pose) * u.speed).as_vec3(),
                size: u.beam.max(u.length).max(5.0) as f32,
                density: (1.0 - health / SMOKE_HEALTH).clamp(0.3, 1.0) as f32,
                burning,
                falling,
                seed: u.id.0.wrapping_mul(7919),
                effect,
            });
        }
        out.crashes = self
            .crashes
            .iter()
            .filter(|c| c.time <= now && now - c.time <= f64::from(CRASH_LIFE))
            .map(|c| {
                let mut p = c.position;
                p.y = surface(input.sea, p);
                Crash {
                    position: rel(p),
                    time: c.time,
                    size: c.size,
                    seed: c.seed,
                    effect: self.air().and_then(|a| a.crash),
                }
            })
            .collect();
        out
    }
}

/// A star shell's height above the sea and how far it has burst (0 rising .. 1 burning)
/// with `left` seconds of its time to go (`opensh_sim::asw::FLARE_TIME` in all).
fn flare_height(left: f64) -> (f64, f32) {
    let left = left.max(0.0);
    let age = (opensh_sim::asw::FLARE_TIME - left).max(0.0);
    let burning = FLARE_LOW + FLARE_SINK * left;
    if age >= FLARE_RISE {
        let burn = ((age - FLARE_RISE) / FLARE_BURST).min(1.0);
        return (burning, burn as f32);
    }
    // Rising and slowing towards the top (where it bursts).
    let top = FLARE_LOW + FLARE_SINK * (opensh_sim::asw::FLARE_TIME - FLARE_RISE).max(0.0);
    let u = age / FLARE_RISE;
    (
        FLARE_FROM + (top - FLARE_FROM) * (1.0 - (1.0 - u) * (1.0 - u)),
        0.0,
    )
}

/// How much the star shells light the sea at `at` (0..1; the simulation's
/// `asw::AswState::illumination` from the captured flares).
pub fn flare_light(view: &CombatView, at: DVec3) -> f64 {
    use opensh_sim::asw::{FLARE_LIGHT, FLARE_RADIUS};
    view.flares
        .iter()
        .filter(|f| f.left > 0.0)
        .map(|f| {
            let d = (f.position.x - at.x).hypot(f.position.z - at.z);
            FLARE_LIGHT * (1.0 - d / FLARE_RADIUS).max(0.0)
        })
        .fold(0.0, f64::max)
}

/// Lights the scene round `at` with the star shells: the ambient (sky and ground colours)
/// raised to at least the flares' warm light (`lighting` stays as it is without flares).
pub fn light_by_flares(lighting: &mut opensh_render::Lighting, view: &CombatView, at: DVec3) {
    let k = flare_light(view, at) as f32;
    if k <= 0.0 {
        return;
    }
    let lit = FLARE_COLOUR * FLARE_AMBIENT * k;
    lighting.sky_color = lighting.sky_color.max(lit);
    lighting.ground_color = lighting.ground_color.max(lit * 0.6);
}

/// A simulation gun mount and its target (every unit's mounts, in mount order), captured
/// with the combat view ([`CombatView`]).
#[derive(Debug, Clone, PartialEq)]
pub struct MountTarget {
    /// The unit carrying it.
    pub unit: UnitId,
    /// The gun (its name matches the model's turret; its range table gives the elevation).
    pub gun: Arc<GunParams>,
    /// The unit it is laid on, if any.
    pub target: Option<UnitId>,
}

/// Every unit's mounts with their targets.
pub fn mount_targets(state: &SimState) -> Vec<MountTarget> {
    state
        .ids()
        .flat_map(|id| {
            state.guns.mounts(id).iter().map(move |m| MountTarget {
                unit: id,
                gun: m.gun.clone(),
                target: m.target(),
            })
        })
        .collect()
}

/// A land site's gun and its target (every site's guns, in gun order), captured with the
/// combat view: the simulation keeps a site's guns by name only, so the gun is the
/// library's of that name (a stand-in of its role and name without one).
#[derive(Debug, Clone, PartialEq)]
pub struct SiteMount {
    /// The site (index in `LandState::sites`).
    pub site: u32,
    /// The gun (its name matches the model's turret; its range table gives the elevation).
    pub gun: Arc<GunParams>,
    /// The boat it fires at, if any.
    pub target: Option<UnitId>,
}

/// Every land site's guns with their targets (the site's).
pub fn site_mounts(state: &SimState) -> Vec<SiteMount> {
    let lib = state.guns.library.as_deref();
    state
        .land
        .active()
        .flat_map(|(i, s)| {
            let target = s.target.filter(|_| s.in_action()).map(UnitId);
            s.guns.iter().map(move |g| {
                let gun = lib
                    .and_then(|l| l.guns.get(&g.name.to_ascii_lowercase()))
                    .cloned()
                    .unwrap_or_else(|| {
                        let stand_in = if g.anti_aircraft {
                            GunParams::stand_in_flak()
                        } else {
                            GunParams::stand_in_deck_gun()
                        };
                        Arc::new(GunParams {
                            name: g.name.clone(),
                            role: if g.anti_aircraft {
                                GunRole::AntiAircraft
                            } else {
                                GunRole::Surface
                            },
                            ..stand_in
                        })
                    });
                SiteMount {
                    site: i as u32,
                    gun,
                    target,
                }
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::Tick;

    fn gun(name: &str, role: GunRole) -> GunParams {
        GunParams {
            name: name.into(),
            role,
            ..GunParams::stand_in_deck_gun()
        }
    }

    #[test]
    fn calibres_from_names() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(near(
            calibre_of(&gun("88mm_UDeck_Gun_High", GunRole::Surface)),
            0.088
        ));
        assert!(near(
            calibre_of(&gun("2cm_Flak", GunRole::AntiAircraft)),
            0.02
        ));
        assert!(near(
            calibre_of(&gun("4inch_gun", GunRole::Surface)),
            0.1016
        ));
        assert!(near(
            calibre_of(&gun("DeckGun", GunRole::AntiAircraft)),
            AA_CALIBRE
        ));
    }

    #[test]
    fn events_become_bursts_and_end() {
        let snap = Snapshot {
            tick: Tick(0),
            units: vec![UnitView::default()],
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            sea_scale: Default::default(),
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
        };
        let mut t = CombatTracker::default();
        let ev = |tick: u64, kind| SimEvent {
            tick: Tick(tick),
            kind,
        };
        t.on_events(
            &[
                ev(
                    20,
                    SimEventKind::GunFired {
                        unit: UnitId(0),
                        mount: 0,
                        position: DVec3::ZERO,
                        target: None,
                        time: 2.0,
                    },
                ),
                ev(
                    60,
                    SimEventKind::ShellBurst {
                        position: DVec3::new(0.0, 0.0, -1500.0),
                        air: false,
                    },
                ),
            ],
            &snap,
        );
        let view = CombatView::default();
        let input = |time| CombatInput {
            time,
            units: &snap.units,
            poses: &[],
            origin: DVec3::ZERO,
            sea: None,
            wind: DVec2::ZERO,
            view: &view,
            props: &[],
            charges: &[],
            modelled: &|_| false,
        };
        let b = t.build(&input(3.5));
        assert_eq!(b.flashes.len(), 1);
        assert_eq!(b.bursts.len(), 1);
        assert_eq!(b.bursts[0].kind, BurstKind::Splash);
        t.observe(&view, 100.0);
        assert_eq!(t.running(), 0);
    }

    #[test]
    fn flak_and_aircraft_show_the_data_effects() {
        use opensh_app::air_effects::{AircraftEffects, AircraftTrail};
        use opensh_render::DataEffectId;
        let plane = UnitView {
            kind: UnitKind::Aircraft,
            ..UnitView::default()
        };
        let snap = Snapshot {
            tick: Tick(0),
            units: vec![plane],
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            sea_scale: Default::default(),
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
        };
        let roles = opensh_app::data_effects::WeaponEffects {
            flak: vec![(0.02, DataEffectId(1))],
            aircraft: AircraftEffects {
                trails: vec![AircraftTrail {
                    damage: 0.2,
                    effect: DataEffectId(2),
                    burning: false,
                }],
                splinter: Some((0.7, DataEffectId(3))),
                crash: Some(DataEffectId(4)),
            },
            ..Default::default()
        };
        let mut t = CombatTracker::default();
        t.set_data_effects(roles, vec![5.0; 5]);
        let ev = |tick: u64, kind| SimEvent {
            tick: Tick(tick),
            kind,
        };
        let unit = UnitId(0);
        t.on_events(
            &[
                ev(
                    10,
                    SimEventKind::ShellBurst {
                        position: DVec3::new(0.0, 300.0, -1500.0),
                        air: true,
                    },
                ),
                ev(11, SimEventKind::AircraftDamaged { unit, health: 0.5 }),
                ev(12, SimEventKind::AircraftDamaged { unit, health: 0.2 }),
                ev(
                    13,
                    SimEventKind::AircraftCrashed {
                        unit,
                        position: DVec3::ZERO,
                    },
                ),
            ],
            &snap,
        );
        let view = CombatView::default();
        let at = |integrity: f64| {
            let units = [UnitView {
                integrity,
                ..snap.units[0].clone()
            }];
            let poses = [UnitPose {
                position: DVec3::new(0.0, 200.0, 0.0),
                ..UnitPose::of(&units[0])
            }];
            t.build(&CombatInput {
                time: 2.0,
                units: &units,
                poses: &poses,
                origin: DVec3::ZERO,
                sea: None,
                wind: DVec2::ZERO,
                view: &view,
                props: &[],
                charges: &[],
                modelled: &|_| false,
            })
        };
        let b = at(0.9);
        // The flak burst shows its round's effect; the splinter burst came once, when the
        // damage passed 70 %.
        let effects: Vec<_> = b.bursts.iter().map(|b| b.effect).collect();
        assert_eq!(effects, vec![Some(DataEffectId(1)), Some(DataEffectId(3))]);
        assert_eq!(b.crashes[0].effect, Some(DataEffectId(4)));
        // Below the zones' first start no trail; past it the data's.
        assert!(b.trails.is_empty());
        assert_eq!(at(0.7).trails[0].effect, Some(DataEffectId(2)));
    }

    #[test]
    fn flashes_and_rounds_start_at_the_placed_muzzle() {
        let snap = Snapshot {
            tick: Tick(0),
            units: vec![UnitView::default()],
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            sea_scale: Default::default(),
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
        };
        let fired = |tick: u64| SimEvent {
            tick: Tick(tick),
            kind: SimEventKind::GunFired {
                unit: UnitId(0),
                mount: 1,
                position: DVec3::new(0.0, 4.0, 0.0),
                target: None,
                time: 2.0,
            },
        };
        let shell = ShellView {
            shooter: Shooter::Unit(UnitId(0)),
            mount: 1,
            origin: DVec3::new(0.0, 4.0, 0.0),
            end: DVec3::new(0.0, 0.0, -1500.0),
            fired: Tick(20).seconds(),
            impact: 30.0,
            calibre: 0.088,
            tracer: false,
        };
        let view = CombatView {
            shells: vec![shell],
            ..CombatView::default()
        };
        let mut t = CombatTracker::default();
        t.observe(&view, 0.0);
        t.on_events(&[fired(20), fired(40)], &snap);
        // Only the deck gun (unit 0, mount 1) has a muzzle: 10 m forward, a barrel per shot.
        t.place_flashes(|u, m, shot| {
            (u == Shooter::Unit(UnitId(0)) && m == 1).then(|| {
                (
                    DVec3::new(f64::from(shot), 2.6, -10.0),
                    DVec3::new(0.0, 0.1, -1.0),
                )
            })
        });
        // Placed once: a later pose does not move the flash (nor its smoke).
        t.place_flashes(|_, _, _| Some((DVec3::splat(99.0), DVec3::X)));
        let b = t.build(&CombatInput {
            time: 2.0,
            units: &snap.units,
            poses: &[],
            origin: DVec3::ZERO,
            sea: None,
            wind: DVec2::ZERO,
            view: &view,
            props: &[],
            charges: &[],
            modelled: &|_| false,
        });
        assert_eq!(b.flashes.len(), 2);
        assert_eq!(b.flashes[0].position, Vec3::new(0.0, 2.6, -10.0));
        assert_eq!(b.flashes[1].position, Vec3::new(1.0, 2.6, -10.0));
        assert_eq!(b.flashes[0].direction, Vec3::new(0.0, 0.1, -1.0));
        assert_eq!(b.shells[0].origin, Vec3::new(0.0, 2.6, -10.0));
    }
}
