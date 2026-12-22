//! Real-data tests of the living campaign world (`opensh_campaign::world`,
//! `opensh_sim::land`; `documentation/campaign/living-world.md`, "The living world"): the land layer's
//! defences as simulation sites and their fire, contact reports, orders and the pack, the
//! supply points. Ignored by default; run with
//! `cargo test --release -p opensh-campaign -- --ignored --nocapture real_world`.

use std::collections::BTreeMap;
use std::time::Instant;

use opensh_campaign::world::{
    ContactReports, DockKind, RadioContacts, Reporter, WorldOrders, WorldTexts, site_specs,
    supply_points,
};
use opensh_campaign::{Area, Campaign, CampaignTime, GroupCategory, SpawnGroup};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_sim::data::UnitCatalog;
use opensh_sim::event::SimEventKind;
use opensh_sim::land::{LandCatalog, SiteKind, add_sites};
use opensh_sim::mission::{self, mis};
use opensh_sim::{SimState, step};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

fn load(vfs: &Vfs) -> Campaign {
    Campaign::load(vfs).expect("campaign loads")
}

/// A scenario with the player's Type VIIC alone at `at` on `t` (noon), surfaced and stopped.
fn boat_at(vfs: &Vfs, at: GeoPos, t: CampaignTime) -> SimState {
    let (year, month, day, hour, minute) = t.ymd_hm();
    let [long, lat, _] = WorldPos::from_geo(at).to_mission();
    let file = mis::MisFile {
        header: mis::MisHeader {
            year,
            month,
            day,
            hour,
            minute,
            ..mis::MisHeader::default()
        },
        units: vec![mis::MisUnit {
            section: "player".into(),
            name: "Player".into(),
            class: "SSTypeVIIC".into(),
            type_code: 200,
            side: 2,
            commander: true,
            long,
            lat,
            crew_rating: mis::DEFAULT_CREW_RATING,
            ..mis::MisUnit::default()
        }],
        ..mis::MisFile::default()
    };
    let catalog = UnitCatalog::build(vfs);
    let mut scenario = mission::build_scenario(
        &file,
        1,
        |n| catalog.load(vfs, n),
        |n| mission::submarine_fit(vfs, n, year),
    );
    mission::finish_scenario(
        vfs,
        &mut scenario.state,
        t.date_code(),
        mis::DEFAULT_CREW_RATING,
    );
    scenario.state
}

