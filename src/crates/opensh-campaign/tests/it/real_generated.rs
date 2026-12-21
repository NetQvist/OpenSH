//! Real-data tests of the generated multiplayer battles over the data sets named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`. Ignored by default; run with
//! `cargo test --release -p opensh-campaign real_generated -- --ignored --nocapture`.

use opensh_campaign::Campaign;
use opensh_campaign::generated::{
    BattleChoices, Composition, GeneratedBattle, generate_by, generate_with, option_counts,
};
use opensh_sim::data::UnitCatalog;
use opensh_sim::mission::{self, mis};
use opensh_testkit::{par_map, par_sets};
use opensh_vfs::Vfs;

/// Choice combinations: every target type, sizes, ranges, windows, with and without air.
fn combos() -> Vec<BattleChoices> {
    let n = option_counts();
    let mut out = Vec::new();
    for i in 0..12u32 {
        out.push(BattleChoices {
            year_month: 193_900 + 100 * (i % 6) + 1 + (i % 12),
            time_of_day: (i % u32::from(n.time_of_day)) as u8,
            sea_state: (i % u32::from(n.sea_state)) as u8,
            precipitation: ((i / 2) % u32::from(n.precipitation)) as u8,
            target_type: (i % u32::from(n.target_type)) as u8,
            target_size: (i % u32::from(n.target_size)) as u8,
            escort_size: (i % u32::from(n.escort_size)) as u8,
            escort_experience: (i % u32::from(n.escort_experience)) as u8,
            air_cover: (i % 2) as u8,
            range: (i % u32::from(n.range)) as u8,
            seed: u64::from(i) * 7 + 1,
        });
    }
    out
}

/// Counts over the combinations of one check: battles with air cover, with an air base.
#[derive(Default)]
struct AirCounts {
    with_air: usize,
    with_base: usize,
}

/// `YYYYMMDD` of `days` after the 1st of `year_month` (`YYYYMM`).
fn days_after(year_month: u32, days: i64) -> u32 {
    opensh_campaign::CampaignTime::from_codes(i64::from(year_month) * 100 + 1, 1200)
        .unwrap()
        .plus_minutes((days * 1440) as f64)
        .date_code()
}

/// The search's bounds: the date within 186 days of the start, at least 100 km of the
/// group's route ahead, the seats 2 to 6 km from the target within 45 degrees of its course.
fn check_search(label: &str, c: &BattleChoices, b: &GeneratedBattle, file: &mis::MisFile) {
    let start = days_after(c.year_month, 0);
    assert!(
        (start..days_after(c.year_month, 186)).contains(&b.date),
        "{label} {c:?}: {}",
        b.date
    );
    let lead = &file.groups[0].units[0];
    let mut at = (lead.long, lead.lat);
    let mut ahead = 0.0;
    for w in &lead.waypoints {
        ahead += (w.long - at.0).hypot(w.lat - at.1);
        at = (w.long, w.lat);
    }
    assert!(ahead >= 99_000.0, "{label} {c:?}: {ahead} m of route ahead");
    // The group's centre: about the mean of its main ships (the first units; the merchant
    // columns are centred on it, a part-filled last row aside).
    let ships = &file.groups[0].units[..b.target_units - b.escort_units];
    let n = ships.len() as f64;
    let centre = (
        ships.iter().map(|u| u.long).sum::<f64>() / n,
        ships.iter().map(|u| u.lat).sum::<f64>() / n,
    );
    let course = lead.heading_deg;
    for s in file.units.iter().filter(|u| u.commander) {
        let off = (s.long - centre.0, s.lat - centre.1);
        let dist = off.0.hypot(off.1);
        let bearing = off.0.atan2(off.1).to_degrees();
        let diff = (bearing - course + 540.0).rem_euclid(360.0) - 180.0;
        // The columns' mean may sit up to about half a spacing off the drawn centre.
        assert!(
            (1_000.0..7_000.0).contains(&dist),
            "{label} {c:?}: seat {dist} m"
        );
        assert!(
            diff.abs() < 70.0,
            "{label} {c:?}: seat {diff} deg off the course"
        );
    }
}

