//! What the game plays when: simulation events → sound-table names, where the listener is,
//! the mixer environment, engine curves and the ambience beds (hull creaks:
//! `opensh_audio::creaks`)
//! (`documentation/audio/event-mapping.md` "Event → sound", `documentation/game/sound.md` "Sound"). Pure
//! functions; [`crate::audio`] plays the results.
//!
//! The thresholds and curves here are ours (marked *our choice*): the data gives the sound
//! names, files, loop flags, volumes and radii, not when the original plays them.

use glam::DVec3;
use opensh_audio::Environment;
use opensh_audio::spatial::{SPEED_OF_SOUND_AIR, SPEED_OF_SOUND_WATER};
use opensh_sim::{Command, SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};

use crate::unit_sounds::Listening;

/// A depth charge closer than this to the boat is heard through the hull as the near
/// "interior" blast (metres, *our choice*).
pub const NEAR_CHARGE: f64 = 300.0;
/// A depth charge deeper than this uses the deep-water blast (metres, *our choice*).
pub const DEEP_CHARGE: f64 = 60.0;
/// A ship's sinking sound ([`SINKING_SOUND`]) starts when her reference point first goes
/// more than this many metres below the calm sea (*reference*), not at her loss: at that
/// moment her engine, propeller, wake and distant loops stop for good and her hydrophone
/// sound becomes her sinking hull's ([`SINKING_HULL_SOUND`]). Nothing ends it but her
/// leaving the scene (or the mission ending); the voice limit bounds how many play.
pub const SINK_START_DEPTH_M: f64 = 5.0;
/// The table record of a ship going down.
pub const SINKING_SOUND: &str = "Ship.Sink";
/// The sinking sound's minimum distance as a share of her model's bounding radius
/// (*reference*) ...
pub const SINK_MIN_RADIUS_SHARE: f32 = 0.4;
/// ... and its maximum distance (*reference*): the range comes from her size, not from the
/// sound table.
pub const SINK_MAX_RADIUS_SHARE: f32 = 4.0;

/// Whether a unit's sinking sound starts with her reference point `calm_depth` m below the
/// calm sea (positive down): more than [`SINK_START_DEPTH_M`] (5.01 m starts it, 5 m does
/// not).
pub fn sink_starts(calm_depth: f64) -> bool {
    calm_depth > SINK_START_DEPTH_M
}

/// Whether a unit has a sinking sound: every surface ship, and a lost submarine other than
/// the player's (*ours*: a boat that only dives never starts it).
pub fn has_sinking_sound(kind: UnitKind, alive: bool, is_player: bool) -> bool {
    match kind {
        UnitKind::Ship => true,
        UnitKind::Submarine => !alive && !is_player,
        UnitKind::Aircraft | UnitKind::Torpedo => false,
    }
}

/// The sinking sound's (minimum, maximum) distance in metres for a model of bounding
/// `radius` m: [`SINK_MIN_RADIUS_SHARE`] and [`SINK_MAX_RADIUS_SHARE`] of it; `None` without
/// a usable radius (the table's radii then).
pub fn sink_radii(radius: f32) -> Option<(f32, f32)> {
    (radius.is_finite() && radius > 0.0).then_some((
        SINK_MIN_RADIUS_SHARE * radius,
        SINK_MAX_RADIUS_SHARE * radius,
    ))
}