/// Every land group of the world on 1941-06-01 as simulation sites: batteries, flak and
/// searchlights by set; then a boat surfaced off the first Allied battery found near a
/// British naval base, fired on for two minutes.
#[test]
#[ignore]
fn real_world_land_defences() {
    let t = CampaignTime::parse("1941-06-01T12:00").unwrap();
    par_sets(|label, vfs| {
        let started = Instant::now();
        let campaign = load(vfs);
        let groups: Vec<_> = campaign
            .spawns_in(t, &Area::World, 1)
            .into_iter()
            .filter(|g| g.category == GroupCategory::Land)
            .collect();
        let catalog = LandCatalog::build(vfs);
        // The sight comes from the data (`AI_Visual`).
        println!("{label}: AI visual range {} m", catalog.sight());
        assert!(catalog.sight() > 0.0);
        let mut state = SimState::new(1);
        let mut specs = 0;
        for g in &groups {
            let s = site_specs(g, WorldPos::ORIGIN);
            specs += s.len();
            add_sites(&mut state, vfs, &catalog, t.date_code(), &s);
        }
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        let mut guns: BTreeMap<String, usize> = BTreeMap::new();
        for s in &state.land.sites {
            *kinds
                .entry(format!("{:?}/{:?}", s.kind, s.side))
                .or_default() += 1;
            for g in &s.guns {
                *guns.entry(g.name.clone()).or_default() += 1;
            }
        }
        println!(
            "{label}: {} land groups, {specs} land units (not bases), {} land classes, {} sites: {kinds:?}; guns {guns:?}; {:.2?}",
            groups.len(),
            catalog.len(),
            state.land.sites.len(),
            started.elapsed()
        );
        let count = |k: SiteKind| state.land.sites.iter().filter(|s| s.kind == k).count();
        assert!(count(SiteKind::Battery) > 0, "{label}: no battery");
        assert!(count(SiteKind::Searchlight) > 0, "{label}: no searchlight");
        // Land units without guns on the date are structures: the packs' houses,
        // lighthouses and memorial, and platforms and bunkers not yet armed (stock's AA
        // platforms in 1941). Sites face the layer's heading.
        println!(
            "  {label}: {} structures, {} sites turned from north",
            count(SiteKind::Structure),
            state.land.sites.iter().filter(|s| s.heading != 0.0).count()
        );
        assert!(count(SiteKind::Structure) > 0, "{label}: structures");
        assert!(
            state.land.sites.iter().any(|s| s.heading != 0.0),
            "{label}: headings"
        );
        assert_eq!(
            opensh_sim::searchlight::count(&state),
            count(SiteKind::Searchlight),
            "{label}: one light per searchlight site"
        );
        // A battery of the Allies: its place and a boat 4 km out to sea from it.
        let site = state
            .land
            .sites
            .iter()
            .filter(|s| s.kind == SiteKind::Battery && s.side == opensh_sim::state::Side::Allies)
            .find(|s| {
                s.guns
                    .iter()
                    .any(|g| !g.anti_aircraft && g.max_range > 8000.0)
            })
            .expect("an Allied battery");
        let site_geo = WorldPos::ORIGIN.offset(site.position).to_geo();
        println!(
            "  {label}: battery {} ({}) at {:.4}N {:.4}E, guns {:?}",
            site.name,
            site.class,
            site_geo.lat,
            site_geo.lon,
            site.guns
                .iter()
                .map(|g| (&g.name, g.max_range, g.damage))
                .collect::<Vec<_>>()
        );
        // Along the site's own heading, inside its guns' traverse (due west put the stock
        // Dover battery's boat 96° off its heading, outside every mount's arc).
        let boat = WorldPos::from_geo(site_geo)
            .travel(site.heading.to_degrees(), 4000.0)
            .to_geo();
        let mut sim = boat_at(vfs, boat, t);
        sim.sensors.environment.visibility = 20_000.0;
        sim.sensors.environment.daylight = 1.0;
        sim.sensors.sky = None;
        let origin = sim.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let group = groups
            .iter()
            .find(|g| g.units.iter().any(|u| u.name == site.name))
            .expect("the site's group");
        let added = add_sites(
            &mut sim,
            vfs,
            &catalog,
            t.date_code(),
            &site_specs(group, origin),
        );
        assert!(!added.is_empty());
        let mut events = Vec::new();
        let (mut fired, mut hits) = (0, 0);
        for _ in 0..120 * 20 {
            events.clear();
            step(&mut sim, &[], &mut events);
            for e in &events {
                match e.kind {
                    SimEventKind::LandGunFired { .. } => fired += 1,
                    SimEventKind::LandShellHit { .. } => hits += 1,
                    _ => {}
                }
            }
        }
        let p = sim.player().unwrap();
        println!(
            "  {label}: hull armour threshold {}, hull hit points {}, damage events {}",
            sim.damage.hull_armour(p),
            sim.damage.hull_hit_points(p),
            sim.damage.compartments(p).len()
        );
        println!(
            "  {label}: 2 min surfaced 4 km off it: {} sites of its group, {fired} rounds, {hits} hits, hull {:.3}",
            added.len(),
            sim.damage.integrity(p)
        );
        assert!(fired > 0, "{label}: the battery did not fire");
        // At night 1.5 km off an Allied searchlight, on the sea side: the site sees her
        // (the night silhouette) and its light burns on her (the observer, 2026-12-13).
        let light = state
            .land
            .sites
            .iter()
            .filter(|s| {
                s.kind == SiteKind::Searchlight && s.side == opensh_sim::state::Side::Allies
            })
            .min_by(|a, b| {
                a.position
                    .distance(site.position)
                    .total_cmp(&b.position.distance(site.position))
            })
            .expect("an Allied searchlight");
        let light_geo = WorldPos::ORIGIN.offset(light.position).to_geo();
        // Unit names repeat between groups: the group with a site at the light's place.
        let group = groups
            .iter()
            .find(|g| {
                site_specs(g, WorldPos::ORIGIN).iter().any(|s| {
                    (s.position.x - light.position.x).hypot(s.position.z - light.position.z) < 50.0
                })
            })
            .expect("the light's group");
        let mut lit = None;
        for bearing in (0..360).step_by(30) {
            let at = WorldPos::from_geo(light_geo)
                .travel(f64::from(bearing), 1500.0)
                .to_geo();
            let mut sim = boat_at(vfs, at, t);
            let p = sim.player().unwrap();
            let b = sim.bodies[p.index()].position;
            if sim.seabed.depth_at(b.x, b.z).is_some_and(|d| d < 10.0) {
                continue;
            }
            sim.sensors.environment.visibility = 20_000.0;
            sim.sensors.environment.daylight = 0.0;
            sim.sensors.sky = None;
            let origin = sim.mission_origin.unwrap_or(WorldPos::ORIGIN);
            add_sites(
                &mut sim,
                vfs,
                &catalog,
                t.date_code(),
                &site_specs(group, origin),
            );
            let mut events = Vec::new();
            for _ in 0..10 * 20 {
                step(&mut sim, &[], &mut events);
            }
            let beams = opensh_sim::searchlight::beams(&sim);
            println!(
                "  {label}: night, 1.5 km off searchlight {} at {:.4}N {:.4}E (boat at {:.4}N \
                 {:.4}E, bearing {bearing}): {} lights of its group burning, hull {:.3}",
                light.name,
                light_geo.lat,
                light_geo.lon,
                at.lat,
                at.lon,
                beams.iter().filter(|b| b.target == p).count(),
                sim.damage.integrity(p)
            );
            lit = Some(!beams.is_empty());
            break;
        }
        assert_eq!(lit, Some(true), "{label}: the searchlight stayed dark");
    });
}

