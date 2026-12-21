//! Real-data tests of the background beds (stock sound table, offline mixer): the
//! five-step switch between places at any frame rate, the radio room's bed in place of the
//! interior's, the wind's gusts and silences, the hydrophone bed under the headphones
//! (alone, switched in, music muted; quiet mode's null output), the mission-start fade, the
//! camera library's places, and a sinking ship's hull in the headphones.

use glam::{DVec3, Vec3};
use opensh_audio::Bus;
use opensh_gamesound::ambience::{INTERIOR_BED, RADIO_ROOM_BED, SWITCH_SECONDS, WIND_BED};
use opensh_gamesound::audio::{AudioFrame, AudioOptions, Ears, GameAudio, Headphones, Output};
use opensh_gamesound::sound_map::DataCamera;
use opensh_gamesound::unit_sounds::Listening;
use opensh_sim::{SimState, Snapshot};

const DT: f32 = 0.05;

struct Run {
    audio: GameAudio,
    snap: Snapshot,
    time: f64,
}

impl Run {
    fn new(root: &std::path::Path) -> Self {
        Self::with(
            root,
            &Output::Offline {
                path: None,
                sample_rate: 22_050,
            },
        )
    }

    fn with(root: &std::path::Path, output: &Output) -> Self {
        let options = AudioOptions {
            music: 0.0,
            ..AudioOptions::default()
        };
        let audio = GameAudio::open(&[root.to_path_buf()], output, options, 3)
            .expect("sound opens")
            .expect("sound table");
        Self {
            audio,
            snap: Snapshot::capture(&SimState::new(1)),
            time: 0.0,
        }
    }

    /// Runs `seconds` heard at `listening`; the bed gains after each update.
    fn run(&mut self, listening: Listening, seconds: f32) -> Vec<Vec<(&'static str, f32)>> {
        self.run_at(listening, seconds, DT)
    }

    /// As [`Run::run`] with updates `dt` seconds apart.
    fn run_at(
        &mut self,
        listening: Listening,
        seconds: f32,
        dt: f32,
    ) -> Vec<Vec<(&'static str, f32)>> {
        let mut out = Vec::new();
        for _ in 0..(seconds / dt).round() as usize {
            self.time += f64::from(dt);
            let frame = AudioFrame {
                snapshot: &self.snap,
                poses: &[],
                ears: Ears {
                    position: DVec3::new(0.0, 5.0, 0.0),
                    forward: Vec3::NEG_Z,
                    up: Vec3::Y,
                    listening,
                },
                compression: 1,
                paused: false,
                time: self.time,
            };
            self.audio.update(&frame, dt);
            self.audio.render_until(self.time);
            out.push(self.audio.bed_gains());
        }
        out
    }
}

fn gain(beds: &[(&str, f32)], name: &str) -> f32 {
    beds.iter().find(|(n, _)| *n == name).map_or(0.0, |b| b.1)
}

fn has(beds: &[(&str, f32)], name: &str) -> bool {
    beds.iter().any(|(n, _)| *n == name)
}

#[test]
#[ignore]
fn real_sound_beds_switch_in_five_steps_and_follow_the_place() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    for fps in [60.0f32, 144.0] {
        let dt = 1.0 / fps;
        let mut r = Run::new(&root);
        // Calm: no wind below 5 m/s.
        r.audio.set_weather(3.0, 0.0);
        let deck = r.run_at(Listening::Deck, 0.5, dt);
        let last = deck.last().unwrap();
        assert!(!has(last, WIND_BED), "{last:?}");
        // The calm sea's own loop, a little under its table level (stock 97: about −3 dB).
        let sea = gain(last, "Ambient.OceanSkylineLight");
        assert!(sea > 0.3, "{last:?}");
        // Down the hatch: the interior comes in and the sea goes out in five steps of
        // 1/60 s, at any frame rate.
        let inside = r.run_at(Listening::Interior, 0.25, dt);
        let first = &inside[0];
        let interior_full = gain(inside.last().unwrap(), INTERIOR_BED);
        assert!(
            gain(first, INTERIOR_BED) < interior_full,
            "{fps}: {first:?}"
        );
        assert!(
            gain(first, "Ambient.OceanSkylineLight") < sea,
            "{fps}: {first:?}"
        );
        let gone = inside
            .iter()
            .position(|b| !has(b, "Ambient.OceanSkylineLight"))
            .expect("the sea stops");
        let t = gone as f32 * dt;
        println!("{fps} frames/s: the sea stopped {t:.4} s after the switch");
        assert!(
            (t - SWITCH_SECONDS).abs() <= dt + 1e-4,
            "{fps}: {t} s against {SWITCH_SECONDS}"
        );
        assert_eq!(inside.last().unwrap().len(), 1, "only the interior is left");
    }
}