/// A model's bounding radius in metres: the farthest vertex of its drawn meshes from the
/// model's origin, each through its node's transform chain (at most 64 levels, so a
/// malformed parent loop cannot hang). `None` without geometry.
pub fn model_radius(scene: &opensh_formats::scene::Scene) -> Option<f32> {
    use opensh_assets::frame;
    let index: std::collections::HashMap<_, _> = scene
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id, i))
        .collect();
    let meshes: std::collections::HashMap<_, _> = scene.meshes.iter().map(|m| (m.id, m)).collect();
    let mut radius: Option<f32> = None;
    for node in scene
        .nodes
        .iter()
        .filter(|n| n.visible && !n.mesh.is_none())
    {
        let Some(mesh) = meshes.get(&node.mesh) else {
            continue;
        };
        let mut m = glam::Mat4::IDENTITY;
        let mut at = node;
        for _ in 0..64 {
            m = frame::local_transform(at.translation, at.rotation) * m;
            match index.get(&at.parent) {
                Some(&p) if !at.parent.is_none() => at = &scene.nodes[p],
                _ => break,
            }
        }
        for p in &mesh.positions {
            let d = m.transform_point3(frame::point(*p)).length();
            if d.is_finite() {
                radius = Some(radius.map_or(d, |r: f32| r.max(d)));
            }
        }
    }
    radius.filter(|r| *r > 0.0)
}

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
    /// Volume level on top of the table's (1: as the table has it), heard on the table's
    /// decibel scale (`opensh_audio::factor_gain`).
    pub volume: f32,
}

/// The boat's own fittings (the dive, breaking the surface, the tube door) heard from
/// inside the hull at this share of their level.
pub const FITTINGS_HEARD_INSIDE: f32 = 0.85;
/// The sounds [`FITTINGS_HEARD_INSIDE`] lowers.
const FITTING_SOUNDS: [&str; 3] = [
    "Submarine.DiveIn",
    "Submarine.ToSurface",
    "Submarine.TorpDoor",
];

impl Cue {
    /// A sound from a place in the mission.
    pub fn at(sound: &'static str, at: DVec3) -> Self {
        Self {
            sound,
            at: Some(at),
            interior: false,
            delay: 0.0,
            source: None,
            ring: None,
            volume: 1.0,
        }
    }

    /// A sound heard inside the hull (at the listener with no place).
    pub fn inside(sound: &'static str, at: Option<DVec3>) -> Self {
        Self {
            interior: true,
            at,
            ..Self::at(sound, DVec3::ZERO)
        }
    }

    fn after(self, delay: f32) -> Self {
        Self { delay, ..self }
    }

    /// At `volume` of the table's level.
    pub fn level(self, volume: f32) -> Self {
        Self {
            volume: volume.max(0.0),
            ..self
        }
    }