/// Rounds bursting beside a land site (near misses): every set's batteries of 1941-06-01,
/// each shelled by its own gun's round just beyond its footprint until destroyed, with no
/// `LandSiteHit`; a round beyond the record's `MaxRadius` does nothing.
#[test]
#[ignore]
fn real_world_land_site_near_misses() {
    let t = CampaignTime::parse("1941-06-01T12:00").unwrap();
    par_sets(|label, vfs| {
        let campaign = load(vfs);
        let catalog = LandCatalog::build(vfs);
        let mut state = SimState::new(1);
        for g in campaign
            .spawns_in(t, &Area::World, 1)
            .iter()
            .filter(|g| g.category == GroupCategory::Land)
        {
            add_sites(
                &mut state,
                vfs,
                &catalog,
                t.date_code(),
                &site_specs(g, WorldPos::ORIGIN),
            );
        }
        let batteries: Vec<usize> = (0..state.land.sites.len())
            .filter(|&i| {
                let s = &state.land.sites[i];
                s.kind == SiteKind::Battery && s.guns.iter().any(|g| g.damage[4] > 0.0)
            })
            .take(20)
            .collect();
        assert!(!batteries.is_empty(), "{label}: no battery with a round");
        let (mut rounds, mut destroyed) = (Vec::new(), 0);
        for &si in &batteries {
            let site = &mut state.land.sites[si];
            site.active = true;
            let g = site.guns.iter().find(|g| g.damage[4] > 0.0).unwrap();
            let [min_effect, max_effect, penetration, min_radius, max_radius] = g.damage;
            let round = opensh_sim::guns::AmmoDamage {
                min_effect,
                max_effect,
                penetration,
                min_radius,
                max_radius,
            };
            let centre = site.position;
            // The first point east of the site outside its footprint.
            let edge = (0..500)
                .map(|m| centre + glam::DVec3::X * f64::from(m))
                .find(|p| opensh_sim::land::site_at(&state, *p, 0.0) != Some(si))
                .expect("a footprint edge");
            let mut events = Vec::new();
            let far = edge + glam::DVec3::X * (max_radius + 1.0);
            opensh_sim::land::near_miss(&mut state, far, max_effect, &round, &mut events);
            assert_eq!(
                state.land.sites[si].damage, 0.0,
                "{label}: beyond MaxRadius"
            );
            let mut n = 0;
            while state.land.sites[si].in_action() && n < 2000 {
                opensh_sim::land::near_miss(&mut state, edge, max_effect, &round, &mut events);
                n += 1;
            }
            assert!(
                !events
                    .iter()
                    .any(|e| matches!(e.kind, SimEventKind::LandSiteHit { .. })),
                "{label}: a near miss strikes nothing"
            );
            if state.land.sites[si].destroyed {
                destroyed += 1;
                let hp = state.land.sites[si].strength.hit_points;
                rounds.push((n, hp.round(), max_effect.round()));
            } else {
                // Armour turns the round: it wore nothing.
                assert_eq!(
                    state.land.sites[si].damage, 0.0,
                    "{label}: worn but standing"
                );
            }
        }
        rounds.sort_by(|a, b| a.partial_cmp(b).unwrap());
        rounds.dedup();
        println!(
            "{label}: {} batteries, {destroyed} destroyed by their own rounds bursting beside \
             them; (rounds, hit points, the round's MaxEF) {rounds:?}",
            batteries.len()
        );
        assert!(destroyed > 0, "{label}: near misses destroy a battery");
    });
}

