//! What the game plays when: simulation events → sound-table names, where the listener is,
//! the mixer environment, engine curves and the ambience beds (hull creaks:
//! `opensh_audio::creaks`)
//! (`documentation/audio.md` "Event → sound", `documentation/game/sound.md` "Sound"). Pure
//! functions; [`crate::audio`] plays the results.
//!
//! The thresholds and curves here are ours (marked *our choice*): the data gives the sound
//! names, files, loop flags, volumes and radii, not when the original plays them.

use glam::DVec3;
use opensh_audio::Environment;
use opensh_audio::spatial::{SPEED_OF_SOUND_AIR, SPEED_OF_SOUND_WATER};
use opensh_sim::{Command, EngineOrder, SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};

use crate::unit_sounds::Listening;

/// A depth charge closer than this to the boat is heard through the hull as the near
/// "interior" blast (metres, *our choice*).
pub const NEAR_CHARGE: f64 = 300.0;
/// A depth charge deeper than this uses the deep-water blast (metres, *our choice*).
pub const DEEP_CHARGE: f64 = 60.0;
/// Seconds a sunk ship's sinking noise plays (*our choice*).
pub const SINKING_SECONDS: f64 = 45.0;

/// Interior damage sounds on hits (3D, 2-30 m: placed in the hull).
const HIT_SOUNDS: [&str; 6] = [
    "Interior.PipeBreak",
    "Interior.PipeSteamBreak",
    "Interior.GlassBreak1",
    "Interior.GlassBreak2",
    "Interior.GlassBreak3",
    "Interior.GlassBreak4",
];
/// Electric sparks when a system is damaged.
const SPARK_SOUNDS: [&str; 2] = ["Interior.ElectricSparkPanou", "Interior.ElectricSparkCutie"];

/// One sound to start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cue {
    /// Sound-table name.
    pub sound: &'static str,
    /// Where (mission frame); `None` plays at the listener.
    pub at: Option<DVec3>,
    /// Heard inside the hull: not low-passed by the hull (`PlayParams::exterior`).
    pub interior: bool,
    /// Start delay, seconds.
    pub delay: f32,
    /// What makes the sound, for the one-shot limits (`opensh_audio::limit`): a gun mount
    /// ([`mount_source`]); `None` for sounds without a repeating source.
    pub source: Option<u64>,
    /// Rings on: loops for this long (seconds from its start) and is then stopped; `None`
    /// plays as the table has it.
    pub ring: Option<f32>,
}

impl Cue {
    fn at(sound: &'static str, at: DVec3) -> Self {
        Self {
            sound,
            at: Some(at),
            interior: false,
            delay: 0.0,
            source: None,
            ring: None,
        }
    }

    fn inside(sound: &'static str, at: Option<DVec3>) -> Self {
        Self {
            sound,
            at,
            interior: true,
            delay: 0.0,
            source: None,
            ring: None,
        }
    }

    fn after(self, delay: f32) -> Self {
        Self { delay, ..self }
    }

    fn ringing(self, seconds: f32) -> Self {
        Self {
            ring: Some(seconds),
            ..self
        }
    }
}

/// What the mapping needs to know besides the event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CueContext {
    /// The player's boat and its position.
    pub player: Option<(UnitId, DVec3)>,
    /// Where the listener is.
    pub listening: Listening,
    /// A random number (picks among variants; seeded by the caller).
    pub pick: u32,
}

impl CueContext {
    fn is_player(&self, id: UnitId) -> bool {
        self.player.is_some_and(|(p, _)| p == id)
    }

    /// A point in the boat's hull a few metres from its reference point.
    fn in_hull(&self) -> Option<DVec3> {
        let (_, at) = self.player?;
        let along = f64::from(self.pick % 21) - 10.0;
        Some(at + DVec3::new(0.0, 4.0, along))
    }
}

fn unit_position(snap: &Snapshot, id: UnitId) -> Option<DVec3> {
    snap.units
        .get(id.index())
        .filter(|u| u.id == id)
        .map(|u| u.position)
}

/// The one-shot sounds of an event.
pub fn event_cues(event: &SimEvent, snap: &Snapshot, ctx: &CueContext) -> Vec<Cue> {
    let inside = ctx.listening == Listening::Interior;
    match &event.kind {
        SimEventKind::TorpedoFired { shooter, .. } => match unit_position(snap, *shooter) {
            // The tube door, then the launch (the table's `TorpDoor` / `TorpPush`).
            Some(at) if ctx.is_player(*shooter) => vec![
                Cue {
                    interior: inside,
                    ..Cue::at("Submarine.TorpDoor", at)
                },
                Cue {
                    interior: inside,
                    ..Cue::at("Submarine.TorpPush", at)
                }
                .after(0.8),
            ],
            Some(at) => vec![Cue::at("Submarine.TorpPush", at)],
            None => Vec::new(),
        },
        SimEventKind::TorpedoHit { position, .. } => {
            vec![Cue::at(
                "Particles.P11_@ref_torp_great_explosion",
                *position,
            )]
        }
        SimEventKind::TorpedoDud { torpedo, target } => unit_position(snap, *torpedo)
            .or_else(|| unit_position(snap, *target))
            .map(|at| Cue::at("Torpedo.Dud", at))
            .into_iter()
            .collect(),
        SimEventKind::DepthChargeDetonated { position, .. } => {
            vec![charge_cue(*position, ctx)]
        }
        // A mine goes off under water like a charge (the data has no mine sound).
        SimEventKind::MineDetonated { position, .. } => vec![charge_cue(*position, ctx)],
        // The net's scrape on the hull: inside or outside (`Collisions` group).
        SimEventKind::NetContact { unit, position, .. } => {
            let inside = ctx.is_player(*unit) && ctx.listening == Listening::Interior;
            vec![Cue {
                interior: inside,
                ..Cue::at(
                    if inside {
                        "Collisions.AntiSubmarineNet_int"
                    } else {
                        "Collisions.AntiSubmarineNet_ext"
                    },
                    *position,
                )
            }]
        }
        SimEventKind::Damaged { unit, .. } if ctx.is_player(*unit) => {
            let a = HIT_SOUNDS[ctx.pick as usize % HIT_SOUNDS.len()];
            let b = HIT_SOUNDS[(ctx.pick as usize / 7 + 3) % HIT_SOUNDS.len()];
            vec![
                Cue::inside(a, ctx.in_hull()),
                Cue::inside(b, ctx.in_hull()).after(0.4),
            ]
        }
        SimEventKind::SystemDamaged { unit, .. } if ctx.is_player(*unit) => {
            let s = SPARK_SOUNDS[ctx.pick as usize % SPARK_SOUNDS.len()];
            vec![Cue::inside(s, ctx.in_hull()).after(0.2)]
        }
        SimEventKind::Leak { unit, .. } if ctx.is_player(*unit) => {
            vec![Cue::inside("Interior.PipeBreak", ctx.in_hull()).after(0.6)]
        }
        // The escort's ping; through the hull ("coat") when submerged.
        SimEventKind::Pinged { target, .. } if ctx.is_player(*target) => {
            let submerged = ctx.player.is_some_and(|(_, p)| p.y < -2.0);
            let mut cues = vec![Cue::inside("Sonar.Ping", None)];
            if submerged {
                cues.push(Cue::inside("Sonar.Ping_Coat", None).after(0.35));
            }
            cues
        }
        // The player's own ping returned an echo.
        SimEventKind::SonarEcho { observer, .. } if ctx.is_player(*observer) => {
            vec![Cue::inside("Sonar.Ping", None)]
        }
        SimEventKind::GunFired {
            unit,
            mount,
            position,
            target,
            ..
        } => vec![Cue {
            source: Some(mount_source(*unit, *mount)),
            ..Cue::at(gun_sound(snap, *unit, *target), *position)
        }],
        SimEventKind::ShellBurst { position, air } => vec![Cue::at(
            if *air {
                "Particles.P19_@AAGun_explosion"
            } else {
                "Particles.P08_&Shell_water_explosion"
            },
            *position,
        )],
        SimEventKind::ShellHit {
            target, position, ..
        } => {
            let aircraft = unit_kind(snap, *target) == Some(UnitKind::Aircraft);
            let sound = if aircraft {
                "Particles.P06_#SmlSplinter_explosion"
            } else {
                "Particles.P10_#Shell_fire_explosion"
            };
            let inside = ctx.is_player(*target) && ctx.listening == Listening::Interior;
            vec![Cue {
                interior: inside,
                ..Cue::at(sound, *position)
            }]
        }
        // A round striking a land site, and the site blowing up (no land sound in the
        // data: the shell's and the splinter explosion's).
        SimEventKind::LandSiteHit { position, .. } => {
            vec![Cue::at("Particles.P10_#Shell_fire_explosion", *position)]
        }
        SimEventKind::LandSiteDestroyed { position, .. } => {
            vec![Cue::at(
                "Particles.P13_#Plane_splinter_explosion",
                *position,
            )]
        }
        SimEventKind::StoreHit { position, .. } => {
            vec![Cue::at("Particles.P17_@ref_bomb_explosion", *position)]
        }
        SimEventKind::AircraftDestroyed { unit, .. } => unit_position(snap, *unit)
            .map(|at| Cue::at("Particles.P13_#Plane_splinter_explosion", at))
            .into_iter()
            .collect(),
        SimEventKind::AircraftCrashed { position, .. } => vec![Cue::at(
            "Particles.P12_#Plane_splinter_explosion_on_water",
            *position,
        )],
        _ => Vec::new(),
    }
}

