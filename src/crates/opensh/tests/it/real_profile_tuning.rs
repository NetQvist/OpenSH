//! The simulation tuning of each data set (`opensh::profile::load_tuning`) on the
//! real data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`, relative roots
//! against `src/`): stock keeps the simulation's defaults but for the environment data's wind
//! rates, OAE reads its disturbance time
//! from its data and takes its profile keys, GWX its profile keys. Per set the pack options'
//! defaults are the shipped state, and an override survives a save round trip. Run with
//! `cargo test -p opensh --release --test real_profile_tuning -- --ignored --nocapture`.

use std::path::PathBuf;

use opensh::profile::{CompressionLimits, install_tuning, load_tuning};
use opensh_app::profile::{self, ProfileId, ProfileSettings};
use opensh_sim::fidelity::Switch;
use opensh_sim::tuning::Tuning;
use opensh_sim::weapons::KNOT;
use opensh_vfs::Vfs;

fn root(var: &str) -> Option<PathBuf> {
    opensh_testkit::data_root(var)
}

fn tuning(var: &str, expected: ProfileId) -> Option<Tuning> {
    let Some(root) = root(var) else {
        eprintln!("skipped: {var} not set");
        return None;
    };
    let vfs = Vfs::new([root]).expect("data root readable");
    let p = profile::detect(&vfs);
    assert_eq!(p.id, expected);
    let settings = ProfileSettings::built_in(p.id);
    let limits = CompressionLimits::load(&vfs, &settings);
    let t = load_tuning(&vfs, &settings, &limits);
    println!("{var}: {t:?}");
    Some(t)
}

