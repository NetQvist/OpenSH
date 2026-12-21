use super::*;
use opensh_ui::screens::career_desk::ManView;

pub(super) fn degrees(radians: f64) -> f32 {
    opensh_core::angle::compass_degrees(radians) as f32
}

pub(super) fn signed_degrees(radians: f64) -> f32 {
    opensh_core::angle::signed_degrees(radians) as f32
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

pub(super) const MONTHS: [&str; 12] = [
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
    opensh_sim::crew::Compartment::ALL
        .into_iter()
        .find(|&c| opensh_ui::hud::find::same_name(&compartment_key(m, c), name))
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
pub(super) fn crew_model(
    c: &HudContext<'_>,
    p: &opensh_sim::snapshot::PlayerView,
) -> Option<CrewModel> {
    let crew = p.crew.as_ref()?;
    let m = c.log.messages();
    let boat = c.snapshot.unit(p.id);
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
        compartments: crew_compartments(crew, |c| compartment_key(m, c)),
    })
}

/// The crew page's compartments of crew view `crew`, named by `name`: per compartment its
/// bar and places, per man his figure, seat, badge, fatigue, wound, needs-rest mark and
/// file.
pub(super) fn crew_compartments(
    crew: &opensh_sim::crew::CrewView,
    name: impl Fn(opensh_sim::crew::Compartment) -> String,
) -> Vec<CompartmentModel> {
    use opensh_sim::crew::{CrewType, Health};
    use opensh_ui::hud::{LOOK_SAILOR, crew_look};
    crew.compartments
        .iter()
        .map(|v| CompartmentModel {
            name: name(v.compartment),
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
            fatigue: per_man(crew, v, |mm| mm.fatigue as f32),
            wounded: per_man(crew, v, |mm| mm.health == Health::Wounded),
            needs_rest: per_man(crew, v, |mm| mm.needs_rest),
            files: v
                .crew
                .iter()
                .map(|&i| {
                    crew.members
                        .get(usize::from(i))
                        .map_or_else(Default::default, |mm| crew_file(i, mm))
                })
                .collect(),
        })
        .collect()
}

/// A value of each man of compartment `v` (the default for an index the view lacks).
fn per_man<T: Default>(
    crew: &opensh_sim::crew::CrewView,
    v: &opensh_sim::crew::CompartmentView,
    f: impl Fn(&opensh_sim::crew::CrewMemberView) -> T,
) -> Vec<T> {
    v.crew
        .iter()
        .map(|&i| crew.members.get(usize::from(i)).map_or_else(T::default, &f))
        .collect()
}

/// First rank string (160 Seaman .. 168 Lieutenant Sr.) and first qualification string
/// (365 Watchman .. 373 Repair) of the menu strings.
const RANK_STRING: u32 = 160;
const QUALIFICATION_STRING: u32 = 365;

/// Man `i`'s file at sea in the barracks' view model (`ManView`): name, rank,
/// qualifications, wounded, experience, patrols and the bars morale (his morale value, as
/// in the barracks), endurance (1 − fatigue), resilience (hit points now) and the
/// experience toward the next rank. What
/// the simulation does not carry at sea (medals, portrait, price) stays empty.
pub(super) fn crew_file(i: u16, mm: &opensh_sim::crew::CrewMemberView) -> ManView {
    use opensh_sim::crew::{CrewType, Health, Qualification};
    let file = &mm.file;
    ManView {
        id: u32::from(i),
        name: mm.name.clone(),
        rank_string: RANK_STRING + u32::from(mm.grade.min(8)),
        group: match mm.crew_type {
            CrewType::Sailor => 0,
            CrewType::PettyOfficer => 1,
            CrewType::Officer => 2,
        },
        experience: file.experience,
        patrols: file.patrols,
        qualifications: mm
            .qualifications
            .iter()
            .map(|&q| QUALIFICATION_STRING + q as u32)
            .collect(),
        badge: Qualification::badge(&mm.qualifications, mm.compartment)
            .map(|q| QUALIFICATION_STRING + q as u32),
        aboard: true,
        wounded: mm.health == Health::Wounded,
        bars: [
            file.morale,
            (1.0 - mm.fatigue).clamp(0.0, 1.0),
            file.resilience,
            file.advancement,
        ],
        ..ManView::default()
    }
}

