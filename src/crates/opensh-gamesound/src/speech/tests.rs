use super::*;

fn index() -> SpeechIndex {
    let files = [
        "data/Sound/Speech_En/1/ChE_K_New_course.ogg",
        "data/Sound/Speech_En/1/ChE_K_0.ogg",
        "data/Sound/Speech_En/1/ChE_K_9.ogg",
        "data/Sound/Speech_En/1/ChE_K_0_end.ogg",
        "data/Sound/Speech_En/1/ChE_K_degrees.ogg",
        "data/Sound/Speech_En/1/ChE_P_Crash_dive.ogg",
        "data/Sound/Speech_En/2/ChE_K_Crash_dive.ogg",
        "data/Sound/Speech_En/4/WaO_K_Ship_spotted.ogg",
        "data/Sound/Speech_En/4/WaO_K_Bearing.ogg",
        "data/Sound/Speech_En/4/WaO_K_Long_range.ogg",
        "data/Sound/Speech_En/2/SoM_S_Enemy_is_pinging_us_sir.ogg",
    ];
    SpeechIndex::build("data/Sound/Speech_En", files)
}

#[test]
fn utterances_follow_the_message_slots() {
    let c = SoundContactView {
        target: opensh_sim::UnitId(1),
        bearing: 14f64.to_radians(),
        class: ContactClass::Warship,
        speed: opensh_sim::sensors::acoustic::SpeedClass::Fast,
        closing: true,
        aspect: opensh_sim::sensors::acoustic::Aspect::Closing,
        range: RangeClass::Long,
    };
    let u = Report::SoundContact(c).utterance().unwrap();
    assert_eq!(u.role, Role::SoundMan);
    assert_eq!(
        u.parts,
        vec![
            Part::Phrase("Contact"),
            Part::Phrase("Warship"),
            Part::Phrase("Closing"),
            Part::Number {
                label: Some("Bearing"),
                digits: "014".into(),
                unit: None
            },
            Part::Phrase("Long_range"),
        ]
    );
    assert_eq!(
        Report::Telegraph(EngineOrder::OneThird)
            .utterance()
            .unwrap()
            .parts,
        vec![Part::Phrase("Ahead_One_Third")]
    );
    assert_eq!(
        Report::FiringTube(2).utterance().unwrap().parts,
        vec![Part::Phrase("Firing_tube_3")]
    );
    assert!(Report::FiringTube(9).utterance().is_none());
    assert!(
        Report::System {
            system: BoatSystem::Sonar,
            destroyed: false
        }
        .utterance()
        .is_none()
    );
    assert_eq!(
        Report::Rudder(-15).utterance().unwrap().parts,
        vec![Part::Number {
            label: Some("Rudder"),
            digits: "15".into(),
            unit: Some("degrees_to_port")
        }]
    );
    assert_eq!(
        Report::Rudder(40).utterance().unwrap().parts,
        vec![Part::Phrase("Hard_to_starboard")]
    );
    assert_eq!(digit_phrases("045"), vec!["0", "4", "5_end"]);
}

#[test]
fn equipment_and_refusals_speak_the_data_lines() {
    let u = Report::Equipment {
        slot: 4,
        destroyed: true,
    }
    .utterance()
    .unwrap();
    assert_eq!(u.role, Role::SoundMan);
    assert_eq!(u.first_phrase(), Some("Hydrophones_destroyed"));
    let u = Report::EquipmentRepaired(10).utterance().unwrap();
    assert_eq!(
        (u.role, u.first_phrase()),
        (Role::ChiefEngineer, Some("Diesel_engines_ready"))
    );
    // No line for the active sonar: text only, the chief's.
    let sonar = Report::Equipment {
        slot: 29,
        destroyed: false,
    };
    assert!(sonar.utterance().is_none());
    assert_eq!(sonar.role(), Some(Role::ChiefEngineer));
    let u = Report::Refusal(CrewRefusal::FlakRoughSea)
        .utterance()
        .unwrap();
    assert_eq!(u.role, Role::WatchOfficer);
    assert!(
        Report::Refusal(CrewRefusal::QuartersFull)
            .utterance()
            .is_none()
    );
    assert_eq!(
        Report::FloodingUncontrolled
            .utterance()
            .unwrap()
            .first_phrase(),
        Some("We_cannot_stop_the_flooding")
    );
}

