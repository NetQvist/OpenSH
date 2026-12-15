//! The original's HUD and station pages in the game (`documentation/game/hud.md`, "HUD"): the
//! `opensh_ui::hud` binding filled from the simulation snapshot each frame ([`model`]),
//! drawn on the GPU over the 3D view ([`GameHud`]), and the player's clicks turned into
//! game actions ([`ops`]). The 3D optics view shows through the page's opening
//! ([`aim_camera`]); the maps and the crew screen are drawn under the pages.

use std::path::PathBuf;

use anyhow::{Context, Result};
use glam::Quat;
use opensh_render::mipmap::MipLevel;
use opensh_render::{Camera, Renderer, RgbaImage, UiCommand, UiFrame, UiRect, UiTextureHandle};
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::snapshot::PlayerView;
use opensh_sim::tdc::Pistol;
use opensh_sim::{EngineOrder, Snapshot, TdcCommand, UnitKind};
use opensh_ui::Ui;
use opensh_ui::draw::DrawList;
use opensh_ui::gpu::{GpuUi, textures_of};
use opensh_ui::hud::{
    AttackCommand, AttackModel, CompartmentModel, CrewModel, DamageCommand, DamageCompartmentModel,
    DamageModel, DamageSystemModel, Hud, HudCommand, HudModel, LogLine, MapView, Officer,
    OrdersModel, PageCommand, PatternModel, RecognitionModel, SharedList, StadimeterModel, Station,
    TargetCard, TdcModel, TdcSetting, Telegraph, TubeLamp, TubeModel, ViewArea, WeaponsModel,
    WeaponsTube,
};
use opensh_ui::placement::Viewport;
use opensh_ui::recognition::BookPage;
use opensh_ui::screens::Input;
use opensh_ui::tree::{CanvasPolicy, Rect};
use opensh_vfs::Vfs;

use crate::campaign::career::PatrolRequest;
use crate::controls::{Action, FireControl, FireSpec};
use crate::session::{MS_TO_KNOTS, MissionInfo};
use crate::tdc_panel::{AttackAction, AttackContext, AttackUi, TargetPick};
use crate::view::{View, ViewMode};
use opensh_gamesound::events::{EventLog, SupplyReport};
use opensh_sim::orders::HARD_RUDDER_DEG;

mod log_lines;
pub use log_lines::LogLines;

/// Log lines handed to the HUD (it shows the newest and scrolls back through these).
const LOG_LINES: usize = 40;
/// Sun elevation below which the optics and maps use the night lighting (degrees; civil
/// dusk, our choice).
pub const NIGHT_SUN_ELEVATION: f64 = -6.0;
/// Side of the generated circular mask texture (pixels).
const MASK_SIZE: u32 = 512;

/// Everything the HUD shows besides the snapshot.
#[derive(Debug, Clone, Copy)]
pub struct HudContext<'a> {
    /// Newest snapshot.
    pub snapshot: &'a Snapshot,
    /// Mission info (clock).
    pub info: &'a MissionInfo,
    /// The station shown.
    pub station: Station,
    /// Requested time compression.
    pub compression: u32,
    /// Achieved compression (simulated seconds per wall second).
    pub effective: f64,
    /// Paused.
    pub paused: bool,
    /// The camera (optic zoom).
    pub view: &'a View,
    /// Torpedo settings (the selected tube without a TDC).
    pub fire: &'a FireControl,
    /// Attack stations (identified ship, recognition manual).
    pub attack: &'a AttackUi,
    /// Message log (reports' wording, visibility).
    pub log: &'a EventLog,
    /// The message log's lines as the HUD shows them ([`LogLines`]).
    pub log_lines: &'a SharedList<LogLine>,
    /// Night lighting.
    pub night: bool,
    /// Chronometer stopwatch (seconds).
    pub chronometer: f32,
    /// Mission orders, if the mission has a briefing.
    pub orders: Option<&'a OrdersModel>,
    /// The original recognition manual's pages (`opensh_ui::recognition::load_book`).
    pub book: &'a [BookPage],
    /// The captain's log entries the player wrote.
    pub captains_log: &'a SharedList<String>,
    /// Radio messages, newest last.
    pub radio: &'a SharedList<LogLine>,
    /// The player's gun stations (the gun pages).
    pub guns: &'a [opensh_sim::guns::StationView],
    /// The attack map's scale bar (layout pixels, metres; `MapState::attack_scale_bar`).
    pub attack_scale: Option<(f64, f64)>,
}

fn degrees(radians: f64) -> f32 {
    radians.to_degrees().rem_euclid(360.0) as f32
}

fn signed_degrees(radians: f64) -> f32 {
    ((radians.to_degrees() + 180.0).rem_euclid(360.0) - 180.0) as f32
}

/// The HUD telegraph of a simulation engine order.
pub fn telegraph_of(t: EngineOrder) -> Telegraph {
    match t {
        EngineOrder::EmergencyAstern => Telegraph::EmergencyAstern,
        EngineOrder::FullAstern => Telegraph::FullAstern,
        EngineOrder::HalfAstern => Telegraph::HalfAstern,
        EngineOrder::SlowAstern => Telegraph::SlowAstern,
        EngineOrder::Stop => Telegraph::Stop,
        EngineOrder::Slow => Telegraph::Slow,
        EngineOrder::OneThird => Telegraph::OneThird,
        EngineOrder::Standard => Telegraph::Standard,
        EngineOrder::Full => Telegraph::Full,
        EngineOrder::Flank => Telegraph::Flank,
    }
}

/// The simulation engine order of a HUD telegraph position.
pub fn engine_order(t: Telegraph) -> EngineOrder {
    match t {
        Telegraph::EmergencyAstern => EngineOrder::EmergencyAstern,
        Telegraph::FullAstern => EngineOrder::FullAstern,
        Telegraph::HalfAstern => EngineOrder::HalfAstern,
        Telegraph::SlowAstern => EngineOrder::SlowAstern,
        Telegraph::Stop => EngineOrder::Stop,
        Telegraph::Slow => EngineOrder::Slow,
        Telegraph::OneThird => EngineOrder::OneThird,
        Telegraph::Standard => EngineOrder::Standard,
        Telegraph::Full => EngineOrder::Full,
        Telegraph::Flank => EngineOrder::Flank,
    }
}

/// A log line split into the role code and the report (`"CE: Ahead flank"`); lines
/// without a role (the game's own notices) get an empty role (the HUD then drops the role
/// column).
pub fn split_role(text: &str) -> (&str, &str) {
    match text.split_once(": ") {
        Some((role, rest))
            if (2..=3).contains(&role.len()) && role.chars().all(|c| c.is_ascii_uppercase()) =>
        {
            (role, rest)
        }
        _ => ("", text),
    }
}

/// The crew page's compartment name (menu strings 245–256, `bridge` … `damage control
/// team`; the layout's check boxes carry the same strings).
pub fn compartment_key(
    m: &opensh_gamesound::messages::Messages,
    c: opensh_sim::crew::Compartment,
) -> String {
    let i = c.id().min(11);
    m.text(245 + i as u32).to_ascii_lowercase()
}

/// The crew page's boat line: the boat's name and its type from the class (`U-99`,
/// `SSTypeVIIC` → `U-99 TypeVIIC`, observed; the class without its `SS` prefix, *ours*).
pub fn boat_line(name: &str, class: &str) -> String {
    let t = class.strip_prefix("SS").unwrap_or(class);
    format!("{name} {t}").trim().to_string()
}