fn unit_kind(snap: &Snapshot, id: UnitId) -> Option<UnitKind> {
    snap.units
        .get(id.index())
        .filter(|u| u.id == id)
        .map(|u| u.kind)
}

/// The one-shot source key of a unit's gun mount.
pub fn mount_source(unit: UnitId, mount: u8) -> u64 {
    (u64::from(unit.0) << 8) | u64::from(mount)
}

/// What the game knows of a gun that fired (the game's combat view collects them per publish).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GunReport {
    /// The gun's muzzle effect (`opensh_sim::guns::GunParams::muzzle_effect`, *data*).
    pub effect: Option<String>,
    /// Bore, metres.
    pub calibre: f32,
}

/// The sound table's reports of the particle effects: effect node name (`$Gun_muzzle_flash`)
/// → table name (`Particles.P09_$Gun_muzzle_flash`). The table names its effect sounds
/// `Particles.P<nn>_<effect>` (*data*: the three muzzle reports of every set, GWX's
/// `P27_$MGunBr_muzzle_flash`, the mods' air-raid siren); `_hyd` and other suffixed
/// variants are separate records and are not matched.
pub fn particle_sounds<'a>(
    names: impl IntoIterator<Item = &'a str>,
) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for name in names {
        let Some(rest) = name.strip_prefix("Particles.P") else {
            continue;
        };
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let Some(effect) = rest[digits..].strip_prefix('_') else {
            continue;
        };
        if digits > 0 && !effect.is_empty() {
            out.entry(effect.to_ascii_lowercase())
                .or_insert_with(|| name.to_string());
        }
    }
    out
}

/// The report of a gun by its bore when its effect has no sound (*our choice*, the bands of
/// the data's own links: light flak up to 40 mm links the machine-gun flash, 3- to 6-inch
/// guns the gun flash, heavier guns the big one).
pub fn calibre_sound(calibre: f32) -> &'static str {
    if calibre < 0.045 {
        "Particles.P02_$MGun_muzzle_flash"
    } else if calibre < 0.16 {
        "Particles.P09_$Gun_muzzle_flash"
    } else {
        "Particles.P03_$Big_muzzle_flash"
    }
}

/// The report of a gun that fired: the table's sound of its muzzle effect (`sounds`:
/// [`particle_sounds`]), else by its bore ([`calibre_sound`]).
pub fn report_sound<'a>(
    report: &GunReport,
    sounds: &'a std::collections::HashMap<String, String>,
) -> &'a str {
    report
        .effect
        .as_ref()
        .and_then(|e| sounds.get(&e.to_ascii_lowercase()))
        .map_or(calibre_sound(report.calibre), String::as_str)
}

/// The report of a gun firing when the game does not know the gun (no
/// [`GunReport`]; *our choice*): aircraft guns and guns firing at aircraft (light flak)
/// the machine-gun report, a boat's deck gun the gun report, a ship's guns the big gun's.
pub fn gun_sound(snap: &Snapshot, shooter: UnitId, target: Option<UnitId>) -> &'static str {
    let at_aircraft = target.and_then(|t| unit_kind(snap, t)) == Some(UnitKind::Aircraft);
    match unit_kind(snap, shooter) {
        Some(UnitKind::Aircraft) => "Particles.P02_$MGun_muzzle_flash",
        _ if at_aircraft => "Particles.P02_$MGun_muzzle_flash",
        Some(UnitKind::Submarine) => "Particles.P09_$Gun_muzzle_flash",
        _ => "Particles.P03_$Big_muzzle_flash",
    }
}

/// The blast of a depth charge: the near interior version when the listener is in the boat
/// and the charge is close, the deep-water version for deep or distant ones heard inside,
/// else the outside blast.
pub fn charge_cue(position: DVec3, ctx: &CueContext) -> Cue {
    let deep = -position.y > DEEP_CHARGE;
    let distance = ctx
        .player
        .map_or(f64::INFINITY, |(_, p)| (p - position).length());
    if ctx.listening == Listening::Interior {
        if distance < NEAR_CHARGE {
            Cue::inside("Particles.P05_DepthCharge_Explosion_int", Some(position))
        } else {
            Cue::at("Particles.P14_@Depthcharge_deepwater", position)
        }
    } else if deep {
        Cue::at("Particles.P14_@Depthcharge_deepwater", position)
    } else {
        Cue::at("Particles.P05_@Depthcharge_explosion", position)
    }
}

/// Where the camera is, as far as sound goes (the game maps its view modes to this).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vantage {
    /// Inside the hull at a station: a periscope, or a station screen covering the view
    /// (maps, TDC, crew screen).
    Station,
    /// On the boat's deck: the bridge, the UZO, the guns.
    Deck,
    /// An outside camera (external, free, ship camera).
    Outside,
}