/// An item back in service reads as its voice line says (observed: a diesel engine ready,
/// a fuel tank intact, the hydrophone repaired).
#[test]
fn repaired_lines_follow_the_voice_word() {
    let m = Messages::from_table(opensh_formats::menu::StringTable::parse(
        b"[STRINGS]\n707=%s fixed\n708=%s good\n709=%s whole\n459=Item\n461=Item\n455=Item\n480=Item\n",
    ));
    let text = |slot| Report::EquipmentRepaired(slot).text(&m);
    assert_eq!(text(10), "CE: Item good");
    assert_eq!(text(8), "CE: Item whole");
    assert_eq!(text(4), "SO: Item fixed");
    assert_eq!(text(29), "CE: Item fixed");
    assert!(Report::CompartmentRepaired(2).text(&m).ends_with(" fixed"));
}

/// A refused order reads as the data's line of its post or of the missing equipment (the
/// observer, 2026-12-14): the posts' lines without a speaker, the guns' by the weapons
/// officer, the sonar's spoken by the sound man.
#[test]
fn refused_orders_read_the_data_lines() {
    use opensh_sim::crew::Post;
    let m = Messages::from_table(opensh_formats::menu::StringTable::parse(
        b"[STRINGS]\n4970=helm\n4974=sound\n4522=no deck gun\n4523=no flak\n\
          4909=sonar off\n661=flak short\n",
    ));
    let text = |r| Report::Refusal(r).text(&m);
    assert_eq!(text(CrewRefusal::PostEmpty(Post::Helm)), "helm");
    assert_eq!(text(CrewRefusal::PostEmpty(Post::Sonar)), "sound");
    assert_eq!(text(CrewRefusal::NoDeckGun), "WE: no deck gun");
    assert_eq!(text(CrewRefusal::NoFlakGun), "WE: no flak");
    assert_eq!(text(CrewRefusal::FlakCrewShort), "WE: flak short");
    assert_eq!(text(CrewRefusal::SonarOff), "SO: sonar off");
    let u = Report::Refusal(CrewRefusal::SonarOff).utterance().unwrap();
    assert_eq!(u.role, Role::SoundMan);
    assert_eq!(u.first_phrase(), Some("Sonar_is_off"));
}

#[test]
fn text_and_voice_name_the_same_officer() {
    let m = Messages::showing_ids();
    for r in Report::samples() {
        let text = r.text(&m);
        assert!(!text.is_empty() && !text.ends_with(' '), "{r:?}");
        match (r.role(), r.utterance()) {
            (Some(role), Some(u)) => {
                assert_eq!(role, u.role, "{r:?}");
                assert!(
                    text.starts_with(&format!("{}: ", role.log_code())),
                    "{text}"
                );
            }
            (None, u) => assert!(u.is_none(), "{r:?}"),
            (Some(_), None) => {}
        }
    }
    let m = Messages::from_table(opensh_formats::menu::StringTable::parse(
        b"[STRINGS]\n4400=rudder %s left\n1026=hard left\n4420=battery %d%%\n\
          4418=fuel %d%%\n113=reach:\n811=plane %s, %s\n802=mid\n",
    ));
    assert_eq!(Report::Rudder(-15).text(&m), "CE: rudder 15 left");
    assert_eq!(Report::Rudder(-40).text(&m), "CE: hard left");
    // OpenSH's own line (no set has one).
    let own = |id| m.text(id).to_string();
    assert_eq!(
        Report::PeriscopeStopped {
            scope: Scope::Attack,
            reason: StopReason::TooFast { limit: 3.8583 },
            refused: true,
        }
        .text(&m),
        format!(
            "WO: {}",
            crate::messages::fill(
                &own(crate::messages::own::PERISCOPE_REFUSED),
                &[&own(crate::messages::own::PERISCOPE_NAMES), "7.5"]
            )
        )
    );
    assert_eq!(Report::BatteryLow(20).text(&m), "CE: battery 20%");
    assert_eq!(
        Report::Fuel {
            percent: 50,
            range_nm: Some(3250)
        }
        .text(&m),
        "CE: fuel 50% reach: 3250 nm"
    );
    assert_eq!(
        Report::Spotted {
            kind: Sighting::Aircraft,
            bearing: 5,
            range: RangeClass::Medium
        }
        .text(&m),
        "WO: plane 005, mid"
    );
}