#[test]
#[ignore]
fn real_sound_radio_room_bed_replaces_the_interior() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let mut r = Run::new(&root);
    r.run(Listening::Interior, 0.5);
    // The radio room's own bed instead of the interior's (stock 76: about −23 dB).
    r.audio.set_radio_room(true);
    let radio = r.run(Listening::Interior, 0.5);
    let end = radio.last().unwrap();
    assert!(gain(end, RADIO_ROOM_BED) > 0.05, "{end:?}");
    assert!(!has(end, INTERIOR_BED), "{end:?}");
    // The headphones: the station's background instead of the room's.
    r.audio.set_headphones(Some(Headphones {
        bearing: 0.0,
        volume: 0.8,
    }));
    let phones = r.run(Listening::Interior, 0.5);
    let end = phones.last().unwrap();
    // At its table level (stock 93: about −6.6 dB).
    assert!(gain(end, "Ambient.Hydrophone") > 0.4, "{end:?}");
    assert_eq!(gain(end, INTERIOR_BED), 0.0, "{end:?}");
    assert_eq!(gain(end, RADIO_ROOM_BED), 0.0, "{end:?}");
}

/// The room clock's bed follows the listener's distance by the table's radii: full inside
/// the minimum radius, fading beyond it, silent past the maximum and with no clock.
#[test]
#[ignore]
fn real_sound_room_clock_follows_the_distance() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let mut r = Run::new(&root);
    let clock = opensh_gamesound::interface::ROOM_CLOCK;
    let heard = |r: &mut Run, d: Option<f32>| {
        r.audio.set_room_clock(d);
        let beds = r.run(Listening::Interior, SWITCH_SECONDS + 0.5);
        gain(beds.last().unwrap(), clock)
    };
    // The record's radii are small (inside a metre and a half): full at the clock, rolling
    // off with distance, silent well beyond the maximum.
    let near = heard(&mut r, Some(0.01));
    assert!(near > 0.0, "at the clock: {near}");
    assert_eq!(heard(&mut r, Some(0.0)), near, "inside the minimum radius");
    let mid = heard(&mut r, Some(0.8));
    assert!(mid > 0.0 && mid < near, "between the radii: {mid} < {near}");
    assert_eq!(heard(&mut r, Some(30.0)), 0.0, "past the maximum radius");
    assert_eq!(heard(&mut r, None), 0.0, "no clock in the room");
}

#[test]
#[ignore]
fn real_sound_wind_gusts_with_silences_louder_with_the_wind() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let mut peaks = Vec::new();
    let mut shares = Vec::new();
    for wind in [6.0, 14.0] {
        let mut r = Run::new(&root);
        r.audio.set_weather(wind, 0.0);
        let gains: Vec<f32> = r
            .run(Listening::Deck, 240.0)
            .iter()
            .map(|b| gain(b, WIND_BED))
            .collect();
        let heard = gains.iter().filter(|g| **g > 0.0).count();
        let share = heard as f32 / gains.len() as f32;
        let peak = gains.iter().copied().fold(0.0, f32::max);
        println!(
            "wind {wind} m/s: gusts {:.0} % of the time, peak gain {peak:.3}",
            share * 100.0
        );
        // Gusts with silences between them.
        assert!(heard > 0 && share < 1.0, "{wind}: {share}");
        assert!(gains[0] == 0.0, "a silence first");
        peaks.push(peak);
        shares.push(share);
        // Under water the wind is not heard.
        let below: Vec<f32> = r
            .run(Listening::BelowWater, 60.0)
            .iter()
            .map(|b| gain(b, WIND_BED))
            .collect();
        assert!(below.iter().all(|g| *g == 0.0), "{wind}: under water");
    }
    // Louder and more often with the wind.
    assert!(peaks[1] > peaks[0], "{peaks:?}");
    assert!(shares[1] > shares[0], "{shares:?}");
    // None at or below 5 m/s.
    let mut r = Run::new(&root);
    r.audio.set_weather(5.0, 0.0);
    assert!(
        r.run(Listening::Deck, 120.0)
            .iter()
            .all(|b| !has(b, WIND_BED))
    );
}