/// Four days at each of four places and dates (west of Biscay in 1939, the western
/// approaches in 1941, the North Atlantic convoy routes in 1942 and 1943): the contact
/// reports the boat hears (by whom), the friendly boats near, the intercept orders and their
/// packs. The data's contact sizes name the reports, single ships included (the observer,
/// 2026-12-14); no orders or packs in stock (the profile's `[CAMPAIGN WORLD]`, the observer);
/// in the packs no pack boats in 1939 and the pack's attack only in the dark (mod-pack
/// documentation).
#[test]
#[ignore]
fn real_world_reports_and_orders() {
    let places = [
        ("1939-11-01T00:00", GeoPos::new(-15.0, 48.0, 0.0)),
        ("1941-06-01T00:00", GeoPos::new(-25.0, 52.0, 0.0)),
        ("1942-10-01T00:00", GeoPos::new(-30.0, 55.0, 0.0)),
        ("1943-03-10T00:00", GeoPos::new(-35.0, 50.0, 0.0)),
    ];
    par_sets(|label, vfs| {
        let started = Instant::now();
        let campaign = load(vfs);
        let texts = WorldTexts::load(vfs, "en");
        let contacts = RadioContacts::load(vfs);
        println!("{label}: radio contacts {contacts:?}");
        let sizes = contacts.sizes;
        let expected = if label == "stock" {
            (1, 3, 7, 13)
        } else {
            (1, 4, 8, 16)
        };
        assert_eq!(
            (sizes.single, sizes.small, sizes.medium, sizes.large),
            expected,
            "{label}: Contacts.cfg sizes"
        );
        // Contacts.cfg decay times and display ranges, per set.
        let (imp, opp, dec_imp, dec_opp) = match label {
            "stock" => (1_500_000.0, 300_000.0, 2880.0, 540.0),
            "oae" => (500_000.0, 200_000.0, 480.0, 360.0),
            _ => (750_000.0, 250_000.0, 480.0, 360.0),
        };
        assert_eq!(contacts.important_range_m, imp, "{label}: important range");
        assert_eq!(
            contacts.opportunity_range_m, opp,
            "{label}: opportunity range"
        );
        assert_eq!(
            contacts.important_decay_min, dec_imp,
            "{label}: important decay"
        );
        assert_eq!(
            contacts.opportunity_decay_min, dec_opp,
            "{label}: opportunity decay"
        );
        assert_eq!(contacts.precise_decay_s, 60.0, "{label}: precise decay");
        assert_eq!(
            contacts.imprecise_decay_s, 600.0,
            "{label}: imprecise decay"
        );
        // The profile's switches (`profiles/<set>.ini` `[CAMPAIGN WORLD]`).
        let orders_on = label != "stock";
        let (mut made, mut hq, mut boats, mut friends_max, mut packs, mut issued) =
            (0, 0, 0, 0, 0, 0);
        let mut singles = 0;
        let mut first_boat = None;
        for (date, at) in places {
            let t0 = CampaignTime::parse(date).unwrap();
            let mut reports = ContactReports::new(1);
            reports.contacts = contacts;
            let mut orders = WorldOrders::new(1);
            orders.contacts = contacts;
            orders.intercept = orders_on;
            orders.packs = orders_on;
            for step in 0..4 * 24 * 2 {
                let t = t0.plus_minutes(30.0 * f64::from(step));
                let scan = reports.update(&campaign, t, at, 2);
                friends_max = friends_max.max(scan.friends.len());
                for r in &scan.reports {
                    assert!(r.ships >= sizes.single, "{label}: an empty contact radioed");
                    if r.ships < sizes.small {
                        singles += 1;
                    }
                    assert_eq!(r.size, sizes.size(r.ships));
                    let word = r.kind_word(&texts);
                    assert!(
                        (4255..=4261).any(|i| texts.get(i).as_deref() == Some(word.as_str())),
                        "{label}: {word} is not the data's"
                    );
                    assert!(r.text(&texts).contains(&word));
                    match r.reporter {
                        Reporter::Headquarters => hq += 1,
                        Reporter::Boat(_) => {
                            boats += 1;
                            first_boat.get_or_insert_with(|| r.text(&texts));
                        }
                    }
                    let ev = orders.on_report(r, at, &texts);
                    if !ev.is_empty() {
                        println!("  {label} {t}: {}", r.text(&texts));
                        println!("  {label} {t}: {ev:?}");
                    }
                }
                // The reported group stays where it was reported (out of the boat's sight):
                // an order stands until it lapses.
                let last = orders.open().map(|o| WorldPos(o.last_known));
                // Packs form only on the player's own reports (no player here), so the
                // update only carries the orders.
                let _ = orders.update(t, WorldPos::from_geo(at), |_| last, &texts);
            }
            if t0.ymd_hm().0 < 1940 {
                assert!(
                    orders.orders.iter().all(|o| o.pack.boats.is_empty()),
                    "{label}: pack boats in 1939"
                );
            }
            made += reports.made;
            issued += orders.orders.len();
            for o in &orders.orders {
                packs = packs.max(o.pack.boats.len());
            }
        }
        println!(
            "{label}: 3 x 4 days: {made} reports ({singles} single contacts; {hq} by headquarters, {boats} by boats), up to {friends_max} friendly boats in reach, {issued} orders, largest pack {packs}; first by a boat: {first_boat:?}; {:.2?}",
            started.elapsed()
        );
        assert!(made > 0, "{label}: no contact report");
        if orders_on && made > singles {
            // An intercept order answers a group's report; a single ship's draws none
            // (GWX's run now makes one report, a single ship).
            assert!(issued > 0, "{label}: no intercept order");
        } else if orders_on {
            println!("{label}: no group reported, no order expected");
        } else {
            assert_eq!(issued, 0, "{label}: no intercept orders in stock");
        }
        if label != "stock" {
            assert!(friends_max > 0, "{label}: no friendly boat");
        }
    });
}