#[test]
fn priorities_come_from_the_message_files() {
    let mut bytes = b"[Msg3]\nMsgId=3\nPriority=1\nTimeout=20\nParam0=1\n".to_vec();
    bytes.extend_from_slice(b"MsgOgg00=We_have_critical_flooding_sir\n");
    let mut files = opensh_audio::MemoryFiles::default();
    files.insert("data/Cfg/Message_CH.cfg", bytes);
    let table = MessageTable::load(&files);
    // `Timeout` is in game minutes: 20 minutes, 1200 game seconds.
    assert_eq!(Report::Flooding(2).priority(&table), (1, 1200.0));
    assert_eq!(
        Report::Telegraph(EngineOrder::Full).priority(&table),
        (ORDER_PRIORITY, ORDER_TIMEOUT)
    );
    assert_eq!(
        Report::Flooding(0).priority(&table),
        (OTHER_PRIORITY, OTHER_TIMEOUT)
    );
}

#[test]
fn resolution_falls_back_over_moods_sets_and_numbers() {
    let idx = index();
    let cast = VoiceCast::default();
    let course = Report::NewCourse(90).utterance().unwrap();
    assert_eq!(
        resolve(&idx, &cast, &course, Mood::Calm).unwrap(),
        ["New_course", "0", "9", "0_end", "degrees"]
            .map(|p| format!("data/Sound/Speech_En/1/ChE_K_{p}.ogg"))
    );
    // Own set 1 has the pressed recording only; the calm mood falls back to it.
    let crash = Report::CrashDive.utterance().unwrap();
    assert_eq!(
        resolve(&idx, &cast, &crash, Mood::Calm).unwrap(),
        ["data/Sound/Speech_En/1/ChE_P_Crash_dive.ogg"]
    );
    // The watch officer has no digits: the bearing is left out.
    let spotted = Report::Spotted {
        kind: Sighting::Ship,
        bearing: 5,
        range: RangeClass::Long,
    }
    .utterance()
    .unwrap();
    assert_eq!(
        resolve(&idx, &cast, &spotted, Mood::Calm).unwrap(),
        [
            "data/Sound/Speech_En/4/WaO_K_Ship_spotted.ogg",
            "data/Sound/Speech_En/4/WaO_K_Long_range.ogg"
        ]
    );
    // Another set's speaker when the own set lacks the line.
    let ping = Report::Pinging.utterance().unwrap();
    assert_eq!(
        resolve(&idx, &cast, &ping, Mood::Calm).unwrap(),
        ["data/Sound/Speech_En/2/SoM_S_Enemy_is_pinging_us_sir.ogg"]
    );
    let dud = Report::TorpedoDud.utterance().unwrap();
    assert!(resolve(&idx, &cast, &dud, Mood::Calm).is_none());
    // Another officer's recording of the same words.
    let course_by_sonar = Utterance {
        role: Role::SoundMan,
        parts: vec![Part::Phrase("New_course")],
    };
    assert!(resolve(&idx, &cast, &course_by_sonar, Mood::Calm).is_none());
    assert_eq!(
        resolve_any(&idx, &cast, &course_by_sonar, Mood::Calm),
        Some((
            Role::ChiefEngineer,
            vec!["data/Sound/Speech_En/1/ChE_K_New_course.ogg".to_string()]
        ))
    );
}

#[test]
fn intercom_when_in_another_compartment() {
    use Listening::*;
    assert_eq!(channel(Role::SoundMan, Interior, true), Channel::Direct);
    assert_eq!(
        channel(Role::WatchOfficer, Interior, true),
        Channel::Intercom
    );
    assert_eq!(
        channel(Role::WatchOfficer, Interior, false),
        Channel::Direct
    );
    assert_eq!(channel(Role::WatchOfficer, Deck, true), Channel::Direct);
    assert_eq!(channel(Role::ChiefEngineer, Deck, true), Channel::Intercom);
    assert_eq!(
        channel(Role::ChiefEngineer, AboveWater, true),
        Channel::Intercom
    );
}

