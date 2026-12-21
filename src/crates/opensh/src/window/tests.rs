//! The window's tests: key tables, voice codes, and a mission reset with real data.

use super::*;

mod periscope_key_tests {
    use super::*;

    #[test]
    fn delete_stops_the_stations_periscope_and_no_other_key_does() {
        for scope in Scope::ALL {
            assert_eq!(
                periscope_key(KeyCode::Delete, scope),
                Some(Action::PeriscopeStop(scope))
            );
            assert_eq!(
                periscope_key(KeyCode::PageUp, scope),
                Some(Action::Periscope { scope, step: 1.0 })
            );
            assert_eq!(
                periscope_key(KeyCode::PageDown, scope),
                Some(Action::Periscope { scope, step: -1.0 })
            );
        }
        // Delete gives no other order outside the crew screen.
        assert_eq!(key_action(KeyCode::Delete, false), None);
        assert_eq!(key_action(KeyCode::Delete, true), None);
        let m = opensh_gamesound::messages::Messages::default();
        assert!(
            crate::controls::controls_list(&m)
                .iter()
                .any(|(k, _)| *k == "Del")
        );
    }
}

mod voice_tests {
    use super::*;

    #[test]
    fn voice_language_codes() {
        let mut s = Settings::default();
        assert!(!german_voice(&s), "English is the default");
        for (code, german) in [
            ("de", true),
            (" GE ", true),
            ("german", true),
            ("en", false),
            ("fr", false),
        ] {
            s.languages.voice = code.into();
            assert_eq!(german_voice(&s), german, "{code}");
        }
    }
}
/// Leaving a mission for the menu and starting another (`documentation/game/patrols.md`, "Leaving
/// a mission"): the second mission must start as from a fresh program start.
pub(in crate::window) mod mission_reset_tests {
    use super::*;
    use clap::Parser;
    use opensh_gamesound::audio::{AudioOptions, MissionSounds, Output};
    use opensh_sim::{SimEvent, SimEventKind};
    use opensh_ui::hud::{Officer, SpottedKind};

    /// The data root from `OPENSH_DATA` (relative roots against `src/`).
    pub(in crate::window) fn data_root() -> Option<String> {
        let root = opensh_testkit::data_root("OPENSH_DATA")?;
        Some(root.to_string_lossy().into_owned())
    }