/// The supply points of the world on the 1st of June of 1940..1944: home bases, foreign
/// ports, supply ships, U-tankers; and the U-tankers known by class and type
/// (`DockKind::tanker`: the scripted supply units and the U-tanker submarines of the player's
/// side), counted.
#[test]
#[ignore]
fn real_world_supply_points() {
    par_sets(|label, vfs| {
        let campaign = load(vfs);
        let mut by: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
        for year in 1940..=1944 {
            let t = CampaignTime::parse(&format!("{year}-06-01T12:00")).unwrap();
            for p in supply_points(&campaign.spawns_in(t, &Area::World, 1), 2, "German") {
                by.entry(format!("{:?}", p.kind))
                    .or_default()
                    .insert(p.name);
            }
        }
        let n = |k: DockKind| by.get(&format!("{k:?}")).map_or(0, |s| s.len());
        let mut tankers = std::collections::BTreeSet::new();
        for year in 1940..=1944 {
            let t = CampaignTime::parse(&format!("{year}-06-01T12:00")).unwrap();
            for p in supply_points(&campaign.spawns_in(t, &Area::World, 1), 2, "German") {
                if p.own_side && p.kind.tanker() {
                    tankers.insert(p.name);
                }
            }
        }
        println!(
            "{label}: U-tankers by class and type {} {:?}",
            tankers.len(),
            tankers
        );
        if label == "stock" {
            assert!(tankers.is_empty(), "stock has no U-tankers");
        } else {
            assert!(!tankers.is_empty(), "{label}: no U-tanker by class");
        }
        println!(
            "{label}: home bases {}, foreign ports {} {:?}, supply ships {} {:?}, U-tankers {}",
            n(DockKind::Base),
            n(DockKind::ForeignPort),
            by.get("ForeignPort"),
            n(DockKind::SupplyShip),
            by.get("SupplyShip"),
            n(DockKind::Tanker)
        );
        assert!(n(DockKind::Base) > 0, "{label}: no home base");
        if label == "stock" {
            assert_eq!(n(DockKind::Tanker), 0, "stock has no U-tankers");
            assert_eq!(n(DockKind::ForeignPort), 0);
        } else {
            assert!(n(DockKind::Tanker) > 0, "{label}: no U-tanker");
            assert!(n(DockKind::ForeignPort) > 0, "{label}: no foreign port");
        }
    });
}