#[test]
#[ignore]
fn real_sound_hydrophone_bed_replaces_the_room_quickly() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    // Quiet mode: the null output, no device.
    let mut r = Run::with(&root, &Output::Null);
    r.audio.set_radio_room(true);
    r.run(Listening::Interior, 0.5);
    let music = |a: &GameAudio| {
        a.bus_volumes()
            .1
            .iter()
            .find(|b| b.0 == Bus::Music)
            .unwrap()
            .1
    };
    let speech = |a: &GameAudio| {
        a.bus_volumes()
            .1
            .iter()
            .find(|b| b.0 == Bus::Speech)
            .unwrap()
            .1
    };
    assert_eq!(music(&r.audio), 0.0, "the test runs without music");
    r.audio.set_options(AudioOptions::default());
    assert_eq!(music(&r.audio), 1.0);
    r.audio.set_headphones(Some(Headphones {
        bearing: 0.0,
        volume: 0.8,
    }));
    assert!(r.audio.on_headphones());
    assert_eq!(music(&r.audio), 0.0, "music and gramophone muted");
    assert_eq!(speech(&r.audio), 1.0, "the crew goes on");
    // One background loop at a time: after the switch only the hydrophone's.
    let on = r.run(Listening::Interior, SWITCH_SECONDS + 0.1);
    let end = on.last().unwrap();
    assert_eq!(end.len(), 1, "the room's beds stopped: {end:?}");
    assert!(gain(end, "Ambient.Hydrophone") > 0.4, "{end:?}");
    // Off again: the room's bed comes back as quickly, the hydrophone's stops.
    r.audio.set_headphones(None);
    assert_eq!(music(&r.audio), 1.0);
    let off = r.run(Listening::Interior, SWITCH_SECONDS + 0.1);
    let end = off.last().unwrap();
    assert!(!has(end, "Ambient.Hydrophone"), "{end:?}");
    assert!(gain(end, RADIO_ROOM_BED) > 0.05, "{end:?}");
    assert!(!has(end, INTERIOR_BED), "{end:?}");
}

/// A mission's sound fades in from level 60 over its first 2 s of game time.
#[test]
#[ignore]
fn real_sound_mission_start_fades_in() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let mut r = Run::new(&root);
    let effects = |a: &GameAudio| {
        a.bus_volumes()
            .1
            .iter()
            .find(|b| b.0 == Bus::Effects)
            .unwrap()
            .1
    };
    assert_eq!(effects(&r.audio), 1.0);
    r.audio.begin_mission(0);
    r.run(Listening::Deck, DT);
    let start = effects(&r.audio);
    assert!(
        (start - opensh_audio::level_gain(0.6)).abs() < 1e-4,
        "{start}"
    );
    r.run(Listening::Deck, 1.0);
    let mid = effects(&r.audio);
    assert!(mid > start && mid < 1.0, "{mid}");
    r.run(Listening::Deck, 1.1);
    assert_eq!(effects(&r.audio), 1.0);
    assert_eq!(r.audio.start_fade(), 1.0);
}

/// The camera library's `Environment` values in every set: the periscopes 2 (inside), the
/// bridge and guns 3 (outside), the rooms 1.
#[test]
#[ignore]
fn real_sound_camera_library_places() {
    let roots =
        ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"].map(opensh_testkit::data_root);
    for root in roots.into_iter().flatten() {
        let r = Run::new(&root);
        let env = |c| r.audio.camera_environment(c);
        let at = root.display();
        assert_eq!(env(DataCamera::Named("Periscope")), Some(2), "{at}");
        assert_eq!(env(DataCamera::Named("Obs_Periscope")), Some(2), "{at}");
        for exterior in [
            "ConningDeck",
            "UZO",
            "DeckGun",
            "AA20mmPortGun",
            "ObjectView",
        ] {
            assert_eq!(
                env(DataCamera::Named(exterior)),
                Some(3),
                "{at}: {exterior}"
            );
        }
        for room in [3, 4, 8, 24] {
            assert_eq!(env(DataCamera::Index(room)), Some(1), "{at}: camera {room}");
        }
        assert_eq!(env(DataCamera::Named("FreeCommandRoom")), Some(1), "{at}");
    }
}

