//! What the game plays when: simulation events → sound-table names, where the listener is,
//! the mixer environment, engine curves and the ambience beds (hull creaks:
//! `opensh_audio::creaks`)
//! (`documentation/audio.md` "Event → sound", `documentation/game.md` "Sound"). Pure
//! functions; [`crate::audio`] plays the results.
//!
//! The thresholds and curves here are ours (marked *our choice*): the data gives the sound
//! names, files, loop flags, volumes and radii, not when the original plays them.

use glam::DVec3;
use opensh_audio::Environment;
use opensh_audio::spatial::{SPEED_OF_SOUND_AIR, SPEED_OF_SOUND_WATER};
use opensh_sim::{EngineOrder, SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};

use crate::unit_sounds::Listening;
use crate::view::ViewMode;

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
}

impl Cue {
    fn at(sound: &'static str, at: DVec3) -> Self {
        Self {
            sound,
            at: Some(at),
            interior: false,
            delay: 0.0,
            source: None,
        }
    }

    fn inside(sound: &'static str, at: Option<DVec3>) -> Self {
        Self {
            sound,
            at,
            interior: true,
            delay: 0.0,
            source: None,
        }
    }

    fn after(self, delay: f32) -> Self {
        Self { delay, ..self }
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

/// What the game knows of a gun that fired (`crate::combat::CombatView::gun_reports`).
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

/// Where the listener is: inside the hull at a station (periscopes, maps, TDC, crew
/// screen), on the bridge, or an outside camera above or below the water (`eye_y`: camera
/// height in metres, sea level 0).
pub fn listening(mode: ViewMode, station_open: bool, eye_y: f64) -> Listening {
    if station_open || mode.periscope() {
        Listening::Interior
    } else if eye_y < 0.0 {
        Listening::BelowWater
    } else if matches!(mode, ViewMode::External | ViewMode::Free) {
        Listening::AboveWater
    } else {
        Listening::Deck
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

/// Shaft revolutions as a share of full for a telegraph order (*our choice*); 0 = engines
/// stopped.
pub fn shaft_share(order: EngineOrder) -> f32 {
    match order {
        EngineOrder::Stop => 0.0,
        EngineOrder::Slow | EngineOrder::SlowAstern => 0.3,
        EngineOrder::OneThird => 0.45,
        EngineOrder::Standard | EngineOrder::HalfAstern => 0.6,
        EngineOrder::Full | EngineOrder::FullAstern => 0.8,
        EngineOrder::Flank => 1.0,
    }
}

/// Engine loop pitch and volume factors for a revolutions share 0..1 (*our choice*: pitch
/// 0.7 → 1.15, volume 0.55 → 1).
pub fn engine_curve(rpm: f32) -> (f32, f32) {
    let r = rpm.clamp(0.0, 1.0);
    (0.7 + 0.45 * r, 0.55 + 0.45 * r)
}

/// Propeller and wake volume for a speed share 0..1 (silent when stopped).
pub fn speed_volume(share: f32) -> f32 {
    share.clamp(0.0, 1.0).sqrt()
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
    let windy = (wind / 15.0).clamp(0.0, 1.0) as f32;
    let mut v = Vec::new();
    match l {
        Listening::AboveWater | Listening::Deck => {
            v.push(if wind >= 7.0 {
                ("Ambient.OceanSkyline", 1.0)
            } else {
                ("Ambient.OceanSkylineLight", 1.0)
            });
            v.push(("Ambient.Wind", 0.15 + 0.85 * windy));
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
}

/// The diving and surfacing sounds for a change of state (`before` → `now`) of the boat at
/// `at`: the alarm and flooding tanks when a dive is ordered on the surface (or a crash
/// dive), the dive itself when the boat leaves the surface, blowing tanks when surfacing is
/// ordered submerged, the breaking surface when it arrives. `aboard`: the listener is in
/// the boat or on its bridge (the alarm and tank sounds play there; outside they come from
/// the boat). `settled`: the last leaving/reaching of the surface was long enough ago (the
/// boat at the surface line would repeat them).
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
    let dive_ordered = now.dive_ordered() && !before.dive_ordered() && now.surfaced;
    if dive_ordered || (now.crash && !before.crash) {
        cues.push(alarm("Submarine.DiveSiren"));
        cues.push(alarm("Submarine.TanksFlood").after(1.5));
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
        }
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
        assert_eq!(
            listening(ViewMode::Periscope, false, 8.0),
            Listening::Interior
        );
        assert_eq!(listening(ViewMode::Bridge, true, 5.0), Listening::Interior);
        assert_eq!(listening(ViewMode::Bridge, false, 5.0), Listening::Deck);
        assert_eq!(
            listening(ViewMode::External, false, -3.0),
            Listening::BelowWater
        );
        assert_eq!(environment(Listening::Interior).exterior_cutoff_hz, 800.0);
        assert_eq!(shaft_share(EngineOrder::Stop), 0.0);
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
        let cues = dive_cues(surfaced, ordered, at, true, true);
        assert_eq!(
            names(&cues),
            ["Submarine.DiveSiren", "Submarine.TanksFlood"]
        );
        assert!(cues[0].at.is_none() && cues[0].interior);
        // Heard from outside: from the boat.
        assert_eq!(
            dive_cues(surfaced, ordered, at, false, true)[0].at,
            Some(at)
        );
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
}