    /// The window's shell without a window: offline sound with music, a headless
    /// renderer, no land. `None` (skipped) without a GPU.
    pub(in crate::window) fn shell(root: &str) -> Option<Shell> {
        let args = Args::parse_from([
            "opensh",
            "--data",
            root,
            "--no-land",
            "--width",
            "640",
            "--height",
            "360",
            "--seed",
            "7",
        ]);
        let (vfs, profile) = crate::session::open_data(&args).unwrap();
        let limits = crate::profile::CompressionLimits::load(&vfs, &profile.settings);
        let tuning = crate::profile::load_tuning(&vfs, &profile.settings, &limits);
        let realism = crate::menu::realism_model(&vfs);
        let settings = crate::config::load_for(None, &realism, &profile.settings, &vfs);
        let rules = crate::profile::SetRules::of(&vfs, &profile);
        let output = Output::Offline {
            path: None,
            sample_rate: 22_050,
        };
        let sound = GameAudio::open(vfs.roots(), &output, AudioOptions::default(), 7).unwrap();
        assert!(sound.is_some(), "the data has sound");
        let renderer = match Renderer::new(renderer_options(&args)) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("no GPU ({e}); skipped");
                return None;
            }
        };
        Some(Shell {
            size: PhysicalSize::new(args.width, args.height),
            quiet: true,
            args,
            renderer,
            vfs,
            running: None,
            sound,
            config: None,
            settings,
            realism,
            front: None,
            gpu: GpuUi::default(),
            game: None,
            mode: Mode::Menu,
            load: None,
            load_hold: None,
            cursor: (0.0, 0.0),
            last_frame: None,
            frames: 0,
            exit_after: None,
            error: None,
            land: None,
            spare_hud: None,
            hud_job: None,
            orders: None,
            limits,
            tuning,
            rules,
            careers_dir: None,
            perf: crate::perf::Perf::new(false, None).unwrap(),
            source: None,
            pending_game: None,
            save_load: None,
            modes: crate::modes::Modes::default(),
            key_aliases: Default::default(),
            modifiers: (false, false),
            frame_interval: None,
            next_frame: None,
            mod_options: profile.mod_options_page(),
            bench: None,
            replay: None,
            net: None,
            hot_reload: Default::default(),
        })
    }

    /// Starts a built-in scenario as the menu does and loads it to the game.
    pub(in crate::window) fn start(shell: &mut Shell, scenario: &str) {
        let mut args = shell.args.clone();
        args.scenario = Some(scenario.into());
        let loaded = load_from_args(&shell.vfs, &shell.rules, &args).unwrap();
        shell.start_loading(None, Some(loaded)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(300);
        while shell.mode == Mode::Loading {
            shell.load_step().unwrap();
            assert!(Instant::now() < deadline, "{scenario} did not load");
        }
        assert_eq!(shell.mode, Mode::Game);
    }

    /// One sound update of the game as a frame gives it (the newest snapshot first).
    fn sound_step(shell: &mut Shell, events: &[SimEvent]) {
        let (Some(g), Some(s)) = (shell.game.as_mut(), shell.sound.as_mut()) else {
            return;
        };
        g.drain(Some(&mut *s));
        let snap = g.link.latest().unwrap();
        s.on_events(events, &snap);
        let poses = crate::headless::snapshot_poses(&snap);
        let frame = g.view.frame(&poses, snap.player.as_ref().map(|p| p.id));
        let audio = AudioFrame {
            snapshot: &snap,
            poses: &poses,
            ears: frame.ears(false),
            compression: g.link.compression,
            paused: g.link.paused,
            time: snap.tick.seconds(),
        };
        s.update(&audio, 0.1);
    }

    /// What a mission start leaves in every subsystem the test can see.
    #[derive(Debug, PartialEq)]
    struct Digest {
        log: usize,
        radio: usize,
        captains_log: usize,
        compression: u32,
        paused: bool,
        station: Station,
        external_station: Station,
        page: Option<Station>,
        view: View,
        help: bool,
        map_open: bool,
        drawings: usize,
        bursts: usize,
        trails: (usize, usize),
        combat: usize,
        interior: Option<crate::interior::Place>,
        event_cam_open: bool,
        chronometer: Option<f64>,
        lost: bool,
        hud_officer: Option<Officer>,
        hud_spotting: Option<SpottedKind>,
        hud_popup: bool,
        hud_pages: usize,
        hud_model: String,
        sound: Option<MissionSounds>,
    }

    fn digest(shell: &Shell) -> Digest {
        let g = shell.game.as_ref().unwrap();
        let hud = g.hud.ghud.as_ref().map(|h| &h.hud);
        Digest {
            log: g.log.len(),
            radio: g.hud.radio.len(),
            captains_log: g.hud.captains_log.len(),
            compression: g.link.compression,
            paused: g.link.paused,
            station: g.station(),
            external_station: g.hud.external_station,
            page: g.hud.page,
            view: g.view.clone(),
            help: g.hud.help,
            map_open: g.map.is_open(),
            drawings: g.map.drawings.len(),
            bursts: g.scene.effects.burst_count(),
            trails: g.scene.effects.trail_count(),
            combat: g.scene.combat.running(),
            interior: g.scene.interiors.place(),
            event_cam_open: g.scene.event_cam.is_open(),
            chronometer: g.hud.chronometer_start,
            lost: g.lost_seen.is_some(),
            hud_officer: hud.and_then(|h| h.officer()),
            hud_spotting: hud.and_then(|h| h.spotting()),
            hud_popup: hud.is_some_and(|h| h.popup().is_some()),
            hud_pages: hud.map_or(0, |h| h.pages().len()),
            hud_model: format!("{:?}", hud.map(|h| h.model())),
            sound: shell.sound.as_ref().map(GameAudio::mission_sounds),
        }
    }

    /// Plays mission A hard: compression, a station and the raised periscope, a torpedo,
    /// the map with a drawing, log and radio lines, a HUD officer and contact dialog,
    /// battle music.
    fn play_hard(shell: &mut Shell) {
        let g = shell.game.as_mut().unwrap();
        for _ in 0..3 {
            g.set_compression(true);
        }
        g.set_station(Station::AttackPeriscope);
        g.move_periscope(Some(true));
        g.order(Action::Fire(FireSpec::default()));
        g.hud.captains_log.push("a line of mission A".into());
        g.hud.help = true;
        if let Some(h) = g.hud.ghud.as_mut() {
            h.hud.select_officer(Some(Officer::Navigator));
            h.hud.show_spotting(&h.ui, SpottedKind::Merchant);
        }
        let snap = g.link.latest().unwrap();
        g.log.push(snap.tick, "a message of mission A".to_string());
        let player = snap.player.as_ref().unwrap().id;
        let fired = SimEvent {
            tick: snap.tick,
            kind: SimEventKind::TorpedoFired {
                shooter: player,
                torpedo: player,
                tube: 0,
                aimed: None,
            },
        };
        // Battle music while the boat's own torpedo runs, judged at the music's 10 s checks
        // (twoteam/behaviour_spec_two_team.md 8.4 (A)): wait for the check that finds it.
        let end = Instant::now() + Duration::from_secs(15);
        let mut first = true;
        while Instant::now() < end
            && shell
                .sound
                .as_ref()
                .is_some_and(|s| s.mission_sounds().music_situation.as_deref() != Some("BATTLE"))
        {
            let events = if first {
                vec![fired.clone()]
            } else {
                Vec::new()
            };
            first = false;
            sound_step(shell, &events);
            std::thread::sleep(Duration::from_millis(50));
        }
        let s = shell.sound.as_ref().unwrap().mission_sounds();
        assert_eq!(s.music_situation.as_deref(), Some("BATTLE"), "{s:?}");
        assert!(s.units > 0, "{s:?}");
    }

    /// The sound in the menu after a mission: nothing of it, the menu track.
    fn assert_menu_sound(shell: &Shell) {
        let s = shell.sound.as_ref().unwrap();
        let m = s.mission_sounds();
        assert_eq!(m.units, 0, "{m:?}");
        assert_eq!(m.beds, 0, "{m:?}");
        assert_eq!(m.sinking, 0, "{m:?}");
        assert!(m.speech_idle, "{m:?}");
        assert!(!m.alarm, "{m:?}");
        assert_eq!(m.music_situation, None, "no situation music over the menu");
        assert_eq!(m.music_track, s.menu_track(), "the menu track plays");
    }

    #[test]
    #[ignore]
    fn real_mission_reset_a_menu_b_equals_a_fresh_b() {
        let Some(root) = data_root() else {
            eprintln!("OPENSH_DATA not set; skipped");
            return;
        };
        // A fresh program: the menu, then mission B.
        let Some(mut fresh) = shell(&root) else {
            return;
        };
        fresh.open_menu().unwrap();
        start(&mut fresh, "escort");
        let want = digest(&fresh);
        sound_step(&mut fresh, &[]);
        let want_sound = fresh.sound.as_ref().unwrap().mission_sounds();
        drop(fresh);

        // Mission A played, Escape to the menu, SINGLE MISSION → B.
        let mut shell = shell(&root).unwrap();
        shell.open_menu().unwrap();
        start(&mut shell, "slice");
        play_hard(&mut shell);
        let a = digest(&shell);
        assert_ne!(a, want, "mission A was changed");
        // Escape pauses the game under the menu (its units' loops are kept, silent, for
        // GO TO GAME; so are the reports waiting to be said, `game/sound.md`); the music is
        // already the menu's.
        shell.open_menu().unwrap();
        let m = shell.sound.as_ref().unwrap().mission_sounds();
        assert!(m.paused && m.beds == 0 && !m.speaking, "{m:?}");
        assert_eq!(m.music_situation, None, "no situation music over the menu");
        assert_eq!(m.music_track, shell.sound.as_ref().unwrap().menu_track());
        start(&mut shell, "escort");
        assert_eq!(digest(&shell), want, "B after A differs from a fresh B");
        sound_step(&mut shell, &[]);
        let got = shell.sound.as_ref().unwrap().mission_sounds();
        assert_eq!(
            got.music_situation, want_sound.music_situation,
            "B's own music"
        );
        assert_eq!(got.music_track, want_sound.music_track);
        assert_eq!(got.compression, 1);

        // Exit To Menu (the debriefing; the boat-lost page ends the same way).
        play_hard(&mut shell);
        let model = opensh_ui::screens::debrief::DebriefModel {
            ended: true,
            ..Default::default()
        };
        shell.open_debrief(model).unwrap();
        shell.end_mission();
        assert!(shell.game.is_none());
        assert_menu_sound(&shell);
        let hud = &shell.spare_hud.as_ref().expect("the HUD is kept").hud;
        assert_eq!(hud.officer(), None);
        assert_eq!(hud.spotting(), None);
        assert!(hud.popup().is_none());
        start(&mut shell, "escort");
        assert_eq!(digest(&shell), want, "B after Exit To Menu differs");
    }
}