/// A U-tanker's torpedoes on a real Type VIIC of 1942 with an empty bow store: four of the
/// kind named (here the fit's `G7a`) into the first four places, nothing elsewhere (mod-pack
/// documentation, `opensh_sim::weapons::WeaponsState::restock_tanker`).
#[test]
#[ignore]
fn real_world_tanker_supply() {
    use opensh_sim::UnitId;
    use opensh_sim::state::{ClassParams, UnitClass};
    use opensh_sim::weapons::{TANKER_PLACES, WeaponsState};
    par_sets(|label, vfs| {
        let mut fit = mission::submarine_fit(vfs, "SSTypeVIIC", 1942).expect("VIIC fit");
        let air = fit
            .kinds
            .iter()
            .position(|k| k.name.to_ascii_lowercase().starts_with("g7a"))
            .unwrap_or_else(|| panic!("{label}: no G7a in the VIIC's fit"));
        let ClassParams::Torpedo(g7a) = &fit.kinds[air].params else {
            panic!("{label}: not a torpedo");
        };
        let g7a = g7a.type_index;
        let g7a_name = fit.kinds[air].name.clone();
        fit.fore_reserve.clear();
        let mut w = WeaponsState::default();
        w.register_fit("SSTypeVIIC", fit);
        let boat = UnitClass {
            name: "SSTypeVIIC".into(),
            model: String::new(),
            params: ClassParams::Submarine(Default::default()),
        };
        w.on_spawn(UnitId(0), &boat);
        let before = w.reserves(UnitId(0));
        assert_eq!(
            w.restock_tanker(UnitId(0), 4, Some(&g7a_name)),
            TANKER_PLACES
        );
        let stores = w.stores(UnitId(0));
        println!(
            "{label}: VIIC stores {before:?} -> {:?}, bow store {:?} (G7a type {g7a})",
            w.reserves(UnitId(0)),
            stores.fore_reserve
        );
        assert!(
            stores.fore_reserve[..TANKER_PLACES]
                .iter()
                .all(|p| *p == Some(g7a))
        );
        assert!(
            stores.fore_reserve[TANKER_PLACES..]
                .iter()
                .all(Option::is_none)
        );
        assert_eq!(w.reserves(UnitId(0)).0, before.0 + TANKER_PLACES);
    });
}

/// Stock's U-tanker rule on a real Type VIIC of 1942 (the observer, 2026-12-14): fuel full,
/// the deck and flak guns stocked as at the start, no repairs.
#[test]
#[ignore]
fn real_world_stock_tanker_refill() {
    par_sets(|label, vfs| {
        let t = CampaignTime::parse("1942-06-01T12:00").unwrap();
        let mut state = boat_at(vfs, GeoPos::new(-30.0, 30.0, 0.0), t);
        let id = state.player().unwrap();
        let rounds = |s: &SimState| -> u32 { s.guns.mounts(id).iter().map(|m| m.rounds()).sum() };
        let stocked = rounds(&state);
        let hull = state.damage.integrity(id);
        let guns: Vec<_> = state
            .guns
            .mounts(id)
            .iter()
            .map(|m| m.gun.clone())
            .collect();
        state.guns.set_mounts(id, guns);
        state.supplies.set_fuel(id, 0.2);
        let loaded = opensh_sim::supplies::tanker_refill(&mut state, id);
        opensh_sim::supplies::rearm_guns(vfs, &mut state, id, t.date_code());
        println!(
            "{label}: stock U-tanker rule: {loaded} torpedoes, fuel {:.2}, rounds {} (stocked {stocked})",
            state.supplies.fuel(id),
            rounds(&state)
        );
        assert_eq!(state.supplies.fuel(id), 1.0);
        assert_eq!(
            rounds(&state),
            stocked,
            "{label}: guns stocked as at the start"
        );
        assert_eq!(state.damage.integrity(id), hull);
    });
}

/// The packs' wolfpack lines are each pack's (stock has none), the open-sea rule reads
/// the set's world relief: the open Atlantic is open, the Bay of Biscay coast is not; and the
/// set's profile gives the packs' 2 to 12 reports to a pack (stock: the default 2 to 24).
#[test]
#[ignore]
fn real_world_pack_rules() {
    use opensh_campaign::world::{OpenSea, PackRules, pack_gate, text_ids};
    use opensh_formats::ini::{Comments, Ini, split_list};
    for (label, vfs) in opensh_testkit::data_sets() {
        let profile = match label {
            "stock" => include_str!("../../../opensh-app/profiles/stock.ini"),
            "oae" => include_str!("../../../opensh-app/profiles/oae.ini"),
            _ => include_str!("../../../opensh-app/profiles/gwx.ini"),
        };
        let reports = Ini::parse_str(profile, Comments::Inline)
            .get("CAMPAIGN WORLD", "PackReports")
            .and_then(|v| {
                let items: Vec<String> = split_list(v).iter().map(|s| s.to_string()).collect();
                pack_gate::parse_reports(&items)
            })
            .unwrap_or(pack_gate::DEFAULT_REPORTS);
        let want = if label == "stock" { (2, 24) } else { (2, 12) };
        assert_eq!(reports, want, "{label}: PackReports");
        assert_eq!(PackRules::default().reports, pack_gate::DEFAULT_REPORTS);
        let texts = WorldTexts::load(&vfs, "en");
        let ids = [
            text_ids::PACK_LOW_FUEL,
            text_ids::PACK_FOG,
            text_ids::PACK_WEATHER,
            text_ids::PACK_UNREACHABLE,
            text_ids::PACK_DISBANDED,
            text_ids::PACK_CONTACT_LOST,
            text_ids::TRANSMISSION_ERROR,
        ];
        let lines = text_ids::HOLD_CONTACT
            .chain(text_ids::PACK_COMING)
            .chain(ids);
        let have = lines.clone().filter(|&i| texts.has(i)).count();
        if label == "stock" {
            assert_eq!(have, 0, "{label}: no pack lines");
        } else {
            assert_eq!(have, lines.count(), "{label}: every pack line");
        }
        let sea = OpenSea::load(&vfs);
        let r = PackRules::default().open_sea_m;
        let at = |lon: f64, lat: f64| WorldPos::from_geo(GeoPos::new(lon, lat, 0.0));
        assert!(sea.is_open(at(-30.0, 50.0), r), "{label}: mid-Atlantic");
        assert!(!sea.is_open(at(-5.0, 47.5), r), "{label}: off Brest");
    }
}