#[test]
fn the_crash_dive_alarm_call_cuts_through_the_queue() {
    use opensh_audio::speaker::{Action, QueueSettings, SpeechQueue};
    let idx = index();
    let cast = VoiceCast::default();
    let table = MessageTable::default();
    let request = |r: Report| {
        r.request(&idx, &table, &cast, Mood::Pressed, Channel::Direct)
            .unwrap()
    };
    // The alarm orders are the most urgent; other order echoes wait their turn.
    assert_eq!(
        Report::CrashDive.priority(&table),
        (ALARM_PRIORITY, ORDER_TIMEOUT)
    );
    assert_eq!(Report::BlowBallast.priority(&table).0, ALARM_PRIORITY);
    assert_eq!(Report::NewCourse(90).priority(&table).0, ORDER_PRIORITY);
    let mut q = SpeechQueue::new(QueueSettings::default());
    // The watch officer reports a ship (5 s); the chief's course echo is said beside him
    // (two voices at once).
    q.push(request(Report::Spotted {
        kind: Sighting::Ship,
        bearing: 5,
        range: RangeClass::Long,
    }));
    let Action::Start { token, .. } = q.poll(0.0).remove(0) else {
        panic!("the report starts");
    };
    q.set_duration(token, 5.0, 0.0);
    q.set_game_time(0.5);
    q.push(request(Report::NewCourse(90)));
    let Action::Start { token, .. } = q.poll(0.5).remove(0) else {
        panic!("the echo starts beside the report");
    };
    q.set_duration(token, 5.0, 0.5);
    // The crash dive answered at 1.0 s: the alarm call starts in the same poll and the
    // chief's echo is cut short; the watch officer talks on.
    q.set_game_time(1.0);
    q.push(request(Report::CrashDive));
    let actions = q.poll(1.0);
    assert!(matches!(actions[0], Action::Interrupt { token: t } if t == token));
    match &actions[1] {
        Action::Start { request, .. } => {
            assert_eq!(
                request.files,
                ["data/Sound/Speech_En/1/ChE_P_Crash_dive.ogg"]
            );
        }
        a => panic!("{a:?}"),
    }
    assert_eq!(actions.len(), 2);
    assert_eq!(q.pending_len(), 0);
    assert_eq!(q.active().len(), 2);
}

/// A dive refused while reserve torpedoes come in from the deck (the packs): the alarm's
/// line 4822 for a crash dive, 4823 for a dive, with the minutes left (the packs'
/// `en_menu.txt` lines; stock has neither).
#[test]
fn a_dive_refused_for_the_deck_transfer_reads_the_packs_lines() {
    let m = Messages::from_table(opensh_formats::menu::StringTable::parse(
        b"[STRINGS]\n4822=Alarm! Wait %2.0f minutes to dive.\n4823=Wait %2.0f minutes to dive.\n",
    ));
    let text = |minutes, alarm| Report::DiveWait { minutes, alarm }.text(&m);
    let (crash, dive) = (text(12, true), text(3, false));
    assert!(
        crash.ends_with("Alarm! Wait 12 minutes to dive."),
        "{crash}"
    );
    assert!(
        dive.contains("Wait") && dive.contains("3 minutes to dive."),
        "{dive}"
    );
}

/// The zones outside the pressure hull report with the data's location names (the
/// original's "Watch Tower damaged" / "Forward Deck damaged"; strings 636 + id).
#[test]
fn outer_zones_read_as_their_locations() {
    let m = Messages::from_table(opensh_formats::menu::StringTable::parse(
        b"[STRINGS]\n633=%s damaged, sir!\n636=Watch Tower\n645=Forward Deck\n646=Flak Gun\n",
    ));
    assert!(
        Report::CompartmentDamaged(8)
            .text(&m)
            .contains("Watch Tower damaged")
    );
    assert!(
        Report::CompartmentDamaged(9)
            .text(&m)
            .contains("Forward Deck damaged")
    );
    assert!(
        Report::CompartmentDamaged(10)
            .text(&m)
            .contains("Flak Gun damaged")
    );
}