/// Where the listener is: inside the hull at a station, on the deck, or an outside camera
/// above or below the water (`eye_y`: camera height in metres, sea level 0).
pub fn listening(vantage: Vantage, eye_y: f64) -> Listening {
    match vantage {
        Vantage::Station => Listening::Interior,
        _ if eye_y < 0.0 => Listening::BelowWater,
        Vantage::Outside => Listening::AboveWater,
        Vantage::Deck => Listening::Deck,
    }
}

/// The mixer environment for a listening place (*our choice* of cut-offs and gains).
pub fn environment(l: Listening) -> Environment {
    match l {
        Listening::AboveWater | Listening::Deck => Environment::default(),
        Listening::BelowWater => Environment {
            exterior_cutoff_hz: 1200.0,
            exterior_gain: 0.8,
            speed_of_sound: SPEED_OF_SOUND_WATER,
        },
        Listening::Interior => Environment {
            exterior_cutoff_hz: 800.0,
            exterior_gain: 0.55,
            speed_of_sound: SPEED_OF_SOUND_AIR,
        },
    }
}

/// Another ship's engine loop pitch and volume factors for a revolutions share 0..1 (*our
/// choice*: pitch 0.7 → 1.15, volume 0.55 → 1; the own boat: [`OwnBoat::mix`]).
pub fn engine_curve(rpm: f32) -> (f32, f32) {
    let r = rpm.clamp(0.0, 1.0);
    (0.7 + 0.45 * r, 0.55 + 0.45 * r)
}

/// Propeller and wake volume for a speed share 0..1 (silent when stopped).
pub fn speed_volume(share: f32) -> f32 {
    share.clamp(0.0, 1.0).sqrt()
}

// The own boat's engine, screws, wake and wave lap (the observer, 2026-12-13;
// `notes/observed/presentation/engine-sounds.md`).

/// Relative engine pitch at the slowest ahead step (Ahead Slow, the telegraph's 0.40 of
/// full revolutions): about 2/3 of the recorded pitch (the observer, 2026-12-13).
pub const DEAD_SLOW_PITCH: f32 = 0.67;
/// Engine and screws volume at a crawl and at full revolutions (the observer, 2026-12-13:
/// about 90 % and 98 %).
pub const ENGINE_VOLUME_CRAWL: f32 = 0.90;
/// See [`ENGINE_VOLUME_CRAWL`].
pub const ENGINE_VOLUME_FULL: f32 = 0.98;
/// Below this many shaft revolutions per minute the engine and screws cut out (the observer:
/// "a few rpm"; 3 is *our choice*).
pub const ENGINE_CUTOUT_RPM: f32 = 3.0;
/// Rated revolutions assumed for a plant whose `.sim` gives none, only for the cut-out
/// and the lap (*our choice*).
pub const FALLBACK_RATED_RPM: f32 = 300.0;
/// Every own-boat loop heard from inside the hull: muffled, at this volume (the observer).
pub const INTERIOR_VOLUME: f32 = 0.86;
/// How muffled the own boat is from inside the hull: the voice's occlusion 0..1 (its
/// low-pass; *our choice*; the occlusion's own gain is made up so the net is
/// [`INTERIOR_VOLUME`]).
pub const INTERIOR_OCCLUSION: f32 = 0.5;
/// The underwater diesel loop is "slightly softer" (the observer); 0.9 is *our choice*.
pub const DIESEL_UNDERWATER_VOLUME: f32 = 0.9;
/// The wake is gone at this keel depth (gauge, m; the observer: "gone by ~6 m").
pub const WAKE_GONE_DEPTH: f64 = 6.0;
/// Wave lap: lying still (under this many shaft rpm) ...
pub const LAP_MAX_RPM: f32 = 5.0;
/// ... and shallower than this keel depth (gauge, m) (the observer: ~5 rpm, ~7 m).
pub const LAP_MAX_DEPTH: f64 = 7.0;
/// The engine loops switch (diesels ↔ motors, or the camera crossing the surface) at once:
/// this fade in and out only avoids a click (s).
pub const ENGINE_SWITCH_FADE: f32 = 0.02;

/// Relative engine pitch at twice the rated revolutions (the observer, 2026-12-13: about
/// 1.45; a boat seldom runs much past her rating, so it is rarely heard).
pub const DOUBLE_RATED_PITCH: f32 = 1.45;
/// Highest revolutions share the pitch follows (twice rated; beyond it the pitch holds).
pub const PITCH_MAX_SHARE: f32 = 2.0;

/// Relative engine pitch for revolutions as a share of the engine's rated revolutions
/// (ahead and astern alike): [`DEAD_SLOW_PITCH`] at Ahead Slow (0.40) and below (the idle
/// floor: winding down the note falls to about 2/3 and holds there until the engine cuts
/// out, the observer, 2026-12-14), exactly 1 at full rated revolutions,
/// [`DOUBLE_RATED_PITCH`] at twice them. The shape is *our choice*: straight lines through
/// those points (0.45 + 0.55 × share up to the rating, then 0.45 more per rating), held past
/// twice rated.
pub fn engine_pitch(share: f32) -> f32 {
    let slow = opensh_sim::physics::Telegraph::STOCK.fraction(EngineOrder::Slow) as f32;
    let share = share.abs().min(PITCH_MAX_SHARE);
    if share > 1.0 {
        return 1.0 + (DOUBLE_RATED_PITCH - 1.0) * (share - 1.0);
    }
    let slope = (1.0 - DEAD_SLOW_PITCH) / (1.0 - slow);
    (1.0 - slope * (1.0 - share)).max(DEAD_SLOW_PITCH)
}

/// Engine (and screws) volume factor for revolutions `share` of rated, `rpm` per minute
/// now: [`ENGINE_VOLUME_CRAWL`] → [`ENGINE_VOLUME_FULL`] with the share, 0 below
/// [`ENGINE_CUTOUT_RPM`].
pub fn engine_volume(share: f32, rpm: f32) -> f32 {
    if rpm < ENGINE_CUTOUT_RPM {
        return 0.0;
    }
    let s = share.clamp(0.0, 1.0);
    ENGINE_VOLUME_CRAWL + (ENGINE_VOLUME_FULL - ENGINE_VOLUME_CRAWL) * s
}

/// The own boat's looping sounds (by the sound-table name's last part).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnLoop {
    /// The diesels heard outside above water or on the bridge (`…DieselEx`).
    DieselEx,
    /// The diesels heard from a camera under water (`…DieselUw`).
    DieselUw,
    /// The electric motors (`…ElectricEx`).
    ElectricEx,
    /// An engine loop that is neither (a ship as the player's unit): always the plant.
    Engine,
    /// The screws (`…Propeller`).
    Propeller,
    /// Bow wave and wake (`…Shipwake`).
    Wake,
    /// Waves slapping the hull (`…WaveLap`).
    WaveLap,
    /// Anything else: silent as a loop.
    Other,
}