mod telegraph_key_tests {
    use super::*;
    use crate::keymap::{KeyMap, Resolved};

    /// The data's four astern commands (keys 6–9 in all three sets) each give their own
    /// astern order.
    #[test]
    fn each_astern_order_has_its_key() {
        let set = "[Cmd167]\nName=Back_slow\nKey0=0x36,C,\"6\"\n\
[Cmd168]\nName=Back_standard\nKey0=0x37,C,\"7\"\n\
[Cmd169]\nName=Back_full\nKey0=0x38,C,\"8\"\n\
[Cmd170]\nName=Back_emergency\nKey0=0x39,C,\"9\"\n";
        let map = KeyMap::build(set, None);
        for (key, order) in [
            (KeyCode::Digit6, EngineOrder::SlowAstern),
            (KeyCode::Digit7, EngineOrder::HalfAstern),
            (KeyCode::Digit8, EngineOrder::FullAstern),
            (KeyCode::Digit9, EngineOrder::EmergencyAstern),
        ] {
            let Resolved::Key(chord) = map.resolve(key, false, false, false) else {
                panic!("{key:?} resolves to a key");
            };
            assert_eq!(
                key_action(chord.code, chord.shift),
                Some(Action::Telegraph(order)),
                "{key:?}"
            );
        }
    }
}
