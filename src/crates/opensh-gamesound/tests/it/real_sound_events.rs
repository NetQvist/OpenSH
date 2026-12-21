//! Real-data tests of the sounds chosen for game events (`documentation/game/sound.md`), in
//! every configured set: an escort's pings one by one at the set's sonar detection time,
//! each heard ping the table's ping files; each officer's reports in the voice of the man
//! at his post (the rosters' `VoiceIdx`); the casualty calls the weapons officer's
//! message lines; the Joy music's tracks back in harbour. Roots from `OPENSH_DATA`
//! (`_OAE`, `_GWX`).

use std::sync::Arc;

use glam::DVec3;
use opensh_audio::speaker::Channel;
use opensh_audio::{MessageTable, SoundBank, SoundFiles};
use opensh_formats::ini::{Comments, Ini};
use opensh_gamesound::audio::speech_index;
use opensh_gamesound::messages::Messages;
use opensh_gamesound::music::MusicDirector;
use opensh_gamesound::sound_map::{CueContext, event_cues};
use opensh_gamesound::speech::{Mood, Report, Role, VoiceCast};
use opensh_gamesound::unit_sounds::Listening;
use opensh_sim::crew::{CrewView, Post, data::load_crew};
use opensh_sim::physics::{HullDims, ShipParams};
use opensh_sim::sensors::acoustic::{AcousticConfig, AcousticSet, ping_interval};
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, SimEventKind, SimState, Snapshot, UnitClass, UnitKind, step};
use opensh_vfs::Vfs;

fn bank(vfs: &Arc<Vfs>) -> SoundBank {
    let files: Arc<dyn SoundFiles> = vfs.clone();
    SoundBank::open(files).expect("sound bank opens")
}

/// The set's `Sim.cfg` `[Sonar]` `Detection time`, read here on its own.
fn sonar_detection_time(vfs: &Vfs) -> f64 {
    let bytes = vfs.read("data/Cfg/Sim.cfg").expect("Sim.cfg");
    Ini::parse(&bytes, Comments::Inline)
        .section("Sonar")
        .and_then(|s| s.get_f64("Detection time"))
        .expect("[Sonar] Detection time")
}

/// An enemy ship pinging the player's boat at 30 m 1 km ahead of it, under the set's sonar
/// constants: once its sonar has her, the heard pings come one per ping interval at that
/// range (1 s plus 1.35 s per km, 2 s more without a catch: twoteam/ai_escorts_spec_two_team.md
/// 2.2, "The ping the player hears" (A)), each the table's ping and, submerged, its hull
/// version.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_sound_events_pings_one_by_one() {
    for (label, vfs) in opensh_testkit::data_sets() {
        let detection_time = sonar_detection_time(&vfs);
        let mut state = SimState::new(3);
        state.sensors.acoustic.config = AcousticConfig::load(&vfs);
        assert_eq!(
            state.sensors.acoustic.config.sonar.detection_time, detection_time,
            "[{label}]"
        );
        let class = state.add_class(UnitClass {
            name: "hull".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams {
                hull: HullDims {
                    length: 80.0,
                    beam: 10.0,
                    draught: 4.0,
                },
                mass: 1.0e6,
                ..ShipParams::default()
            }),
        });
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            class,
            true,
            Body {
                position: DVec3::new(0.0, -30.0, -1000.0),
                ..Body::default()
            },
        );
        let ship = state.spawn(
            "ship",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body::default(),
        );
        state
            .sensors
            .acoustic
            .set_sets(ship, None, Some(AcousticSet::ai_sonar()));
        state.sensors.acoustic.set_sonar_active(ship, true);
        let mut events = Vec::new();
        // A ship pings only a boat it has a contact of (twoteam/ai_escorts_spec_two_team.md
        // 2.2, "The chosen target" (A); answers_round9_sensors sonarsurface AI 2.2 (A)): the
        // count starts once her sonar has the boat.
        let mut found = false;
        for _ in 0..20 * 1200 {
            step(&mut state, &[], &mut events);
            if state.sensors.acoustic.sonar_fix(ship, boat).is_some() {
                found = true;
                break;
            }
        }
        assert!(found, "[{label}] the sonar finds the boat");
        let start = state.tick;
        events.clear();
        for _ in 0..(30.0 * 20.0) as u32 {
            step(&mut state, &[], &mut events);
        }
        let pings: Vec<_> = events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::PingHeard { by, .. } if by == ship))
            .collect();
        let reports = events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::Pinged { .. }))
            .count();
        let gaps: Vec<f64> = pings
            .windows(2)
            .map(|w| w[1].tick.seconds() - w[0].tick.seconds())
            .collect();
        println!(
            "[{label}] {} pings heard in {:.0} s from the contact, gaps {gaps:?} s, {reports} report",
            pings.len(),
            state.tick.seconds() - start.seconds()
        );
        // Caught or not, one ping per interval at about 1 km (the hulls drift together a
        // little: 800–1000 m, a tick either way).
        let every = [true, false].map(|caught| {
            (
                ping_interval(800.0, caught) - 0.051,
                ping_interval(1000.0, caught) + 0.051,
            )
        });
        assert!(pings.len() as f64 >= 30.0 / every[1].1, "[{label}]");
        for g in &gaps {
            assert!(
                every.iter().any(|(lo, hi)| (lo..=hi).contains(&g)),
                "[{label}] {g} s between pings, outside {every:?}"
            );
        }
        assert_eq!(reports, 1, "[{label}]");
        let bank = bank(&vfs);
        let snap = Snapshot::capture(&state);
        let ctx = CueContext {
            player: Some((boat, DVec3::new(0.0, -30.0, -1000.0))),
            listening: Listening::Interior,
            pick: 0,
        };
        let files: Vec<String> = event_cues(pings[0], &snap, &ctx)
            .iter()
            .map(|c| {
                let def = bank
                    .get(c.sound)
                    .unwrap_or_else(|| panic!("[{label}] {}", c.sound));
                def.path
                    .clone()
                    .unwrap_or_else(|| panic!("[{label}] {} has no file", c.sound))
                    .to_ascii_lowercase()
            })
            .collect();
        println!("[{label}] each ping: {files:?}");
        assert_eq!(files.len(), 2, "[{label}]");
        // The table's `Sonar.Ping` and `Sonar.Ping_Coat` files (GWX spells one in lower case).
        assert!(files[0].ends_with("/sonar.wav"), "[{label}] {files:?}");
        assert!(files[1].ends_with("/sonar_coat.wav"), "[{label}] {files:?}");
    }
}