/// The HUD clock (seconds since midnight) `seconds` into the mission for a boat at
/// longitude `lon_deg`: the time of day moved by one hour per 15° of longitude east of
/// Greenwich (*reference*; 1 800 000 map metres), wrapped to the day. The offset is whole
/// hours, the longitude's nautical time zone rounded to the nearest hour (*ours*: the same zone a
/// mission file's clock is read in, `opensh_sim::mission::clock_zone_hours`, so at the
/// mission's origin the HUD shows the briefed time). It counts from UTC: a mission file's
/// clock, already on its origin's zone ([`MissionInfo::clock_offset_h`]), is not moved
/// twice. Only the HUD clock: the log, the chronometer and every rule keep the game clock.
pub fn hud_clock(info: &MissionInfo, seconds: f64, lon_deg: f64) -> f64 {
    let now = info.time_at(seconds);
    let of_day = f64::from(now.hour) * 3600.0 + f64::from(now.minute) * 60.0 + now.second;
    let zone = opensh_sim::mission::clock_zone_hours(lon_deg) - info.clock_offset_h;
    (of_day + f64::from(zone) * 3600.0).rem_euclid(86_400.0)
}

/// The player's boat's longitude (degrees east), else the mission frame origin's.
fn boat_longitude(snap: &Snapshot, info: &MissionInfo) -> f64 {
    use opensh_core::coords::{GeoPos, WorldPos};
    let (lat, lon) = info.origin_lat_lon;
    let at = snap
        .player
        .as_ref()
        .and_then(|p| snap.unit(p.id))
        .map_or(glam::DVec3::ZERO, |u| u.position);
    WorldPos::from_geo(GeoPos::new(lon, lat, 0.0))
        .offset(at)
        .to_geo()
        .lon
}

/// The compression the HUD's readout shows and whether it is held below the one asked: the
/// achieved rate (simulated seconds per wall second, rounded, at least ×1) when it falls
/// more than a tenth short of the requested `compression` (the simulation cannot keep up),
/// else the requested one. Never a rate the simulation does not reach.
pub fn compression_shown(compression: u32, effective: f64, paused: bool) -> (u32, bool) {
    let limited = !paused && effective < f64::from(compression) * 0.9;
    if limited {
        (
            (effective.round() as u32).clamp(1, compression.max(1)),
            true,
        )
    } else {
        (compression, false)
    }
}