/// Headquarters' status answer and the player's contact report resolve in every set's
/// words: stock answers with its two lines and has none of the packs' graded ones; each pack
/// has every graded line but the hull line (4834), whose answer is the fuel line; the
/// contact report's heading, place line and sighting lines are in every set, and a report
/// of a convoy and a task force makes one entry with a line for each.
#[test]
#[ignore]
fn real_world_hq_answers_and_contact_report_form() {
    use opensh_campaign::career::hq::{
        HqReplyRules, PatrolStanding, STATUS_NO_TONNAGE, STATUS_WITH_TONNAGE, StatusAnswer,
        status_answer, status_answer_kind,
    };
    use opensh_campaign::world::{
        ContactKind, ContactReport, ContactSize, player_report_entry, text_ids,
    };
    for (label, vfs) in opensh_testkit::data_sets() {
        let texts = WorldTexts::load(&vfs, "en");
        assert!(texts.has(STATUS_NO_TONNAGE) && texts.has(STATUS_WITH_TONNAGE));
        let graded = (4835..=4862).filter(|&i| i != 4834 && texts.has(i)).count();
        assert!(!texts.has(4834), "{label}: the hull line");
        if label == "stock" {
            assert_eq!(graded, 0, "{label}: no graded answers");
        } else {
            assert_eq!(graded, 28, "{label}: every graded answer");
            let rules = HqReplyRules::default();
            let hull = PatrolStanding {
                tonnage: 45_000.0,
                hull: 0.1,
                fuel: 1.0,
            };
            let k = (0..500)
                .find(|&k| {
                    status_answer_kind(&rules, (0.5, 0.25), hull, 1, k) == StatusAnswer::HullTrouble
                })
                .unwrap();
            let line = status_answer(&texts, &rules, (0.5, 0.25), hull, 1, k).unwrap();
            assert!(line.ends_with(&texts.get(4837).unwrap()), "{label}: {line}");
        }
        for id in [
            text_ids::PLAYER_REPORT,
            text_ids::POSITION,
            text_ids::CONVOY_SIGHTED,
            text_ids::TASK_FORCE_SIGHTED,
            text_ids::MONTHS,
        ] {
            assert!(texts.has(id), "{label}: {id}");
        }
        let group = |warship: bool| ContactReport {
            kind: if warship {
                ContactKind::TaskForce
            } else {
                ContactKind::Convoy
            },
            size: ContactSize::Medium,
            ships: 9,
            warship,
            speed_kn: 7.6,
            course_deg: 245.4,
            ..ContactReport::default()
        };
        let t = CampaignTime::parse("1942-09-15T12:30").unwrap();
        let entry = player_report_entry(&texts, t, "U-99", "AK6213", &[group(false), group(true)]);
        let lines: Vec<&str> = entry.split('|').collect();
        println!("{label}: {lines:?}");
        assert_eq!(lines.len(), 4, "{label}: {entry}");
        assert!(lines[1].contains("U-99") && lines[1].contains("AK6213"));
        assert!(lines[2].contains('7') && lines[2].contains("245"));
    }
}