    /// As heard from `at`: the boat's own fittings a little lower from inside the hull
    /// ([`FITTINGS_HEARD_INSIDE`]); everything else unchanged.
    pub fn heard_from(self, at: Listening) -> Self {
        if at == Listening::Interior && FITTING_SOUNDS.contains(&self.sound) {
            let volume = self.volume * FITTINGS_HEARD_INSIDE;
            self.level(volume)
        } else {
            self
        }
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
    snap.unit(id).map(|u| u.position)
}

/// The one-shot sounds of an event.
pub fn event_cues(event: &SimEvent, snap: &Snapshot, ctx: &CueContext) -> Vec<Cue> {
    match &event.kind {
        SimEventKind::TorpedoFired { .. }
        | SimEventKind::TorpedoHit { .. }
        | SimEventKind::TorpedoDud { .. }
        | SimEventKind::DepthChargeDetonated { .. }
        | SimEventKind::MineDetonated { .. }
        | SimEventKind::NetContact { .. } => weapon_cues(&event.kind, snap, ctx),
        SimEventKind::Damaged { .. }
        | SimEventKind::SystemDamaged { .. }
        | SimEventKind::Leak { .. }
        | SimEventKind::PingHeard { .. }
        | SimEventKind::SonarEcho { .. } => hull_cues(&event.kind, ctx),
        SimEventKind::GunFired { .. }
        | SimEventKind::ShellBurst { .. }
        | SimEventKind::ShellHit { .. }
        | SimEventKind::LandSiteHit { .. }
        | SimEventKind::LandSiteDestroyed { .. }
        | SimEventKind::StoreHit { .. }
        | SimEventKind::AircraftDestroyed { .. }
        | SimEventKind::AircraftCrashed { .. } => gunnery_cues(&event.kind, snap, ctx),
        _ => Vec::new(),
    }
}

/// Torpedoes, charges, mines and the net.
fn weapon_cues(kind: &SimEventKind, snap: &Snapshot, ctx: &CueContext) -> Vec<Cue> {
    let inside = ctx.listening == Listening::Interior;
    match kind {
        SimEventKind::TorpedoFired { shooter, .. } => match unit_position(snap, *shooter) {
            // The tube door, then the launch (the table's `TorpDoor` / `TorpPush`).
            Some(at) if ctx.is_player(*shooter) => vec![
                Cue {
                    interior: inside,
                    ..Cue::at("Submarine.TorpDoor", at)
                }
                .heard_from(ctx.listening),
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
        _ => Vec::new(),
    }
}

/// An enemy ping heard at the hydrophone station is this many points (of 100) louder.
pub const PING_HEADPHONES_LIFT: f64 = 3.0;

/// An enemy ping's volume level (0..1) from the loudness the simulation gave it (0–100,
/// `opensh_sim::sensors::acoustic::ping_loudness`: fainter the farther and while her sonar
/// has not caught the boat); `on_headphones`: [`PING_HEADPHONES_LIFT`] louder, at most full.
pub fn ping_level(loudness: f64, on_headphones: bool) -> f32 {
    let lift = if on_headphones {
        PING_HEADPHONES_LIFT
    } else {
        0.0
    };
    if loudness.is_nan() {
        return 0.0;
    }
    ((loudness + lift).clamp(0.0, 100.0) / 100.0) as f32
}

/// Damage, leaks and sonar heard inside the boat.
fn hull_cues(kind: &SimEventKind, ctx: &CueContext) -> Vec<Cue> {
    match kind {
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
        // Each escort ping the boat hears (`PingHeard`, one per ping; the `Pinged` report
        // is silent here), as loud as the simulation heard it; through the hull ("coat")
        // when submerged. Only heard inside the boat: on the bridge or from outside the
        // sea covers it.
        SimEventKind::PingHeard {
            target, loudness, ..
        } if ctx.is_player(*target) && ctx.listening == Listening::Interior => {
            let level = ping_level(*loudness, false);
            let submerged = ctx.player.is_some_and(|(_, p)| p.y < -2.0);
            let mut cues = vec![Cue::inside("Sonar.Ping", None).level(level)];
            if submerged {
                cues.push(
                    Cue::inside("Sonar.Ping_Coat", None)
                        .after(0.35)
                        .level(level),
                );
            }
            cues
        }
        // The player's own ping returned an echo.
        SimEventKind::SonarEcho { observer, .. } if ctx.is_player(*observer) => {
            vec![Cue::inside("Sonar.Ping", None)]
        }
        _ => Vec::new(),
    }
}

/// Guns, shells, land sites and aircraft.
fn gunnery_cues(kind: &SimEventKind, snap: &Snapshot, ctx: &CueContext) -> Vec<Cue> {
    match kind {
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
    snap.unit(id).map(|u| u.kind)
}

/// The one-shot source key of a unit's gun mount.
pub fn mount_source(unit: UnitId, mount: u8) -> u64 {
    (u64::from(unit.0) << 8) | u64::from(mount)
}

/// What the game knows of a gun that fired (`opensh_player::guns::GunReport`).
pub use opensh_player::guns::GunReport;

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

/// Where the camera is, as far as sound goes (the game's view modes map to this:
/// `opensh_player::view::ViewMode::vantage`).
pub use opensh_player::view::Vantage;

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

/// The camera library's `CameraParams.Environment` of an exterior camera (*data*: the
/// bridge, UZO, binoculars, guns and outside cameras carry 3, the rooms 1, the periscopes 2).
pub const CAMERA_EXTERIOR: i32 = 3;

/// Where the listener is with the active camera's data `environment`
/// (`CameraParams.Environment` of its camera library node; `None` for a camera the data
/// does not define): inside the hull for any value but [`CAMERA_EXTERIOR`] (so the
/// periscopes count as inside), else above or below the water by the camera's height
/// `eye_y` against the flat sea level 0 (not the waves); above the water on the deck when
/// the `vantage` is the deck (its rain and channel gains). A camera without data keeps
/// [`listening`].
pub fn listening_at(vantage: Vantage, environment: Option<i32>, eye_y: f64) -> Listening {
    match environment {
        None => listening(vantage, eye_y),
        Some(e) if e != CAMERA_EXTERIOR => Listening::Interior,
        Some(_) if eye_y < 0.0 => Listening::BelowWater,
        Some(_) if vantage == Vantage::Deck => Listening::Deck,
        Some(_) => Listening::AboveWater,
    }
}

/// The camera library's `CameraParams.Environment` by camera (`data/Library/Cameras.dat`,
/// through the mod layers): by the camera dummy's name (lower case, without the leading
/// `_Dummy_Cam_`) and by its `CamUserData.Camera` index.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CameraEnvironments {
    by_name: std::collections::HashMap<String, i32>,
    by_index: std::collections::HashMap<i32, i32>,
}

/// A camera of the camera library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataCamera<'a> {
    /// By its dummy's name without `_Dummy_Cam_` (`Periscope`, `ConningDeck`).
    Named(&'a str),
    /// By its `CamUserData.Camera` index (the rooms' eye points).
    Index(i32),
}

impl CameraEnvironments {
    /// The table of a parsed camera library: each `CameraParams` controller's `Environment`
    /// on the nearest camera dummy at or above its node (the first one found per camera).
    pub fn of_scene(scene: &opensh_formats::scene::Scene) -> Self {
        use opensh_formats::controllers::{self, ControllerBody, Value};
        let tree = |c: &opensh_formats::scene::Controller| match controllers::decode(c) {
            Ok(ControllerBody::Tree(t)) => Some(t),
            _ => None,
        };
        // The camera dummy at or above a node.
        let camera_of = |mut id: opensh_formats::container::ObjectId| {
            for _ in 0..16 {
                let name = scene.name(id).unwrap_or("");
                if let Some(n) = camera_name(name) {
                    return Some(n);
                }
                id = scene.node(id)?.parent;
            }
            None
        };
        let mut table = Self::default();
        for c in scene
            .controllers
            .iter()
            .filter(|c| c.class == "CameraParams")
        {
            let env = tree(c).and_then(|t| t.get("Environment").and_then(Value::as_i32));
            if let (Some(env), Some(name)) = (env, camera_of(c.target)) {
                table.by_name.entry(name).or_insert(env);
            }
        }
        for c in scene
            .controllers
            .iter()
            .filter(|c| c.class == "CamUserData")
        {
            let index = tree(c).and_then(|t| t.get("Camera").and_then(Value::as_i32));
            if let (Some(index), Some(name)) = (index, camera_of(c.target))
                && let Some(env) = table.by_name.get(&name)
            {
                table.by_index.entry(index).or_insert(*env);
            }
        }
        table
    }

    /// Reads the camera library of the data (an empty table when it is unreadable).
    pub fn read(vfs: &opensh_vfs::Vfs) -> Self {
        let scene = vfs
            .read(opensh_assets::interior::CAMERA_LIBRARY)
            .ok()
            .and_then(|b| opensh_formats::scene::Scene::parse(&b).ok());
        match scene {
            Some(s) => Self::of_scene(&s),
            None => {
                tracing::warn!("camera library unreadable: listening places from the views");
                Self::default()
            }
        }
    }

    /// The `Environment` of `camera`, if the library defines it.
    pub fn get(&self, camera: DataCamera<'_>) -> Option<i32> {
        match camera {
            DataCamera::Named(n) => self.by_name.get(&n.to_ascii_lowercase()).copied(),
            DataCamera::Index(i) => self.by_index.get(&i).copied(),
        }
    }

    /// Cameras in the table.
    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    /// The table is empty (no library).
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

/// A camera dummy's name without `_Dummy_Cam_` (lower case); `None` for other nodes.
fn camera_name(node: &str) -> Option<String> {
    let lower = node.to_ascii_lowercase();
    let rest = lower.trim_start_matches('_').strip_prefix("dummy_cam_")?;
    (!rest.is_empty()).then(|| rest.to_string())
}

/// The mixer environment for a listening place (*our choice* of cut-offs and gains; a
/// camera under water hears distant sounds fall off more slowly,
/// [`opensh_audio::spatial::ROLLOFF_WATER`]).
pub fn environment(l: Listening) -> Environment {
    match l {
        Listening::AboveWater | Listening::Deck => Environment::default(),
        Listening::BelowWater => Environment {
            exterior_cutoff_hz: 1200.0,
            exterior_gain: 0.8,
            speed_of_sound: SPEED_OF_SOUND_WATER,
            rolloff: opensh_audio::spatial::ROLLOFF_WATER,
        },
        Listening::Interior => Environment {
            exterior_cutoff_hz: 800.0,
            exterior_gain: 0.55,
            speed_of_sound: SPEED_OF_SOUND_AIR,
            rolloff: opensh_audio::spatial::ROLLOFF_AIR,
        },
    }
}

mod dive;
mod hydrophone;
mod own_boat;
#[cfg(test)]
mod tests;

pub use dive::*;
pub use hydrophone::*;
pub use own_boat::*;

#[cfg(test)]
mod place_tests {
    use super::*;

    #[test]
    fn the_place_follows_the_cameras_data_environment() {
        // Not exterior: inside the hull, whatever the height (a periscope, 2, and a room, 1).
        for y in [-20.0, 0.0, 8.0] {
            assert_eq!(
                listening_at(Vantage::Station, Some(2), y),
                Listening::Interior
            );
            assert_eq!(listening_at(Vantage::Deck, Some(1), y), Listening::Interior);
        }
        // Exterior (3): by the camera's height against the flat sea level 0.
        assert_eq!(
            listening_at(Vantage::Outside, Some(3), 0.01),
            Listening::AboveWater
        );
        assert_eq!(
            listening_at(Vantage::Outside, Some(3), 0.0),
            Listening::AboveWater
        );
        assert_eq!(
            listening_at(Vantage::Outside, Some(3), -0.01),
            Listening::BelowWater
        );
        // The bridge (exterior) is the deck above the water, under water below it.
        assert_eq!(listening_at(Vantage::Deck, Some(3), 5.0), Listening::Deck);
        assert_eq!(
            listening_at(Vantage::Deck, Some(3), -2.0),
            Listening::BelowWater
        );
        // The data rules over the view: an exterior camera at a station is outside.
        assert_eq!(
            listening_at(Vantage::Station, Some(3), 5.0),
            Listening::AboveWater
        );
        // No data camera: the views' own places.
        for (v, y) in [
            (Vantage::Outside, 5.0),
            (Vantage::Outside, -5.0),
            (Vantage::Deck, 5.0),
            (Vantage::Station, 5.0),
        ] {
            assert_eq!(listening_at(v, None, y), listening(v, y));
        }
    }

    #[test]
    fn camera_dummy_names() {
        assert_eq!(
            camera_name("_Dummy_Cam_Periscope").as_deref(),
            Some("periscope")
        );
        assert_eq!(camera_name("Dummy_Cam_UZO").as_deref(), Some("uzo"));
        assert_eq!(camera_name("_Dummy_Cam_"), None);
        assert_eq!(camera_name("Dmy_INTCAM1"), None);
        let empty = CameraEnvironments::default();
        assert!(empty.is_empty());
        assert_eq!(empty.get(DataCamera::Named("Periscope")), None);
        assert_eq!(empty.get(DataCamera::Index(3)), None);
    }
}