/// The cutaway picture of a boat class (0 Type II, 1 VII, 2 IX, 3 XXI in stock), from the
/// class name (`…TypeVIIC…`).
pub fn boat_type(class: &str) -> usize {
    let c = class.to_ascii_uppercase();
    let c = c.split("TYPE").nth(1).unwrap_or(&c);
    if c.starts_with("XXI") {
        3
    } else if c.starts_with("IX") {
        2
    } else if c.starts_with("VII") {
        1
    } else {
        0
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The crew compartment a crew page box name stands for (`compartment_key` reversed).
pub fn compartment_named(
    m: &opensh_gamesound::messages::Messages,
    name: &str,
) -> Option<opensh_sim::crew::Compartment> {
    opensh_sim::crew::Compartment::ALL.into_iter().find(|&c| {
        compartment_key(m, c)
            .trim()
            .eq_ignore_ascii_case(name.trim())
    })
}

/// A crew page box's green bar: the effect against the box's need
/// (`CompartmentView::bar`), the bridge officer's share included, also when the station
/// does not work (the observer, 2026-12-13, screenshots: the empty flak's bar about 3/4
/// green, the empty casing's a stub; the bar rule is still being investigated).
pub fn crew_bar(v: &opensh_sim::crew::CompartmentView) -> f32 {
    v.bar.clamp(0.0, 1.0) as f32
}

/// The crew page's model from the crew model (`None` without one): compartments with
/// their efficiency, places and one figure per man (officer or sailor, wounded or dead:
/// `opensh_ui::hud::crew_look`; the dead keep their place until buried), hull integrity,
/// the boat line and the date.
fn crew_model(c: &HudContext<'_>, p: &opensh_sim::snapshot::PlayerView) -> Option<CrewModel> {
    use opensh_sim::crew::{CrewType, Health};
    use opensh_ui::hud::{LOOK_SAILOR, crew_look};
    let crew = p.crew.as_ref()?;
    let m = c.log.messages();
    let boat = c.snapshot.units.get(p.id.index());
    let d = c.info.time_at(c.snapshot.tick.seconds());
    Some(CrewModel {
        date: format!(
            "{} {}, {}",
            MONTHS[usize::from(d.month.clamp(1, 12)) - 1],
            d.day,
            d.year
        ),
        boat: boat.map_or_else(String::new, |b| boat_line(&b.name, &b.class)),
        hull_integrity: boat.map_or(1.0, |b| b.integrity as f32),
        boat_type: boat.map_or(1, |b| boat_type(&b.class)),
        tower: p.fit.as_ref().and_then(|f| f.tower),
        guns: p.fit.as_ref().map_or_else(Vec::new, |f| {
            f.guns
                .iter()
                .map(|(pos, &gun)| (pos.key().to_string(), gun))
                .collect()
        }),
        labels: crew.labels.iter().map(|&c| compartment_key(m, c)).collect(),
        compartments: crew
            .compartments
            .iter()
            .map(|v| CompartmentModel {
                name: compartment_key(m, v.compartment),
                efficiency: crew_bar(v),
                crew: v
                    .crew
                    .iter()
                    .map(|&i| {
                        crew.members.get(usize::from(i)).map_or(LOOK_SAILOR, |mm| {
                            // Petty officers and officers in the brown figure
                            // (observed); only officers take the portrait seats.
                            crew_look(
                                mm.crew_type != CrewType::Sailor,
                                mm.health == Health::Wounded,
                                mm.health == Health::Dead,
                            )
                        })
                    })
                    .collect(),
                officers: v
                    .crew
                    .iter()
                    .map(|&i| {
                        crew.members
                            .get(usize::from(i))
                            .is_some_and(|mm| mm.crew_type == CrewType::Officer)
                    })
                    .collect(),
                members: v.crew.clone(),
                dead: v
                    .crew
                    .iter()
                    .map(|&i| {
                        crew.members
                            .get(usize::from(i))
                            .is_some_and(|mm| mm.health == Health::Dead)
                    })
                    .collect(),
                // His qualification badge (`Qualification::badge`): the QSmall cell is
                // the qualification's id.
                badges: v
                    .crew
                    .iter()
                    .map(|&i| {
                        let mm = crew.members.get(usize::from(i))?;
                        opensh_sim::crew::Qualification::badge(&mm.qualifications, mm.compartment)
                            .map(|q| q as usize)
                    })
                    .collect(),
                capacity: v.capacity as usize,
            })
            .collect(),
    })
}

/// The HUD's instruments from the snapshot.
pub fn model(c: &HudContext<'_>) -> HudModel {
    let snap = c.snapshot;
    let now = c.info.time_at(snap.tick.seconds());
    let clock = f64::from(now.hour) * 3600.0 + f64::from(now.minute) * 60.0 + now.second;
    let mut m = HudModel {
        station: c.station,
        clock,
        compression: c.compression,
        compression_limited: !c.paused && c.effective < f64::from(c.compression) * 0.9,
        paused: c.paused,
        periscope_raised: optic_open(c.station, c.snapshot.player.as_ref()),
        zoom: c.view.magnification(),
        night: c.night,
        chronometer: c.chronometer,
        recognition_manual: c.attack.book.open,
        log: c.log_lines.clone(),
        orders: c.orders.cloned(),
        captains_log: c.captains_log.clone(),
        radio_messages: c.radio.clone(),
        unavailable: Station::ALL
            .into_iter()
            .filter(|&s| !station_available(s, c.snapshot.player.as_ref()))
            .collect(),
        officers_away: officers_away(c.snapshot.player.as_ref()),
        ..HudModel::default()
    };
    // The gun pages: the station's shells and counts; the flak gun's position names the
    // page.
    let gun_station = match c.station {
        Station::DeckGun => Some(opensh_sim::guns::GunStation::Deck),
        Station::FlakGun => Some(opensh_sim::guns::GunStation::Flak),
        _ => None,
    };
    if let Some(gs) = gun_station {
        let station = c.guns.iter().find(|v| v.station == gs);
        let mut gun = crate::guns_ui::panel(station, c.view);
        // The laid range: the horizontal distance to the station's target.
        let pos = |id: opensh_sim::UnitId| {
            c.snapshot
                .units
                .get(id.index())
                .filter(|u| u.id == id && u.alive && !u.removed)
                .map(|u| u.position)
        };
        gun.range = c.snapshot.player.as_ref().and_then(|p| {
            let t = pos(station?.target?)?;
            let own = pos(p.id)?;
            let d = t - own;
            Some(d.x.hypot(d.z) as f32)
        });
        m.gun = Some(gun);
        if gs == opensh_sim::guns::GunStation::Flak {
            m.title = c.view.flak().map(|f| f.seat.title());
        }
    }
    // The ship camera's own title (SHIP CAMERA) over the free camera's station title.
    if let Some(t) = c
        .view
        .title_string()
        .filter(|_| c.view.mode == ViewMode::Ship)
    {
        m.title = Some(t);
    }
    // The optic's aim for the UZO's bearing strip (relative to the bow; our reading: the
    // observed boat headed north, so true and relative bearings were the same).
    m.optic_look = c
        .view
        .optic()
        .map(|_| c.view.look.to_degrees().rem_euclid(360.0) as f32);
    // The open manual page: the game's book page by class in the original's book.
    if c.attack.book.open
        && let Some(page) = c.attack.book.current()
        && let Some(entry) = c
            .book
            .iter()
            .find(|b| b.class.eq_ignore_ascii_case(&page.class))
    {
        m.recognition = Some(RecognitionModel {
            entry: entry.entry.clone(),
            selected: c.attack.notepad.ship == Some(c.attack.book.page),
        });
    }
    m.stadimeter = Some(StadimeterModel {
        mast: c.attack.notepad.mast.map(|v| v as f32),
        angle: None,
        range: c.attack.notepad.range.map(|v| v as f32),
        measuring: c.attack.stadimeter.is_some(),
    });
    let Some(p) = snap.player.as_ref() else {
        return m;
    };
    m.crew = crew_model(c, p);
    let boat = snap.units.get(p.id.index()).filter(|u| u.id == p.id);
    let heading = boat.map_or(0.0, |b| b.heading);
    m.heading = degrees(heading);
    m.speed = boat.map_or(0.0, |b| (b.speed * MS_TO_KNOTS) as f32);
    m.ordered_course = p.ordered_course.map(degrees);
    m.ordered_speed = p.ordered_speed.map(|s| (s * MS_TO_KNOTS) as f32);
    m.telegraph = telegraph_of(p.telegraph);
    m.answered_telegraph = telegraph_of(p.answered_telegraph);
    m.rudder = p.rudder.to_degrees() as f32;
    m.ordered_rudder = p.ordered_rudder.map(|r| r.to_degrees() as f32);
    m.depth = p.keel_depth as f32;
    m.ordered_depth = p.ordered_depth as f32;
    m.periscope_depth = opensh_sim::orders::periscope_depth(p) as f32;
    // At a periscope: the height scale's marker and the cover (`eyepiece`).
    if matches!(c.station, Station::AttackPeriscope | Station::ObsPeriscope) {
        let v = &p.periscopes[station_scope(c.station).index()];
        m.periscope_depth = crate::eyepiece::scale_mark(p.keel_depth, v.head_height) as f32;
        m.periscope_cover = Some(crate::eyepiece::cover_open(
            v.extension * v.travel,
            v.working,
        ));
    }
    m.crush_depth = p.crush_depth.map(|d| d as f32);
    m.battery = (p.max_speed_submerged > 0.0).then_some(p.battery as f32);
    if let Some(s) = &p.supplies {
        m.fuel = Some(s.fuel as f32);
        m.compressed_air = Some(s.compressed_air as f32);
        m.co2 = Some(s.air_gauge as f32);
    }
    m.silent_running = p.silent_running;
    m.noise = p.noise as f32;
    m.detection_time = p.detection_time.map(|t| t as f32);
    m.noise_meter_hidden = p.realism.no_noise_meter;
    // The mods' visibility report (`Fog_*` levels): the weather's sea-level visibility, the
    // number the sensors and the renderer use (via the log, which follows the snapshot's
    // weather), and its wind for the high-winds level.
    // Deep, GWX's report hides and OAE's meter reads clear (the profile's `[REPORTS]`).
    let rules = c.log.rules();
    let deeper = |d: Option<f64>| d.is_some_and(|d| p.keel_depth > d);
    m.visibility = if deeper(rules.visibility_clear_below) {
        None
    } else {
        c.log.visibility().map(|v| v as f32)
    };
    m.visibility_hidden = deeper(rules.visibility_hidden_below);
    m.wind_speed = snap
        .weather
        .as_ref()
        .map(|w| w.conditions.wind_speed as f32);
    m.contacts = snap.contacts.len().max(p.sound_contacts.len());
    m.tubes = p
        .tubes
        .iter()
        .map(|t| TubeModel {
            stern: t.stern,
            lamp: if t.reload_seconds > 0.0 {
                TubeLamp::Loading
            } else if t.loaded.is_some() {
                TubeLamp::Ready
            } else {
                TubeLamp::Empty
            },
            torpedo: t.loaded.clone(),
            torpedo_type: t
                .loaded
                .as_ref()
                .and(t.type_index)
                .and_then(|k| u8::try_from(k).ok()),
        })
        .collect();
    m.selected_tube = usize::from(p.tdc.map_or(c.fire.tube, |t| t.tdc.tube));
    m.attack_scale = c.attack_scale.map(|(px, m)| (px as f32, m as f32));
    m.torpedoes_running = snap
        .units
        .iter()
        .filter(|u| {
            u.kind == UnitKind::Torpedo && u.alive && !u.removed && u.launcher == Some(p.id)
        })
        .count();
    m.tdc = p.tdc.map(|t| {
        let identified = c
            .attack
            .notepad
            .ship
            .and_then(|i| c.attack.book.get(i))
            .map(|page| page.class.clone());
        TdcModel {
            bearing: degrees(t.tdc.bearing - heading),
            range: t.tdc.range as f32,
            angle_on_bow: signed_degrees(t.aob),
            target_speed: (t.tdc.target_speed * MS_TO_KNOTS) as f32,
            gyro_angle: t.solution.map_or(0.0, |s| degrees(s.gyro)),
            unsolved: t.solution.is_none(),
            torpedo_depth: t.tdc.depth as f32,
            torpedo_speed_setting: t.tdc.speed_setting,
            torpedo_speed: t.torpedo_speed.map_or(0.0, |s| (s * MS_TO_KNOTS) as f32),
            magnetic: t.tdc.pistol == Pistol::Magnetic,
            salvo: t.tdc.salvo,
            salvo_tubes: t.tdc.salvo_tubes,
            salvo_preset: t.salvo_preset(),
            salvo_labels: t.salvo_presets.iter().map(salvo_label).collect(),
            spread: t.tdc.spread.to_degrees() as f32,
            auto_update: t.tdc.auto_update,
            locked: t.tdc.lock.is_some(),
            target_name: identified,
            run_time: t.solution.map(|s| s.run_time as f32),
        }
    });
    m.attack = p.tdc.map(|t| attack_model(p, &t));
    if c.view.optic().is_some() {
        m.card = target_card(c);
    }
    if c.attack.weapons_screen {
        m.weapons = Some(weapons_model(
            p,
            &m.tubes,
            boat.map_or(1, |b| boat_type(&b.class)),
            c.attack.torpedo_card,
        ));
    }
    m.damage = p
        .damage
        .as_ref()
        .map(|d| damage_model(d, boat.map(|b| boat_type(&b.class)), has_repair_team(p)));
    m
}

/// The weapons screen (`HudModel.weapons`): tubes with their lamps (the HUD's tube
/// lamps) and torpedo types, the stores place by place (the bow room's extra places
/// last), the open card, the "Auto Loading" switch.
pub fn weapons_model(
    p: &opensh_sim::snapshot::PlayerView,
    lamps: &[TubeModel],
    boat_type: usize,
    card: Option<u8>,
) -> WeaponsModel {
    let ty = |t: i32| u8::try_from(t).ok();
    let tubes = |stern: bool| {
        p.tubes
            .iter()
            .zip(lamps)
            .filter(|(t, _)| t.stern == stern)
            .map(|(t, l)| WeaponsTube {
                torpedo: t.type_index.and_then(ty),
                lamp: l.lamp,
            })
            .collect()
    };
    let list = |v: &[Option<i32>]| v.iter().map(|t| t.and_then(ty)).collect();
    WeaponsModel {
        boat_type,
        auto_loading: p.stores.auto_loading,
        fore_extra: p.stores.fore_extra,
        fore_tubes: tubes(false),
        aft_tubes: tubes(true),
        fore_reserve: list(&p.stores.fore_reserve),
        aft_reserve: list(&p.stores.aft_reserve),
        fore_external: list(&p.stores.fore_external),
        aft_external: list(&p.stores.aft_external),
        card,
    }
}

/// The simulation's place of a weapons-page place (group, place in the group); tubes are
/// numbered bow first (`n_fore` bow tubes).
pub fn store_place(
    group: opensh_ui::hud::weapons::WeaponGroup,
    place: u8,
    n_fore: usize,
) -> opensh_sim::weapons::StorePlace {
    use opensh_sim::weapons::{Store, StorePlace};
    use opensh_ui::hud::weapons::WeaponGroup as G;
    match group {
        G::ForeTubes => StorePlace::new(Store::Tube, place),
        G::AftTubes => StorePlace::new(
            Store::Tube,
            u8::try_from(n_fore)
                .unwrap_or(u8::MAX)
                .saturating_add(place),
        ),
        G::ForeReserve => StorePlace::new(Store::ForeReserve, place),
        G::AftReserve => StorePlace::new(Store::AftReserve, place),
        G::ForeExternal => StorePlace::new(Store::ForeExternal, place),
        G::AftExternal => StorePlace::new(Store::AftExternal, place),
    }
}

/// The page's order for a dropped torpedo.
pub fn move_command(
    p: &opensh_sim::snapshot::PlayerView,
    from: (opensh_ui::hud::weapons::WeaponGroup, u8),
    to: (opensh_ui::hud::weapons::WeaponGroup, u8),
) -> opensh_sim::Command {
    let n_fore = p.tubes.iter().filter(|t| !t.stern).count();
    opensh_sim::Command::Weapons(opensh_sim::weapons::WeaponsCommand::Move {
        from: store_place(from.0, from.1, n_fore),
        to: store_place(to.0, to.1, n_fore),
    })
}

/// The optics' target card (`HudModel.card`): the crew's estimate of the ship under the
/// crosshair or locked (assisted targeting), else the notepad; the class shown by its
/// recognition-manual name.
pub fn target_card(c: &HudContext<'_>) -> TargetCard {
    let ctx = AttackContext {
        snap: c.snapshot,
        view_bearing: crate::headless::view_bearing(c.view, c.snapshot),
        pick: TargetPick::of_view(c.view),
    };
    let card = c.attack.card(&ctx);
    TargetCard {
        ship: card.class.map(|class| {
            c.book
                .iter()
                .find(|b| b.class.eq_ignore_ascii_case(&class))
                .map(|b| b.entry.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or(class)
        }),
        range: card.range.map(|r| r as f32),
        angle_on_bow: card.aob.map(signed_degrees),
        speed: card.speed.map(|v| (v * MS_TO_KNOTS) as f32),
    }
}

/// The TDC page's pattern dials and FaT/LuT buttons (`HudModel.attack`): which tubes hold
/// a pattern torpedo (`TubeView.guidance`), the pattern settings of the TDC, the automatic
/// straight run (the selected tube's solution run), the selected tube's validity.
pub fn attack_model(
    p: &opensh_sim::snapshot::PlayerView,
    t: &opensh_sim::tdc::TdcView,
) -> AttackModel {
    use opensh_sim::weapons::{DEFAULT_LEG, DEFAULT_STRAIGHT_RUN, GuidanceKind};
    let pattern = t.tdc.pattern;
    let selected = p.tubes.iter().find(|tube| tube.index == t.tdc.tube);
    let first_leg = selected
        .and_then(|tube| tube.pattern_legs.first().copied())
        .unwrap_or(DEFAULT_LEG);
    let signed = |r: f64| ((r.to_degrees() + 180.0).rem_euclid(360.0) - 180.0) as f32;
    AttackModel {
        pattern_tubes: p
            .tubes
            .iter()
            .map(|tube| matches!(tube.guidance, Some(GuidanceKind::Fat | GuidanceKind::Lut)))
            .collect(),
        pattern: PatternModel {
            straight_run: pattern.straight_run.map(|m| m as f32),
            auto_run: t.solution.map_or(DEFAULT_STRAIGHT_RUN, |s| s.run_distance) as f32,
            second_gyro: signed(pattern.second_gyro),
            leg: pattern.leg.unwrap_or(first_leg) as f32,
            angle: if pattern.starboard {
                pattern.angle.to_degrees() as f32
            } else {
                -(pattern.angle.to_degrees() as f32)
            },
        },
        solution_valid: selected
            .filter(|tube| tube.loaded.is_some())
            .map(|tube| tube.solution_valid())
            .or_else(|| t.solution.map(|s| s.gyro_ok && s.range_ok)),
    }
}

/// The damage page (`HudModel.damage`) from the simulation's view: per location its
/// colour, flooding, clocks and state, the equipment not functional, the team.
pub fn damage_model(
    d: &opensh_sim::damage::BoatDamageView,
    boat_type: Option<usize>,
    team: bool,
) -> DamageModel {
    use opensh_sim::damage::SystemStatus;
    DamageModel {
        boat_type: boat_type.unwrap_or(1),
        compartments: d
            .locations
            .iter()
            .map(|l| DamageCompartmentModel {
                id: l.location.id() as u8,
                level: if l.destroyed { 3 } else { l.level.tint() },
                flooding: l.flooding.clamp(0.0, 1.0) as f32,
                repair_time: l.estimate.map(|t| t as f32),
                flood_time: l.flood_time.map(|t| t as f32),
                destroyed: l.destroyed,
            })
            .collect(),
        systems: d
            .equipment
            .iter()
            .filter(|e| e.status != SystemStatus::Functional)
            .map(|e| DamageSystemModel {
                slot: e.slot,
                status: e.status as u8,
                health: e.health.clamp(0.0, 1.0) as f32,
                variant: 0,
            })
            .collect(),
        team: d.team_at.map(|c| c.id() as u8),
        team_order: d.team_order.map(|c| c.id() as u8),
        team_available: team,
        team_power: d.team_power as f32,
        estimate_hours: d.estimate_step.is_some_and(|s| (s - 3600.0).abs() < 0.5),
    }
}

/// What the game does besides the boat's orders.
#[derive(Debug, Clone, PartialEq)]
pub enum GameOp {
    /// Switch to a station.
    Station(Station),
    /// Time compression one step up (+1) or down (-1).
    Compression(i32),
    /// Pause or resume.
    TogglePause,
    /// Raise or lower the periscope.
    TogglePeriscope,
    /// The periscope lever held up (1), down (-1) or let go (0): raise or lower the
    /// station's periscope while held, stop it where it is when let go.
    PeriscopeLever(i8),
    /// The navigator returns to the plotted course.
    ReturnToCourse,
    /// The navigator reports the water under the keel.
    DepthUnderKeel,
    /// The radio man sends a weather report (string 2907, "Send weather report").
    WeatherReport,
    /// An officer reports the weather (the data's `Report_weather`, the menus' "Weather",
    /// string 2851): the weather summary (string 4128).
    ReportWeather,
    /// The watch officer reports the nearest visual contact (the data's
    /// `Report_nearest_visual_contact`, "Nearest visual contact", string 2968).
    NearestVisual,
    /// The chief puts the diesels on recharge (`true`) or standard propulsion (the data's
    /// `Propulsion_recharge` / `Propulsion_standard`, his menu's "Recharge" / "Standard").
    Propulsion(bool),
    /// The weapons officer identifies the target in the recognition manual (the data's
    /// `WP_Identify_target`, "Identify target", string 1073; refused with the realism
    /// switch `NoWeaponOfficerAssist`).
    IdentifyTarget,
    /// The chief engineer reports a supply (his menu's "Fuel Level", "CO2 Level",
    /// "Compressed Air Level", strings 2819, 2821, 2822).
    EngineerReport(opensh_gamesound::events::SupplyReport),
    /// A request to headquarters or an outcome of a career patrol (the radio man's menu);
    /// `order` is the menu entry, done as itself where the set's switch does not offer
    /// the request (stock's "Report contacts" on the button the packs relabel "Abandon").
    Request {
        /// What is asked.
        request: crate::campaign::career::PatrolRequest,
        /// The menu entry (layout name).
        order: String,
    },
    /// The weapons officer picks a target and sends his solution to the TDC (refused with
    /// the realism switch `NoWeaponOfficerAssist`).
    OfficerSolution,
    /// An order to the sound man (`crate::sonar_watch`): report, follow, sweep, repeat.
    Sonar(crate::sonar_watch::SonarOrder),
    /// A map tool button.
    MapTool(opensh_ui::hud::MapTool),
    /// The torpedo speed setting (index).
    SpeedSetting(u8),
    /// A command of the data's key table (lower-case name), done as its key does: an
    /// officer's menu entry whose order is a keyed command (`heading_to_view`, ...).
    Command(&'static str),
    /// A navigator's report of the plotted course or the fuel (his "Reports" menu).
    Navigator(crate::map::NavAsk),
    /// The navigator plots a search pattern (1-based: the data's `Menu/Patterns`).
    SearchPattern(u8),
    /// The navigator's "Plot course": the navigation map with the course tool in hand.
    PlotCourse,
    /// The sound man's range to the locked target by an active ping (his "Sonar" menu:
    /// "Estimate range to contact", `precise`: "Precise range to contact").
    SonarRange {
        /// The precise range (else the range word).
        precise: bool,
    },
    /// The radio man's gramophone.
    Gramophone(opensh_gamesound::gramophone::GramophoneOrder),
    /// Something OpenSH does not do yet (an order or a button), for the log.
    Unavailable(String),
}

/// One effect of a HUD command: a player action (boat orders, attack stations) or a
/// game operation.
#[derive(Debug, Clone, PartialEq)]
pub enum HudOp {
    /// Through the same path as the keys (`controls::to_commands`, `AttackUi::apply`).
    Order(Action),
    /// The game's own.
    Game(GameOp),
}

/// The officers off their posts (the bottom bar's portraits disabled; the observer,
/// 2026-12-13, screenshot: CE, NO and WP moved off the command room; 2026-12-14: an empty
/// post or its man out of action, the sound man's and radioman's places included).
pub fn officers_away(player: Option<&PlayerView>) -> Vec<Officer> {
    let Some(crew) = player.and_then(|p| p.crew.as_ref()) else {
        return Vec::new();
    };
    crew.away
        .iter()
        .map(|p| crate::officer_gate::officer(*p))
        .collect()
}

/// An officer order without a command of its own in the HUD, by layout name (without
/// `&`).
fn officer_order(officer: Officer, order: &str) -> Vec<HudOp> {
    let n = order.to_ascii_lowercase();
    let n = n.as_str();
    let order_op = |a| vec![HudOp::Order(a)];
    let engineer = |r| vec![HudOp::Game(GameOp::EngineerReport(r))];
    let request = |request| {
        vec![HudOp::Game(GameOp::Request {
            request,
            order: order.to_string(),
        })]
    };
    let guns = crate::guns_ui::officer_order(n);
    if !guns.is_empty() {
        return guns
            .into_iter()
            .map(|g| HudOp::Order(Action::Gun(g)))
            .collect();
    }
    if let Some(op) = menu_op(officer, n) {
        return vec![HudOp::Game(op)];
    }
    match n {
        "rise snorkel" | "raise snorkel" => order_op(Action::Snorkel(Some(true))),
        // The watch to the bridge (the crew model's men from the quarters).
        "watch crew" => order_op(Action::Crew(opensh_sim::crew::CrewCommand::Station(
            opensh_sim::crew::Compartment::Bridge,
        ))),
        "lower snorkel" => order_op(Action::Snorkel(Some(false))),
        "knuckle port" | "double knuckle port" => order_op(Action::Rudder(-HARD_RUDDER_DEG)),
        "knuckle starboard" | "double knuckle starboard" => {
            order_op(Action::Rudder(HARD_RUDDER_DEG))
        }
        "no return to course" => vec![HudOp::Game(GameOp::ReturnToCourse)],
        _ if n.contains("keel") => vec![HudOp::Game(GameOp::DepthUnderKeel)],
        "send weather report" => vec![HudOp::Game(GameOp::WeatherReport)],
        "weather" | "weather report" => vec![HudOp::Game(GameOp::ReportWeather)],
        "wa nearest visual contact" | "nearest visual contact" => {
            vec![HudOp::Game(GameOp::NearestVisual)]
        }
        "wp identify target" | "identify target" => vec![HudOp::Game(GameOp::IdentifyTarget)],
        // The chief's propulsion menu (`Propulsion_standard` / `Propulsion_recharge`).
        "standard" => vec![HudOp::Game(GameOp::Propulsion(false))],
        "recharge" => vec![HudOp::Game(GameOp::Propulsion(true))],
        "fuel level" => engineer(SupplyReport::Fuel),
        "co2 level" => engineer(SupplyReport::Oxygen),
        "compressed air level" => engineer(SupplyReport::CompressedAir),
        "send contact report" => request(PatrolRequest::ContactReport),
        "send patrol report" => request(PatrolRequest::StatusReport),
        // The packs relabel stock's "Report contacts" (2905) "Abandon U-boat!".
        "report contacts" | "abandon" => request(PatrolRequest::AbandonShip),
        "request_new_grid" | "request new grid" => request(PatrolRequest::NewGrid),
        "wp fire torpedo" | "fire torpedo" => order_op(Action::Fire(FireSpec::default())),
        // The weapons officer's own target and solution (realism may refuse it).
        _ if officer == Officer::Weapons
            && (n.contains("target nearest")
                || n.contains("target recommended")
                || n.contains("solution to target")) =>
        {
            vec![HudOp::Game(GameOp::OfficerSolution)]
        }
        // The weapons officer locks and gives his estimate (the card's tick).
        _ if n.contains("target nearest") || n.contains("target recommended") => vec![
            HudOp::Order(Action::Attack(AttackAction::Lock)),
            HudOp::Order(Action::Attack(AttackAction::Send)),
        ],
        "one sweep" | "continuous sweep" if officer == Officer::Sonar => {
            order_op(Action::SonarPing)
        }
        // The sound man's hydrophone orders (strings 2883-2890).
        _ if sonar_order(n).is_some() => sonar_order(n)
            .map(|o| vec![HudOp::Game(GameOp::Sonar(o))])
            .unwrap_or_default(),
        _ => vec![HudOp::Game(GameOp::Unavailable(order.to_string()))],
    }
}

/// The menu entries that are the data's keyed commands or the navigator's, sound man's and
/// radio man's own operations (layout name, lower case, without `&`; all three sets'
/// menus).
fn menu_op(officer: Officer, n: &str) -> Option<GameOp> {
    use opensh_gamesound::gramophone::GramophoneOrder as G;
    let command = |c| Some(GameOp::Command(c));
    match (officer, n) {
        // The chief's maneuvers (GWX's "CE NEW Maneuvers": its rudder entries are the
        // stock keys' hard rudder, *our reading*), decoys, the view's heading.
        (_, "leave decoys") => command("deploy_decoys"),
        (_, "heading to view") => command("heading_to_view"),
        (_, "rudder left") => command("rudder_hard_to_port"),
        (_, "rudder right") => command("rudder_hard_to_starboard"),
        (_, "rudder amidship") => command("rudder_amidship"),
        (_, "ce maintain depth") => command("order_maintain_depth"),
        (_, "ce dive") => command("dive"),
        (_, "ce surface") => command("surface"),
        (_, "ce snorkel depth") => command("snorkel_depth"),
        (_, "ce captains bed view") => command("captains_bed_view"),
        // GWX's "use periscope": each scope all the way up or down.
        (_, "rise obs periscope") => command("rise_whole_obs_periscope"),
        (_, "lower obs periscope") => command("lower_whole_obs_periscope"),
        (_, "rise atk periscope") => command("rise_whole_periscope"),
        (_, "lower atk periscope") => command("lower_whole_periscope"),
        // The packs' tube doors (OAE "Open tube", GWX "WP Open tube").
        (_, "open tube" | "wp open tube") => command("open_sel_torpedo_tube"),
        (_, "close tube" | "wp close tube") => command("close_sel_torpedo_tube"),
        // The weapons officer's solution on the attack map.
        (_, "solution on map" | "wp solution on map") => Some(GameOp::Station(Station::AttackMap)),
        // The radio man's radar.
        (Officer::Radio, "one sweep") => command("radar_one_sweep"),
        (Officer::Radio, "continuous sweep") => command("radar_continuous_sweep"),
        (Officer::Radio, "turn off") => command("radar_turn_off"),
        (Officer::Radio, "play") => Some(GameOp::Gramophone(G::Play)),
        (Officer::Radio, "stop") => Some(GameOp::Gramophone(G::Stop)),
        (Officer::Radio, "next") => Some(GameOp::Gramophone(G::Next)),
        (Officer::Radio, "prev") => Some(GameOp::Gramophone(G::Prev)),
        // The navigator.
        (_, "no plot course" | "plot course") => Some(GameOp::PlotCourse),
        (_, "pattern 1") => Some(GameOp::SearchPattern(1)),
        (_, "pattern 2") => Some(GameOp::SearchPattern(2)),
        (_, "pattern 3") => Some(GameOp::SearchPattern(3)),
        // The stock layout names this entry "Time to turn"; its tooltip and the manual
        // make it the maximum range at the current speed (string 2847).
        (_, "time to turn" | "maximum range at current speed") => {
            Some(GameOp::Navigator(crate::map::NavAsk::MaxRange))
        }
        (_, "time to course end") => Some(GameOp::Navigator(crate::map::NavAsk::TimeToEnd)),
        (_, "range to course end") => Some(GameOp::Navigator(crate::map::NavAsk::RangeToEnd)),
        // The sound man's active sonar.
        (_, "estimate range to contact") => Some(GameOp::SonarRange { precise: false }),
        (_, "precise range to contact") => Some(GameOp::SonarRange { precise: true }),
        _ => None,
    }
}

/// The sound man's order of a sonar-menu entry (layout name, lower case, without `&`).
fn sonar_order(n: &str) -> Option<crate::sonar_watch::SonarOrder> {
    use crate::sonar_watch::SonarOrder as S;
    Some(match n {
        "normal sweep" => S::Sweep,
        "follow nearest sound contact" => S::Follow { warship: false },
        "follow nearest sound warship contact" | "follow nearest warship sound contact" => {
            S::Follow { warship: true }
        }
        "report on nearest contact" | "report on nearest sound contact" => {
            S::Report { warship: false }
        }
        "report on nearest warship contact" => S::Report { warship: true },
        "repeat last report" => S::Repeat,
        _ => return None,
    })
}

/// A stations-column button that is not a station (OAE's "DF Antenna Up", "Flag Down",
/// "Radar Up"; the buttons carry the menu ids of the officer commands the pack's keys
/// use).
fn shortcut(name: &str) -> Vec<HudOp> {
    use opensh_sim::fittings::Fitting;
    let n = name.trim().to_ascii_lowercase();
    let fit = |f, up| vec![HudOp::Order(Action::Fitting(f, up))];
    match n.as_str() {
        "df antenna up" => fit(Fitting::Aerial, true),
        "df antenna down" => fit(Fitting::Aerial, false),
        "flag up" => fit(Fitting::Flag, true),
        "flag down" => fit(Fitting::Flag, false),
        // The pack's radar keys: Shift+R a continuous sweep, Ctrl+R off.
        "radar up" => vec![
            HudOp::Order(Action::Radar(Some(true))),
            HudOp::Order(Action::RadarFocus(false)),
        ],
        "radar down" => vec![HudOp::Order(Action::Radar(Some(false)))],
        _ => vec![HudOp::Game(GameOp::Unavailable(name.to_string()))],
    }
}

/// What a HUD command does in the game (`documentation/ui/README.md`, the HudCommand table).
pub fn ops(cmd: &HudCommand) -> Vec<HudOp> {
    let order = |a| vec![HudOp::Order(a)];
    let attack = |a| vec![HudOp::Order(Action::Attack(a))];
    let game = |g| vec![HudOp::Game(g)];
    let tdc = |c| vec![HudOp::Order(Action::Tdc(c))];
    match cmd {
        HudCommand::Telegraph(t) => order(Action::Telegraph(engine_order(*t))),
        HudCommand::Speed(kn) => order(Action::Speed(f64::from(*kn))),
        HudCommand::Course(deg) => order(Action::Course(f64::from(*deg))),
        HudCommand::Rudder(deg) => order(Action::Rudder(f64::from(*deg))),
        HudCommand::Depth(m) => order(Action::Depth(f64::from(*m))),
        // The simulation has no ballast blowing yet: surface (`documentation/ui/README.md`).
        HudCommand::Surface => order(Action::Surface),
        HudCommand::EmergencySurface => order(Action::BlowBallast),
        HudCommand::PeriscopeDepth => order(Action::PeriscopeDepth),
        HudCommand::CrashDive => order(Action::CrashDive),
        HudCommand::SilentRunning(on) => order(Action::SilentRunning(Some(*on))),
        HudCommand::Station(s) => game(GameOp::Station(*s)),
        HudCommand::Shortcut(name) => shortcut(name),
        HudCommand::TimeCompression(d) => game(GameOp::Compression(*d)),
        HudCommand::TogglePause => game(GameOp::TogglePause),
        HudCommand::OfficerOrder { officer, order } => officer_order(*officer, order),
        // The weapons officer's and the watch officer's "Weapons management" (the manual:
        // one screen for torpedoes, deck gun and flak ammunition).
        HudCommand::OpenPage(page)
            if page.trim().eq_ignore_ascii_case("page torpedo")
                || page.trim().eq_ignore_ascii_case("page shell") =>
        {
            attack(AttackAction::WeaponsScreen(Some(true)))
        }
        HudCommand::OpenPage(page) => game(GameOp::Unavailable(page.clone())),
        HudCommand::SelectTube(t) => attack(AttackAction::Tube(*t)),
        HudCommand::Fire => order(Action::Fire(FireSpec::default())),
        HudCommand::ToggleLock => attack(AttackAction::ToggleLock),
        HudCommand::TogglePeriscope => game(GameOp::TogglePeriscope),
        HudCommand::PeriscopeLever(d) => game(GameOp::PeriscopeLever(*d)),
        HudCommand::ToggleRecognitionManual => attack(AttackAction::BookToggle),
        HudCommand::NotepadAccept => attack(AttackAction::Send),
        HudCommand::NotepadReject => attack(AttackAction::Reset),
        HudCommand::MapTool(tool) => game(GameOp::MapTool(*tool)),
        HudCommand::UnknownMapButton(name) => game(GameOp::Unavailable(name.clone())),
        HudCommand::Tdc(s) => match *s {
            TdcSetting::Bearing(deg) => order(Action::TdcRelativeBearing(f64::from(deg))),
            TdcSetting::Range(m) => tdc(TdcCommand::Range(f64::from(m).max(0.0))),
            TdcSetting::AngleOnBow(deg) => tdc(TdcCommand::AngleOnBow(f64::from(deg).to_radians())),
            TdcSetting::TargetSpeed(kn) => tdc(TdcCommand::TargetSpeed(
                f64::from(kn).max(0.0) / MS_TO_KNOTS,
            )),
            TdcSetting::TorpedoDepth(m) => attack(AttackAction::SetDepth(f64::from(m))),
            TdcSetting::TorpedoSpeed(i) => game(GameOp::SpeedSetting(i)),
            TdcSetting::Magnetic(on) => tdc(TdcCommand::Pistol(if on {
                Pistol::Magnetic
            } else {
                Pistol::Impact
            })),
            TdcSetting::Salvo(on) => attack(AttackAction::Salvo(on)),
            TdcSetting::SalvoPreset(n) => attack(AttackAction::SalvoPreset(n)),
            TdcSetting::Tube(t) => attack(AttackAction::Tube(t)),
            TdcSetting::Spread(deg) => attack(AttackAction::SetSpread(f64::from(deg).to_radians())),
            TdcSetting::AutoUpdate(on) => tdc(TdcCommand::AutoUpdate(on)),
        },
    }
}

/// The simulation order of a TDC pattern dial (`documentation/ui/README.md`, `AttackCommand`):
/// straight run and leg in metres, the second gyro angle signed, the pattern angle's size
/// (the dial's sign has no known meaning).
pub fn attack_command(c: AttackCommand) -> TdcCommand {
    match c {
        AttackCommand::StraightRun(m) => TdcCommand::StraightRun(Some(f64::from(m.max(0.0)))),
        AttackCommand::SecondGyro(deg) => TdcCommand::SecondGyro(f64::from(deg).to_radians()),
        AttackCommand::PatternLeg(m) => TdcCommand::PatternLeg(Some(f64::from(m.max(0.0)))),
        AttackCommand::PatternAngle(deg) => {
            TdcCommand::PatternAngle(f64::from(deg.abs()).to_radians())
        }
    }
}

/// The boat has men in its damage-control team (a boat without a crew model: yes).
pub fn has_repair_team(p: &opensh_sim::snapshot::PlayerView) -> bool {
    p.crew.as_ref().is_none_or(|c| {
        c.compartments
            .iter()
            .find(|v| v.compartment == opensh_sim::crew::Compartment::DamageControl)
            .is_some_and(|v| !v.crew.is_empty())
    })
}

/// Why a damage-page order cannot be carried out (the menu string's id),
/// checked before it is sent: no damage-control team (504), or a location outside the
/// pressure hull while submerged (109).
pub fn repair_refusal(
    p: &opensh_sim::snapshot::PlayerView,
    target: Option<opensh_sim::crew::Compartment>,
) -> Option<u32> {
    p.damage.as_ref()?;
    if target.is_some() && !has_repair_team(p) {
        return Some(504);
    }
    if target.is_some_and(|t| t.is_outside()) && !p.surfaced {
        return Some(109);
    }
    None
}

/// The mission orders page of a single mission (its briefing), by the mission's virtual
/// path; `None` for the built-in scenarios and missions without a briefing.
pub fn orders_for(vfs: &Vfs, lang: &str, mission: &str) -> Option<OrdersModel> {
    let norm = |p: &str| p.replace('\\', "/").to_ascii_lowercase();
    opensh_ui::missions::list_single_missions(vfs, lang)
        .into_iter()
        .find(|m| norm(&m.path) == norm(mission))
        .and_then(|m| orders_of_briefing(&m.briefing))
}

/// The orders page of a briefing text.
pub fn orders_of_briefing(briefing: &str) -> Option<OrdersModel> {
    (!briefing.trim().is_empty()).then(|| OrdersModel {
        briefing: briefing.to_string(),
        ..OrdersModel::default()
    })
}

/// Parses a station name for `--station` (`command-room`, `attack-periscope`,
/// `obs-periscope`, `bridge`, `uzo`, `binoculars`, `nav-map`, `attack-map`, `crew`,
/// `orders`, `captains-log`, `radio-messages`, `radio-room`, `deck-gun`, `flak-gun`,
/// `free-camera`).
pub fn parse_station(s: &str) -> Option<Station> {
    Some(match s.to_ascii_lowercase().replace('_', "-").as_str() {
        // `command-free` (`command-aft`): the command room's free camera (Shift+F2;
        // `crate::interior`).
        "command-room" | "command" | "command-free" | "command-aft" | "command-room-aft" => {
            Station::CommandRoom
        }
        "attack-periscope" | "periscope" => Station::AttackPeriscope,
        "obs-periscope" | "observation" => Station::ObsPeriscope,
        "bridge" => Station::Bridge,
        "uzo" => Station::Uzo,
        "binoculars" => Station::Binoculars,
        "nav-map" | "navigation-map" => Station::NavigationMap,
        "attack-map" | "tdc" => Station::AttackMap,
        "crew" => Station::Crew,
        "orders" | "mission-orders" => Station::MissionOrders,
        "captains-log" | "log" => Station::CaptainsLog,
        "radio-messages" => Station::RadioMessages,
        "radio-room" => Station::RadioRoom,
        "deck-gun" => Station::DeckGun,
        "flak-gun" => Station::FlakGun,
        "free-camera" | "external" => Station::FreeCamera,
        _ => return None,
    })
}

/// The station of a key (the original's default keys, `notes/manual/controls.md`).
pub fn station_key(code: winit::keyboard::KeyCode) -> Option<Station> {
    use winit::keyboard::KeyCode as K;
    Some(match code {
        K::F2 => Station::CommandRoom,
        K::F3 => Station::AttackPeriscope,
        K::F4 => Station::Bridge,
        K::F5 => Station::NavigationMap,
        K::F6 => Station::AttackMap,
        K::F7 => Station::Crew,
        K::F8 => Station::MissionOrders,
        K::F9 => Station::RadioRoom,
        K::F10 => Station::DeckGun,
        K::F11 => Station::FlakGun,
        K::F12 => Station::FreeCamera,
        K::KeyU => Station::Uzo,
        K::KeyO => Station::ObsPeriscope,
        K::KeyB => Station::Binoculars,
        K::KeyM => Station::RadioMessages,
        K::KeyK => Station::CaptainsLog,
        _ => return None,
    })
}

/// The periscope a station looks through (the observation periscope at its station, else
/// the attack periscope: Page Up / Page Down and the HUD lever move it).
pub fn station_scope(station: Station) -> Scope {
    match station {
        Station::ObsPeriscope => Scope::Observation,
        _ => Scope::Attack,
    }
}

/// Whether the station's optic shows the world: at a periscope station while that
/// periscope is working and out of its well (any share raised; lowered it is black, as
/// observed by an agent playing the original stock game, `notes/observed/ui/stations.md`). A
/// raised head under the water still shows the world, seen from the head's real height
/// under the surface (`periscope::awash_note`; *open value*); the other optics always (the
/// UZO's own blind reason is drawn by `periscope::blind_reason`).
pub fn optic_open(station: Station, player: Option<&PlayerView>) -> bool {
    match (station, player) {
        (Station::AttackPeriscope | Station::ObsPeriscope, Some(p)) => {
            mast_shows(&p.periscopes[station_scope(station).index()])
        }
        _ => true,
    }
}

/// Whether a periscope's optic shows the world ([`optic_open`]): working and not lowered,
/// whatever its head's height (under the water: the under-water view, not black).
pub fn mast_shows(mast: &opensh_sim::sensors::periscope::PeriscopeView) -> bool {
    mast.working && mast.extension > 0.0
}

/// The camera of a 3D station (`None` for the 2D screens). F12 is the free camera
/// ([`ViewMode::Free`]). The command room and the radio room have no interior in OpenSH
/// yet: the external camera orbiting the boat.
pub fn station_view(station: Station) -> Option<(ViewMode, bool)> {
    Some(match station {
        Station::AttackPeriscope => (ViewMode::Periscope, false),
        Station::ObsPeriscope => (ViewMode::ObsPeriscope, false),
        Station::Uzo => (ViewMode::Uzo, false),
        Station::Bridge => (ViewMode::Bridge, false),
        Station::Binoculars => (ViewMode::Bridge, true),
        // At the gun: its camera dummy (`crate::station_eye`).
        Station::DeckGun => (ViewMode::DeckGun, false),
        Station::FlakGun => (ViewMode::Flak, false),
        Station::FreeCamera => (ViewMode::Free, false),
        Station::CommandRoom | Station::RadioRoom => (ViewMode::External, false),
        _ => return None,
    })
}

/// A station on the bridge or the deck (the bridge, its binoculars, the UZO, the deck and
/// flak guns): manned only while the bridge is above water ([`station_available`]).
pub fn on_deck(station: Station) -> bool {
    matches!(
        station,
        Station::Bridge | Station::Binoculars | Station::Uzo | Station::DeckGun | Station::FlakGun
    )
}

/// Whether the boat's bridge is above water: the reference point (the surfaced waterline,
/// `Depths::reference_depth` of the gauge's keel depth) at most the simulation's surfaced
/// tolerance under the sea, the same rule that sends the bridge watch and the gun crews
/// below (`crew` `on_dive`). A dived boat's bridge is under: an agent playing the original
/// stock game found the bridge, deck gun and flak keys doing nothing at 12 m
/// (`notes/observed/ui/stations.md`, 2026-12-12). The sea's waves are not counted (the
/// simulation has none).
pub fn bridge_above_water(p: &PlayerView) -> bool {
    p.depths.reference_depth(p.keel_depth) <= opensh_sim::sensors::SURFACED_MAX_DEPTH
}

/// Whether a station can be manned now: the deck stations ([`on_deck`]) only while the
/// bridge is above water; every station without a player boat.
pub fn station_available(station: Station, player: Option<&PlayerView>) -> bool {
    !on_deck(station) || player.is_none_or(bridge_above_water)
}

/// The station shown for `station`: itself while it can be manned, else the command room
/// (a deck station when the boat dives, or a start station the dived boat cannot man).
pub fn available_station(station: Station, player: Option<&PlayerView>) -> Station {
    if station_available(station, player) {
        station
    } else {
        Station::CommandRoom
    }
}

/// The station a camera mode shows: `chosen` (the last camera station picked) while the
/// camera is still the one it set, else the station of the camera mode (the external
/// camera: `chosen` if external, else the command room).
pub fn station_of_view(view: &View, chosen: Station) -> Station {
    if station_view(chosen) == Some((view.mode, view.zoomed)) {
        return chosen;
    }
    match view.mode {
        ViewMode::Periscope => Station::AttackPeriscope,
        ViewMode::ObsPeriscope => Station::ObsPeriscope,
        ViewMode::Uzo => Station::Uzo,
        ViewMode::Bridge if view.zoomed => Station::Binoculars,
        ViewMode::Bridge => Station::Bridge,
        ViewMode::DeckGun => Station::DeckGun,
        ViewMode::Flak => Station::FlakGun,
        ViewMode::External => Station::CommandRoom,
        ViewMode::Free | ViewMode::Ship | ViewMode::Remote => Station::FreeCamera,
    }
}

/// A key the free camera uses while it is active (arrows, Home/End, the numpad's
/// 1–4 and 6–9; `notes/content/rules/commands.md`, "Free camera"): it moves the camera
/// instead of giving its usual order.
pub fn is_free_camera_key(code: winit::keyboard::KeyCode) -> bool {
    use winit::keyboard::KeyCode as K;
    matches!(
        code,
        K::ArrowUp
            | K::ArrowDown
            | K::ArrowLeft
            | K::ArrowRight
            | K::Home
            | K::End
            | K::Numpad1
            | K::Numpad2
            | K::Numpad3
            | K::Numpad4
            | K::Numpad6
            | K::Numpad7
            | K::Numpad8
            | K::Numpad9
    )
}

/// The free camera's movement from the keys held (the original's defaults: Up/Down and
/// numpad 8/2 forward/back, Left/Right and numpad 4/6 turn, Home/End and numpad 7/1
/// raise/lower, numpad 9/3 look up/down; Shift fast, Ctrl slow).
pub fn free_camera_move(
    held: &std::collections::HashSet<winit::keyboard::KeyCode>,
    shift: bool,
    ctrl: bool,
) -> crate::view::FreeMove {
    use winit::keyboard::KeyCode as K;
    let axis = |plus: [K; 2], minus: [K; 2]| {
        let on = |ks: [K; 2]| ks.iter().any(|k| held.contains(k));
        f64::from(i8::from(on(plus)) - i8::from(on(minus)))
    };
    crate::view::FreeMove {
        forward: axis([K::ArrowUp, K::Numpad8], [K::ArrowDown, K::Numpad2]),
        strafe: 0.0,
        rise: axis([K::Home, K::Numpad7], [K::End, K::Numpad1]),
        turn: axis([K::ArrowRight, K::Numpad6], [K::ArrowLeft, K::Numpad4]),
        tilt: axis([K::Numpad9, K::Numpad9], [K::Numpad3, K::Numpad3]),
        speed: if shift {
            5.0
        } else if ctrl {
            0.2
        } else {
            1.0
        },
    }
}

/// The station's own pages are replaced by an OpenSH screen drawn under the HUD: the crew
/// page (`Page barracks`) shows only with a crew model; a boat without one gets OpenSH's
/// crew screen instead.
pub fn replaces_pages(station: Station, crew_bound: bool) -> bool {
    station == Station::Crew && !crew_bound
}

/// The optic's radius as a fraction of the screen height for a view opening: the circle
/// its field fills (`ViewArea::field`; the camera's field of view follows,
/// `periscope::fov_y`).
pub fn optic_radius_of(area: &ViewArea, height: u32) -> f64 {
    f64::from(area.field) / f64::from(height.max(1))
}

/// Turns `camera` so that its view direction shows at the centre of `area` instead of
/// the screen centre (the optic's opening is off-centre on the page). The projection
/// stays centred, so the picture is rotated, not shifted: exact at the centre, a slight
/// tilt towards the edges of an opening far off-centre.
pub fn aim_camera(camera: &mut Camera, area: Rect, width: u32, height: u32) {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let f = (h / 2.0) / (camera.fov_y / 2.0).tan();
    let x = (area.x + area.w / 2.0 - w / 2.0) / f;
    let y = -(area.y + area.h / 2.0 - h / 2.0) / f;
    let yaw = x.atan();
    let pitch = (y / (1.0 + x * x).sqrt()).atan();
    let offset = Quat::from_rotation_y(-yaw) * Quat::from_rotation_x(pitch);
    camera.rotation = (camera.rotation * offset.inverse()).normalize();
}

/// OpenSH's crew screen as an image for under the HUD: right of the stations column,
/// between the title and the bottom strip (`notes/observed/ui/hud.md`: column 0.04 of the
/// 4:3 width, strip from 0.83 of the height); its buttons in screen pixels.
pub fn crew_image(
    player: &opensh_sim::snapshot::PlayerView,
    integrity: f64,
    screen: &crate::crew_ui::CrewScreen,
    messages: &opensh_gamesound::messages::Messages,
    width: u32,
    height: u32,
) -> (RgbaImage, Vec<crate::crew_ui::CrewButton>) {
    use opensh_render::overlay::OverlayCanvas;
    let left = ((f64::from(height) * 4.0 / 3.0 * 0.04).ceil() as u32 + 8).min(width / 4);
    let inner = width - left;
    let mut c = OverlayCanvas::new(inner, height);
    let scale = if height >= 700 && inner >= 1100 { 2 } else { 1 };
    let mut buttons = crate::crew_ui::draw(
        &mut c,
        player,
        integrity,
        screen,
        messages,
        scale,
        (f64::from(height) * 0.04) as i32,
        (f64::from(height) * 0.83) as i32,
    );
    let src = c.image();
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let row = (inner * 4) as usize;
    for y in 0..height as usize {
        let d = (y * width as usize + left as usize) * 4;
        pixels[d..d + row].copy_from_slice(&src.pixels[y * row..(y + 1) * row]);
    }
    for b in &mut buttons {
        b.x += left as i32;
    }
    (
        RgbaImage {
            width,
            height,
            pixels,
        },
        buttons,
    )
}

/// A square texture: transparent inside the inscribed circle, black outside (with a
/// one-pixel soft edge), to round off an optic's opening.
fn circle_mask(size: u32) -> MipLevel {
    let c = size as f32 / 2.0;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let d = (dx * dx + dy * dy).sqrt();
            let a = ((d - (c - 1.0)).clamp(0.0, 1.0) * 255.0) as u8;
            pixels.extend_from_slice(&[0, 0, 0, a]);
        }
    }
    MipLevel {
        width: size,
        height: size,
        pixels,
    }
}

/// What shows under the HUD pages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Under {
    /// The 3D view, as is (command room, bridge, 2D pages with their own art).
    Scene,
    /// The 3D view only through the optic's opening.
    Optic(ViewArea),
    /// The image set with [`GameHud::set_under`] (maps, crew screen) over the 3D view.
    Image,
}

/// The HUD of a game: the loaded interface, the binding and its GPU textures.
#[derive(Debug)]
pub struct GameHud {
    /// The interface (layout, textures, fonts, strings).
    pub ui: Ui,
    /// The HUD binding.
    pub hud: Hud,
    /// The original recognition manual's pages.
    pub book: Vec<BookPage>,
    /// The text language it was loaded in (a HUD kept for the next mission is reused only
    /// in the same language).
    pub lang: String,
    gpu: GpuUi,
    mask: Option<UiTextureHandle>,
    under: Option<(UiTextureHandle, u32, u32)>,
    /// The pixels last written into `under`'s texture: a redraw uploads only the row bands
    /// that differ from them ([`changed_rows`]).
    under_shadow: Vec<u8>,
    commands: Vec<UiCommand>,
    /// The event camera's window and icons over the HUD ([`Self::set_event_cam`]).
    event_cam: Option<EventCamHud>,
    /// The periscope eyepiece's bubbles and lens water (set each frame by the game).
    pub eyepiece: crate::eyepiece::Eyepiece,
    /// The message log's lines, kept between frames ([`HudContext::log_lines`]).
    pub log_lines: LogLines,
}

/// The event camera as the HUD shows it ([`GameHud::set_event_cam`]).
#[derive(Debug, Clone)]
pub struct EventCamHud {
    /// The window (border and close button) with the picture: the renderer's secondary
    /// view texture and its size; `None` while the window is closed.
    pub window: Option<(crate::event_cam::WindowLayout, UiTextureHandle, (u32, u32))>,
    /// The torpedo icons.
    pub icons: Vec<opensh_ui::draw::DrawCmd>,
}

impl GameHud {
    /// Loads the interface of `roots` in the text language `lang` and binds the HUD.
    pub fn load(roots: &[PathBuf], lang: &str) -> Result<GameHud> {
        let vfs = Vfs::shared(roots.to_vec()).context("opening data roots for the HUD")?;
        let book = opensh_ui::recognition::load_book(&vfs, lang);
        let ui = Ui::load(vfs, lang, CanvasPolicy::Auto).context("loading the interface")?;
        let hud = Hud::new(&ui);
        Ok(GameHud {
            ui,
            hud,
            book,
            lang: lang.to_string(),
            gpu: GpuUi::default(),
            mask: None,
            under: None,
            under_shadow: Vec::new(),
            commands: Vec::new(),
            event_cam: None,
            eyepiece: Default::default(),
            log_lines: LogLines::default(),
        })
    }

    /// The textures not loaded yet that the HUD shows at `stations`: the pages' bitmaps
    /// and font atlases, the damage sprites of boat type `boat_type` ([`boat_type`]), the
    /// event camera's window and torpedo icons. Decode them anywhere
    /// ([`opensh_ui::assets::decode_textures`], a worker thread behind the loading screen)
    /// and hand them to [`Self::finish_preload`] (`documentation/ui/gpu-backend.md`, "Preloading"). A
    /// HUD kept from an earlier mission has most of them already.
    pub fn preload_paths(&self, stations: &[Station], boat_type: usize) -> Vec<String> {
        let mut keys = self.hud.preload_paths(&self.ui, stations, boat_type);
        if let Some(page) = self.ui.tree.find_page(crate::event_cam::PAGE) {
            for k in self.ui.preload_paths(&[page], [crate::event_cam::ICON]) {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        keys
    }

    /// Adds the textures decoded for `keys` ([`Self::preload_paths`]), loads the fonts and
    /// puts every interface texture on the GPU, with the optics' mask: a first switch to
    /// a station then loads and uploads nothing. Returns the number of textures added.
    pub fn finish_preload(
        &mut self,
        renderer: &mut Renderer,
        keys: Vec<String>,
        decoded: Vec<Result<opensh_ui::assets::Texture, String>>,
    ) -> usize {
        let added = self.add_preloaded(keys, decoded);
        while !self.upload_step(renderer, std::time::Duration::MAX) {}
        added
    }

    /// The first half of [`Self::finish_preload`]: adds the decoded textures and loads the
    /// fonts; [`Self::upload_step`] then puts them on the GPU. Returns the number added.
    pub fn add_preloaded(
        &mut self,
        keys: Vec<String>,
        decoded: Vec<Result<opensh_ui::assets::Texture, String>>,
    ) -> usize {
        self.ui.add_preloaded(keys, decoded)
    }

    /// Adds textures decoded for `keys` elsewhere (a part of [`Self::preload_paths`]'s,
    /// in their order) without the fonts ([`Self::add_preloaded`] loads them). Returns the
    /// number added.
    pub fn add_decoded(
        &mut self,
        keys: Vec<String>,
        decoded: Vec<Result<opensh_ui::assets::Texture, String>>,
    ) -> usize {
        self.ui.textures.add_decoded(keys, decoded)
    }

    /// Uploads the interface's textures not on the GPU yet for about `budget` (at least
    /// one), so the loading screen keeps drawing; once all were tried, adds the optics'
    /// mask. Each uploaded texture's pixels are freed. True when done.
    pub fn upload_step(&mut self, renderer: &mut Renderer, budget: std::time::Duration) -> bool {
        if !self.upload_some(renderer, budget) {
            return false;
        }
        if self.mask.is_none() {
            self.mask = renderer
                .add_ui_texture(&[circle_mask(MASK_SIZE)])
                .inspect_err(|e| tracing::warn!("hud: optic mask: {e}"))
                .ok();
        }
        true
    }

    /// Uploads the interface's textures not on the GPU yet for about `budget` (at least
    /// one) and frees the pixels of those on the GPU; true when every texture was tried
    /// (one that fails stays off the GPU).
    pub fn upload_some(&mut self, renderer: &mut Renderer, budget: std::time::Duration) -> bool {
        let start = std::time::Instant::now();
        let gpu = &self.gpu;
        let ids: Vec<opensh_ui::assets::TextureId> = (0..self.ui.textures.len())
            .map(|i| opensh_ui::assets::TextureId(i as u32))
            .filter(|&id| !gpu.is_uploaded(id))
            .collect();
        let (count, mut tried) = (ids.len(), 0);
        self.gpu.upload_ids(
            renderer,
            &self.ui.textures,
            ids.into_iter().take_while(|_| {
                let go = tried == 0 || start.elapsed() < budget;
                tried += usize::from(go);
                go
            }),
        );
        // The pixels on the GPU are not needed again (`documentation/ui/gpu-backend.md`).
        let gpu = &self.gpu;
        self.ui.textures.release_pixels(|id| gpu.is_uploaded(id));
        tried == count
    }

    /// Whether every texture of the HUD's interface is on the GPU (after [`Self::finish_preload`]
    /// a station switch uploads nothing).
    pub fn all_uploaded(&self) -> bool {
        (0..self.ui.textures.len())
            .all(|i| self.gpu.is_uploaded(opensh_ui::assets::TextureId(i as u32)))
    }

    /// Fills the HUD from `model` (kept by the HUD, not copied) and draws it at `width` ×
    /// `height` (hit tests use this draw). The station's pages are left out where OpenSH
    /// draws its own screen.
    pub fn frame(&mut self, model: HudModel, width: u32, height: u32) -> DrawList {
        let (station, crew, damage) = (model.station, model.crew.is_some(), model.damage.is_some());
        self.hud.update(&self.ui, model);
        let viewport = Viewport::new(width, height);
        if replaces_pages(station, crew) {
            let own = opensh_ui::hud::stations::page_names(station);
            return self.hud.draw_except(&mut self.ui, viewport, own);
        }
        let mut list = self.hud.draw(&mut self.ui, viewport);
        if damage {
            self.draw_damage_clocks(&mut list, viewport);
        }
        list
    }

    /// The damage page's countdowns (`Hud::damage_clocks`, after the draw that placed the
    /// page): `mm:ss` in the layout's first font, fitted to the clock's place (flooding in
    /// light blue, repairs in amber; *our colours*: the layout has no text items there).
    fn draw_damage_clocks(&mut self, list: &mut DrawList, viewport: Viewport) {
        let clocks = self.hud.damage_clocks(&self.ui, viewport);
        if clocks.is_empty() {
            return;
        }
        let ui = &mut self.ui;
        let ids: Vec<u32> = ui.tree.layout.items.iter().filter_map(|i| i.font).collect();
        let font = ids.into_iter().find_map(|id| {
            ui.fonts
                .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, id)
                .cloned()
        });
        let Some(font) = font else {
            return;
        };
        for c in clocks {
            let scale = (c.rect.h / font.line_height.max(1.0)).clamp(0.5, 3.0);
            let tint = if c.flooding {
                [150, 200, 255, 255]
            } else {
                [255, 200, 90, 255]
            };
            // Centred both ways (`TextFlags` bits 0 and 2).
            let style = opensh_ui::draw::TextStyle::new(1 | 4, scale, tint);
            opensh_ui::draw::layout_text(&font, &c.text, c.rect, &style, &mut list.cmds);
        }
    }

    /// Advances the slide-out panels by `dt` wall seconds.
    pub fn tick(&mut self, dt: f32) {
        self.hud.tick(dt);
    }

    /// The map station's chart area and tool buttons of the last draw.
    pub fn map_view(&self) -> Option<MapView> {
        self.hud.map_view(&self.ui)
    }

    /// The optic opening of the last frame.
    pub fn view_area(&self) -> Option<ViewArea> {
        self.hud.view_area(&self.ui)
    }

    /// Feeds one input; whether the HUD used it, the player's commands and the 2D pages'
    /// commands.
    pub fn input(&mut self, input: &Input) -> (bool, Vec<HudCommand>, Vec<PageCommand>) {
        let used = self.hud.handle(&self.ui, input);
        (
            used,
            self.hud.take_commands(),
            self.hud.take_page_commands(),
        )
    }

    /// The TDC page's pattern-dial orders and the damage page's orders since the last
    /// call.
    pub fn take_extra(&mut self) -> (Vec<AttackCommand>, Vec<DamageCommand>) {
        (
            self.hud.take_attack_commands(),
            self.hud.take_damage_commands(),
        )
    }

    /// Sets (or clears) the image drawn under the HUD for [`Under::Image`]. An image of the
    /// size already shown is written into the same texture (no new texture or bind group;
    /// the 2D layer re-records with it); another size replaces the texture.
    pub fn set_under(&mut self, renderer: &mut Renderer, image: Option<&RgbaImage>) {
        let Some(img) = image else {
            if let Some((old, ..)) = self.under.take() {
                renderer.remove_ui_texture(old);
            }
            self.under_shadow = Vec::new();
            return;
        };
        let size = (img.width, img.height);
        // The same size: only the row bands that changed since the last upload (the map's
        // chart stays, its marks move; a full-screen upload took 4 ms at 1080p).
        if let Some((h, w, hh)) = self.under
            && (w, hh) == size
            && self.under_shadow.len() == img.pixels.len()
        {
            let row_bytes = img.width as usize * 4;
            let mut ok = true;
            for rows in changed_rows(&self.under_shadow, &img.pixels, row_bytes, UNDER_BAND) {
                ok &= renderer.write_ui_texture_rows(h, size, &img.pixels, rows.clone());
                let bytes = rows.start as usize * row_bytes..rows.end as usize * row_bytes;
                self.under_shadow[bytes.clone()].copy_from_slice(&img.pixels[bytes]);
            }
            if ok {
                return;
            }
        }
        if let Some((old, ..)) = self.under.take() {
            renderer.remove_ui_texture(old);
        }
        let level = MipLevel {
            width: img.width,
            height: img.height,
            pixels: img.pixels.clone(),
        };
        match renderer.add_ui_texture(std::slice::from_ref(&level)) {
            Ok(h) => {
                self.under = Some((h, img.width, img.height));
                self.under_shadow = level.pixels;
            }
            Err(e) => {
                self.under_shadow = Vec::new();
                tracing::warn!("hud: map/crew image upload failed: {e}");
            }
        }
    }

    /// The event camera's window drawn from the layout for a `width`×`height` screen.
    pub fn event_cam_window(
        &mut self,
        width: u32,
        height: u32,
    ) -> Option<crate::event_cam::WindowLayout> {
        crate::event_cam::WindowLayout::draw(&mut self.ui, width, height)
    }

    /// Torpedo icons (one per entry, true for a steam torpedo) for a screen `height`
    /// lines high.
    pub fn event_cam_icons(
        &mut self,
        steam: &[bool],
        height: u32,
    ) -> Vec<opensh_ui::draw::DrawCmd> {
        crate::event_cam::icons(&mut self.ui, steam, height)
    }

    /// Sets (or clears) the event camera shown over the HUD by [`Self::present`].
    pub fn set_event_cam(&mut self, cam: Option<EventCamHud>) {
        self.event_cam = cam;
    }

    /// The event camera's close button, if its window shows.
    pub fn event_cam_close(&self) -> Option<Rect> {
        self.event_cam
            .as_ref()
            .and_then(|c| c.window.as_ref())
            .and_then(|w| w.0.close)
    }

    /// Sets the HUD as the renderer's interface layer over `under`.
    pub fn present(
        &mut self,
        renderer: &mut Renderer,
        list: &DrawList,
        under: Under,
        width: u32,
        height: u32,
    ) -> Result<()> {
        // Only what this frame draws goes to the GPU (turning items too: the GPU turns
        // them); the HUD is drawn on the GPU only, so the uploaded images need no CPU copy.
        let mut used: Vec<_> = textures_of(&list.cmds).collect();
        if let Some(cam) = &self.event_cam {
            if let Some((layout, ..)) = &cam.window {
                used.extend(textures_of(&layout.list.cmds));
            }
            used.extend(textures_of(&cam.icons));
        }
        if self.gpu.upload_ids(renderer, &self.ui.textures, used) > 0 {
            let gpu = &self.gpu;
            self.ui.textures.release_pixels(|id| gpu.is_uploaded(id));
        }
        // Mip chains for what this frame draws smaller than its size.
        self.gpu.add_mips(renderer, &self.ui.textures, &list.cmds);
        if let Some(cam) = &self.event_cam {
            if let Some((layout, ..)) = &cam.window {
                self.gpu
                    .add_mips(renderer, &self.ui.textures, &layout.list.cmds);
            }
            self.gpu.add_mips(renderer, &self.ui.textures, &cam.icons);
        }
        let mut out = std::mem::take(&mut self.commands);
        out.clear();
        let (w, h) = (width as f32, height as f32);
        match under {
            Under::Scene => {}
            Under::Image => {
                if let Some((t, iw, ih)) = self.under {
                    out.push(UiCommand::Image {
                        texture: t,
                        src: UiRect::new(0.0, 0.0, iw as f32, ih as f32),
                        dst: UiRect::new(0.0, 0.0, w, h),
                        tint: [255; 4],
                        clip: None,
                    });
                }
            }
            Under::Optic(area) => {
                // Black around the opening (the pages may leave the sides open).
                let r = area.rect;
                let (x0, y0) = (r.x.clamp(0.0, w), r.y.clamp(0.0, h));
                let (x1, y1) = ((r.x + r.w).clamp(0.0, w), (r.y + r.h).clamp(0.0, h));
                let black = [0, 0, 0, 255];
                for dst in [
                    UiRect::new(0.0, 0.0, w, y0),
                    UiRect::new(0.0, y1, w, h - y1),
                    UiRect::new(0.0, y0, x0, y1 - y0),
                    UiRect::new(x1, y0, w - x1, y1 - y0),
                ] {
                    if dst.w > 0.0 && dst.h > 0.0 {
                        out.push(UiCommand::Fill { dst, color: black });
                    }
                }
                // Bubbles and lens water, under the page (its cover and reticle on top).
                let lens = UiRect::new(r.x, r.y, r.w, r.h);
                out.extend(self.eyepiece.commands(renderer, lens));
                if area.circular {
                    if self.mask.is_none() {
                        self.mask = renderer
                            .add_ui_texture(&[circle_mask(MASK_SIZE)])
                            .inspect_err(|e| tracing::warn!("hud: optic mask: {e}"))
                            .ok();
                    }
                    if let Some(m) = self.mask {
                        let d = r.w.min(r.h);
                        out.push(UiCommand::Image {
                            texture: m,
                            src: UiRect::new(0.0, 0.0, MASK_SIZE as f32, MASK_SIZE as f32),
                            dst: UiRect::new(r.x + (r.w - d) / 2.0, r.y + (r.h - d) / 2.0, d, d),
                            tint: [255; 4],
                            clip: None,
                        });
                    }
                }
            }
        }
        out.extend(self.gpu.commands(list));
        // The event camera over the HUD: the picture, then its border and button.
        if let Some(cam) = &self.event_cam {
            if let Some((layout, picture, (pw, ph))) = &cam.window {
                let r = layout.picture;
                out.push(UiCommand::Image {
                    texture: *picture,
                    src: UiRect::new(0.0, 0.0, *pw as f32, *ph as f32),
                    dst: UiRect::new(r.x, r.y, r.w, r.h),
                    tint: [255; 4],
                    clip: None,
                });
                out.extend(self.gpu.commands(&layout.list));
            }
            if !cam.icons.is_empty() && !crate::event_cam::layout_shows_icons(&self.ui, list) {
                out.extend(self.gpu.commands(&DrawList {
                    cmds: cam.icons.clone(),
                    placed: Vec::new(),
                }));
            }
        }
        let result = renderer.set_ui(Some(&UiFrame {
            width,
            height,
            commands: &out,
        }));
        self.commands = out;
        result.context("setting the HUD layer")
    }

    /// Bytes of the interface textures on the GPU (the levels there).
    pub fn texture_bytes(&self) -> usize {
        self.gpu.bytes()
    }

    /// The interface textures on the GPU: path, width, height and bytes of the levels there
    /// (memory reports, `crate::memory::log_hud_textures`).
    pub fn texture_list(&self) -> Vec<(String, u32, u32, usize)> {
        let textures = &self.ui.textures;
        (0..textures.len() as u32)
            .map(opensh_ui::assets::TextureId)
            .filter(|&id| self.gpu.is_uploaded(id))
            .filter_map(|id| {
                let t = textures.get(id)?;
                let bytes = self.gpu.texture_bytes(id, textures);
                Some((t.path.clone(), t.width(), t.height(), bytes))
            })
            .collect()
    }

    /// Frees the GPU images of the map and the mask (the interface textures stay with the
    /// renderer for the next mission) and resets the HUD's state for the next mission.
    pub fn release(&mut self, renderer: &mut Renderer) {
        self.set_under(renderer, None);
        if let Some(m) = self.mask.take() {
            renderer.remove_ui_texture(m);
        }
        self.eyepiece.release(renderer);
        // The next mission gets the HUD as loaded: no page, dialog, scroll position, dial
        // or slide of this one (the interface's textures and fonts stay loaded).
        self.hud = Hud::new(&self.ui);
        self.commands.clear();
        self.event_cam = None;
    }
}

/// A salvo preset as the knob's face shows it: the tubes in the data's order, in Roman
/// numerals ("I, III, II, IV"); empty for an empty position.
fn salvo_label(p: &opensh_sim::weapons::SalvoPreset) -> String {
    const ROMAN: [&str; 16] = [
        "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV",
        "XV", "XVI",
    ];
    p.tubes()
        .iter()
        .map(|&t| ROMAN[usize::from(t).min(15)])
        .collect::<Vec<_>>()
        .join(", ")
}

/// Rows per band compared and uploaded by [`GameHud::set_under`].
const UNDER_BAND: usize = 16;

/// The row ranges of an image (`row_bytes` per row) where `new` differs from `old`, in
/// bands of `band` rows, neighbouring changed bands merged: the rows to upload again.
fn changed_rows(
    old: &[u8],
    new: &[u8],
    row_bytes: usize,
    band: usize,
) -> Vec<std::ops::Range<u32>> {
    let mut out: Vec<std::ops::Range<u32>> = Vec::new();
    if row_bytes == 0 || band == 0 {
        return out;
    }
    let step = row_bytes * band;
    for (k, (a, b)) in old.chunks(step).zip(new.chunks(step)).enumerate() {
        if a == b {
            continue;
        }
        let start = (k * band) as u32;
        let end = start + (b.len() / row_bytes) as u32;
        match out.last_mut() {
            Some(last) if last.end == start => last.end = end,
            _ => out.push(start..end),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_rows_finds_and_merges_the_bands_that_differ() {
        let (w, h) = (3usize, 40usize);
        let old = vec![0u8; w * 4 * h];
        let mut new = old.clone();
        assert!(changed_rows(&old, &new, w * 4, 16).is_empty());
        // A pixel in row 2 and one in row 17: the first two bands, merged.
        new[2 * w * 4 + 1] = 9;
        new[17 * w * 4] = 9;
        assert_eq!(changed_rows(&old, &new, w * 4, 16), vec![0..32]);
        // Only the last, short band (rows 32..40).
        let mut last = old.clone();
        last[39 * w * 4 + 5] = 1;
        assert_eq!(changed_rows(&old, &last, w * 4, 16), vec![32..40]);
        // Two bands apart stay apart.
        let mut apart = old.clone();
        apart[0] = 1;
        apart[33 * w * 4] = 1;
        assert_eq!(changed_rows(&old, &apart, w * 4, 16), vec![0..16, 32..40]);
    }
    use glam::Vec3;

    #[test]
    fn salvo_labels_keep_the_data_order() {
        use opensh_sim::weapons::SalvoPreset;
        assert_eq!(
            salvo_label(&SalvoPreset::new(&[0, 2, 1, 3])),
            "I, III, II, IV"
        );
        assert_eq!(salvo_label(&SalvoPreset::default()), "");
    }

    #[test]
    fn an_unworked_station_still_shows_the_officers_share() {
        use opensh_sim::crew::{Compartment, CompartmentView, EfficiencyLevel};
        let v = CompartmentView {
            compartment: Compartment::Flak,
            capacity: 1,
            crew: Vec::new(),
            level: EfficiencyLevel::None,
            efficiency: 0.0,
            bar: 0.76,
            fatigue: 0.0,
        };
        assert!(
            (crew_bar(&v) - 0.76).abs() < 1e-6,
            "the empty flak: the officer's share"
        );
    }

    #[test]
    fn periscope_cover_only_when_lowered_or_broken() {
        use opensh_sim::sensors::periscope::PeriscopeView;
        let up = PeriscopeView {
            extension: 1.0,
            ordered: 1.0,
            head_height: 1.0,
            working: true,
            sees: true,
            ..PeriscopeView::default()
        };
        assert!(mast_shows(&up));
        // A raised head under the water still shows (the under-water view), also while
        // the scope is still rising.
        assert!(mast_shows(&PeriscopeView {
            head_height: -1.5,
            sees: false,
            ..up
        }));
        assert!(mast_shows(&PeriscopeView {
            extension: 0.25,
            head_height: -2.0,
            sees: false,
            ..up
        }));
        assert!(!mast_shows(&PeriscopeView {
            extension: 0.0,
            ..up
        }));
        assert!(!mast_shows(&PeriscopeView {
            working: false,
            ..up
        }));
    }

    #[test]
    fn roles_split_off_log_lines() {
        assert_eq!(split_role("CE: Ahead flank"), ("CE", "Ahead flank"));
        assert_eq!(split_role("Sound off"), ("", "Sound off"));
        assert_eq!(split_role("Note: x"), ("", "Note: x"));
        assert_eq!(boat_type("SSTypeVIIC"), 1);
        assert_eq!(boat_type("SSTypeIXB"), 2);
        assert_eq!(boat_type("SSTypeXXI"), 3);
        assert_eq!(boat_type("SSTypeIIA"), 0);
    }

    #[test]
    fn telegraph_round_trips() {
        for t in Telegraph::ALL {
            assert_eq!(telegraph_of(engine_order(t)), t);
        }
    }

    #[test]
    fn hud_commands_map_to_orders() {
        assert_eq!(
            ops(&HudCommand::Telegraph(Telegraph::Full)),
            vec![HudOp::Order(Action::Telegraph(EngineOrder::Full))]
        );
        assert_eq!(
            ops(&HudCommand::Depth(20.0)),
            vec![HudOp::Order(Action::Depth(20.0))]
        );
        assert_eq!(
            ops(&HudCommand::Station(Station::NavigationMap)),
            vec![HudOp::Game(GameOp::Station(Station::NavigationMap))]
        );
        assert_eq!(
            ops(&HudCommand::OfficerOrder {
                officer: Officer::ChiefEngineer,
                order: "Rise snorkel".into()
            }),
            vec![HudOp::Order(Action::Snorkel(Some(true)))]
        );
        let Some(HudOp::Order(Action::Tdc(TdcCommand::TargetSpeed(v)))) =
            ops(&HudCommand::Tdc(TdcSetting::TargetSpeed(10.0)))
                .first()
                .cloned()
        else {
            panic!("target speed");
        };
        assert!((v - 10.0 / MS_TO_KNOTS).abs() < 1e-9);
    }

    #[test]
    fn supply_and_request_orders() {
        let op = |officer, order: &str| {
            ops(&HudCommand::OfficerOrder {
                officer,
                order: order.into(),
            })
        };
        assert_eq!(
            op(Officer::ChiefEngineer, "Fuel Level"),
            vec![HudOp::Game(GameOp::EngineerReport(SupplyReport::Fuel))]
        );
        assert_eq!(
            op(Officer::Radio, "Abandon"),
            vec![HudOp::Game(GameOp::Request {
                request: PatrolRequest::AbandonShip,
                order: "Abandon".into()
            })]
        );
        assert_eq!(
            op(Officer::Radio, "Send patrol report"),
            vec![HudOp::Game(GameOp::Request {
                request: PatrolRequest::StatusReport,
                order: "Send patrol report".into()
            })]
        );
        assert_eq!(
            op(Officer::Weapons, "WP Target nearest ship"),
            vec![HudOp::Game(GameOp::OfficerSolution)]
        );
        // The chief's propulsion modes, the officers' reports, the identification.
        assert_eq!(
            op(Officer::ChiefEngineer, "Recharge"),
            vec![HudOp::Game(GameOp::Propulsion(true))]
        );
        assert_eq!(
            op(Officer::ChiefEngineer, "Standard"),
            vec![HudOp::Game(GameOp::Propulsion(false))]
        );
        assert_eq!(
            op(Officer::Navigator, "Weather"),
            vec![HudOp::Game(GameOp::ReportWeather)]
        );
        assert_eq!(
            op(Officer::Watch, "WA Nearest visual contact"),
            vec![HudOp::Game(GameOp::NearestVisual)]
        );
        assert_eq!(
            op(Officer::Weapons, "WP Identify target"),
            vec![HudOp::Game(GameOp::IdentifyTarget)]
        );
    }

    #[test]
    fn menu_entries_and_their_commands() {
        use crate::keymap::{Resolved, command_resolved, implemented};
        use crate::tdc_panel::AttackAction;
        use opensh_gamesound::gramophone::GramophoneOrder;
        let op = |officer, order: &str| {
            ops(&HudCommand::OfficerOrder {
                officer,
                order: order.into(),
            })
        };
        let game = |g| vec![HudOp::Game(g)];
        assert_eq!(
            op(Officer::Navigator, "Time to turn"),
            game(GameOp::Navigator(crate::map::NavAsk::MaxRange))
        );
        assert_eq!(
            op(Officer::Navigator, "Pattern 2"),
            game(GameOp::SearchPattern(2))
        );
        assert_eq!(
            op(Officer::Navigator, "NO Plot course"),
            game(GameOp::PlotCourse)
        );
        assert_eq!(
            op(Officer::Radio, "Next"),
            game(GameOp::Gramophone(GramophoneOrder::Next))
        );
        assert_eq!(
            op(Officer::Radio, "Turn off"),
            game(GameOp::Command("radar_turn_off"))
        );
        assert_eq!(
            op(Officer::ChiefEngineer, "Leave decoys"),
            game(GameOp::Command("deploy_decoys"))
        );
        assert_eq!(
            op(Officer::Sonar, "Precise range to contact"),
            game(GameOp::SonarRange { precise: true })
        );
        assert_eq!(
            op(Officer::Watch, "Watch crew"),
            vec![HudOp::Order(Action::Crew(
                opensh_sim::crew::CrewCommand::Station(opensh_sim::crew::Compartment::Bridge)
            ))]
        );
        assert_eq!(
            op(Officer::Watch, "Man the deck and flak guns").len(),
            2,
            "both stations"
        );
        for c in [
            "set_torpedo_pistol",
            "set_tdc_target_range",
            "search_pattern_2",
            "gramophone_next",
            "dguns_aim_waterline",
            "aaguns_closing_targets",
            "select_salvo_tube_index",
            "report_time_to_course_end",
            "wp_solution_on_map",
        ] {
            assert!(implemented(c), "{c}");
        }
        assert_eq!(
            command_resolved("Set_salvo_mode"),
            Some(Resolved::Orders(vec![Action::Attack(
                AttackAction::ToggleSalvo
            )]))
        );
    }

    #[test]
    fn sonar_orders_and_fitting_buttons() {
        use crate::sonar_watch::SonarOrder;
        use opensh_sim::fittings::Fitting;
        let sonar = |order: &str| {
            ops(&HudCommand::OfficerOrder {
                officer: Officer::Sonar,
                order: order.into(),
            })
        };
        assert_eq!(
            sonar("Follow nearest sound warship contact"),
            vec![HudOp::Game(GameOp::Sonar(SonarOrder::Follow {
                warship: true
            }))]
        );
        assert_eq!(
            sonar("Repeat last report"),
            vec![HudOp::Game(GameOp::Sonar(SonarOrder::Repeat))]
        );
        assert_eq!(
            ops(&HudCommand::Shortcut("DF Antenna Down".into())),
            vec![HudOp::Order(Action::Fitting(Fitting::Aerial, false))]
        );
        assert!(matches!(
            ops(&HudCommand::Shortcut("UZO Up ".into()))[..],
            [HudOp::Game(GameOp::Unavailable(_))]
        ));
    }

    #[test]
    fn stations_and_views_agree() {
        for s in Station::ALL {
            if let Some((mode, zoomed)) = station_view(s) {
                let view = View {
                    mode,
                    zoomed,
                    ..View::default()
                };
                assert_eq!(station_of_view(&view, s), s);
                let other = if mode == ViewMode::External {
                    Station::Bridge
                } else {
                    Station::RadioRoom
                };
                let derived = station_of_view(&view, other);
                assert_eq!(station_view(derived), Some((mode, zoomed)), "{s:?}");
            }
        }
        assert_eq!(parse_station("nav-map"), Some(Station::NavigationMap));
        // F12 is the free camera, F2 the command room (the original's keys).
        use winit::keyboard::KeyCode as K;
        assert_eq!(station_key(K::F12), Some(Station::FreeCamera));
        assert_eq!(station_key(K::F2), Some(Station::CommandRoom));
        assert_eq!(
            station_view(Station::FreeCamera),
            Some((ViewMode::Free, false))
        );
        let free = View {
            mode: ViewMode::Free,
            ..View::default()
        };
        assert_eq!(station_of_view(&free, Station::Bridge), Station::FreeCamera);
        assert_eq!(parse_station("nonsense"), None);
    }

    #[test]
    fn deck_stations_need_the_bridge_above_water() {
        use opensh_sim::physics::Depths;
        let depths = Depths::default();
        let at = |keel: f64| PlayerView {
            keel_depth: keel,
            depths,
            ..PlayerView::default()
        };
        // Surfaced (the gauge reads the draught), a little deeper in a seaway's squat,
        // at the surfaced tolerance: the bridge is out.
        for keel in [depths.keel, depths.keel + 0.3, depths.keel + 0.5] {
            assert!(bridge_above_water(&at(keel)), "{keel}");
        }
        // Going down, at periscope depth, deep: under.
        for keel in [depths.keel + 0.6, 8.0, depths.periscope, depths.crash] {
            let p = at(keel);
            assert!(!bridge_above_water(&p), "{keel}");
            for s in Station::ALL {
                assert_eq!(
                    station_available(s, Some(&p)),
                    !on_deck(s),
                    "{s:?} at {keel}"
                );
            }
        }
        let deck = [
            Station::Bridge,
            Station::Binoculars,
            Station::Uzo,
            Station::DeckGun,
            Station::FlakGun,
        ];
        assert_eq!(Station::ALL.into_iter().filter(|&s| on_deck(s)).count(), 5);
        assert!(deck.into_iter().all(on_deck));
        // No boat: nothing is refused; a ship (no depths) floats.
        assert!(Station::ALL.into_iter().all(|s| station_available(s, None)));
        assert!(station_available(
            Station::Bridge,
            Some(&PlayerView::default())
        ));
    }

    #[test]
    fn diving_moves_the_player_off_the_deck() {
        use opensh_sim::physics::Depths;
        let depths = Depths::default();
        let surfaced = PlayerView {
            keel_depth: depths.keel,
            depths,
            ..PlayerView::default()
        };
        let dived = PlayerView {
            keel_depth: depths.periscope,
            ..surfaced.clone()
        };
        for s in Station::ALL {
            assert_eq!(available_station(s, Some(&surfaced)), s);
            let want = if on_deck(s) { Station::CommandRoom } else { s };
            assert_eq!(available_station(s, Some(&dived)), want, "{s:?}");
        }
        // The disabled buttons of the HUD model follow the same rule.
        let unavailable: Vec<Station> = Station::ALL
            .into_iter()
            .filter(|&s| !station_available(s, Some(&dived)))
            .collect();
        assert_eq!(unavailable.len(), 5);
        assert!(!unavailable.contains(&Station::AttackPeriscope));
    }

    #[test]
    fn free_camera_keys_move_it() {
        use winit::keyboard::KeyCode as K;
        let held: std::collections::HashSet<K> = [K::ArrowUp, K::ArrowLeft, K::End].into();
        let m = free_camera_move(&held, true, false);
        assert_eq!((m.forward, m.turn, m.rise, m.speed), (1.0, -1.0, -1.0, 5.0));
        let m = free_camera_move(&[K::ArrowUp, K::ArrowDown].into(), false, true);
        assert_eq!((m.forward, m.speed), (0.0, 0.2));
        assert!(is_free_camera_key(K::ArrowLeft) && is_free_camera_key(K::Home));
        assert!(!is_free_camera_key(K::F12) && !is_free_camera_key(K::Enter));
    }

    #[test]
    fn aiming_puts_the_view_direction_at_the_opening() {
        let mut cam = Camera::look_at(Vec3::ZERO, Vec3::NEG_Z, 0.5, 0.1, 100.0);
        let forward = cam.forward();
        let (w, h) = (1920, 1080);
        let area = Rect {
            x: 300.0,
            y: 100.0,
            w: 800.0,
            h: 800.0,
        };
        aim_camera(&mut cam, area, w, h);
        // Project the old forward direction with the new camera: it lands on the centre.
        let clip = cam.view_projection(w as f32 / h as f32) * forward.extend(0.0);
        let ndc = clip.truncate() / clip.w;
        let px = (ndc.x + 1.0) / 2.0 * w as f32;
        let py = (1.0 - ndc.y) / 2.0 * h as f32;
        assert!((px - 700.0).abs() < 1.0, "{px}");
        assert!((py - 500.0).abs() < 1.0, "{py}");
    }

    #[test]
    fn mask_is_open_inside() {
        let m = circle_mask(64);
        let at = |x: u32, y: u32| m.pixels[((y * 64 + x) * 4 + 3) as usize];
        assert_eq!(at(32, 32), 0);
        assert_eq!(at(0, 0), 255);
    }
}