impl OwnLoop {
    /// From a sound-table record name.
    pub fn of(name: &str) -> Self {
        let last = name.rsplit('.').next().unwrap_or(name).to_ascii_lowercase();
        if last.starts_with("dieseluw") {
            Self::DieselUw
        } else if last.starts_with("diesel") {
            Self::DieselEx
        } else if last.starts_with("electric") {
            Self::ElectricEx
        } else if last.contains("engine") {
            Self::Engine
        } else if last.contains("propeller") {
            Self::Propeller
        } else if last.contains("wake") {
            Self::Wake
        } else if last.contains("wavelap") {
            Self::WaveLap
        } else {
            Self::Other
        }
    }

    /// An engine loop (they switch at once: [`ENGINE_SWITCH_FADE`]).
    pub fn is_engine(self) -> bool {
        matches!(
            self,
            Self::DieselEx | Self::DieselUw | Self::ElectricEx | Self::Engine
        )
    }
}

/// What the own boat's loops follow at one look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OwnBoat {
    /// A submarine (diesels and motors); false: a ship, whose engine loop is its plant.
    pub submarine: bool,
    /// The diesels drive (the simulation's engine state); false: the electric motors.
    pub on_diesels: bool,
    /// Shaft revolutions as a share of the driving plant's rated revolutions, 0 and up.
    pub shaft_share: f32,
    /// Shaft revolutions per minute now.
    pub shaft_rpm: f32,
    /// Keel depth (the gauge, m).
    pub keel_depth: f64,
    /// Keel depth surfaced in calm water (the draught; the gauge's zero).
    pub surfaced_keel: f64,
    /// Keel depth at which the whole hull, tower included, is under.
    pub hull_under: f64,
    /// Speed through the water as a share of the plant's flank speed (wake volume).
    pub speed_share: f32,
}

impl OwnBoat {
    /// From the player's view and the boat's speed (m/s).
    pub fn of(p: &opensh_sim::snapshot::PlayerView, speed: f64) -> Self {
        let rated = if p.rated_rpm > 0.0 {
            p.rated_rpm
        } else {
            f64::from(FALLBACK_RATED_RPM)
        };
        let max = if p.surfaced {
            p.max_speed_surfaced
        } else {
            p.max_speed_submerged
        };
        let submarine = p.hull_under_depth > 0.0;
        Self {
            submarine,
            on_diesels: p.on_diesels,
            shaft_share: p.shaft_share.abs() as f32,
            shaft_rpm: (p.shaft_share.abs() * rated) as f32,
            keel_depth: if submarine { p.keel_depth } else { 0.0 },
            surfaced_keel: p.depths.keel,
            hull_under: p.hull_under_depth,
            speed_share: (speed.abs() / max.max(1.0)) as f32,
        }
    }

    /// Share of the hull still above the water, 1 surfaced → 0 once the tower is under
    /// (linear in the keel depth; ships 1).
    pub fn above_water(&self) -> f32 {
        if !self.submarine || self.hull_under <= self.surfaced_keel {
            return 1.0;
        }
        ((self.hull_under - self.keel_depth) / (self.hull_under - self.surfaced_keel))
            .clamp(0.0, 1.0) as f32
    }

    /// The wake's depth factor: 1 surfaced → 0 at [`WAKE_GONE_DEPTH`] (at least 1 m below
    /// the surfaced keel, for a boat of deeper draught; *our choice*).
    pub fn wake_depth(&self) -> f32 {
        if !self.submarine {
            return 1.0;
        }
        let gone = WAKE_GONE_DEPTH.max(self.surfaced_keel + 1.0);
        ((gone - self.keel_depth) / (gone - self.surfaced_keel).max(0.1)).clamp(0.0, 1.0) as f32
    }

    /// The wave lap's volume: lying still (under [`LAP_MAX_RPM`]) and shallower than
    /// [`LAP_MAX_DEPTH`] (at least 2 m below the surfaced keel), louder the shallower (1
    /// surfaced → 0 at that depth; *our choice* of shape); 0 otherwise.
    pub fn lap(&self) -> f32 {
        let limit = LAP_MAX_DEPTH.max(self.surfaced_keel + 2.0);
        if self.shaft_rpm >= LAP_MAX_RPM || self.keel_depth >= limit {
            return 0.0;
        }
        ((limit - self.keel_depth) / (limit - self.surfaced_keel).max(0.1)).clamp(0.0, 1.0) as f32
    }

    /// The engine loop that sounds for a listening place: one at a time.
    pub fn engine_loop(&self, at: Listening) -> OwnLoop {
        match (self.submarine, self.on_diesels, at) {
            (false, ..) => OwnLoop::Engine,
            (true, true, Listening::BelowWater) => OwnLoop::DieselUw,
            (true, true, _) => OwnLoop::DieselEx,
            (true, false, _) => OwnLoop::ElectricEx,
        }
    }

    /// The engine loop's place factor: inside [`INTERIOR_VOLUME`]; outside above water
    /// fading with the hull going under ([`Self::above_water`]); outside under water the
    /// diesels [`DIESEL_UNDERWATER_VOLUME`], the motors in full.
    fn engine_place(&self, at: Listening) -> f32 {
        match (at, self.engine_loop(at)) {
            (Listening::Interior, _) => INTERIOR_VOLUME,
            (Listening::AboveWater | Listening::Deck, _) => self.above_water(),
            (Listening::BelowWater, OwnLoop::DieselUw) => DIESEL_UNDERWATER_VOLUME,
            (Listening::BelowWater, _) => 1.0,
        }
    }

    /// Volume and pitch factors (on the table's) of one own-boat loop heard from `at`.
    /// The engine loop chosen by [`Self::engine_loop`] and the screws share the pitch and
    /// volume of the revolutions; the other engine loops are silent.
    pub fn mix(&self, which: OwnLoop, at: Listening) -> (f32, f32) {
        let pitch = engine_pitch(self.shaft_share);
        let engine = engine_volume(self.shaft_share, self.shaft_rpm) * self.engine_place(at);
        let inside = if at == Listening::Interior {
            INTERIOR_VOLUME
        } else {
            1.0
        };
        match which {
            OwnLoop::DieselEx | OwnLoop::DieselUw | OwnLoop::ElectricEx | OwnLoop::Engine => {
                if which == self.engine_loop(at) {
                    (engine, pitch)
                } else {
                    (0.0, 1.0)
                }
            }
            OwnLoop::Propeller => (engine, pitch),
            OwnLoop::Wake => (
                speed_volume(self.speed_share) * self.wake_depth() * inside,
                1.0,
            ),
            OwnLoop::WaveLap => (self.lap() * inside, 1.0),
            OwnLoop::Other => (0.0, 1.0),
        }
    }
}

// The sound station's headphones (`documentation/game/sound.md`, "Hydrophone station").
// The data gives the sounds (`_hyd` channels, `Ambient.Hydrophone`); how they are mixed
// by bearing is *our choice* (the original's mix is not observed).

