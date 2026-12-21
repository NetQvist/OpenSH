use super::*;
use opensh_sim::UnitId;

/// The built-in profiles' tuning without data: stock stays at the simulation's
/// defaults, OAE and GWX take their keys.
#[test]
fn tuning_from_the_built_in_profiles() {
    use opensh_app::profile::ProfileId;
    let dir = std::env::temp_dir().join(format!("opensh-tuning-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let vfs = Vfs::new([&dir]).unwrap();
    let limits = CompressionLimits::default();
    let stock = load_tuning(&vfs, &ProfileSettings::built_in(ProfileId::Stock), &limits);
    assert_eq!(stock, Tuning::default());
    // No explosion deafens anyone in stock (OAE's time comes from its data's tuning file).
    assert_eq!(stock.disturbance_time, 0.0);
    let oae = load_tuning(&vfs, &ProfileSettings::built_in(ProfileId::Oae), &limits);
    // The repair factor, failure periods and storm reload depth come from the pack's
    // the patch settings file (data; `real_profile_tuning`), not from the built-in profile.
    assert_eq!(oae.hydrophone_block_depth, Some([7.7, 9.0, 9.5, 8.5]));
    assert!(oae.torpedo.wave_depth_failure);
    // The older on/off key of a user's profile file still turns the block on or off.
    let older = |text: &str, id| {
        let mut s = ProfileSettings::built_in(id);
        s.add_user_layer(dir.join("user.ini"), text.as_bytes());
        load_tuning(&vfs, &s, &limits).hydrophone_block_depth
    };
    let on = "[SENSORS]\nHydrophoneDeafOnSnorkel=true\n";
    let off = "[SENSORS]\nHydrophoneDeafOnSnorkel=false\n";
    let blocks = opensh_sim::sensors::acoustic::BLOCK_DEPTHS;
    assert_eq!(older(on, ProfileId::Stock), Some(blocks));
    assert_eq!(older(off, ProfileId::Oae), None);
    assert!(oae.dive_waits_for_transfer && !stock.dive_waits_for_transfer);
    assert!(oae.silent_depth_creep && oae.silent_creep_depth == 100.0);
    assert!((oae.periscope_max_speed.unwrap() - 7.5 * KNOT).abs() < 1e-12);
    assert!((oae.periscope_blur_speed.unwrap() - 5.0 * KNOT).abs() < 1e-12);
    assert_eq!(oae.night_visibility, 0.5);
    assert_eq!(oae.boat_collision_factor, 16.0);
    assert_eq!(oae.repair_estimate_step, Some(3600.0));
    assert_eq!(oae.air, AirModel::oxygen(3.5, 1.0));
    // The launcher's random options: OAE only.
    assert!(oae.random_start_weather && !stock.random_start_weather);
    assert_eq!(oae.sensor_factors.random_sonar, 0.15);
    assert_eq!(oae.sensor_factors.random_thermocline, 0.25);
    let gwx = load_tuning(&vfs, &ProfileSettings::built_in(ProfileId::Gwx), &limits);
    // The packs' wolfpack eye (`[SENSORS] PackEye*`): 1 km, 6 km and the certain level
    // 10 000 in both packs; stock has none (an ordinary eye).
    let packs =
        opensh_sim::sensors::pack_eye::PackEye::new(Some(1000.0), Some(6000.0), Some(10_000.0));
    assert!(packs.is_some());
    assert_eq!((oae.pack_eye, gwx.pack_eye), (packs, packs));
    assert_eq!(stock.pack_eye, None);
    assert!(!gwx.torpedo.wave_depth_failure);
    assert!(gwx.dive_waits_for_transfer);
    assert!(!gwx.silent_depth_creep && !stock.silent_depth_creep);
    // GWX ships the patch's periscope rule off (twoteam/diving_spec_two_team.md 7.2 (A)).
    assert_eq!(gwx.periscope_max_speed, None);
    assert_eq!(gwx.periscope_blur_speed, None);
    // The packs' crash-dive tank fix (4.4 (A)).
    assert!(gwx.crash_tank_fix && oae.crash_tank_fix && !stock.crash_tank_fix);
    // The night-vision factor is kept; it acts only with its pack option.
    assert_eq!(gwx.night_visibility, 0.5);
    assert_eq!(gwx.disturbance_time, 0.0, "GWX: no charge deafening");
    assert_eq!(gwx.boat_collision_factor, 8.0);
    assert_eq!(gwx.repair_estimate_step, Some(3600.0));
    assert_eq!(gwx.air, AirModel::oxygen(2.0, 2.5));
    assert!(!gwx.random_start_weather && gwx.sensor_factors.random_sonar == 0.0);
    // The visibility report's depths (`[REPORTS]`): GWX hides it, OAE's meter clears.
    let reports = |id| report_rules(&vfs, &ProfileSettings::built_in(id));
    let (g, o) = (reports(ProfileId::Gwx), reports(ProfileId::Oae));
    assert_eq!(
        (g.visibility_hidden_below, g.visibility_clear_below),
        (Some(13.0), None)
    );
    assert_eq!(
        (o.visibility_hidden_below, o.visibility_clear_below),
        (None, Some(20.0))
    );
    assert_eq!(reports(ProfileId::Stock).visibility_hidden_below, None);
    // The smoke report's group is the data's `Small Contact Min Size` (no file here: stock's 3).
    assert_eq!(g.smoke.map(|r| r.group), Some(3));
    assert_eq!(reports(ProfileId::Stock).smoke, None);
    // The living world: stock has no orders, packs, kill reports, fog grounding or
    // pack U-tanker rules (the observer, 2026-12-14); the packs as their documents say.
    let world = |id| world_rules(&ProfileSettings::built_in(id));
    // Stock: 12 hours between the player's contact reports
    // (twoteam/crew_reports_spec_two_team.md 9.2 (A)).
    assert_eq!(
        world(ProfileId::Stock),
        opensh_campaign::world::WorldRules {
            contact_report_interval_min: Some(720.0),
            ..Default::default()
        }
    );
    let (o, g) = (world(ProfileId::Oae), world(ProfileId::Gwx));
    assert_eq!(o.contact_report_interval_min, Some(55.0));
    assert_eq!(g.contact_report_interval_min, Some(55.0));
    assert!(o.intercept_orders && o.wolfpacks && o.pack_tanker && !o.boat_kill_reports);
    assert!(g.intercept_orders && g.wolfpacks && g.pack_tanker && !g.boat_kill_reports);
    // The packs' fewer-contact-reports option: 2 to 12 reports to a pack (stock's default 2 to
    // 24, no key).
    assert_eq!(
        (o.pack_reports, g.pack_reports),
        (Some((2, 12)), Some((2, 12)))
    );
    // The packs' U-tanker values (`[RESUPPLY]`).
    let tanker = |r: &opensh_campaign::world::WorldRules| {
        let t = r.tanker;
        let (days, fuel, wind) = (t.tanker_min_days, t.tanker_fuel_share, t.max_wind);
        (days, fuel, t.tanker_torpedoes, wind, t.tanker_hull)
    };
    assert_eq!(tanker(&o), (14.0, 0.3, (1, 4), 10.0, (5, 20)));
    assert_eq!(tanker(&g), tanker(&o));
    // A user layer's values win; out-of-range ones keep the defaults.
    let mut user = ProfileSettings::built_in(ProfileId::Oae);
    user.add_user_layer(
        "user.ini".into(),
        b"[RESUPPLY]\nTankerMinDays=7\nTankerFuelShare=1.5\nTankerMaxTorpedoes=2\nTankerMaxWind=12\nTankerHull=10,30\n",
    );
    assert_eq!(
        tanker(&world_rules(&user)),
        (7.0, 0.3, (1, 2), 12.0, (10, 30))
    );
    user.add_user_layer("user2.ini".into(), b"[RESUPPLY]\nTankerHull=30,10\n");
    assert_eq!(world_rules(&user).tanker.tanker_hull, (5, 20));
    // The packs' status-answer odds (`[HQ REPLIES]`) and the trouble limits.
    let hq = |r: &opensh_campaign::world::WorldRules| {
        let h = r.hq;
        (
            h.acknowledgement_one_in,
            h.small_band_share,
            h.hull_trouble,
            h.fuel_trouble,
        )
    };
    assert_eq!(hq(&o), (8, 0.75, Some(0.5), Some(0.25)));
    assert_eq!(hq(&g), (4, 0.5, Some(0.5), Some(0.25)));
    assert_eq!(
        (o.grounding_fog_level, g.grounding_fog_level),
        (None, Some(2))
    );
    // The CAM ships' one flight: GWX only.
    assert!(g.cam_one_flight && !o.cam_one_flight && !world(ProfileId::Stock).cam_one_flight);
    let unknown = load_tuning(
        &vfs,
        &ProfileSettings::built_in(ProfileId::Unknown),
        &limits,
    );
    assert_eq!(unknown, Tuning::default());
    std::fs::remove_dir_all(dir).unwrap();
}

/// The pack options of the built-in profiles (no data): each data profile offers the
/// options it carries with the state it ships them in, and the fidelity's defaults give
/// back exactly the shipped tuning in both profiles; set apart, an option turns its
/// feature on or to stock's neutral values.
#[test]
fn pack_options_default_to_each_profiles_shipped_state() {
    use opensh_app::profile::ProfileId;
    use opensh_sim::fidelity::{Fidelity, Profile, Switch, SwitchKind};
    let dir = std::env::temp_dir().join(format!("opensh-packs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let vfs = Vfs::new([&dir]).unwrap();
    let limits = CompressionLimits::default();
    let load = |id| load_tuning(&vfs, &ProfileSettings::built_in(id), &limits);
    let (stock, oae, gwx) = (
        load(ProfileId::Stock),
        load(ProfileId::Oae),
        load(ProfileId::Gwx),
    );
    for (t, set) in [(&stock, "stock"), (&oae, "oae"), (&gwx, "gwx")] {
        for profile in Profile::ALL {
            let f = Fidelity::new(profile).with_pack_defaults(t.pack_defaults());
            assert_eq!(t.with_pack_options(&f), *t, "{set} {profile}: as shipped");
            for &s in Switch::ALL {
                if s.kind() == SwitchKind::PackOption {
                    assert_eq!(f.on(s), t.pack_defaults().get(&s) == Some(&true), "{s}");
                }
            }
        }
    }
    assert!(stock.pack_defaults().is_empty(), "stock carries no option");
    let shipped = |t: &Tuning, s| t.pack_defaults().get(&s).copied();
    for (s, on) in [
        (Switch::PackCollisionDamage, true),
        (Switch::PackHydrophoneBlock, true),
        (Switch::PackPeriscopeSpeed, true),
        (Switch::PackTorpedoLaunchFailure, true),
        (Switch::PackOxygen, true),
        (Switch::PackWeatherRules, true),
        (Switch::PackRangeRounding, true),
        (Switch::PackNightVisionCut, false),
        (Switch::PackAirHomingTorpedoes, false),
    ] {
        assert_eq!(shipped(&oae, s), Some(on), "oae {s}");
    }
    for (s, on) in [
        (Switch::PackPeriscopeSpeed, Some(false)),
        (Switch::PackChargePush, Some(true)),
        (Switch::PackWindCutsOrders, Some(true)),
        (Switch::PackNightVisionCut, Some(false)),
        (Switch::PackHydrophoneBlock, None),
        (Switch::PackAirHomingTorpedoes, None),
    ] {
        assert_eq!(shipped(&gwx, s), on, "gwx {s}");
    }
    // Every OAE option set off: none of the features applied to the tuning is left.
    let mut off = Fidelity::default();
    for &s in oae.pack_defaults().keys() {
        off.set(s, false);
    }
    let neutral = oae.with_pack_options(&off);
    for &s in oae.pack_defaults().keys() {
        let at_run_time = matches!(
            s,
            Switch::PackNightVisionCut | Switch::PackAirHomingTorpedoes
        );
        assert_eq!(neutral.carries(s), at_run_time, "oae {s} off");
    }
    assert_eq!(neutral.boat_collision_factor, 1.0);
    assert_eq!(neutral.air, AirModel::default());
    assert!(neutral.crash_tank_fix, "a fix is no option");
    // GWX's periscope rule set on: the speeds its profile carries.
    let mut on = Fidelity::default();
    on.set(Switch::PackPeriscopeSpeed, true);
    let t = gwx.with_pack_options(&on);
    assert!((t.periscope_max_speed.unwrap() - 7.0 * KNOT).abs() < 1e-12);
    assert!((t.periscope_blur_speed.unwrap() - 4.5 * KNOT).abs() < 1e-12);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn failure_periods_parse() {
    let e = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let p = parse_failure_periods(&e(&["19420701:0.03:0.02", "0:0.25:0.15", "x:1:1", "1:2:0"]));
    assert_eq!(p.len(), 2);
    assert_eq!((p[0].from, p[0].impact_dud), (0, 0.25));
    assert_eq!(p[1].magnetic_failure, 0.02);
}

#[test]
fn attention_takes_the_data_limits() {
    let l = CompressionLimits {
        enemy_detected: 16,
        air_enemy_detected: 2,
        critical_damage: 4,
        render_3d: 32,
        maximum: 1024,
        ..CompressionLimits::default()
    };
    let ship = AttentionReason::EnemyContact { target: UnitId(1) };
    assert_eq!(l.attention(&ship, 8, |_| false), 16);
    assert_eq!(l.attention(&ship, 8, |_| true), 2);
    assert_eq!(l.attention(&AttentionReason::Damaged, 1, |_| false), 4);
    let depth = AttentionReason::DepthReached { depth: 30.0 };
    assert_eq!(l.attention(&depth, 8, |_| false), 8);
    assert_eq!(CompressionLimits::default().render_3d, 32);
}

/// The plotting tools' digits: stock and GWX keep the defaults, OAE writes more digits and
/// leaves the ruler unmarked.
#[test]
fn map_tool_style_from_the_built_in_profiles() {
    use opensh_app::profile::ProfileId;
    let style = |id| tool_style(&ProfileSettings::built_in(id));
    assert_eq!(style(ProfileId::Stock), opensh_map::ToolStyle::default());
    let gwx = style(ProfileId::Gwx);
    assert_eq!(gwx.decimals, opensh_map::ToolStyle::default().decimals);
    assert!(gwx.ruler_marks);
    let oae = style(ProfileId::Oae);
    assert_eq!(oae.decimals, [1, 2, 3, 3, 1]);
    assert!(!oae.ruler_marks);
}

/// The chart's inks: stock keeps the chart's own and draws no degree labels; GWX keeps the
/// stock tool inks and draws its own chart lines; OAE has its own tool inks and chart lines.
#[test]
fn map_colours_from_the_built_in_profiles() {
    use opensh_app::profile::ProfileId;
    let ink = |id| map_colours(&ProfileSettings::built_in(id));
    let stock = ink(ProfileId::Stock);
    assert_eq!(stock, opensh_map::MapColours::default());
    let gwx = ink(ProfileId::Gwx);
    assert_eq!(
        (gwx.tool, gwx.drawn, gwx.course),
        (stock.tool, stock.drawn, stock.course)
    );
    let oae = ink(ProfileId::Oae);
    assert_eq!(oae.tool, [128, 20, 19, 255]);
    assert_eq!(oae.drawn, [64, 58, 52, 255]);
    assert_eq!(oae.course, [12, 0, 117, 255]);
    for (pack, set) in [(gwx, "gwx"), (oae, "oae")] {
        assert_eq!(pack.equator, [255, 0, 0, 255], "{set}: opaque red");
        assert_eq!(pack.meridian, [0, 0, 255, 255], "{set}: blue");
        assert_eq!(
            pack.degree_labels,
            Some(pack.course),
            "{set}: the course colour"
        );
        assert_eq!(pack.degree_inset, 12, "{set}");
    }
}

#[test]
fn map_colour_keys_read_and_fall_back() {
    use opensh_app::profile::ProfileId;
    let mut s = ProfileSettings::built_in(ProfileId::Stock);
    s.add_user_layer(
        "user.ini".into(),
        b"[MAP]\r\nToolColour=1,2,3,4\r\nDrawnColour=red\r\nDegreeLabelColour=9,9,9\r\n\
          DegreeLabelInset=500\r\n",
    );
    let ink = map_colours(&s);
    assert_eq!(ink.tool, [1, 2, 3, 4]);
    assert_eq!(
        ink.drawn,
        opensh_map::MapColours::default().drawn,
        "unreadable: kept"
    );
    assert_eq!(ink.degree_labels, Some([9, 9, 9, 255]));
    assert_eq!(ink.degree_inset, 200, "held to its range");
    assert_eq!(tool_style(&s).colours, ink, "the tool style carries them");
}
