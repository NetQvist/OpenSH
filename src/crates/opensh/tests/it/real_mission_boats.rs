//! The single missions' boat choice over real data (`documentation/simulation/missions.md`,
//! "The player's boat"): the boat list of each set's `Basic.cfg`, the boat each mission
//! starts with, and the XXI mission loaded with every choice of the list. Ignored by
//! default: `cargo test -p opensh --profile realtest --test it -- --ignored
//! real_mission_boats`.

use opensh::menu::{FrontEnd, parse_script, realism_model, run_script};
use opensh::session::load_scenario_as;
use opensh_formats::ini::{Comments, Ini};
use opensh_sim::fit::BoatFit;
use opensh_sim::state::ClassParams;
use opensh_testkit::{par_map, par_sets};
use opensh_ui::missions::{BoatChoice, default_boat, list_boats, list_single_missions};
use opensh_ui::screens::Action;
use opensh_vfs::Vfs;

fn basic(vfs: &Vfs) -> Ini {
    Ini::parse(
        &vfs.read(opensh_sim::weapons::load::BASIC_CFG).unwrap(),
        Comments::Inline,
    )
}

/// Every set lists the boat versions of its `Basic.cfg` in each of their years (stock 60
/// rows, the packs 59: their XXI from 1944), and every mission with a player boat starts
/// on its class in the mission year (or the version's nearest year).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_mission_boats_list_per_set() {
    par_sets(|set, vfs| {
        let boats = list_boats(vfs);
        let expected = match set {
            "stock" => 60,
            _ => 59,
        };
        assert_eq!(boats.len(), expected, "{set}: boat rows");
        assert_eq!(boats[0].label(), "IIA (1939)", "{set}");
        let xxi: Vec<String> = boats
            .iter()
            .filter(|b| b.name == "XXI")
            .map(BoatChoice::label)
            .collect();
        let mut lines = Vec::new();
        for m in list_single_missions(vfs, "en") {
            let Some(class) = &m.player_class else {
                lines.push(format!("{}: no player boat", m.name));
                continue;
            };
            let row = default_boat(&boats, class, m.date.0)
                .unwrap_or_else(|| panic!("{set} {}: no row for {class}", m.name));
            let b = &boats[row];
            assert!(
                class.ends_with(b.name.as_str()),
                "{set} {}: {class} → {}",
                m.name,
                b.label()
            );
            if boats.iter().any(|o| o.boat == b.boat && o.year == m.date.0) {
                assert_eq!(b.year, m.date.0, "{set} {}", m.name);
            }
            lines.push(format!("{}: {class} → {}", m.name, b.label()));
        }
        println!(
            "{set}: {} boat rows (XXI: {}); {} missions:\n  {}",
            boats.len(),
            xxi.join(", "),
            lines.len(),
            lines.join("\n  ")
        );
    });
}

/// The XXI mission loaded with every row of the boat list: the player unit has the chosen
/// version's class at the mission's place, the version's tubes and its year's fit.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_mission_boats_xxi_with_each_choice() {
    par_sets(|set, vfs| {
        let mission = list_single_missions(vfs, "en")
            .into_iter()
            .find(|m| m.name == "XXI")
            .expect("the XXI mission");
        let basic = basic(vfs);
        let own = load_scenario_as(vfs, Some(&mission.path), "slice", 1, None).unwrap();
        let own_player = own.state.player().expect("the mission's boat");
        let start = own.state.bodies[own_player.index()].position;
        let boats = list_boats(vfs);
        let done = par_map(&boats, |choice| {
            let s = load_scenario_as(vfs, Some(&mission.path), "slice", 1, Some(choice))
                .unwrap_or_else(|e| panic!("{set} {}: {e:#}", choice.label()));
            let st = &s.state;
            let p = st
                .player()
                .unwrap_or_else(|| panic!("{set} {}: no player", choice.label()));
            let class = &st.class_of(p).name;
            let stem = choice.name.split('/').next().unwrap();
            assert_eq!(
                class.to_ascii_lowercase(),
                format!("sstype{}", stem.to_ascii_lowercase()),
                "{set} {}",
                choice.label()
            );
            assert!(matches!(st.class_of(p).params, ClassParams::Submarine(_)));
            assert!(
                st.bodies[p.index()]
                    .position
                    .with_y(0.0)
                    .distance(start.with_y(0.0))
                    < 1.0,
                "{set} {}: the mission's place ({} m deep)",
                choice.label(),
                -st.bodies[p.index()].position.y
            );
            let fit = BoatFit::year_default(&basic, choice.boat, choice.year);
            assert!(fit.is_some(), "{set} {}: a year row", choice.label());
            assert_eq!(st.fit, fit, "{set} {}: the year's fit", choice.label());
            let ammo = opensh_sim::fit::ammo_section(&basic, choice.boat).unwrap();
            let tubes =
                ammo.get_i64("ForeTubes").unwrap_or(0) + ammo.get_i64("AftTubes").unwrap_or(0);
            let have = st.weapons.tubes(p).len();
            assert_eq!(have, tubes as usize, "{set} {}: tubes", choice.label());
            choice.label()
        });
        println!(
            "{set}: XXI mission loaded with {} boats: {}",
            done.len(),
            done.join(", ")
        );
    });
}

/// The single-missions page: choosing the XXI mission shows the data's boat list with
/// "XXI (1944)" chosen; another row starts the mission with that boat.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_mission_boats_menu_shows_the_choices() {
    let Some((_, vfs)) = opensh_testkit::first_set() else {
        return;
    };
    let model = realism_model(&vfs);
    let mut front = FrontEnd::open(
        vfs.roots(),
        opensh::config::defaults(&model),
        model,
        false,
        opensh::profile::SetRules::detect(&vfs).profile,
    )
    .unwrap();
    let xxi = front
        .stack
        .data
        .missions
        .iter()
        .position(|m| m.name == "XXI")
        .expect("the XXI mission");
    let steps = parse_script(&format!("click:4; click:1941; row:0x66000004:{xxi}")).unwrap();
    run_script(&mut front, &steps, (1024, 768), |_, _| Ok(())).unwrap();
    let list = front
        .stack
        .item_named(&front.ui, "SubmarineList")
        .expect("boat list");
    let state = front.stack.state().unwrap();
    let rows = &state.list(list).unwrap().rows;
    let boats = front.stack.data.boats.clone();
    assert_eq!(rows.len(), boats.len());
    let chosen = state.selected_row(list).expect("a chosen boat");
    assert_eq!(rows[chosen], "XXI (1944)");
    let first = state.list(list).unwrap().first;
    println!(
        "boat list window: {:?}",
        &rows[first..(first + 3).min(rows.len())]
    );
    // The visible row above the chosen one: another boat.
    let steps = parse_script(&format!(
        "row:0x66000006:{}; click:0x66000002",
        chosen - first - 1
    ))
    .unwrap();
    let out = run_script(&mut front, &steps, (1024, 768), |_, _| Ok(())).unwrap();
    let launch = out
        .actions
        .iter()
        .find_map(|a| match a {
            Action::StartMission(l) => Some(l.clone()),
            _ => None,
        })
        .expect("a start");
    assert_eq!(launch.mission.name, "XXI");
    assert_eq!(launch.boat.as_ref(), boats.get(chosen - 1));
    println!("started with {:?}", launch.boat.map(|b| b.label()));
}
