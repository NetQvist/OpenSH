use super::*;
use opensh_sim::fidelity::{Fidelity, Profile, Switch};
use opensh_sim::physics::ShipParams;
use opensh_sim::state::{ClassParams, UnitClass};
use opensh_sim::tunables::{Tunable, Tunables};
use opensh_sim::{AttentionReason, Body, Command, EngineOrder, Side};

/// Two ships 1 km apart, an escort and a merchant, on the Faithful profile with one switch
/// and one tunable set.
fn state() -> SimState {
    let mut state = SimState::new(9);
    let class = state.add_class(UnitClass {
        name: "TestShip".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams::default()),
    });
    for (name, z) in [("Escort", 0.0), ("Merchant", -1000.0)] {
        state.spawn(
            name,
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position: DVec3::new(0.0, 0.0, z),
                heading: std::f64::consts::FRAC_PI_2,
                speed: 5.0 * opensh_core::units::KNOT,
                ..Body::default()
            },
        );
    }
    let mut fidelity = Fidelity::new(Profile::Faithful);
    fidelity.set(Switch::AirCosts, true);
    state.set_fidelity(fidelity);
    let mut tunables = Tunables::default();
    tunables.set(Tunable::CorridorMargin, 60.0).unwrap();
    state.set_tunables(tunables);
    state
}

fn event(tick: u64, kind: SimEventKind) -> SimEvent {
    SimEvent {
        tick: Tick(tick),
        kind,
    }
}