/// The extra `reactive_air_cover` on the real air bases: over a day in the Bay of Biscay
/// in June 1943 the sessions launch as without it while the boat is not sighted, and at
/// least as often (the same draws against a larger chance) after a sighting there.
#[test]
#[ignore]
fn real_world_reactive_air_cover() {
    use opensh_campaign::air::SightingBoost;
    use opensh_campaign::{AirCover, AirPatrols};
    let t0 = CampaignTime::parse("1943-06-01T00:00").unwrap();
    let boat = WorldPos::from_geo(GeoPos::new(-8.0, 46.0, 0.0));
    par_sets(|label, vfs| {
        let campaign = load(vfs);
        let cover = AirCover::load(vfs, &campaign);
        let boost = SightingBoost {
            factor: 1.5,
            decay_days: 3.0,
        };
        let run = |seed: u64, reactive: Option<SightingBoost>, sighted: bool| {
            let mut p = AirPatrols::new(seed);
            p.reactive = reactive;
            p.update(&cover, t0, boat, 2);
            if sighted {
                p.sighted(boat, t0);
            }
            (15..=24 * 60)
                .step_by(15)
                .flat_map(|m| p.update(&cover, t0.plus_minutes(f64::from(m)), boat, 2))
                .map(|l| l.key)
                .collect::<Vec<_>>()
        };
        let (mut plain, mut raised) = (0, 0);
        for seed in 1..=5u64 {
            let off = run(seed, None, true);
            assert_eq!(run(seed, Some(boost), false), off, "{label}: unsighted");
            let on = run(seed, Some(boost), true);
            assert!(off.iter().all(|k| on.contains(k)), "{label}: seed {seed}");
            plain += off.len();
            raised += on.len();
        }
        println!(
            "{label}: Biscay 1943-06-01, 5 seeds: {plain} launches, {raised} after a sighting"
        );
        assert!(raised >= plain);
    });
}

/// The single missions in the campaign's world (`documentation/simulation/missions.md`,
/// "The world around a single mission"): prints what the layers place around each mission's
/// boat at its start. The missions whose file holds only the boat (stock's harbour raid,
/// many of GWX's) find ships there, and a ship that joins counts for the mission's script
/// with her class's tonnage and renown.
#[test]
#[ignore]
fn real_world_single_missions_have_their_surroundings() {
    par_sets(|label, vfs| {
        let campaign = load(vfs);
        let catalog = UnitCatalog::build(vfs);
        let paths: Vec<String> = vfs
            .files_in("data")
            .into_iter()
            .map(|e| e.path.clone())
            .filter(|p| {
                let p = p.to_ascii_lowercase();
                p.starts_with("data/singlemissions/english/") && p.ends_with(".mis")
            })
            .collect();
        assert!(!paths.is_empty(), "{label}");
        let mut joined = 0;
        for path in &paths {
            let f = mis::parse(&vfs.read(path).unwrap()).unwrap();
            let h = &f.header;
            let t = CampaignTime::from_ymd_hm(h.year, h.month, h.day, h.hour, h.minute).unwrap();
            let boat = f.all_units().find(|u| u.commander).expect("a boat");
            let at = WorldPos::from_mission(boat.long, boat.lat, 0.0);
            let near = campaign.spawns_in(t, &Area::around(at.to_geo(), 200_000.0), 1);
            let sea: Vec<_> = near
                .iter()
                .filter(|g| g.category == GroupCategory::Sea && !g.units.is_empty())
                .collect();
            let alone = f.all_units().count() == 1;
            println!(
                "{label} {} {t}: {} others in the file, {} groups at sea around",
                h.title,
                f.all_units().count() - 1,
                sea.len()
            );
            if !alone {
                continue;
            }
            assert!(!sea.is_empty(), "{label} {path}: an empty sea");
            // The nearest group joins the running mission.
            let g = sea
                .iter()
                .min_by(|a, b| {
                    let km = |g: &SpawnGroup| g.position.horizontal_distance(at);
                    km(a).total_cmp(&km(b))
                })
                .unwrap();
            let mut state = mission::load_mission_with(vfs, &catalog, path, 1)
                .unwrap()
                .state;
            let group = g.to_mis_group();
            let (ids, _) = mission::spawn_group(&mut state, vfs, &catalog, &group, t.date_code());
            let Some(&id) = ids.first() else { continue };
            joined += 1;
            let script = state.mission.as_deref().expect("a script");
            assert_eq!(script.class_tonnage.len(), state.classes.len());
            let class = state.units[id.index()].class.0 as usize;
            let renown = mission::class_cfg_number(
                vfs,
                &catalog,
                &state.classes[class].name,
                "RenownAwarded",
            );
            assert_eq!(script.renown_awarded(&state, id), renown.unwrap_or(0.0));
            assert!(script.class_tonnage[class].is_some_and(|t| t > 0.0));
        }
        println!("{label}: {joined} missions with only the boat");
        assert!(joined >= 1 || label == "oae", "{label}");
    });
}
