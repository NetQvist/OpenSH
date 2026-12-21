//! Out-of-range values (`documentation/game/data-checker.md`, "Out of range").

use opensh_formats::controllers::{PropertyTree, Value};
use opensh_formats::ini::{Entry, Ini, Section, parse_f64, split_list, value_part};
use opensh_sim::mission::MisFile;

use super::{Finding, Group, Level, Rule};

/// A damage-zone list this long or longer is reported (*reference*).
pub const ZONE_LIMIT: usize = 256;
/// The `Side` values of a unit: 0 neutral, 1 Allied, 2 Axis (`notes/formats/mis/sections.md`).
pub const SIDES: std::ops::RangeInclusive<i64> = 0..=2;
/// The `CrewRating` values of a unit (`notes/formats/mis/sections.md`).
pub const CREW_RATINGS: std::ops::RangeInclusive<i64> = 0..=4;
/// A gun's maximum-range elevation must stay below this (degrees).
pub const RIGHT_ANGLE: f64 = 90.0;

macro_rules! rule {
    ($name:ident, $id:literal, $level:ident, $summary:literal) => {
        #[doc = concat!("`", $id, "`.")]
        pub static $name: Rule = Rule {
            id: $id,
            level: Level::$level,
            group: Group::Ranges,
            summary: $summary,
        };
    };
}

rule!(
    ZONE_HIT_POINTS,
    "range-zone-hit-points",
    Warning,
    "a damage zone with hit points 0 or less"
);
rule!(
    FLOODING_TIME,
    "range-flooding-time",
    Warning,
    "a damage zone with flooding time 0 or less"
);
rule!(
    ZONE_COUNT,
    "range-zone-count",
    Warning,
    "256 or more damage zones"
);
rule!(
    SWEEP_PERIOD,
    "range-sweep-period",
    Warning,
    "a revolving sensor with sweep period 0 or less"
);
rule!(
    SPAWN_INTERVAL,
    "range-spawn-interval",
    Info,
    "a random group with spawn interval 0 or less"
);
rule!(
    COLUMNS,
    "range-columns",
    Warning,
    "a random group with 0 columns or fewer"
);
rule!(
    GUN_ANGLE,
    "range-gun-angle",
    Warning,
    "a gun whose maximum-range elevation is 90 degrees or more"
);
rule!(
    SHELL_SPEED,
    "range-shell-speed",
    Warning,
    "a gun with shell speed 0 or less"
);
rule!(
    ROUNDS_PER_SLOT,
    "range-rounds-per-slot",
    Warning,
    "a shell slot that holds 0 rounds or fewer"
);
rule!(
    AIRCRAFT_SPEED,
    "range-aircraft-speed",
    Warning,
    "an aircraft with top speed 0 or less"
);
rule!(
    ENGINE_RPM,
    "range-engine-rpm",
    Warning,
    "a moving unit's engine with rated revolutions 0 or less"
);
rule!(
    MAP_ZOOM_FRACTION,
    "range-map-zoom-fraction",
    Warning,
    "a fractional map zoom level"
);
rule!(
    MAP_ZOOM,
    "range-map-zoom",
    Warning,
    "a map zoom level of 0 or less, or not a number"
);
rule!(
    MAX_PARTICLES,
    "range-max-particles",
    Warning,
    "a particle stream with MaxParticles 0 or less"
);
rule!(
    SIDE,
    "range-side",
    Warning,
    "a unit Side other than 0, 1 or 2"
);
rule!(
    CREW_RATING,
    "range-crew-rating",
    Warning,
    "a unit CrewRating outside 0..4"
);
rule!(
    EMPTY_ARC,
    "range-empty-arc",
    Warning,
    "a sensor bearing window with equal ends (covers nothing)"
);

/// The group's rules.
pub static RULES: &[&Rule] = &[
    &ZONE_HIT_POINTS,
    &FLOODING_TIME,
    &ZONE_COUNT,
    &SWEEP_PERIOD,
    &SPAWN_INTERVAL,
    &COLUMNS,
    &GUN_ANGLE,
    &SHELL_SPEED,
    &ROUNDS_PER_SLOT,
    &AIRCRAFT_SPEED,
    &ENGINE_RPM,
    &MAP_ZOOM_FRACTION,
    &MAP_ZOOM,
    &MAX_PARTICLES,
    &SIDE,
    &CREW_RATING,
    &EMPTY_ARC,
];