/// Half-width of the hydrophone's listening beam (degrees): a contact this far off the
/// dial's bearing is heard at 1/e of the full strength. *Our choice.*
pub const HYDROPHONE_BEAM_DEG: f64 = 12.0;
/// Share of the full strength heard from any other side (the array's side lobes). *Our
/// choice.*
pub const HYDROPHONE_SIDE_LOBE: f32 = 0.05;
/// Off the beam the sound is also muffled: occlusion 1 − e^−(offset / this)² (degrees).
/// *Our choice.*
pub const HYDROPHONE_MUFFLE_DEG: f64 = 25.0;
/// A contact at the edge of the model's range is heard at this share of one beside the
/// boat. *Our choice.*
pub const HYDROPHONE_FAINTEST: f32 = 0.15;
/// The station's own bed (`Ambient.Hydrophone`, the table's hydrophone background) at the
/// headphones' volume.
pub const HYDROPHONE_BED: &str = "Ambient.Hydrophone";

/// One contact's voice in the headphones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HydrophoneMix {
    /// Gain on top of the table's.
    pub gain: f32,
    /// Occlusion 0..1 (the mixer's low-pass, `opensh_audio::spatial::cutoff`).
    pub occlusion: f32,
    /// Pitch factor (faster screws turn faster).
    pub pitch: f32,
}

/// A contact heard `offset` radians off the dial's bearing, `margin` inside the acoustic
/// model's range (`opensh_sim::sensors::acoustic::HydrophoneSignal::margin`: 1 beside the
/// boat, 0 at the edge), moving at `speed_share` of a fast ship (0..1), with the
/// headphones at `volume`: louder and clearer on the beam and the nearer inside the
/// range; muffled off the beam and far out; pitch 0.85 → 1.15 with speed.
pub fn hydrophone_mix(offset: f64, margin: f64, speed_share: f32, volume: f32) -> HydrophoneMix {
    let off = offset.abs().to_degrees();
    let beam = (-(off / HYDROPHONE_BEAM_DEG).powi(2)).exp() as f32;
    let beam = HYDROPHONE_SIDE_LOBE + (1.0 - HYDROPHONE_SIDE_LOBE) * beam;
    let m = margin.clamp(0.0, 1.0) as f32;
    let level = HYDROPHONE_FAINTEST + (1.0 - HYDROPHONE_FAINTEST) * m;
    let muffle = 1.0 - (-(off / HYDROPHONE_MUFFLE_DEG).powi(2)).exp() as f32;
    HydrophoneMix {
        gain: volume.clamp(0.0, 1.0) * level * beam,
        occlusion: (1.0 - (1.0 - muffle) * (1.0 - 0.5 * (1.0 - m))).clamp(0.0, 1.0),
        pitch: 0.85 + 0.3 * speed_share.clamp(0.0, 1.0),
    }
}

/// What sounds in the game's mix, by the headphones' rule ([`heard_on_headphones`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MixLayer {
    /// The own boat's loops: engines, screws, wake and wave lap on the hull.
    OwnBoat,
    /// Other ships', boats' and running torpedoes' 3D loops (engines, screws, wakes).
    UnitLoop,
    /// Aircraft engines.
    AircraftEngine,
    /// A contact's hydrophone sound in the headphones.
    HydrophoneContact,
    /// The background bed (one at a time: above water, under water, interior or the
    /// hydrophone's).
    Bed,
    /// Music.
    Music,
    /// The radio room's gramophone.
    Gramophone,
    /// The crew's voices.
    Speech,
    /// Sonar pings (the enemy's on the hull, the own echo).
    SonarPing,
    /// Other one-shots (explosions, the diving sounds), creaks and sinking ships.
    Other,
}

/// Whether a layer sounds while the player listens on the hydrophone (the observer,
/// 2026-12-15): the own boat's engines and hull splashes, other units' 3D engine noise
/// (their hydrophone sounds are heard instead), aircraft engines, music and the gramophone
/// are muted; the crew's speech goes on (played flat), sonar pings stay audible. What the
/// observer did not name (`Other`) stays as it is (*ours*).
pub fn heard_on_headphones(layer: MixLayer) -> bool {
    !matches!(
        layer,
        MixLayer::OwnBoat
            | MixLayer::UnitLoop
            | MixLayer::AircraftEngine
            | MixLayer::Music
            | MixLayer::Gramophone
    )
}

/// Effects and ambience bus factors at a time compression (*our choice*, like the
/// original's attention rules lowering compression for events: full at 1×, thinned up to
/// 8×, silent above; voice lines stay).
pub fn compression_mix(compression: u32) -> (f32, f32) {
    match compression {
        0 | 1 => (1.0, 1.0),
        2..=8 => (0.6, 0.5),
        _ => (0.0, 0.0),
    }
}

/// The ambience beds for a place and the weather: (table name, volume factor). Wind in m/s,
/// precipitation 0..2 (mission weather).
pub fn beds(l: Listening, wind: f64, precip: i64) -> Vec<(&'static str, f32)> {
    let wind_level = crate::ambience::wind_level(wind);
    let mut v = Vec::new();
    match l {
        Listening::AboveWater | Listening::Deck => {
            v.push(if wind >= 7.0 {
                ("Ambient.OceanSkyline", 1.0)
            } else {
                ("Ambient.OceanSkylineLight", 1.0)
            });
            // In steps from 5 m/s; the gusts move it (`crate::ambience`).
            if wind_level > 0.0 {
                v.push((crate::ambience::WIND_BED, wind_level));
            }
            if precip > 0 {
                let rain = if l == Listening::Deck {
                    "Ambient.RainLocal"
                } else {
                    "Ambient.Rain"
                };
                v.push((rain, (precip as f32 / 2.0).min(1.0)));
            }
        }
        Listening::BelowWater => v.push(("Ambient.Underwater", 1.0)),
        Listening::Interior => v.push(("Ambient.Interior", 1.0)),
    }
    v
}

/// The player's diving state at one look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiveState {
    /// On the surface.
    pub surfaced: bool,
    /// Ordered keel depth.
    pub ordered_depth: f64,
    /// The class's surfaced keel depth (an order at or above it + 1 m is "surface").
    pub surface_depth: f64,
    /// Crash dive in progress.
    pub crash: bool,
}

impl DiveState {
    fn dive_ordered(&self) -> bool {
        self.ordered_depth > self.surface_depth + 1.0
    }

    /// The tanks take water: a dive ordered on the surface, or a crash dive carried out.
    fn flooding(&self) -> bool {
        (self.surfaced && self.dive_ordered()) || self.crash
    }
}

