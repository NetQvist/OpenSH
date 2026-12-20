use super::*;
use clap::Parser;

#[test]
fn parses_settings_comments_and_entries() {
    let f = parse(
        "# a comment\n\
         data gwx\n\
         mission some/path.mis   # trailing comment\n\
         seconds 600\nseed 7\ndump-every 30\n\
         t=0:telegraph slow\n\
         t=5..10:expect eventually unit 3 alive\n",
    )
    .unwrap();
    assert_eq!(f.data, ["gwx"]);
    assert_eq!(f.mission.as_deref(), Some("some/path.mis"));
    assert_eq!(
        (f.seconds, f.seed, f.dump_every),
        (Some(600.0), Some(7), Some(30.0))
    );
    assert_eq!(f.script.len(), 2);
    assert!(f.script[1].starts_with("t=5..10:expect"));
}

#[test]
fn a_hash_inside_a_word_is_no_comment() {
    assert_eq!(uncomment("note a#b # c"), "note a#b");
}

#[test]
fn rejects_bad_files() {
    assert!(parse("seconds\n").is_err());
    assert!(parse("seconds x\n").is_err());
    assert!(parse("seconds 1\nseconds 2\n").is_err());
    assert!(parse("mission a\nscenario b\n").is_err());
}

#[test]
fn data_words_name_the_environment_and_other_words_are_paths() {
    assert_eq!(data_root("some/dir").unwrap(), PathBuf::from("some/dir"));
}

#[test]
fn the_command_line_wins_and_a_script_is_appended() {
    let mut args = Args::parse_from(["opensh", "--seed", "3", "--script", "t=1:depth 20"]);
    let f = parse("seconds 60\nseed 9\nscenario escort\nt=0:telegraph full\n").unwrap();
    f.apply(&mut args, &|name| name == "seed").unwrap();
    assert_eq!(args.seed, 3);
    assert_eq!(args.seconds, Some(60.0));
    assert_eq!(args.scenario.as_deref(), Some("escort"));
    assert_eq!(
        args.script.as_deref(),
        Some("t=0:telegraph full\nt=1:depth 20")
    );
}

#[test]
fn a_file_without_a_length_is_refused() {
    let mut args = Args::parse_from(["opensh"]);
    assert!(
        parse("seed 1\n")
            .unwrap()
            .apply(&mut args, &|_| false)
            .is_err()
    );
}

#[test]
fn parses_the_run_settings() {
    use opensh_sim::fidelity::{EscortDoctrine, Profile, Switch};
    let f = parse(
        "seconds 60\n\
         realism realistic,DudTorpedoes=off\n\
         fidelity opensh+\nescorts hard\n\
         switch air_costs=off\nswitch charge_deafening=on\n\
         start-hour 22\nwind 12 270\n\
         tune runs/margin.tune\ntrace out/run.jsonl\ntrace-every 1.5\n",
    )
    .unwrap();
    assert_eq!(f.realism.as_deref(), Some("realistic,DudTorpedoes=off"));
    assert_eq!(
        (f.fidelity, f.escorts),
        (Some(Profile::OpenShPlus), Some(EscortDoctrine::Hard))
    );
    assert_eq!(f.switches.len(), 2);
    assert_eq!(
        (f.switches[0].switch, f.switches[0].on),
        (Switch::AirCosts, false)
    );
    assert_eq!(
        (f.start_hour, f.wind),
        (Some(22), Some((12.0, Some(270.0))))
    );
    assert_eq!(f.tune, Some(PathBuf::from("runs/margin.tune")));
    assert_eq!(f.trace, Some(PathBuf::from("out/run.jsonl")));
    assert_eq!(f.trace_every, Some(1.5));
    assert!(f.script.is_empty(), "no key fell through to the script");
    let w = parse("weather 1,2,1,10\n").unwrap();
    assert_eq!(w.weather.as_deref(), Some("1,2,1,10"));
    assert_eq!(parse("wind 5\n").unwrap().wind, Some((5.0, None)));
}

#[test]
fn rejects_bad_run_settings() {
    for bad in [
        "fidelity best\n",
        "escorts gentle\n",
        "switch no_such=on\n",
        "switch air_costs\n",
        "realism nightmare\n",
        "weather sunny-ish\n",
        "start-hour 24\n",
        "wind fast\n",
        "wind 5 90 3\n",
        "trace-every 0\n",
        "fidelity corrected\n",
        "switch sensor_flags_as_written=on\n",
        "switch room_flood_condition_fixed=on\n",
        "fidelity faithful\nfidelity opensh+\n",
        "weather calm\nwind 5\n",
    ] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn the_command_line_wins_over_the_run_settings() {
    use opensh_sim::fidelity::{Profile, Switch};
    let mut args = Args::parse_from([
        "opensh",
        "--fidelity",
        "faithful",
        "--switch",
        "air_costs=on",
        "--start-weather",
        "storm",
    ]);
    let f = parse(
        "seconds 60\nfidelity opensh+\nswitch air_costs=off\nswitch auto_repair_team=on\n\
         wind 3 90\nstart-hour 5\ntrace-every 2\n",
    )
    .unwrap();
    let given = |name: &str| ["fidelity", "switches", "start_weather"].contains(&name);
    f.apply(&mut args, &given).unwrap();
    assert_eq!(args.fidelity, Some(Profile::Faithful));
    let fid = args.fidelity_setting();
    assert!(fid.on(Switch::AirCosts), "the command line's switch wins");
    assert!(
        fid.on(Switch::AutoRepairTeam),
        "the file's other switch stays"
    );
    assert_eq!(args.start_weather.as_deref(), Some("storm"));
    assert_eq!(
        (args.wind, args.wind_heading),
        (None, None),
        "weather given: no wind"
    );
    assert_eq!((args.start_hour, args.trace_every), (Some(5), Some(2.0)));
    assert_eq!(args.trace_interval(), 2.0);
}