/// The entry that gives `key`'s value (the last one, as [`Section::get`]).
fn entry<'a>(s: &'a Section, key: &str) -> Option<&'a Entry> {
    s.entries
        .iter()
        .rev()
        .find(|e| e.key.eq_ignore_ascii_case(key))
}

/// `key`'s number and line when it is at most `limit`.
fn at_most(s: &Section, key: &str, limit: f64) -> Option<(f64, usize)> {
    let e = entry(s, key)?;
    let v = parse_f64(value_part(&e.value))?;
    (v <= limit).then_some((v, e.line))
}

/// `data/Zones.cfg`: zones without hit points or flooding time, and a zone list of
/// [`ZONE_LIMIT`] or more.
pub fn zones(path: &str, ini: &Ini) -> Vec<Finding> {
    let mut out = Vec::new();
    if let Some(list) = ini.section("Zones List") {
        let n = list
            .entries
            .iter()
            .filter(|e| e.key.trim().parse::<u32>().is_ok())
            .count();
        if n >= ZONE_LIMIT {
            out.push(Finding::new(
                &ZONE_COUNT,
                path,
                format!(
                    "[Zones List] has {n} zones; OpenSH reads them all, a stricter reader may \
                     keep fewer than {ZONE_LIMIT}"
                ),
            ));
        }
    }
    for s in &ini.sections {
        if let Some((v, line)) = at_most(s, "HitPoints", 0.0) {
            out.push(
                Finding::new(
                    &ZONE_HIT_POINTS,
                    path,
                    format!("[{}] HitPoints={v}: the zone has no strength", s.name),
                )
                .at(line),
            );
        }
        if let Some((v, line)) = at_most(s, "FloodingTime", 0.0) {
            out.push(
                Finding::new(
                    &FLOODING_TIME,
                    path,
                    format!("[{}] FloodingTime={v}: the zone floods at once", s.name),
                )
                .at(line),
            );
        }
    }
    out
}

/// `Basic.cfg` `[SUBMARINE_AMMOLIMITS<n>] MaxAmmoPerSlot` of 0 or less.
pub fn ammo_limits(path: &str, ini: &Ini) -> Vec<Finding> {
    ini.sections
        .iter()
        .filter(|s| {
            s.name
                .to_ascii_uppercase()
                .starts_with("SUBMARINE_AMMOLIMITS")
        })
        .filter_map(|s| {
            let (v, line) = at_most(s, "MaxAmmoPerSlot", 0.0)?;
            Some(
                Finding::new(
                    &ROUNDS_PER_SLOT,
                    path,
                    format!(
                        "[{}] MaxAmmoPerSlot={v}: OpenSH puts no slot limit on these shells",
                        s.name
                    ),
                )
                .at(line),
            )
        })
        .collect()
}

/// `Maps.cfg` and `TerMaps.cfg` `[Map<n>] ZoomLevels`: fractional levels and levels that are
/// 0, negative or not numbers.
pub fn map_zoom(path: &str, ini: &Ini) -> Vec<Finding> {
    let mut out = Vec::new();
    for s in ini
        .sections
        .iter()
        .filter(|s| s.name.to_ascii_lowercase().starts_with("map"))
    {
        let Some(e) = entry(s, "ZoomLevels") else {
            continue;
        };
        for item in split_list(value_part(&e.value)) {
            match parse_f64(item) {
                Some(z) if z > 0.0 && z.fract() != 0.0 => out.push(
                    Finding::new(
                        &MAP_ZOOM_FRACTION,
                        path,
                        format!(
                            "[{}] zoom level {item} is fractional; OpenSH reads it as written, a \
                             stricter reader may cut it to a whole number",
                            s.name
                        ),
                    )
                    .at(e.line),
                ),
                Some(z) if z > 0.0 => {}
                _ => out.push(
                    Finding::new(
                        &MAP_ZOOM,
                        path,
                        format!(
                            "[{}] zoom level `{item}` is not a positive number; OpenSH skips it",
                            s.name
                        ),
                    )
                    .at(e.line),
                ),
            }
        }
    }
    out
}