/// `(Index or radio-room seat, VoiceIdx)` of a roster read on its own: the officers by
/// their post `Index`, the radio room's (`NrComp=1`) men in slot order.
fn roster_voices(vfs: &Vfs, path: &str) -> [Option<u8>; 6] {
    let bytes = vfs.read(path).expect("roster");
    let ini = Ini::parse(&bytes, Comments::Inline);
    let mut men: Vec<(u32, i64, i64, i64, u8)> = ini
        .sections
        .iter()
        .filter_map(|s| {
            let slot = s.name.strip_prefix("CREW_MEMBER_")?.parse().ok()?;
            s.get("Name").filter(|n| !n.trim().is_empty())?;
            let int = |k: &str| s.get_i64(k).unwrap_or(0);
            Some((
                slot,
                int("Type"),
                int("Index"),
                int("NrComp"),
                int("VoiceIdx") as u8,
            ))
        })
        .collect();
    men.sort_by_key(|m| m.0);
    let officer = |index: i64| men.iter().find(|m| m.1 == 2 && m.2 == index).map(|m| m.4);
    let radio: Vec<u8> = men.iter().filter(|m| m.3 == 1).map(|m| m.4).collect();
    Post::ALL.map(|p| {
        match p {
            Post::Watch => officer(5),
            Post::Helm => officer(3),
            Post::Navigation => officer(13),
            Post::Weapons => officer(8),
            Post::Sonar => radio.first().copied(),
            Post::Radio => radio.get(1).copied(),
        }
        .filter(|v| *v > 0)
    })
}

/// Each officer's report is said from the voice folder of the man at his post, the
/// roster's `VoiceIdx` (German folders: every voice has every line).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_sound_events_officers_speak_in_their_roster_voices() {
    let samples = Report::samples();
    for (label, vfs) in opensh_testkit::data_sets() {
        let bank = bank(&vfs);
        let german = speech_index(&bank, true);
        for (class, roster) in [
            ("SSTypeVIIC", "VII_1"),
            ("SSTypeVIIC", "VII_3"),
            ("SSTypeIXB", "IX_1"),
        ] {
            let tier = roster[roster.len() - 1..].parse::<u8>().unwrap();
            let crew = load_crew(&vfs, class, tier).expect("crew loads");
            let voices = crew.post_voices();
            let expected = roster_voices(&vfs, &format!("data/Cfg/crew_config_{roster}.cfg"));
            assert_eq!(voices, expected, "[{label}] {roster}");
            println!("[{label}] {roster}: voices by post {voices:?}");
            let view = CrewView {
                compartments: Vec::new(),
                members: Vec::new(),
                ashore: 0,
                refusal: None,
                away: Vec::new(),
                labels: Vec::new(),
                voices,
            };
            let cast = VoiceCast::default().with_crew(&view);
            for role in Role::ALL {
                let Some(v) = Post::ALL
                    .iter()
                    .position(|p| *p == role.post())
                    .and_then(|i| voices[i])
                else {
                    continue;
                };
                let r = samples
                    .iter()
                    .find(|r| r.role() == Some(role) && r.utterance().is_some())
                    .unwrap_or_else(|| panic!("a sample report of {role:?}"));
                let u = r.utterance().unwrap();
                let files = opensh_gamesound::speech::resolve(&german, &cast, &u, Mood::Calm)
                    .unwrap_or_else(|| panic!("[{label}] {r:?}"));
                assert!(
                    files[0].contains(&format!("/{v}/{}_", role.code())),
                    "[{label}] {roster} {role:?}: {files:?}"
                );
            }
        }
    }
}