/// The HUD's instruments from the snapshot.
pub fn model(c: &HudContext<'_>) -> HudModel {
    let snap = c.snapshot;
    let clock = hud_clock(c.info, snap.tick.seconds(), boat_longitude(snap, c.info));
    let (compression, compression_limited) =
        compression_shown(c.compression, c.effective, c.paused);
    let mut m = HudModel {
        station: c.station,
        clock,
        compression,
        compression_limited,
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
    model_gun(&mut m, c);
    // The ship camera's own title (SHIP CAMERA) over the free camera's station title.
    if let Some(t) = c
        .view
        .title_string()
        .filter(|_| c.view.mode() == ViewMode::Ship)
    {
        m.title = Some(t);
    }
    // The optic's aim for the UZO's bearing strip (relative to the bow; our reading: the
    // observed boat headed north, so true and relative bearings were the same).
    m.optic_look = c.view.optic().map(|_| degrees(c.view.look()));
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
    let boat = snap.unit(p.id);
    let heading = boat.map_or(0.0, |b| b.heading);
    model_dials(&mut m, c, p, boat, heading);
    model_visibility(&mut m, c, p);
    model_tubes(&mut m, c, p);
    model_tdc(&mut m, c, p, heading);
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
    m.damage = p.damage.as_ref().map(|d| {
        let ty = boat.map(|b| boat_type(&b.class));
        damage_model(d, ty, has_repair_team(p), p.fit.as_ref())
    });
    m
}

/// The gun pages: the station's shells and counts; the flak gun's position names the page.
fn model_gun(m: &mut HudModel, c: &HudContext<'_>) {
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
        let pos =
            |id: opensh_sim::UnitId| c.snapshot.unit(id).filter(|u| u.alive).map(|u| u.position);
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
}

/// The boat's dials: course, speed, rudder, depth, the scale marks and the supplies.
fn model_dials(
    m: &mut HudModel,
    c: &HudContext<'_>,
    p: &opensh_sim::snapshot::PlayerView,
    boat: Option<&opensh_sim::snapshot::UnitView>,
    heading: f64,
) {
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
    // The simulation keeps one battery: the fore and aft needles both show its charge.
    m.battery_banks = m.battery.map(|b| [b, b]);
    // One plant per unit: both shafts turn at the unit's revolutions.
    m.shaft_rpm = boat.map(|b| [b.shaft_rpm as f32; 2]);
    if let Some(s) = &p.supplies {
        m.fuel = Some(s.fuel as f32);
        m.compressed_air = Some(s.compressed_air as f32);
        m.co2 = Some(s.air_gauge as f32);
    }
    m.silent_running = p.silent_running;
    m.noise = p.noise as f32;
    m.detection_time = p.detection_time.map(|t| t as f32);
    m.noise_meter_hidden = p.realism.no_noise_meter;
}

/// The visibility report, the wind and the contact count.
fn model_visibility(m: &mut HudModel, c: &HudContext<'_>, p: &opensh_sim::snapshot::PlayerView) {
    let snap = c.snapshot;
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
}

/// The tubes' lamps, the selected tube and the running torpedoes.
fn model_tubes(m: &mut HudModel, c: &HudContext<'_>, p: &opensh_sim::snapshot::PlayerView) {
    let snap = c.snapshot;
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
    m.tube_doors = p.tubes.iter().map(|t| t.door as f32).collect();
    m.selected_tube = usize::from(p.tdc.map_or(c.fire.tube, |t| t.tdc.tube));
    m.attack_scale = c.attack_scale.map(|(px, m)| (px as f32, m as f32));
    m.attack_target = c
        .attack_target
        .map(|(x, y, course)| opensh_ui::hud::AttackTarget {
            x: x as f32,
            y: y as f32,
            course: course as f32,
        });
    m.torpedoes_running = snap
        .units
        .iter()
        .filter(|u| u.kind == UnitKind::Torpedo && u.alive && u.launcher == Some(p.id))
        .count();
}

/// The TDC's dials and the attack page.
fn model_tdc(
    m: &mut HudModel,
    c: &HudContext<'_>,
    p: &opensh_sim::snapshot::PlayerView,
    heading: f64,
) {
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
    m.target_mark = target_mark(c.snapshot, p, c.view);
}

/// The locked target's mark on an optic page ([`opensh_ui::hud::TargetMark`]), with
/// assisted targeting: where the target lies in the view and the gyro angle of the TDC's
/// solution (without one, of a shot straight at the target).
pub(super) fn target_mark(
    snap: &Snapshot,
    p: &opensh_sim::snapshot::PlayerView,
    view: &dyn crate::camera::CameraView,
) -> Option<opensh_ui::hud::TargetMark> {
    use opensh_core::angle::wrap_pi;
    use opensh_sim::tdc::solve;
    let optic = view.optic().filter(|_| !p.realism.manual_targeting)?;
    let t = p.tdc?;
    let (own, target) = (snap.unit(p.id)?, snap.unit(t.tdc.lock?)?);
    let away = solve::plane(target.position) - solve::plane(own.position);
    let bearing = solve::compass(away);
    let off = wrap_pi(bearing - own.heading - view.look());
    let half_field = optic.field(view.magnification()) / 2.0;
    // Abeam of the view or behind it: beside the view on that side.
    let x = if off.abs() < std::f64::consts::FRAC_PI_2 {
        off.tan() / half_field.tan()
    } else {
        f64::INFINITY.copysign(off)
    };
    let drop = target.position.y - own.position.y - view.periscope_height();
    let gyro = t.solution.map_or_else(
        || {
            let stern = t
                .tdc
                .firing_tubes(p.tubes.len())
                .first()
                .and_then(|i| p.tubes.iter().find(|t| t.index == *i))
                .is_some_and(|t| t.stern);
            let tube = own.heading + if stern { std::f64::consts::PI } else { 0.0 };
            wrap_pi(bearing - tube)
        },
        |s| s.gyro,
    );
    Some(opensh_ui::hud::TargetMark {
        x: x as f32,
        above: drop.atan2(away.length()) > view.look_up(),
        gyro: gyro.abs().to_degrees() as f32,
    })
}

/// The weapons screen (`HudModel.weapons`): tubes with their lamps (the HUD's tube
/// lamps) and torpedo types, the stores place by place (the bow room's extra places
/// last) with the work on them, the torpedo rooms' damage, the open card, the "Auto
/// Loading" switch.
pub fn weapons_model(
    p: &opensh_sim::snapshot::PlayerView,
    lamps: &[TubeModel],
    boat_type: usize,
    card: Option<u8>,
) -> WeaponsModel {
    use opensh_ui::hud::{SlotWork, SlotWorkKind};
    let ty = |t: i32| u8::try_from(t).ok();
    let s = &p.stores;
    // A tube's time left is its work over the room's working pace (while the work is held,
    // e.g. rigged for silent running: over the crew's pace, standing still); none without
    // men to work.
    let tube_work = |i: usize, stern: bool| {
        let w = s.tube_work.get(i).copied().flatten()?;
        let side = usize::from(stern);
        let (crew, room) = (s.crew_pace[side], s.room_pace[side]);
        let pace = if room > 0.0 { room } else { crew };
        Some(SlotWork {
            kind: if w.unloading {
                SlotWorkKind::Unloading
            } else {
                SlotWorkKind::Loading
            },
            torpedo: w.type_index.and_then(ty),
            queued: !w.started,
            seconds_left: (crew > 0.0 && pace > 0.0).then(|| (w.work_left / pace) as f32),
            stern,
            done: share_done(w.work_left, w.work_total),
        })
    };
    let tubes = |stern: bool| {
        p.tubes
            .iter()
            .enumerate()
            .zip(lamps)
            .filter(|((_, t), _)| t.stern == stern)
            .map(|((i, t), l)| WeaponsTube {
                torpedo: t.type_index.and_then(ty),
                lamp: l.lamp,
                work: tube_work(i, stern),
            })
            .collect()
    };
    // The torpedoes ordered down from the deck, each shown on its container; the time left
    // is the work over the room crew's pace (none without men to work).
    let deck_work = |stern: bool, places: usize| {
        let mut v: Vec<Option<SlotWork>> = vec![None; places];
        let crew = s.crew_pace[usize::from(stern)];
        for tr in s
            .transfers
            .iter()
            .filter(|tr| tr.stern == stern && !tr.outward)
        {
            if let Some(slot) = tr.place.and_then(|i| v.get_mut(usize::from(i))) {
                *slot = Some(SlotWork {
                    kind: SlotWorkKind::Moving,
                    torpedo: tr.type_index.and_then(ty),
                    queued: !tr.started,
                    seconds_left: (crew > 0.0).then(|| (tr.seconds_left / crew) as f32),
                    stern,
                    done: tr.done() as f32,
                });
            }
        }
        v
    };
    // The torpedoes being restowed, each shown on both its places: a place fills with the
    // torpedo coming to it, or empties; the time left as a tube's (the room's tube work).
    let restow_work = |stern: bool, places: usize| {
        let mut v: Vec<Option<SlotWork>> = vec![None; places];
        let side = usize::from(stern);
        let (crew, room) = (s.crew_pace[side], s.room_pace[side]);
        let pace = if room > 0.0 { room } else { crew };
        for r in s.restows.iter().filter(|r| r.stern == stern) {
            let work = |kind: SlotWorkKind, t: Option<i32>| SlotWork {
                kind,
                torpedo: t.and_then(ty),
                queued: !r.started,
                seconds_left: (crew > 0.0 && pace > 0.0).then(|| (r.seconds_left / pace) as f32),
                stern,
                done: r.done() as f32,
            };
            let back = match r.to_type {
                Some(_) => work(SlotWorkKind::Arriving, r.to_type),
                None => work(SlotWorkKind::Moving, r.from_type),
            };
            if let Some(slot) = v.get_mut(usize::from(r.from)) {
                *slot = Some(back);
            }
            if let Some(slot) = v.get_mut(usize::from(r.to)) {
                *slot = Some(work(SlotWorkKind::Arriving, r.from_type));
            }
        }
        v
    };
    let list = |v: &[Option<i32>]| v.iter().map(|t| t.and_then(ty)).collect();
    WeaponsModel {
        fore_external_work: deck_work(false, s.fore_external.len()),
        aft_external_work: deck_work(true, s.aft_external.len()),
        fore_reserve_work: restow_work(false, s.fore_reserve.len()),
        aft_reserve_work: restow_work(true, s.aft_reserve.len()),
        room_damage: s.room_damage.map(|d| d as f32),
        submerged: !p.surfaced,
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

/// Share of a piece of work done (0..=1) from its work left and whole work (0 when the
/// whole is not known).
fn share_done(left: f64, total: f64) -> f32 {
    if total > 0.0 {
        (1.0 - left / total).clamp(0.0, 1.0) as f32
    } else {
        0.0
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
        view_bearing: c.view.bearing(c.snapshot),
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
    let signed = signed_degrees;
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
/// colour, flooding, clocks and state, the equipment not functional (a sensor with the
/// fitted set of `fit`, the player's), the team.
pub fn damage_model(
    d: &opensh_sim::damage::BoatDamageView,
    boat_type: Option<usize>,
    team: bool,
    fit: Option<&opensh_sim::fit::BoatFit>,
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
                clock_time: l.clock.map(|t| t as f32),
                flood_time: l.flood_time.map(|t| t as f32),
                destroyed: l.destroyed,
                state: l.level as u8,
                recovery_time: l.recovery_time.map(|t| t as f32),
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
                fitted: opensh_sim::damage::equipment::fit_slot(&e.name).and_then(|s| fit?.get(s)),
                location: e.location.id() as u8,
                repair_time: e.repair_time.map(|t| t as f32),
            })
            .collect(),
        team: d.team_at.map(|c| c.id() as u8),
        team_order: d.team_order.map(|c| c.id() as u8),
        team_available: team,
        team_power: d.team_power as f32,
        estimate_hours: d.estimate_step.is_some_and(|s| (s - 3600.0).abs() < 0.5),
    }
}

#[cfg(test)]
mod weapons_tests;

#[cfg(test)]
mod compression_tests {
    use super::compression_shown;

    #[test]
    fn the_readout_shows_the_achieved_rate_when_the_simulation_falls_behind() {
        // On pace (within a tenth): the level asked.
        assert_eq!(compression_shown(8192, 8000.0, false), (8192, false));
        assert_eq!(compression_shown(1024, 1024.0, false), (1024, false));
        // Behind: what the simulation reaches, never more than asked, at least x1.
        assert_eq!(compression_shown(8192, 3127.4, false), (3127, true));
        assert_eq!(compression_shown(4, 0.2, false), (1, true));
        // Paused: the level asked (the readout shows the pause itself).
        assert_eq!(compression_shown(2048, 0.0, true), (2048, false));
    }
}

#[cfg(test)]
mod clock_tests {
    use super::*;
    use opensh_core::astro::UtcDateTime;

    fn info(h: u8, m: u8, s: f64, offset: i32) -> MissionInfo {
        MissionInfo {
            start: UtcDateTime::new(1941, 6, 1, h, m, s).unwrap(),
            origin_lat_lon: (50.0, -20.0),
            clock_offset_h: offset,
        }
    }

    const HOUR: f64 = 3600.0;

    #[test]
    fn the_hud_clock_runs_an_hour_ahead_per_15_degrees_east() {
        let i = info(13, 30, 15.0, 0);
        let game = 13.0 * HOUR + 30.0 * 60.0 + 15.0;
        assert_eq!(hud_clock(&i, 0.0, 0.0), game);
        assert_eq!(hud_clock(&i, 0.0, 30.0), game + 2.0 * HOUR);
        assert_eq!(hud_clock(&i, 0.0, -45.0), game - 3.0 * HOUR);
        // Minutes and seconds stay the game's: the offset is whole hours.
        assert_eq!(hud_clock(&i, 0.0, 37.0), game + 2.0 * HOUR);
        assert_eq!(hud_clock(&i, 90.0, 30.0), game + 2.0 * HOUR + 90.0);
    }

    #[test]
    fn the_hud_clock_wraps_at_midnight() {
        let i = info(23, 30, 0.0, 0);
        assert_eq!(hud_clock(&i, 0.0, 30.0), 1.5 * HOUR);
        let i = info(0, 30, 0.0, 0);
        assert_eq!(hud_clock(&i, 0.0, -30.0), 22.5 * HOUR);
        // Across the date line the zone stays within a day.
        assert_eq!(hud_clock(&i, 0.0, 179.0), 12.5 * HOUR);
    }

    #[test]
    fn a_zone_clock_is_not_moved_twice() {
        // A mission file read on its origin's zone (UTC-1 at 20 W): at the origin the HUD
        // shows the mission clock; 30 degrees further east, two hours more.
        let i = info(6, 0, 0.0, -1);
        assert_eq!(hud_clock(&i, 0.0, -20.0), 6.0 * HOUR);
        assert_eq!(hud_clock(&i, 0.0, 10.0), 8.0 * HOUR);
    }
}

#[cfg(test)]
mod crew_tests {
    use super::*;
    use opensh_sim::crew::{
        Compartment, CompartmentView, CrewMemberView, CrewType, CrewView, EfficiencyLevel, Health,
        MemberFile, Qualification,
    };

    /// A man of the synthetic crew.
    fn man(crew_type: CrewType, grade: u8, health: Health, fatigue: f64) -> CrewMemberView {
        CrewMemberView {
            name: format!("man {grade}"),
            crew_type,
            grade,
            qualifications: vec![Qualification::Machinist],
            morale: 0.5,
            fatigue,
            health,
            compartment: Some(Compartment::DieselEngines),
            needs_rest: fatigue >= 0.9,
            file: MemberFile {
                experience: 40.0,
                patrols: 2,
                morale: 0.35,
                resilience: 0.25,
                advancement: 0.4,
            },
        }
    }

    #[test]
    fn the_crew_page_carries_each_mans_fatigue_wound_mark_and_file() {
        let crew = CrewView {
            compartments: vec![CompartmentView {
                compartment: Compartment::DieselEngines,
                capacity: 4,
                crew: vec![2, 0, 1],
                level: EfficiencyLevel::Normal,
                efficiency: 2.0 / 3.0,
                bar: 0.5,
                fatigue: 0.0,
            }],
            members: vec![
                man(CrewType::Sailor, 1, Health::Healthy, 0.2),
                man(CrewType::PettyOfficer, 4, Health::Wounded, 0.95),
                man(CrewType::Officer, 7, Health::Dead, 0.0),
            ],
            ashore: 0,
            refusal: None,
            away: Vec::new(),
            labels: Vec::new(),
            voices: [None; 6],
        };
        let rooms = crew_compartments(&crew, |_| "diesel engines".into());
        let c = &rooms[0];
        // Per figure, in the compartment's order (men 2, 0, 1).
        assert_eq!(c.members, vec![2, 0, 1]);
        assert_eq!(c.fatigue, vec![0.0, 0.2, 0.95]);
        assert_eq!(c.wounded, vec![false, false, true]);
        assert_eq!(c.dead, vec![true, false, false]);
        assert_eq!(c.needs_rest, vec![false, false, true]);
        let f = &c.files[2];
        assert_eq!(f.id, 1);
        assert_eq!(f.rank_string, 164);
        assert_eq!(f.group, 1);
        assert_eq!(f.qualifications, vec![370]);
        assert!(f.wounded);
        assert_eq!(f.patrols, 2);
        // The morale bar is his morale value (the file's), not the share of his rank's.
        assert!((f.bars[0] - 0.35).abs() < 1e-9);
        assert!((f.bars[1] - 0.05).abs() < 1e-9);
        assert_eq!(f.bars[2], 0.25);
        assert_eq!(f.bars[3], 0.4);
        assert_eq!(c.files[0].group, 2);
    }
}