/// Random groups of a campaign layer (`[RndGroup N]`, `[RndGroup N.RndUnit M]`): spawn
/// interval, columns, sides and crew ratings.
pub fn random_groups(path: &str, ini: &Ini) -> Vec<Finding> {
    let mut out = Vec::new();
    for s in &ini.sections {
        let lower = s.name.to_ascii_lowercase();
        if !lower.starts_with("rndgroup") {
            continue;
        }
        if lower.contains("rndunit") {
            out.extend(side_and_rating(path, s));
            continue;
        }
        if lower.contains('.') {
            continue;
        }
        if let Some((v, line)) = at_most(s, "DelayMinInterv", 0.0) {
            out.push(
                Finding::new(
                    &SPAWN_INTERVAL,
                    path,
                    format!(
                        "[{}] DelayMinInterv={v}: OpenSH makes one spawn attempt, at the \
                         group's start",
                        s.name
                    ),
                )
                .at(line),
            );
        }
        if let Some((v, line)) = at_most(s, "ColumnsNo", 0.0) {
            out.push(
                Finding::new(
                    &COLUMNS,
                    path,
                    format!("[{}] ColumnsNo={v}: OpenSH forms one column", s.name),
                )
                .at(line),
            );
        }
    }
    out
}

/// A random unit's `Side` and `CrewRating` as written.
fn side_and_rating(path: &str, s: &Section) -> Vec<Finding> {
    let mut out = Vec::new();
    let raw = |key: &str| {
        let e = entry(s, key)?;
        Some((parse_f64(value_part(&e.value))?, e.line))
    };
    if let Some((v, line)) = raw("Side")
        && !SIDES.contains(&(v as i64))
    {
        out.push(Finding::new(&SIDE, path, side_message(&s.name, v)).at(line));
    }
    if let Some((v, line)) = raw("CrewRating")
        && !CREW_RATINGS.contains(&(v as i64))
    {
        out.push(Finding::new(&CREW_RATING, path, rating_message(&s.name, v)).at(line));
    }
    out
}

fn side_message(section: &str, side: f64) -> String {
    format!("[{section}] Side={side} is none of 0 (neutral), 1 (Allied), 2 (Axis)")
}

fn rating_message(section: &str, rating: f64) -> String {
    format!("[{section}] CrewRating={rating} is outside 0..4")
}

/// A mission's units: `Side` and `CrewRating` as the mission reader keeps them.
pub fn mission_units(path: &str, mis: &MisFile) -> Vec<Finding> {
    let mut out = Vec::new();
    for u in mis.all_units() {
        if !SIDES.contains(&u.side) {
            out.push(Finding::new(
                &SIDE,
                path,
                side_message(&u.section, u.side as f64),
            ));
        }
        if !CREW_RATINGS.contains(&u.crew_rating) {
            out.push(Finding::new(
                &CREW_RATING,
                path,
                rating_message(&u.section, u.crew_rating as f64),
            ));
        }
    }
    out
}

/// An aircraft class's cfg `[Unit] MaxSpeed` of 0 or less.
pub fn aircraft_cfg(path: &str, ini: &Ini) -> Option<Finding> {
    let unit = ini.section("Unit")?;
    let (v, line) = at_most(unit, "MaxSpeed", 0.0)?;
    Some(
        Finding::new(
            &AIRCRAFT_SPEED,
            path,
            format!(
                "[Unit] MaxSpeed={v}: the unit list shows no speed; OpenSH flies the flight \
                 model's top speed, or a stand-in's"
            ),
        )
        .at(line),
    )
}