/// The packs' deck-reload rule (profile, *reference*): the telegraph held to a quarter of
/// flank while the work or the securing runs, 270-781 s to secure the deck; the storm hold
/// of the tube work takes each boat's own storm wind, no profile wind.
fn assert_pack_reload_rules(t: &Tuning, id: ProfileId) {
    let r = t.external_reload.expect("deck-reload rule");
    assert_eq!(r.speed_cap, Some(0.25));
    assert_eq!(r.secure, (270.0, 781.0));
    let settings = ProfileSettings::built_in(id);
    assert!(settings.get_f64("TORPEDOES", "StormReloadWind").is_none());
    assert!(
        settings
            .get_bool("TORPEDOES", "ExternalReloadSlowOnly")
            .is_none()
    );
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_profile_tuning_stock_is_unchanged() {
    if let Some(mut t) = tuning("OPENSH_DATA", ProfileId::Stock) {
        // The environment data's wind rates are read in every set, stock too: 0.01 m/s and
        // 0.01° per game second (twoteam/behaviour_spec_two_team.md 5.1 (A), round 9).
        let (a, b) = t.weather.wind_rates.take().expect("wind rates");
        assert!(
            (a - 0.01).abs() < 1e-6 && (b - 0.01).abs() < 1e-6,
            "{a} {b}"
        );
        // Everything else keeps the simulation's defaults.
        assert_eq!(t, Tuning::default());
    }
}

#[test]
#[ignore = "needs OPENSH_DATA_OAE"]
fn real_profile_tuning_oae() {
    if let Some(t) = tuning("OPENSH_DATA_OAE", ProfileId::Oae) {
        // The data's tuning file: 60 s.
        assert_eq!(t.disturbance_time, 60.0);
        assert_eq!(t.equipment_repair_factor, 60.0);
        assert_eq!(t.hydrophone_block_depth, Some([7.7, 9.0, 9.5, 8.5]));
        assert!(t.torpedo.wave_depth_failure);
        // The packs' patch settings file (data): Val3..Val8 and Val24.
        let p = &t.torpedo.failure_periods;
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].impact_dud, p[0].magnetic_failure), (0.20, 0.35));
        assert_eq!((p[2].impact_dud, p[2].magnetic_failure), (0.05, 0.10));
        // The periods change on 15 June 1940 and 15 June 1942.
        assert_eq!((p[1].from, p[2].from), (19400615, 19420615));
        // The patch's type depths (profile `[SENSORS] PackTypeDepth`) and the fog cut
        // behind the watch's warning.
        assert_eq!(t.pack_type_depth, Some([12.0, 13.0, 13.6, 16.0]));
        assert!(t.attention.fog_change_near_surface);
        assert_eq!(t.storm_reload.unwrap().depth, 16.0);
        assert_pack_reload_rules(&t, ProfileId::Oae);
        assert!(t.silent_depth_creep && t.silent_creep_depth == 100.0);
        // the patch settings file Val2, Val18, Val19: night visibility, periscope blur and lowering speeds.
        assert_eq!(t.night_visibility, 0.5);
        assert!((t.periscope_blur_speed.unwrap() - 5.0 * KNOT).abs() < 1e-9);
        assert!((t.periscope_max_speed.unwrap() - 7.5 * KNOT).abs() < 1e-9);
        // The global tuning file's random crush depth (twoteam/diving_spec_two_team.md 8.5).
        assert_eq!(t.crush_depth_spread, Some(0.05));
        assert!(t.crash_tank_fix);
        // the patch settings file Val20/21 (snorkel winds), Val9..16 (diesels).
        let w = t.snorkel_wind.expect("snorkel wind limits");
        assert_eq!((w.slow, w.max), (10.0, 13.0));
        // The packs ship the overload off and no data file switches it on (profile
        // `[DAMAGE] DieselOverload`, absent; twoteam/behaviour_spec_two_team.md 1.14 (A)).
        assert!(t.diesel_overload.is_none());
        // The pack's weather rules (profile `[WEATHER]`; twoteam/behaviour_spec_two_team.md
        // 5.1 (A)); the patch settings file's Val22/23 are not used.
        let w = t.weather;
        assert_eq!(w.fixed_interval_h, Some(18.0));
        assert!(w.random_first && w.storm_end);
        // OAE's first change at the mission's start (profile `[WEATHER] ChangeAtStart`).
        assert!(w.change_at_start);
        assert_eq!(w.past_max, opensh_sim::tuning::WindPastMax::Redraw);
        assert_eq!(w.least_wind, None);
        assert!(!t.wind_cuts_orders);
        // The environment data's wind rates, 0.01 m/s and 0.01° per game second (5.1 (A),
        // round 9).
        let (a, b) = w.wind_rates.expect("wind rates");
        assert!(
            (a - 0.01).abs() < 1e-6 && (b - 0.01).abs() < 1e-6,
            "{a} {b}"
        );
        // Main.cfg's caps.
        assert_eq!(t.attention.enemy_detected, 8);
        assert_eq!(t.attention.order_completed, 8);
        // The global tuning file's moon and night fog (one source for the watch and the
        // picture, `sensors::factors::night_look`): the moon light multiplier 3.2, the
        // night fog distances against the sky scene's day ones (0.8 / 0.45 / 0.25 / 0.05).
        let f = &t.sensor_factors;
        let m = f.moonlight.expect("moonlight");
        assert_eq!((m.light_multiplier, m.full_moon_impact), (3.2, 0.6));
        assert!((m.drawn_light(0.0) - 3.2).abs() < 1e-9);
        assert!((m.drawn_light(0.5) - 3.2 * 0.6).abs() < 1e-9);
        assert_eq!(m.drawn_light(1.0), 0.0);
        let d = f.night_fog_distance.as_ref().expect("night fog distances");
        assert_eq!(d.full_moon, [0.35, 0.30]);
        assert_eq!(d.new_moon, [0.25, 0.20, 0.15, 0.09]);
        assert_eq!(d.new_moon_impact, 1.0);
        assert_eq!(d.day.len(), 4);
        assert!((d.day[0] - 0.8).abs() < 1e-6 && (d.day[3] - 0.05).abs() < 1e-6);
        // A dark clear night: a new moon 0.25 / 0.8 of the day's visibility, a full one 0.35 / 0.8.
        assert!((d.visibility_scale(0, 0.0, 0.0) - 0.25 / 0.8).abs() < 1e-6);
        assert!((d.visibility_scale(0, 1.0, 0.0) - 0.35 / 0.8).abs() < 1e-6);
        assert_eq!(d.visibility_scale(0, 1.0, 1.0), 1.0);
        // The enemy impairment's values (`sensors::impairment`): the charge disturbance, the
        // shallow-water blend, the out-of-charges rule and the year table.
        let c = f.charge_disturbance.expect("charge disturbance");
        assert_eq!((c.duration, c.fading_point), (60.0, 0.0));
        assert_eq!((c.hydrophone, c.sonar, c.own_hydrophone), (3.0, 0.3, 0.0));
        let s = f.shallow_water.expect("shallow water");
        assert_eq!((s.effect.hydrophone, s.effect.sonar), (0.0, 8.0));
        assert_eq!(
            (s.effect.max_depth, s.linear, s.exponential),
            (100.0, 0.3, 0.1)
        );
        let n = f.near_surface.expect("near surface");
        assert_eq!((n.hydrophone, n.sonar, n.max_depth), (1.5, 0.0, 40.0));
        let o = f.out_of_charges.expect("out of charges");
        assert_eq!((o.attempts, o.hours, o.message), (60, 2.0, 0));
        assert_eq!(
            f.year_effect,
            [
                (1939, 1.0),
                (1940, 1.0),
                (1941, 0.9),
                (1942, 0.8),
                (1943, 0.5),
                (1944, 0.3),
                (1945, 0.1)
            ]
        );
    }
}