#[test]
#[ignore]
fn real_sound_thunder_of_each_lightning_effect() {
    // The sky scene's Flash effects: the table names their thunder by effect (every set).
    let roots =
        ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"].map(opensh_testkit::data_root);
    for root in roots.into_iter().flatten() {
        let mut r = Run::new(&root);
        r.run(Listening::Deck, 0.1);
        for k in 1..=4 {
            let effect = format!("@Lightning0{k}");
            // A bolt 1.5 km off: heard after the sound's travel.
            let started = r
                .audio
                .thunder(&effect, DVec3::new(1500.0, 200.0, 0.0), 4.4);
            assert!(started, "{}: thunder of {effect}", root.display());
        }
    }
}

/// The boat 20 m down with a ship lost 2 km dead ahead (north), the headphones on and
/// turned to her; the ship's id.
fn lose_a_ship(r: &mut Run) -> opensh_sim::UnitId {
    use opensh_sim::snapshot::{PlayerView, UnitView};
    use opensh_sim::{SimEvent, SimEventKind, Tick, UnitId, UnitKind};
    let (boat, ship) = (UnitId(0), UnitId(1));
    r.snap.units.push(UnitView {
        id: boat,
        kind: UnitKind::Submarine,
        position: DVec3::new(0.0, -20.0, 0.0),
        alive: true,
        ..Default::default()
    });
    // Two kilometres dead ahead (north), lost and settling, past the 5 m at which her
    // sinking sounds start.
    r.snap.units.push(UnitView {
        id: ship,
        kind: UnitKind::Ship,
        position: DVec3::new(0.0, -6.0, -2000.0),
        alive: false,
        ..Default::default()
    });
    r.snap.player = Some(PlayerView {
        id: boat,
        ..Default::default()
    });
    r.audio.on_events(
        &[SimEvent {
            tick: Tick(0),
            kind: SimEventKind::Sunk { unit: ship },
        }],
        &r.snap,
    );
    r.audio.set_headphones(Some(Headphones {
        bearing: 0.0,
        volume: 1.0,
    }));
    ship
}

/// A ship that went down is heard in the headphones by her sinking hull, full down to 20 m,
/// fainter the deeper she goes and steady from 200 m; once she leaves the scene her sounds
/// stop.
#[test]
#[ignore]
fn real_sound_sinking_hull_fades_in_the_headphones() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let mut r = Run::new(&root);
    let ship = lose_a_ship(&mut r);
    let heard = |r: &mut Run, depth: f64| {
        r.snap.unit_mut(ship).unwrap().position.y = -depth;
        r.run(Listening::Interior, 1.0);
        let gains = r.audio.headphone_gains();
        assert_eq!(gains.len(), 1, "{gains:?}");
        assert_eq!(gains[0].0, ship);
        // Back from the gain to the volume level it was heard at.
        1.0 + 20.0 * gains[0].1.log10() / opensh_audio::bank::LEVEL_SPAN_DB
    };
    let (shallow, full, mid, deep, deeper) = (
        heard(&mut r, 6.0),
        heard(&mut r, 20.0),
        heard(&mut r, 110.0),
        heard(&mut r, 200.0),
        heard(&mut r, 400.0),
    );
    println!("levels: 6 m {shallow:.4}, 20 m {full:.4}, 110 m {mid:.4}, 200 m {deep:.4}");
    // (The few metres further off as she sinks barely count at 2 km.)
    assert!((shallow - full).abs() < 1e-3);
    assert!((mid / full - 0.8).abs() < 2e-3, "{mid}");
    assert!((deep / full - 0.6).abs() < 2e-3, "{deep}");
    assert!((deep - deeper).abs() < 1e-3, "steady from 200 m");
    assert_eq!(r.audio.sinking_sounding(), [ship]);
    // Gone from the scene: both her voices stop.
    r.snap.units.retain(|u| u.id != ship);
    r.run(Listening::Interior, 1.0);
    assert!(r.audio.headphone_gains().is_empty());
    assert!(r.audio.sinking_sounding().is_empty());
}