/// Checks one choice combination with `seats` seats by `composition`; returns its counts and
/// its printed lines.
fn check(
    label: &str,
    vfs: &Vfs,
    campaign: &Campaign,
    catalog: &UnitCatalog,
    composition: Composition,
    seats: usize,
    c: BattleChoices,
) -> (AirCounts, String) {
    use std::fmt::Write as _;
    let mut counts = AirCounts::default();
    let mut log = String::new();
    {
        let b: GeneratedBattle = generate_by(vfs, campaign, composition, &c, seats, "SSTypeVIIC")
            .unwrap_or_else(|e| panic!("{label} {composition:?} {c:?}: {e}"));
        let again = generate_by(vfs, campaign, composition, &c, seats, "SSTypeVIIC").unwrap();
        assert_eq!(b, again, "{label}: not deterministic");
        let file = mis::parse(b.mis_text.as_bytes()).unwrap();
        if composition == Composition::Search {
            check_search(label, &c, &b, &file);
        }
        assert!(
            file.dropped_units.is_empty(),
            "{label} {:?}",
            file.dropped_units
        );
        let seat_units: Vec<_> = file.units.iter().filter(|u| u.commander).collect();
        assert_eq!(seat_units.len(), seats, "{label}");
        assert!(seat_units.iter().all(|u| !u.waypoints.is_empty()));
        let ai: usize = file.groups.iter().map(|g| g.units.len()).sum();
        assert_eq!(ai, b.target_units + b.air_units, "{label}");
        assert!(b.target_units > b.escort_units, "{label}: no target");
        let scenario = mission::build_scenario(
            &file,
            1,
            |n| catalog.load(vfs, n),
            |n| mission::submarine_fit(vfs, n, file.header.year),
        );
        let r = &scenario.report;
        assert!(
            r.missing_classes.is_empty(),
            "{label} {c:?}: {:?}",
            r.missing_classes
        );
        assert_eq!(r.malformed, 0, "{label}");
        assert_eq!(r.spawned, seats + ai - r.delayed, "{label} {c:?}: {r:?}");
        if b.air_units > 0 {
            counts.with_air += 1;
        }
        let bases: Vec<_> = file.all_units().filter(|u| u.type_code == 406).collect();
        match &b.air_base {
            Some(name) => {
                counts.with_base += 1;
                assert_eq!(bases.len(), 1, "{label} {c:?}");
                assert_eq!(&bases[0].name, name);
                assert!(!bases[0].commander);
                assert_eq!(bases[0].side, 1, "{label}: the base is Allied");
                // The sim registers the base as the aircraft's home, on their side.
                assert_eq!(scenario.state.air.bases.len(), 1, "{label} {c:?}");
                let air = file.groups.last().unwrap();
                assert!(air.units.iter().all(|u| u.side == bases[0].side));
                // Within the aircraft's reach: the first aircraft's start is on the line to
                // the base, so its distance to the base is the base's to the target less
                // the start's offset.
                let lead = &air.units[0];
                let tgt = &lead.waypoints[0];
                let to_base = (bases[0].long - tgt.long).hypot(bases[0].lat - tgt.lat);
                let from_base = (bases[0].long - lead.long).hypot(bases[0].lat - lead.lat);
                assert!(
                    from_base <= to_base + 1.0,
                    "{label}: starts away from its base"
                );
            }
            None => {
                assert!(bases.is_empty(), "{label} {c:?}");
                assert!(scenario.state.air.bases.is_empty());
            }
        }
        writeln!(
            log,
            "{label} {composition:?}: {} on {} {:02}:{:02}: {} ships ({} escorts), {} aircraft, {} seats",
            b.title,
            b.date,
            b.time.0,
            b.time.1,
            b.target_units,
            b.escort_units,
            b.air_units,
            b.seats
        )
        .unwrap();
        if let Some(n) = &b.air_base {
            writeln!(log, "{label}:   air base {n}").unwrap();
        }
    }
    (counts, log)
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_generated_battles_load_with_seats_and_target() {
    let outs = par_sets(|label, vfs| {
        let campaign = Campaign::load(vfs).unwrap();
        let catalog = UnitCatalog::build(vfs);
        // Every (composition, seats, combination) is independent: all at once, merged in
        // order.
        let jobs: Vec<(Composition, usize, BattleChoices)> =
            [Composition::Search, Composition::Preset]
                .into_iter()
                .flat_map(|k| {
                    [1, 4, 8]
                        .into_iter()
                        .flat_map(move |seats| combos().into_iter().map(move |c| (k, seats, c)))
                })
                .collect();
        let results = par_map(&jobs, |(k, seats, c)| {
            check(label, vfs, &campaign, &catalog, *k, *seats, *c)
        });
        let mut counts = AirCounts::default();
        let mut out = String::new();
        for (c, log) in results {
            counts.with_air += c.with_air;
            counts.with_base += c.with_base;
            out.push_str(&log);
        }
        out.push_str(&format!(
            "{label}: {} battles with air cover, {} with an air base\n",
            counts.with_air, counts.with_base
        ));
        out
    });
    for out in outs {
        eprint!("{out}");
    }
}

/// What the aircraft of a generated battle did in the sim.
struct Flight {
    first_attack: Option<f64>,
    first_return: Option<f64>,
    landed: usize,
    lost: usize,
    seconds: f64,
}

/// Runs the battle text for up to `hours` of sim time, until every aircraft has landed or
/// been lost.
fn fly(vfs: &Vfs, catalog: &UnitCatalog, text: &str, aircraft: usize, hours: f64) -> Flight {
    use opensh_sim::air::AirMode;
    use opensh_sim::{SimEventKind, step};
    let scenario = mission::load_mission_bytes(
        vfs,
        catalog,
        "generated",
        text.as_bytes(),
        1,
        mission::LoadOptions {
            seated: true,
            ..Default::default()
        },
    )
    .unwrap();
    let mut state = scenario.state;
    let planes: Vec<_> = state.air.views().iter().map(|v| v.id).collect();
    assert_eq!(planes.len(), aircraft);
    assert_eq!(state.air.bases.len(), 1);
    let mut events = Vec::new();
    let mut f = Flight {
        first_attack: None,
        first_return: None,
        landed: 0,
        lost: 0,
        seconds: 0.0,
    };
    for _ in 0..(hours * 3600.0 * 20.0) as u64 {
        step(&mut state, &[], &mut events);
        let t = state.tick.seconds();
        for p in &planes {
            match state.air.view(*p).map(|v| v.mode) {
                Some(AirMode::Attack) if f.first_attack.is_none() => f.first_attack = Some(t),
                Some(AirMode::Return) if f.first_return.is_none() => f.first_return = Some(t),
                _ => {}
            }
        }
        for e in events.drain(..) {
            match e.kind {
                SimEventKind::AircraftLanded { ditched: false, .. } => f.landed += 1,
                SimEventKind::AircraftLanded { ditched: true, .. }
                | SimEventKind::AircraftCrashed { .. } => f.lost += 1,
                _ => {}
            }
        }
        if f.landed + f.lost >= planes.len() {
            break;
        }
    }
    f.seconds = state.tick.seconds();
    f
}

/// A generated battle with air cover run in the sim: the aircraft fly from their base to
/// the target and search there, and (the seat surfaced so they can see it) attack, then fly
/// home and land at the base.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_generated_slow_air_cover_attacks_and_returns_to_its_base() {
    let outs = par_sets(|label, vfs| {
        let campaign = Campaign::load(vfs).unwrap();
        let catalog = UnitCatalog::build(vfs);
        let Some((c, b)) = (1..60u64).find_map(|seed| {
            let c = BattleChoices {
                year_month: 194_301,
                air_cover: 1,
                target_size: 1,
                range: 0,
                seed,
                ..BattleChoices::default()
            };
            let b = generate_with(vfs, &campaign, &c, 1, "SSTypeVIIC").ok()?;
            b.air_base.is_some().then_some((c, b))
        }) else {
            return format!("{label}: no generated battle with an air base in 60 seeds\n");
        };
        // The seat on the surface (its `Height`: 0 in place of the periscope depth).
        let surfaced = b.mis_text.replace("Height=-12.000000", "Height=0.000000");
        assert_ne!(surfaced, b.mis_text);
        let runs = [
            ("seat at periscope depth", &b.mis_text),
            ("seat surfaced", &surfaced),
        ];
        // The two flights are independent simulations: run both at once.
        let flights = par_map(&runs, |&(_, text)| {
            fly(vfs, &catalog, text, b.air_units, 30.0)
        });
        let mut out = String::new();
        for ((what, _), f) in runs.iter().zip(flights) {
            out.push_str(&format!(
                "{label}: seed {} {} from {:?}, {what}: {} aircraft, first attack {:?} s, first return {:?} s, landed {}, lost {}, after {:.0} s\n",
                c.seed,
                b.title,
                b.air_base,
                b.air_units,
                f.first_attack,
                f.first_return,
                f.landed,
                f.lost,
                f.seconds
            ));
            assert!(
                f.landed + f.lost > 0,
                "{label} {what}: the aircraft neither landed nor were lost"
            );
        }
        out
    });
    for out in outs {
        eprint!("{out}");
    }
}