/// The casualty calls: the weapons officer's lines and the message table's priority and
/// timeout, in each language the set has voices for; the log text from the data.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_sound_events_casualty_calls() {
    for (label, vfs) in opensh_testkit::data_sets() {
        let bank = bank(&vfs);
        let table = MessageTable::load(vfs.as_ref());
        let messages = Messages::load(&vfs, "en");
        let cast = VoiceCast::default();
        for (report, phrase) in [
            (Report::Medic, "Meediiiiiic"),
            (Report::MenDown, "Men_down_on_the_deck"),
        ] {
            let m = table
                .find("WE", phrase)
                .unwrap_or_else(|| panic!("[{label}] Message_WE offers {phrase}"));
            let text = report.text(&messages);
            assert!(
                text.starts_with("WE: ") && text.len() > 6,
                "[{label}] {text:?}"
            );
            for german in [false, true] {
                let index = speech_index(&bank, german);
                let request = report.request(&index, &table, &cast, Mood::Pressed, Channel::Direct);
                // OAE has no English voices: silent there.
                if index.is_empty() {
                    assert!(request.is_none(), "[{label}]");
                    continue;
                }
                let request = request.unwrap_or_else(|| panic!("[{label}] {report:?}"));
                let file = &request.files[0];
                assert!(
                    file.ends_with(&format!("/WeO_P_{phrase}.ogg")),
                    "[{label}] {file}"
                );
                assert!(vfs.exists(file), "[{label}] {file} exists");
                assert_eq!(
                    (request.priority, request.timeout),
                    (m.priority, m.timeout * 60.0),
                    "[{label}]"
                );
                println!(
                    "[{label}] {text} -> {file} (priority {}, {} game s)",
                    request.priority, request.timeout
                );
            }
        }
    }
}

/// Back in harbour the director picks Normal (Joy is never chosen), and the set's music config lists its tracks,
/// each a file of the set (OAE names an `Empty.ogg` it does not ship: silence there).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_sound_events_back_in_harbour_is_normal() {
    use opensh_audio::music::Situation;
    use opensh_formats::music::MusicConfig;
    for (label, vfs) in opensh_testkit::data_sets() {
        let bytes = vfs
            .read("data/Sound/Music/music.cfg")
            .expect("music config");
        let config = MusicConfig::parse(&bytes).expect("music config parses");
        let joy = config
            .state(Situation::Joy.config_name())
            .unwrap_or_else(|| panic!("[{label}] JOY state"));
        assert!(!joy.tracks.is_empty(), "[{label}]");
        let present = joy
            .tracks
            .iter()
            .filter(|t| vfs.exists(&format!("data/Sound/Music/{t}")))
            .count();
        println!(
            "[{label}] Joy: {:?}, {present} of the files in the set",
            joy.tracks
        );
        if label != "oae" {
            assert_eq!(present, joy.tracks.len(), "[{label}]");
        }
        // In harbour and at sea: Normal; the mission's first track comes from `take_start`.
        let mut state = SimState::new(1);
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            class,
            true,
            Body::default(),
        );
        let mut d = MusicDirector::default();
        opensh_sim::fittings::set_harbour(&mut state, boat, true);
        assert_eq!(
            d.situation(&Snapshot::capture(&state), 0.0),
            Situation::Normal
        );
        assert!(d.take_start(), "the mission's start");
        assert!(!d.take_start(), "once");
        // The situation is judged at the music's checks (`music::CHECK_INTERVAL`, 10 s):
        // each time is at or past the next check.
        opensh_sim::fittings::set_harbour(&mut state, boat, false);
        assert_eq!(
            d.situation(&Snapshot::capture(&state), 10.0),
            Situation::Normal
        );
        opensh_sim::fittings::set_harbour(&mut state, boat, true);
        assert_eq!(
            d.situation(&Snapshot::capture(&state), 5000.0),
            Situation::Normal
        );
    }
}

/// The watch officer's smoke-on-the-horizon line is found in both packs under each pack's
/// own spelling of the file (OAE's with an underscore, GWX's without), and in no voice
/// folder of stock.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_sound_events_smoke_line_in_both_packs() {
    let u = Report::SmokeOnHorizon.utterance().expect("a voice form");
    for (label, vfs) in opensh_testkit::data_sets() {
        let bank = bank(&vfs);
        let mut found = false;
        for german in [false, true] {
            let index = speech_index(&bank, german);
            let Some((role, files)) = opensh_gamesound::speech::resolve_any(
                &index,
                &VoiceCast::default(),
                &u,
                Mood::Calm,
            ) else {
                continue;
            };
            assert_eq!(role, Role::WatchOfficer, "[{label}]");
            assert!(vfs.exists(&files[0]), "[{label}] {files:?}");
            println!("[{label}] German {german}: {files:?}");
            found = true;
        }
        assert_eq!(found, label != "stock", "[{label}]");
    }
}