/// One controller's tree (`class`, on node `node`): sensor sweeps, guns, particle streams,
/// engines and aircraft speeds.
pub fn controller(path: &str, node: &str, class: &str, tree: &PropertyTree) -> Vec<Finding> {
    match class {
        "SensorData" => sweep(path, node, tree).into_iter().collect(),
        "wpn_Cannon" => gun(path, node, tree),
        "ParticleGenerator" | "FastParticleGenerator" => particles(path, node, tree),
        "unit_Ship" => engine(path, node, tree, "Propulsion"),
        "unit_Submarine" => engine(path, node, tree, "unit_Ship.Propulsion"),
        "unit_Airplane" => airplane(path, node, tree).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// A revolving `SensorData` set without a sweep period.
fn sweep(path: &str, node: &str, tree: &PropertyTree) -> Option<Finding> {
    let revolving = tree.get("Revolving").and_then(Value::as_bool)?;
    let period = tree.number("SweepPeriod").unwrap_or(0.0);
    (revolving && period <= 0.0).then(|| {
        Finding::new(
            &SWEEP_PERIOD,
            path,
            format!(
                "sensor `{node}` revolves with SweepPeriod {period}; OpenSH sweeps it once in \
                 {} s",
                opensh_sim::sensors::radar::DEFAULT_SWEEP
            ),
        )
    })
}

/// A `wpn_Cannon`'s maximum-range elevation and shell speed.
fn gun(path: &str, node: &str, tree: &PropertyTree) -> Vec<Finding> {
    let mut out = Vec::new();
    if let Some(angle) = tree.number("Range.angle")
        && angle >= RIGHT_ANGLE
    {
        out.push(Finding::new(
            &GUN_ANGLE,
            path,
            format!(
                "gun `{node}`: Range.angle {angle} degrees; the elevation of a gun's longest \
                 range lies below {RIGHT_ANGLE}"
            ),
        ));
    }
    if let Some(speed) = tree.number("shell_speed")
        && speed <= 0.0
    {
        out.push(Finding::new(
            &SHELL_SPEED,
            path,
            format!("gun `{node}`: shell_speed {speed:.3}; OpenSH uses its own muzzle speed"),
        ));
    }
    out
}

/// A particle generator's streams with no particle budget.
fn particles(path: &str, node: &str, tree: &PropertyTree) -> Vec<Finding> {
    let mut out = Vec::new();
    for list in ["BitmapParticles", "ObjectParticles"] {
        let Some(items) = tree.get(list).and_then(Value::as_array) else {
            continue;
        };
        for (i, item) in items.iter().enumerate() {
            if let Some(max) = item.get("MaxParticles").and_then(Value::as_number)
                && max <= 0.0
            {
                out.push(Finding::new(
                    &MAX_PARTICLES,
                    path,
                    format!(
                        "generator `{node}`: {list}[{i}].MaxParticles {max}: the stream shows \
                         no particles"
                    ),
                ));
            }
        }
    }
    out
}

/// A ship's or submarine's engine with no rated revolutions on a unit that moves.
fn engine(path: &str, node: &str, tree: &PropertyTree, propulsion: &str) -> Vec<Finding> {
    let top = tree
        .number(&format!("{propulsion}.max_speed"))
        .unwrap_or(0.0);
    match tree.number(&format!("{propulsion}.eng_rpm")) {
        Some(rpm) if rpm <= 0.0 && top > 0.0 => vec![Finding::new(
            &ENGINE_RPM,
            path,
            format!(
                "unit `{node}`: {propulsion}.eng_rpm {rpm} with top speed {top} knots; OpenSH \
                 derives the shaft revolutions from the top speed"
            ),
        )],
        _ => Vec::new(),
    }
}

/// An aircraft flight model's top speed of 0 or less.
fn airplane(path: &str, node: &str, tree: &PropertyTree) -> Option<Finding> {
    let speed = tree
        .number("unit_Ship.Propulsion.max_speed")
        .or_else(|| tree.number("Propulsion.max_speed"))?;
    (speed <= 0.0).then(|| {
        Finding::new(
            &AIRCRAFT_SPEED,
            path,
            format!(
                "aircraft `{node}`: flight model top speed {speed}; OpenSH flies the cfg's \
                 MaxSpeed, or a stand-in's"
            ),
        )
    })
}