fn lines(bytes: &[u8]) -> Vec<Value> {
    std::str::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn a_trace_writes_its_header_samples_and_mapped_events() {
    let state = state();
    let snap = Snapshot::capture(&state);
    let (escort, merchant) = (UnitId(0), UnitId(1));
    let weather = Weather {
        wind_speed: 7.0,
        wind_heading_deg: 90.0,
        ..Weather::default()
    };
    let start = UtcDateTime {
        year: 1941,
        month: 6,
        day: 1,
        hour: 22,
        minute: 30,
        second: 0.0,
    };
    let run = RunInfo {
        scenario: "test",
        data_set: "stock",
        seed: 9,
        weather: &weather,
        start: &start,
        every: 0.5,
        no_land: true,
    };
    let mut t = Tracer::new(Vec::new(), run.every);
    t.header(&state, &run);
    t.sample(&snap);
    let charge = DVec3::new(0.0, -20.0, -998.0);
    let events = [
        event(
            20,
            SimEventKind::ContactGained {
                observer: escort,
                target: merchant,
            },
        ),
        event(
            40,
            SimEventKind::DepthChargeLaunched {
                escort,
                position: DVec3::new(0.0, 0.0, -997.0),
                depth: 20.0,
            },
        ),
        event(
            60,
            SimEventKind::DepthChargeDetonated {
                position: charge,
                strength: 100.0,
                range: 30.0,
            },
        ),
        event(
            61,
            SimEventKind::Damaged {
                unit: merchant,
                integrity: 0.75,
            },
        ),
        event(70, SimEventKind::Sunk { unit: merchant }),
        event(
            71,
            SimEventKind::Attention {
                boat: escort,
                reason: AttentionReason::EnemyContact { target: merchant },
                max_compression: 1,
            },
        ),
        event(
            72,
            SimEventKind::OrderAcknowledged {
                unit: escort,
                command: Command::Telegraph(EngineOrder::Full),
            },
        ),
        event(
            73,
            SimEventKind::MissionUnitsEntered {
                units: vec![escort, merchant],
            },
        ),
        event(
            74,
            SimEventKind::ShellHit {
                shooter: escort,
                mount: 0,
                target: merchant,
                position: DVec3::new(1.0, 2.0, -1000.0),
            },
        ),
    ];
    t.events(&snap, &events);
    let mut log = EventLog::default();
    log.push(Tick(80), "WATCH: Ship sighted!".into());
    t.log_lines(&snap, &log);
    // Read again unchanged: no line twice; a newer line comes.
    t.log_lines(&snap, &log);
    log.push(Tick(80), "SONAR: \"Contact\"".into());
    t.log_lines(&snap, &log);
    let out = lines(&t.finish().unwrap());

    let h = &out[0];
    assert_eq!(
        (h["type"].as_str(), h["engine"].as_str()),
        (Some("header"), Some("opensh"))
    );
    assert_eq!(
        (h["schema"].as_u64(), h["seed"].as_u64()),
        (Some(1), Some(9))
    );
    assert_eq!(h["tick_s"].as_f64(), Some(0.05));
    let s = &h["settings"];
    assert_eq!(
        (&s["fidelity"], &s["escort_profile"]),
        (&json!("faithful"), &json!("faithful"))
    );
    assert_eq!(s["switches"]["air_costs"], true);
    assert_eq!(s["switches"]["charge_deafening"], false);
    assert_eq!(s["switch_overrides"], json!({"air_costs": true}));
    assert_eq!(s["tunables"]["sensors.corridor_margin"], 60.0);
    assert_eq!(s["realism"]["DudTorpedoes"], true);
    assert_eq!(s["realism"].as_object().unwrap().len(), 17);
    assert_eq!(s["no_land"], true);
    assert_eq!(
        (s["start_hour"].as_u64(), s["wind"]["speed_ms"].as_f64()),
        (Some(22), Some(7.0))
    );

    let samples: Vec<&Value> = out.iter().filter(|v| v["type"] == "sample").collect();
    assert_eq!(samples.len(), 2);
    let m = samples[1];
    // The trace's frame: x east, y north, z up.
    assert_eq!(
        (m["unit"].as_str(), m["y"].as_f64(), m["z"].as_f64()),
        (Some("Merchant"), Some(1000.0), Some(0.0))
    );
    assert_eq!(m["heading_deg"].as_f64(), Some(90.0));
    assert!((m["speed_kn"].as_f64().unwrap() - 5.0).abs() < 1e-3);
    assert!(
        m.get("depth_m").is_none() && m.get("battery").is_none(),
        "ships lack them"
    );
    assert!(m["hull"].as_f64().is_some() && m["rudder_deg"].as_f64().is_some());

    let ev: Vec<&Value> = out.iter().filter(|v| v["type"] == "event").collect();
    let kind = |k: &str| ev.iter().copied().find(|v| v["kind"] == k).unwrap();
    let c = kind("contact_gained");
    assert_eq!(
        (c["t"].as_f64(), c["unit"].as_str()),
        (Some(1.0), Some("Escort"))
    );
    assert_eq!(
        (c["target"].as_str(), c["range_m"].as_f64()),
        (Some("Merchant"), Some(1000.0))
    );
    let launched = kind("charge_launched");
    assert_eq!(
        (&launched["set_depth_m"], &launched["y"], &launched["z"]),
        (&json!(20.0), &json!(997.0), &json!(0.0))
    );
    let d = kind("charge_detonated");
    assert_eq!(
        (d["unit"].as_str(), d["set_depth_m"].as_f64()),
        (Some("Escort"), Some(20.0))
    );
    assert_eq!(
        (d["depth_m"].as_f64(), d["y"].as_f64(), d["z"].as_f64()),
        (Some(20.0), Some(998.0), Some(-20.0))
    );
    let dmg = kind("damage");
    assert_eq!(
        (dmg["zone_or_room"].as_str(), dmg["amount"].as_f64()),
        (Some("hull"), Some(0.25))
    );
    let sunk = kind("unit_sunk");
    assert_eq!(
        (sunk["unit"].as_str(), sunk["cause"].as_str()),
        (Some("Merchant"), Some("unknown"))
    );
    assert_eq!(
        (sunk["weapon"].as_str(), sunk["source"].as_str()),
        (Some("depth_charge"), Some("Escort"))
    );
    assert!(
        ev.iter()
            .all(|v| v["unit"].as_str().is_some_and(|u| !u.is_empty())),
        "every event names a unit"
    );
    let drop = kind("compression_drop");
    assert_eq!(
        (drop["to"].as_u64(), drop["reason"].as_str()),
        (Some(1), Some("enemy_contact"))
    );
    assert_eq!(drop["detail"]["target"], "Merchant");
    let ack = kind("order_acknowledged");
    assert_eq!(ack["unit"], "Escort");
    assert_eq!(ack["command"], json!({"telegraph": "full"}));
    let entered = kind("mission_units_entered");
    assert_eq!(
        (&entered["units"], &entered["unit"]),
        (&json!(["Escort", "Merchant"]), &json!(WORLD))
    );
    let shell = kind("shell_hit");
    assert_eq!(
        (shell["unit"].as_str(), shell["source"].as_str()),
        (Some("Merchant"), Some("Escort"))
    );
    assert_eq!(
        (&shell["x"], &shell["y"], &shell["z"]),
        (&json!(1.0), &json!(1000.0), &json!(2.0))
    );
    let msgs: Vec<&str> = ev
        .iter()
        .filter(|v| v["kind"] == "crew_message")
        .map(|v| v["text"].as_str().unwrap())
        .collect();
    assert_eq!(msgs, ["WATCH: Ship sighted!", "SONAR: \"Contact\""]);
}

#[test]
fn debug_text_reads_as_json() {
    let names = |n: u32| Value::from(format!("u{n}"));
    let (kind, f) = debug_record(
        r#"FireStarted { unit: UnitId(2), zone: 3, position: DVec3(1.5, -2.0, 1e-7), kind: Engine, note: Some("a \"b\"\n"), none: None, far: inf, map: {1: true}, list: [Tick(4)], .. }"#,
        &names,
    );
    assert_eq!(kind, "fire_started");
    assert_eq!(
        Value::Object(f),
        json!({
            "unit": "u2", "zone": 3, "position": [1.5, -1e-7, -2.0], "kind": "engine",
            "note": "a \"b\"\n", "none": null, "far": null, "map": {"1": true}, "list": [4],
        })
    );
    let (kind, f) = debug_record("FogChanged { fog: true }", &names);
    assert_eq!(
        (kind.as_str(), &f["fog"]),
        ("fog_changed", &Value::Bool(true))
    );
    // What it cannot read comes back whole.
    let (_, f) = debug_record("Odd { a: ¤ }", &names);
    assert_eq!(f["debug"], "Odd { a: ¤ }");
    assert_eq!(snake_case("HPAirLow"), "hp_air_low");
    assert_eq!(snake_case("TorpedoRanOut"), "torpedo_ran_out");
}