/// A ship that takes minutes to go down is still heard going down: two minutes after the
/// loss both her sinking noise and her hull in the headphones play on, and they go on with
/// her wreck at rest; only her leaving the scene ends them.
#[test]
#[ignore]
fn real_sound_a_slow_sinking_is_heard_to_the_end() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let mut r = Run::new(&root);
    let ship = lose_a_ship(&mut r);
    r.run(Listening::Interior, 1.0);
    assert_eq!(r.audio.sinking_sounding(), [ship]);
    // Two minutes on, 60 m down and still settling.
    r.time = 120.0;
    r.snap.unit_mut(ship).unwrap().position.y = -60.0;
    r.run(Listening::Interior, 1.0);
    assert_eq!(r.audio.sinking_sounding(), [ship]);
    let gains = r.audio.headphone_gains();
    assert_eq!(gains.len(), 1, "{gains:?}");
    assert_eq!(gains[0].0, ship);
    assert!(gains[0].1 > 0.0);
    // Resting on the bottom there: both sounds play on.
    r.run(Listening::Interior, 10.5);
    assert_eq!(r.audio.sinking_sounding(), [ship]);
    let gains = r.audio.headphone_gains();
    assert_eq!(gains.len(), 1, "{gains:?}");
    assert!(gains[0].1 > 0.0);
    // Gone from the scene: both end.
    r.snap.units.retain(|u| u.id != ship);
    r.run(Listening::Interior, 1.0);
    assert!(r.audio.sinking_sounding().is_empty());
    assert!(r.audio.headphone_gains().is_empty());
}

/// The weather above the water in every data set, as heard (each loop's gain × its
/// recording's loudness): never over the ceiling, rain setting in all but silent, and a
/// rising wind never makes the sea quieter.
#[test]
#[ignore]
fn real_sound_weather_is_never_overpowering() {
    use opensh_gamesound::ambience::WEATHER_CEILING_DB;
    for (set, root) in opensh_testkit::set_roots() {
        let files = opensh_vfs::Vfs::new([root.clone()]).expect("data root");
        let bank = opensh_audio::SoundBank::open(std::sync::Arc::new(files)).expect("sound table");
        let mut r = Run::new(&root);
        let mut loudest = |wind: f64, rain: f64, name: &str| -> f32 {
            r.audio.set_weather(wind, rain);
            let gain = r
                .run(Listening::AboveWater, 2.0)
                .iter()
                .skip(20)
                .map(|b| gain(b, name))
                .fold(0.0, f32::max);
            let id = bank.id(name).expect("the loop");
            let own = bank.buffer(id).expect("decodes").loudness_db().unwrap();
            own + 20.0 * gain.max(1e-9).log10()
        };
        let calm = loudest(6.9, 0.0, "Ambient.OceanSkylineLight");
        let rough = loudest(7.1, 0.0, "Ambient.OceanSkyline");
        let storm = loudest(15.0, 1.0, "Ambient.OceanSkyline");
        let heavy = loudest(15.0, 1.0, "Ambient.Rain");
        let light = loudest(15.0, 0.5, "Ambient.Rain");
        let trace = loudest(6.9, 1.0 / 1200.0, "Ambient.Rain");
        println!(
            "{set}: sea {calm:.1} calm, {rough:.1} at 7.1 m/s, {storm:.1} storm; rain {heavy:.1} heavy, {light:.1} light, {trace:.1} setting in (dB)"
        );
        for db in [calm, rough, storm, heavy, light] {
            assert!(db <= WEATHER_CEILING_DB + 0.2, "{set}: {db}");
            assert!(db > -60.0, "{set}: still heard, {db}");
        }
        assert!(calm <= rough + 0.5 && rough < storm, "{set}");
        assert!(light < heavy - 5.0, "{set}: {light} against {heavy}");
        assert!(trace < -80.0, "{set}: {trace}");
    }
}