/// The dive sounds for the crew's answer to the player's order `command`
/// (`SimEventKind::OrderAcknowledged`, given in the tick of the key; nothing holds a dive,
/// so the vents open [`opensh_sim::physics::orders::ACK_CRASH`] later). The data's
/// `Submarine.DiveSiren` is the bell (`Submarine Bell.wav`); there is no klaxon. A crash
/// dive (the alarm), surfaced or not: the dive sequence (`Submarine.DiveSequence`) once
/// from the top and the bell together, the bell rung on for [`BELL_RING`] and then cut, the
/// sequence ending by itself. A dive ordered on the surface: the sequence alone (the
/// observer, 2026-12-14, estimated; the normal dive less sure). Each starts after the
/// table's `Delay` (bell 2 s, sequence 3.2 s). `before`: the player's diving state (its
/// surface depth and whether she is surfaced); `at` and `aboard` as for [`dive_cues`].
pub fn order_cues(command: &Command, before: &DiveState, at: DVec3, aboard: bool) -> Vec<Cue> {
    let sound = |name| {
        if aboard {
            Cue::inside(name, None)
        } else {
            Cue::at(name, at)
        }
    };
    match *command {
        Command::CrashDive => vec![
            sound("Submarine.DiveSequence"),
            sound("Submarine.DiveSiren").ringing(BELL_RING),
        ],
        Command::Depth(d) if before.surfaced && d > before.surface_depth + 1.0 => {
            vec![sound("Submarine.DiveSequence")]
        }
        _ => Vec::new(),
    }
}

/// How long the dive alarm's bell rings on a crash dive before it is cut (s; the observer,
/// 2026-12-14, estimated: about 10 s, the 11 s dive sequence running about 1 s longer). The
/// table does not loop the bell (`Loop` 0; one ring of 2.9 s in stock and GWX, 0.7 s in
/// OAE): it is looped for this long.
pub const BELL_RING: f32 = 10.0;

/// The diving and surfacing sounds for a change of state (`before` → `now`) of the boat at
/// `at`: the flooding tanks when the tanks start to take water (a dive ordered on the
/// surface, a crash dive carried out; the dive sequence and the bell before them come with
/// the crew's answer, [`order_cues`]), the dive itself when the boat leaves the surface, blowing tanks
/// when surfacing is ordered submerged, the breaking surface when it arrives. `aboard`: the
/// listener is in the boat or on its bridge (the tank sounds play there; outside they come
/// from the boat). `settled`: the last leaving/reaching of the surface was long enough ago
/// (the boat at the surface line would repeat them).
pub fn dive_cues(
    before: DiveState,
    now: DiveState,
    at: DVec3,
    aboard: bool,
    settled: bool,
) -> Vec<Cue> {
    let mut cues = Vec::new();
    let on_board = |sound| Cue {
        interior: aboard,
        ..Cue::at(sound, at)
    };
    let alarm = |sound| {
        if aboard {
            Cue::inside(sound, None)
        } else {
            Cue::at(sound, at)
        }
    };
    if now.flooding() && !before.flooding() {
        cues.push(alarm("Submarine.TanksFlood").after(TANKS_AFTER_ALARM));
    }
    if before.surfaced && !now.surfaced && settled {
        cues.push(on_board("Submarine.DiveIn"));
    }
    if !now.dive_ordered() && before.dive_ordered() && !now.surfaced {
        cues.push(alarm("Submarine.TanksBlow"));
    }
    if !before.surfaced && now.surfaced && settled {
        cues.push(on_board("Submarine.ToSurface"));
    }
    cues
}