#[test]
fn officers_speak_in_the_voices_of_the_men_at_their_posts() {
    let crew = |voices| CrewView {
        compartments: Vec::new(),
        members: Vec::new(),
        ashore: 0,
        refusal: None,
        away: Vec::new(),
        labels: Vec::new(),
        voices,
    };
    let ours = VoiceCast::default();
    // `Post::ALL` order: watch, helm, navigation, weapons, radio, sonar.
    let cast = ours.with_crew(&crew([Some(6), Some(1), Some(3), Some(2), None, Some(9)]));
    assert_eq!(cast.set(Role::WatchOfficer), 6);
    assert_eq!(cast.set(Role::ChiefEngineer), 1);
    assert_eq!(cast.set(Role::Navigator), 3);
    assert_eq!(cast.set(Role::WeaponsOfficer), 2);
    assert_eq!(cast.set(Role::SoundMan), 9);
    // No man (or no voice) at the radio: our cast's set.
    assert_eq!(cast.set(Role::RadioMan), ours.set(Role::RadioMan));
    assert_eq!(ours.with_crew(&crew([None; 6])), ours);
    // The watch officer's report in his own voice, set 4 here.
    let idx = index();
    let spotted = Report::Spotted {
        kind: Sighting::Ship,
        bearing: 5,
        range: RangeClass::Long,
    }
    .utterance()
    .unwrap();
    let cast = ours.with_crew(&crew([Some(4), None, None, None, None, None]));
    assert!(resolve(&idx, &cast, &spotted, Mood::Calm).unwrap()[0].contains("/4/WaO_K_"));
}

#[test]
fn casualty_calls_are_the_weapons_officers_message_lines() {
    let medic = Report::Medic.utterance().unwrap();
    let down = Report::MenDown.utterance().unwrap();
    assert_eq!(medic.role, Role::WeaponsOfficer);
    assert_eq!(medic.first_phrase(), Some("Meediiiiiic"));
    assert_eq!(down.first_phrase(), Some("Men_down_on_the_deck"));
    assert!(Report::Medic.is_alarm() && Report::MenDown.is_alarm());
}

/// The smoke-on-the-horizon line is found under either pack's spelling of its file (with
/// and without the underscore), at the speech folder's root.
#[test]
fn the_smoke_line_resolves_under_either_spelling() {
    let u = Report::SmokeOnHorizon.utterance().unwrap();
    assert_eq!(u.role, Role::WatchOfficer);
    for file in ["WaO_K_Smoke_Horizon.ogg", "WaO_K_SmokeHorizon.ogg"] {
        let path = format!("data/Sound/Speech/{file}");
        let idx = SpeechIndex::build("data/Sound/Speech", [path.as_str()]);
        let (role, files) = resolve_any(&idx, &VoiceCast::default(), &u, Mood::Calm)
            .unwrap_or_else(|| panic!("{file}"));
        assert_eq!((role, files), (Role::WatchOfficer, vec![path.clone()]));
    }
}

/// The packs' own lines read the set's strings by id, said by their officer; the escorts'
/// line is the id the data names, no officer's; none has a voice form.
#[test]
fn the_pack_lines_read_their_ids() {
    let m = Messages::from_table(opensh_formats::menu::StringTable::parse(
        b"[STRINGS]\n4818=fog in\n4814=fog out\n4827=held\n4826=on\n4995=hit\n4321=dry\n",
    ));
    let text = |l| Report::Pack(l).text(&m);
    assert_eq!(text(PackLine::Fog { setting_in: true }), "WO: fog in");
    assert_eq!(text(PackLine::Fog { setting_in: false }), "WO: fog out");
    assert_eq!(text(PackLine::StormReload { held: true }), "WE: held");
    assert_eq!(text(PackLine::StormReload { held: false }), "WE: on");
    assert_eq!(text(PackLine::HomingTorpedoHit), "CE: hit");
    assert_eq!(text(PackLine::EscortsOutOfCharges(4321)), "dry");
    for l in [
        PackLine::Fog { setting_in: true },
        PackLine::HomingTorpedoHit,
        PackLine::EscortsOutOfCharges(4321),
    ] {
        assert!(Report::Pack(l).utterance().is_none());
    }
}