#[test]
#[ignore = "needs OPENSH_DATA_GWX"]
fn real_profile_tuning_gwx() {
    if let Some(t) = tuning("OPENSH_DATA_GWX", ProfileId::Gwx) {
        assert_eq!(t.disturbance_time, Tuning::default().disturbance_time);
        assert_eq!(t.equipment_repair_factor, 60.0);
        let p = &t.torpedo.failure_periods;
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].impact_dud, p[0].magnetic_failure), (0.25, 0.15));
        assert_eq!((p[2].impact_dud, p[2].magnetic_failure), (0.03, 0.02));
        assert_eq!((p[1].from, p[2].from), (19400615, 19420615));
        assert_eq!(t.pack_type_depth, Some([12.0, 13.0, 13.6, 16.0]));
        assert!(t.attention.fog_change_near_surface);
        assert!(!t.torpedo.wave_depth_failure);
        assert!(t.hydrophone_block_depth.is_none() && !t.silent_depth_creep);
        assert!(t.storm_reload.is_some());
        assert_pack_reload_rules(&t, ProfileId::Gwx);
        assert_eq!(t.night_visibility, 0.5);
        // The patch settings file holds the periscope speeds (Val18/19: 4.5, 7.0), but GWX
        // ships the rule off (profile `[SENSORS] PeriscopeRule`;
        // twoteam/diving_spec_two_team.md 7.2 (A)).
        assert!(t.periscope_blur_speed.is_none() && t.periscope_max_speed.is_none());
        assert!(t.crash_tank_fix && t.crush_depth_spread.is_none());
        // the patch settings file Val9..16, Val22/23; its snorkel winds (Val20/21: 10, 15)
        // stay unused, GWX shipping the snorkel rule off (profile `[DIVING] SnorkelRule`).
        assert!(t.snorkel_wind.is_none());
        // The packs ship the overload off and no data file switches it on (profile
        // `[DAMAGE] DieselOverload`, absent; twoteam/behaviour_spec_two_team.md 1.14 (A)).
        assert!(t.diesel_overload.is_none());
        let w = t.weather;
        assert_eq!(w.fixed_interval_h, None);
        assert!(w.random_first && !w.storm_end);
        assert!(!w.change_at_start);
        assert_eq!(w.past_max, opensh_sim::tuning::WindPastMax::Fold);
        assert_eq!(w.least_wind, Some(3.0));
        assert!(t.wind_cuts_orders);
        // The environment data's wind rates, 0.01 m/s and 0.01° per game second (5.1 (A),
        // round 9).
        let (a, b) = w.wind_rates.expect("wind rates");
        assert!(
            (a - 0.01).abs() < 1e-6 && (b - 0.01).abs() < 1e-6,
            "{a} {b}"
        );
        // No global tuning file: no moon multiplier, no night fog distances.
        assert!(t.sensor_factors.is_empty());
    }
}