/// The flooding tanks are heard this long after the tanks start to take water (s; *ours*,
/// the bell first).
const TANKS_AFTER_ALARM: f32 = 1.5;

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::Tick;

    fn snap() -> Snapshot {
        Snapshot {
            tick: Tick(0),
            units: vec![opensh_sim::snapshot::UnitView::default()],
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
            sea_scale: Default::default(),
        }
    }

    #[test]
    fn the_hydrophone_hears_best_on_its_bearing() {
        let on = hydrophone_mix(0.0, 0.5, 0.5, 1.0);
        let near = hydrophone_mix(8f64.to_radians(), 0.5, 0.5, 1.0);
        let off = hydrophone_mix(90f64.to_radians(), 0.5, 0.5, 1.0);
        assert!(
            on.gain > near.gain && near.gain > 4.0 * off.gain,
            "{on:?} {near:?} {off:?}"
        );
        assert!(on.occlusion < near.occlusion && near.occlusion < off.occlusion);
        // Nearer inside the range: louder; the volume knob scales it; faster: higher.
        assert!(hydrophone_mix(0.0, 0.9, 0.5, 1.0).gain > on.gain);
        assert!((hydrophone_mix(0.0, 0.5, 0.5, 0.5).gain - 0.5 * on.gain).abs() < 1e-6);
        assert!(hydrophone_mix(0.0, 0.5, 1.0, 1.0).pitch > on.pitch);
        // At the range's edge still faintly heard.
        assert!(hydrophone_mix(0.0, 0.0, 0.0, 1.0).gain > 0.1);
    }

    fn ctx(listening: Listening) -> CueContext {
        CueContext {
            player: Some((UnitId(0), DVec3::new(0.0, -40.0, 0.0))),
            listening,
            pick: 5,
        }
    }

    fn ev(kind: SimEventKind) -> SimEvent {
        SimEvent {
            tick: Tick(0),
            kind,
        }
    }

    fn sounds(c: &[Cue]) -> Vec<&'static str> {
        c.iter().map(|c| c.sound).collect()
    }

    fn names(c: &[Cue]) -> Vec<&str> {
        c.iter().map(|c| c.sound).collect()
    }

    #[test]
    fn guns_shells_and_aircraft() {
        let mut s = snap();
        s.units.push(opensh_sim::snapshot::UnitView {
            id: UnitId(1),
            kind: UnitKind::Aircraft,
            ..Default::default()
        });
        s.units[0].kind = UnitKind::Submarine;
        let c = ctx(Listening::AboveWater);
        let fired = |unit, target| {
            sounds(&event_cues(
                &ev(SimEventKind::GunFired {
                    unit: UnitId(unit),
                    mount: 0,
                    position: DVec3::ZERO,
                    target,
                    time: 1.0,
                }),
                &s,
                &c,
            ))
        };
        assert_eq!(fired(0, None), ["Particles.P09_$Gun_muzzle_flash"]);
        assert_eq!(
            fired(0, Some(UnitId(1))),
            ["Particles.P02_$MGun_muzzle_flash"]
        );
        assert_eq!(
            fired(1, Some(UnitId(0))),
            ["Particles.P02_$MGun_muzzle_flash"]
        );
        let burst = sounds(&event_cues(
            &ev(SimEventKind::ShellBurst {
                position: DVec3::ZERO,
                air: false,
            }),
            &s,
            &c,
        ));
        assert_eq!(burst, ["Particles.P08_&Shell_water_explosion"]);
    }

    #[test]
    fn each_gun_has_the_report_of_its_muzzle_effect() {
        let sounds = particle_sounds([
            "Particles.P02_$MGun_muzzle_flash",
            "Particles.P02_$MGun_muzzle_flash_hyd",
            "Particles.P03_$Big_muzzle_flash",
            "Particles.P09_$Gun_muzzle_flash",
            "Particles.P08_&Shell_water_explosion",
            "Weapons.ShellNoise",
        ]);
        let report = |effect: Option<&str>, calibre: f32| GunReport {
            effect: effect.map(str::to_string),
            calibre,
        };
        // The data's link decides: light flak the machine gun, a 4-inch the gun.
        assert_eq!(
            report_sound(&report(Some("$MGun_muzzle_flash"), 0.02), &sounds),
            "Particles.P02_$MGun_muzzle_flash"
        );
        assert_eq!(
            report_sound(&report(Some("$Gun_muzzle_flash"), 0.1016), &sounds),
            "Particles.P09_$Gun_muzzle_flash"
        );
        assert_eq!(
            report_sound(&report(Some("$Big_muzzle_flash"), 0.356), &sounds),
            "Particles.P03_$Big_muzzle_flash"
        );
        // An effect without a sound (or no link): by the bore.
        assert_eq!(
            report_sound(&report(Some("$AA_Gun_muzzle_flash"), 0.02), &sounds),
            "Particles.P02_$MGun_muzzle_flash"
        );
        assert_eq!(
            report_sound(&report(None, 0.12), &sounds),
            "Particles.P09_$Gun_muzzle_flash"
        );
        assert_eq!(
            report_sound(&report(None, 0.38), &sounds),
            "Particles.P03_$Big_muzzle_flash"
        );
        assert_ne!(mount_source(UnitId(1), 2), mount_source(UnitId(2), 1));
    }

    #[test]
    fn depth_charges_by_distance_depth_and_place() {
        let near = DVec3::new(100.0, -50.0, 0.0);
        let far = DVec3::new(900.0, -30.0, 0.0);
        let deep = DVec3::new(100.0, -120.0, 0.0);
        let inside = ctx(Listening::Interior);
        let outside = ctx(Listening::AboveWater);
        assert_eq!(
            charge_cue(near, &inside).sound,
            "Particles.P05_DepthCharge_Explosion_int"
        );
        assert!(charge_cue(near, &inside).interior);
        assert_eq!(
            charge_cue(far, &inside).sound,
            "Particles.P14_@Depthcharge_deepwater"
        );
        assert_eq!(
            charge_cue(near, &outside).sound,
            "Particles.P05_@Depthcharge_explosion"
        );
        assert_eq!(
            charge_cue(deep, &outside).sound,
            "Particles.P14_@Depthcharge_deepwater"
        );
        let e = ev(SimEventKind::DepthChargeDetonated {
            position: near,
            strength: 1.0,
            range: 50.0,
        });
        assert_eq!(event_cues(&e, &snap(), &inside).len(), 1);
    }

    #[test]
    fn torpedo_and_damage_events() {
        let s = snap();
        let c = ctx(Listening::Interior);
        let fired = ev(SimEventKind::TorpedoFired {
            shooter: UnitId(0),
            torpedo: UnitId(5),
            tube: 0,
        });
        let cues = event_cues(&fired, &s, &c);
        assert_eq!(names(&cues), ["Submarine.TorpDoor", "Submarine.TorpPush"]);
        assert!(cues[1].delay > 0.0 && cues[0].interior);
        let hit = ev(SimEventKind::TorpedoHit {
            torpedo: UnitId(5),
            target: UnitId(1),
            position: DVec3::X,
        });
        assert_eq!(
            names(&event_cues(&hit, &s, &c)),
            ["Particles.P11_@ref_torp_great_explosion"]
        );
        let damaged = ev(SimEventKind::Damaged {
            unit: UnitId(0),
            integrity: 0.5,
        });
        let cues = event_cues(&damaged, &s, &c);
        assert_eq!(cues.len(), 2);
        assert!(
            cues.iter()
                .all(|c| c.interior && c.sound.starts_with("Interior."))
        );
        // Someone else's damage is silent here.
        let other = ev(SimEventKind::Damaged {
            unit: UnitId(1),
            integrity: 0.5,
        });
        assert!(event_cues(&other, &s, &c).is_empty());
        let ping = ev(SimEventKind::Pinged {
            by: UnitId(1),
            target: UnitId(0),
        });
        assert_eq!(
            names(&event_cues(&ping, &s, &c)),
            ["Sonar.Ping", "Sonar.Ping_Coat"]
        );
    }

    #[test]
    fn places_curves_and_bands() {
        assert_eq!(listening(Vantage::Station, 8.0), Listening::Interior);
        assert_eq!(listening(Vantage::Station, -3.0), Listening::Interior);
        assert_eq!(listening(Vantage::Deck, 5.0), Listening::Deck);
        assert_eq!(listening(Vantage::Outside, 5.0), Listening::AboveWater);
        assert_eq!(listening(Vantage::Outside, -3.0), Listening::BelowWater);
        assert_eq!(environment(Listening::Interior).exterior_cutoff_hz, 800.0);
        let (p0, v0) = engine_curve(0.3);
        let (p1, v1) = engine_curve(1.0);
        assert!(p1 > p0 && v1 > v0 && (p1 - 1.15).abs() < 1e-6);
        assert_eq!(compression_mix(1), (1.0, 1.0));
        assert_eq!(compression_mix(32), (0.0, 0.0));
        let b = beds(Listening::Deck, 10.0, 2);
        assert_eq!(b[0].0, "Ambient.OceanSkyline");
        assert_eq!(b[2], ("Ambient.RainLocal", 1.0));
        assert_eq!(
            beds(Listening::Interior, 10.0, 2),
            [("Ambient.Interior", 1.0)]
        );
    }

    #[test]
    fn diving_and_surfacing() {
        let surfaced = DiveState {
            surfaced: true,
            ordered_depth: 4.5,
            surface_depth: 4.5,
            crash: false,
        };
        let ordered = DiveState {
            ordered_depth: 30.0,
            ..surfaced
        };
        let under = DiveState {
            surfaced: false,
            ..ordered
        };
        let at = DVec3::ZERO;
        // The bell comes with the crew's answer (`order_cues`), the tanks as they flood.
        let cues = dive_cues(surfaced, ordered, at, true, true);
        assert_eq!(names(&cues), ["Submarine.TanksFlood"]);
        assert!(cues[0].at.is_none() && cues[0].interior);
        // Heard from outside: from the boat.
        assert_eq!(
            dive_cues(surfaced, ordered, at, false, true)[0].at,
            Some(at)
        );
        // A crash dive ordered on the surface: the vents opening later floods nothing anew.
        let crashing = DiveState {
            crash: true,
            ..ordered
        };
        assert!(dive_cues(ordered, crashing, at, true, true).is_empty());
        assert_eq!(
            names(&dive_cues(ordered, under, at, true, true)),
            ["Submarine.DiveIn"]
        );
        assert!(dive_cues(ordered, under, at, true, false).is_empty());
        let blow = DiveState {
            ordered_depth: 0.0,
            ..under
        };
        assert_eq!(
            names(&dive_cues(under, blow, at, true, true)),
            ["Submarine.TanksBlow"]
        );
        assert_eq!(
            names(&dive_cues(blow, surfaced, at, false, true)),
            ["Submarine.ToSurface"]
        );
        assert!(dive_cues(under, under, at, true, true).is_empty());
    }

    #[test]
    fn a_crash_dive_rings_the_bell_with_the_dive_sequence() {
        let surfaced = DiveState {
            surfaced: true,
            ordered_depth: 4.5,
            surface_depth: 4.5,
            crash: false,
        };
        let under = DiveState {
            surfaced: false,
            ordered_depth: 40.0,
            ..surfaced
        };
        let at = DVec3::new(1.0, 2.0, 3.0);
        // A crash dive, surfaced or not: the sequence once and the bell together, with the
        // crew's answer; the bell rings on for 10 s and is cut, the sequence plays as the
        // table has it.
        for before in [surfaced, under] {
            let cues = order_cues(&Command::CrashDive, &before, at, true);
            assert_eq!(
                names(&cues),
                ["Submarine.DiveSequence", "Submarine.DiveSiren"]
            );
            assert!(cues.iter().all(|c| c.delay == 0.0));
            assert!(cues.iter().all(|c| c.interior && c.at.is_none()));
            assert_eq!(cues[0].ring, None);
            assert_eq!(cues[1].ring, Some(10.0));
        }
        // Outside: from the boat.
        assert!(
            order_cues(&Command::CrashDive, &surfaced, at, false)
                .iter()
                .all(|c| c.at == Some(at))
        );
        // A dive ordered on the surface: the sequence alone, no bell. A depth order dived,
        // or the surface depth, plays nothing; nor does any other order.
        let normal = order_cues(&Command::Depth(12.0), &surfaced, at, true);
        assert_eq!(names(&normal), ["Submarine.DiveSequence"]);
        assert_eq!(normal[0].ring, None);
        assert!(order_cues(&Command::Depth(5.0), &surfaced, at, true).is_empty());
        assert!(order_cues(&Command::Depth(60.0), &under, at, true).is_empty());
        assert!(
            order_cues(&Command::Telegraph(EngineOrder::Flank), &surfaced, at, true).is_empty()
        );
    }

    /// A stock Type VIIC-like boat: draught 4.8 m, tower top 5.7 m above the waterline,
    /// diesels 480 rpm, motors 290 rpm.
    fn boat(on_diesels: bool, share: f32, keel: f64) -> OwnBoat {
        let rated = if on_diesels { 480.0 } else { 290.0 };
        OwnBoat {
            submarine: true,
            on_diesels,
            shaft_share: share,
            shaft_rpm: share * rated,
            keel_depth: keel,
            surfaced_keel: 4.8,
            hull_under: 10.5,
            speed_share: share,
        }
    }

    /// Through the change from the diesels to the motors (the observer, 2026-12-14) the
    /// note follows the shafts: falling with them to the idle floor, silent once they
    /// nearly stop, rising again with the motors' revolutions.
    #[test]
    fn engine_note_follows_the_shafts_through_the_changeover() {
        // Shaft revolutions as the simulation gives them: 0.8 of 480 fading to nothing, then
        // the motors at 0.8 of 290.
        let diesel = [384.0f32, 250.0, 120.0, 40.0, 6.0, 2.0];
        let motors = [2.0f32, 100.0, 200.0, 232.0];
        let mix = |rpm: f32, rated: f32, on_diesels: bool| {
            let b = boat(on_diesels, rpm / rated, 0.0);
            b.mix(b.engine_loop(Listening::Interior), Listening::Interior)
        };
        let fade: Vec<_> = diesel.iter().map(|r| mix(*r, 480.0, true)).collect();
        assert!(fade.windows(2).all(|w| w[1].1 <= w[0].1), "{fade:?}");
        assert!((fade[3].1 - DEAD_SLOW_PITCH).abs() < 1e-6, "idle floor");
        assert_eq!(fade[5].0, 0.0, "silent as the shafts nearly stop");
        let rise: Vec<_> = motors.iter().map(|r| mix(*r, 290.0, false)).collect();
        assert_eq!(rise[0].0, 0.0);
        assert!(
            rise.windows(2)
                .all(|w| w[1].1 >= w[0].1 && w[1].0 >= w[0].0)
        );
        assert!((rise[3].1 - engine_pitch(0.8)).abs() < 1e-3);
    }

    #[test]
    fn engine_pitch_and_volume_follow_the_revolutions() {
        // About 2/3 of the recorded pitch at Ahead Slow (0.40), exactly it at full.
        assert!((engine_pitch(0.40) - 0.67).abs() < 1e-4);
        assert!((engine_pitch(1.0) - 1.0).abs() < 1e-6);
        assert!(engine_pitch(0.6) > engine_pitch(0.4));
        // Past the rating it keeps climbing, to about 1.45 at twice rated, then holds.
        assert!((engine_pitch(2.0) - 1.45).abs() < 1e-6);
        assert!(engine_pitch(1.5) > 1.0 && engine_pitch(1.5) < 1.45);
        assert_eq!(engine_pitch(3.0), engine_pitch(2.0));
        // Volume barely changes: 90 % at a crawl, 98 % at full; cut out under 3 rpm.
        assert!((engine_volume(0.0, 3.0) - 0.90).abs() < 1e-6);
        assert!((engine_volume(1.0, 480.0) - 0.98).abs() < 1e-6);
        assert_eq!(engine_volume(0.004, 2.0), 0.0);
        // Motors and diesels at the same telegraph step: the same relative pitch.
        let standard = opensh_sim::physics::Telegraph::STOCK.fraction(EngineOrder::Standard);
        let d = boat(true, standard as f32, 4.8).mix(OwnLoop::DieselEx, Listening::Deck);
        let e = boat(false, standard as f32, 40.0).mix(OwnLoop::ElectricEx, Listening::Interior);
        assert_eq!(d.1, e.1);
        // Inside the hull everything at 86 %.
        let full = boat(true, 1.0, 4.8);
        assert!((full.mix(OwnLoop::DieselEx, Listening::Interior).0 - 0.86 * 0.98).abs() < 1e-6);
        assert!((full.mix(OwnLoop::DieselEx, Listening::AboveWater).0 - 0.98).abs() < 1e-6);
        // The screws share the engine's pitch and volume.
        assert_eq!(
            full.mix(OwnLoop::Propeller, Listening::Interior),
            full.mix(OwnLoop::DieselEx, Listening::Interior)
        );
        // All stop: quiet.
        let stopped = boat(true, 0.0, 4.8);
        assert_eq!(stopped.mix(OwnLoop::DieselEx, Listening::Deck).0, 0.0);
        assert_eq!(stopped.mix(OwnLoop::Propeller, Listening::Deck).0, 0.0);
    }

    #[test]
    fn the_switch_between_diesels_and_motors_is_instant() {
        // One tick on the diesels, the next on the motors (the simulation's switch): the
        // diesel loop goes silent and the motors' loop sounds at once, at its own scale.
        let before = boat(true, 0.8, 12.0);
        let after = boat(false, 0.8, 12.0);
        let at = Listening::Interior;
        assert!(before.mix(OwnLoop::DieselEx, at).0 > 0.8);
        assert_eq!(before.mix(OwnLoop::ElectricEx, at).0, 0.0);
        assert_eq!(after.mix(OwnLoop::DieselEx, at).0, 0.0);
        assert!(after.mix(OwnLoop::ElectricEx, at).0 > 0.8);
        assert_eq!(
            before.mix(OwnLoop::DieselEx, at).1,
            after.mix(OwnLoop::ElectricEx, at).1
        );
    }
}