/// Per set: the fidelity's pack defaults are the data profile's shipped state, every default
/// gives back the shipped tuning exactly (in both profiles), and an option shipped on and set
/// off is applied at a new game's start and again after a save round trip (the save keeps
/// the override only; the load derives the same defaults from the same data).
fn assert_pack_options(var: &str, expected: ProfileId, shipped_on: Switch) {
    use opensh::saves::{self, Source};
    use opensh_sim::fidelity::{Fidelity, Profile};
    let Some(t) = tuning(var, expected) else {
        return;
    };
    let defaults = t.pack_defaults();
    println!("{var}: pack defaults {defaults:?}");
    for profile in Profile::ALL {
        let f = Fidelity::new(profile).with_pack_defaults(defaults.clone());
        assert_eq!(t.with_pack_options(&f), t, "{var} {profile}: as shipped");
    }
    assert_eq!(
        defaults.get(&shipped_on),
        Some(&true),
        "{var}: {shipped_on}"
    );
    assert_eq!(defaults.get(&Switch::PackNightVisionCut), Some(&false));
    let root = root(var).expect("set");
    let vfs = Vfs::new([root]).expect("data root readable");
    let rules = opensh::profile::SetRules::detect(&vfs);
    let mut scenario = opensh::session::load_scenario(&vfs, None, "slice", 5).unwrap();
    let mut chosen = Fidelity::default();
    chosen.set(shipped_on, false);
    opensh::menu::start_fidelity(&mut scenario.state, &chosen);
    install_tuning(&mut scenario.state, &t);
    let off = t.with_pack_options(&chosen);
    assert_ne!(off, t, "{var}: {shipped_on} off changes the tuning");
    assert!(!off.carries(shipped_on), "{var}: {shipped_on} neutral");
    assert_eq!(scenario.state.tuning, off);
    let body = saves::capture(&scenario.state, None).unwrap();
    let profile = opensh::campaign::career::save_profile(&vfs, rules.profile);
    let source = Source::Builtin("slice".into());
    let text = saves::compose(&source, "", &body, &profile);
    let file = saves::parse(&text, &profile).unwrap();
    let mut loaded = saves::rebuild(&vfs, &rules, None, &file).unwrap();
    let state = &mut loaded.scenario.state;
    assert_eq!(state.fidelity, chosen, "{var}: the override saved");
    install_tuning(state, &t);
    assert_eq!(state.tuning, off, "{var}: applied again after the load");
    assert_eq!(state.fidelity.pack_defaults, defaults);
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_profile_tuning_stock_carries_no_pack_option() {
    if let Some(t) = tuning("OPENSH_DATA", ProfileId::Stock) {
        assert!(t.pack_defaults().is_empty());
    }
}

#[test]
#[ignore = "needs OPENSH_DATA_OAE"]
fn real_profile_tuning_oae_pack_options() {
    if let Some(t) = tuning("OPENSH_DATA_OAE", ProfileId::Oae) {
        let d = t.pack_defaults();
        for (s, on) in [
            (Switch::PackRepairTime, true),
            (Switch::PackSnorkelRule, true),
            (Switch::PackPeriscopeSpeed, true),
            (Switch::PackHydrophoneBlock, true),
            (Switch::PackStormReload, true),
            (Switch::PackFogWarning, true),
            (Switch::PackCollisionDamage, true),
            (Switch::PackOxygen, true),
            (Switch::PackTorpedoLaunchFailure, true),
            (Switch::PackDieselOverload, false),
            (Switch::PackNightVisionCut, false),
            (Switch::PackAirHomingTorpedoes, false),
        ] {
            assert_eq!(d.get(&s), Some(&on), "{s}");
        }
    }
    assert_pack_options("OPENSH_DATA_OAE", ProfileId::Oae, Switch::PackRepairTime);
}

#[test]
#[ignore = "needs OPENSH_DATA_GWX"]
fn real_profile_tuning_gwx_pack_options() {
    if let Some(t) = tuning("OPENSH_DATA_GWX", ProfileId::Gwx) {
        let d = t.pack_defaults();
        for (s, on) in [
            (Switch::PackRepairTime, Some(true)),
            (Switch::PackCollisionDamage, Some(true)),
            (Switch::PackStormReload, Some(true)),
            (Switch::PackSnorkelRule, Some(false)),
            (Switch::PackPeriscopeSpeed, Some(false)),
            (Switch::PackDieselOverload, Some(false)),
            (Switch::PackTorpedoLaunchFailure, Some(false)),
            (Switch::PackNightVisionCut, Some(false)),
            (Switch::PackHydrophoneBlock, None),
            (Switch::PackAirHomingTorpedoes, None),
        ] {
            assert_eq!(d.get(&s).copied(), on, "{s}");
        }
        // GWX's snorkel winds (Val20/21: 10, 15), carried for the option.
        let mut f = opensh_sim::fidelity::Fidelity::default();
        f.set(Switch::PackSnorkelRule, true);
        let w = t.with_pack_options(&f).snorkel_wind.expect("snorkel winds");
        assert_eq!((w.slow, w.max), (10.0, 15.0));
    }
    assert_pack_options(
        "OPENSH_DATA_GWX",
        ProfileId::Gwx,
        Switch::PackCollisionDamage,
    );
}
