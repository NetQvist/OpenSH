//! Real-data tests of the background beds (stock sound table, offline mixer): the
//! equal-power cross-fade between places, the radio room's own bed, the wind's threshold
//! and gusts, the hydrophone bed under the headphones (alone, quickly cross-faded, music
//! muted; quiet mode's null output), and a sinking ship's hull in the headphones.

use glam::{DVec3, Vec3};
use opensh_audio::Bus;
use opensh_gamesound::ambience::{BED_FADE, HYDROPHONE_FADE, RADIO_ROOM_BED, WIND_BED};
use opensh_gamesound::audio::{AudioFrame, AudioOptions, Ears, GameAudio, Headphones, Output};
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
        let mut out = Vec::new();
        for _ in 0..(seconds / DT).round() as usize {
            self.time += f64::from(DT);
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
            self.audio.update(&frame, DT);
            self.audio.render_until(self.time);
            out.push(self.audio.bed_gains());
        }
        out
    }
}

fn gain(beds: &[(&str, f32)], name: &str) -> f32 {
    beds.iter().find(|(n, _)| *n == name).map_or(0.0, |b| b.1)
}

#[test]
#[ignore]
fn real_sound_beds_cross_fade_and_follow_the_place() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let mut r = Run::new(&root);
    // Calm: no wind below 5 m/s.
    r.audio.set_weather(3.0, 0);
    let deck = r.run(Listening::Deck, 3.0);
    let last = deck.last().unwrap();
    assert_eq!(gain(last, WIND_BED), 0.0, "{last:?}");
    // The calm sea's own loop at its table level (stock 97: about −3 dB).
    let sea = gain(last, "Ambient.OceanSkylineLight");
    assert!(sea > 0.5, "{last:?}");
    // Down the hatch: the sea goes out as the interior comes in, with equal power.
    let inside = r.run(Listening::Interior, BED_FADE + 0.5);
    let mid = &inside[(BED_FADE / 2.0 / DT) as usize];
    let interior_full = r
        .audio
        .bed_gains()
        .iter()
        .find(|(n, _)| *n == "Ambient.Interior")
        .map(|b| b.1)
        .unwrap();
    let (out_share, in_share) = (
        gain(mid, "Ambient.OceanSkylineLight") / sea,
        gain(mid, "Ambient.Interior") / interior_full,
    );
    println!("half-way: out {out_share:.3}, in {in_share:.3}");
    assert!(out_share > 0.6 && in_share > 0.6, "both sound half-way");
    assert!((out_share.powi(2) + in_share.powi(2) - 1.0).abs() < 0.08);
    let end = inside.last().unwrap();
    assert_eq!(end.len(), 1, "only the interior is left: {end:?}");
    // The radio room adds its own bed (at its table level, stock 76: about −23 dB).
    r.audio.set_radio_room(true);
    let radio = r.run(Listening::Interior, BED_FADE + 0.5);
    assert!(gain(radio.last().unwrap(), RADIO_ROOM_BED) > 0.05);
    // The headphones: the station's background instead of the room's.
    r.audio.set_headphones(Some(Headphones {
        bearing: 0.0,
        volume: 0.8,
    }));
    let phones = r.run(Listening::Interior, BED_FADE + 0.5);
    let end = phones.last().unwrap();
    // At its table level (stock 93: about −6.6 dB).
    assert!(gain(end, "Ambient.Hydrophone") > 0.4, "{end:?}");
    assert_eq!(gain(end, "Ambient.Interior"), 0.0, "{end:?}");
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
        let beds = r.run(Listening::Interior, BED_FADE + 0.5);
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
fn real_sound_wind_gusts_above_five_metres_louder_with_the_wind() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let mut levels = Vec::new();
    let mut means = Vec::new();
    for wind in [6.0, 14.0] {
        let mut r = Run::new(&root);
        r.audio.set_weather(wind, 0);
        r.run(Listening::Deck, 3.0);
        let wind_gains: Vec<f32> = r
            .run(Listening::Deck, 40.0)
            .iter()
            .map(|b| gain(b, WIND_BED))
            .collect();
        let lo = wind_gains.iter().copied().fold(f32::MAX, f32::min);
        let hi = wind_gains.iter().copied().fold(0.0, f32::max);
        let mean = wind_gains.iter().sum::<f32>() / wind_gains.len() as f32;
        println!("wind {wind} m/s: gain {lo:.3}..{hi:.3}, mean {mean:.3}");
        assert!(lo > 0.0 && hi > 1.6 * lo, "gusts come and go: {lo}..{hi}");
        levels.push(hi);
        means.push(mean);
    }
    // Louder with the wind (a gust's peak is held at the table's level).
    assert!(means[1] > 1.2 * means[0], "louder with the wind: {means:?}");
    assert!(levels[1] >= levels[0], "{levels:?}");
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
    r.run(Listening::Interior, BED_FADE + 0.5);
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
    // One background loop at a time: after the quick fade only the hydrophone's.
    let on = r.run(Listening::Interior, HYDROPHONE_FADE + 0.1);
    let end = on.last().unwrap();
    assert_eq!(end.len(), 1, "the room's beds stopped: {end:?}");
    assert!(gain(end, "Ambient.Hydrophone") > 0.4, "{end:?}");
    // Off again: the room's beds come back as quickly, the hydrophone's stops.
    r.audio.set_headphones(None);
    assert_eq!(music(&r.audio), 1.0);
    let off = r.run(Listening::Interior, HYDROPHONE_FADE + 0.1);
    let end = off.last().unwrap();
    assert_eq!(gain(end, "Ambient.Hydrophone"), 0.0, "{end:?}");
    assert!(!end.iter().any(|b| b.0 == "Ambient.Hydrophone"), "{end:?}");
    assert!(gain(end, "Ambient.Interior") > 0.3, "{end:?}");
    assert!(gain(end, RADIO_ROOM_BED) > 0.05, "{end:?}");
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
    // Two kilometres dead ahead (north), lost and settling.
    r.snap.units.push(UnitView {
        id: ship,
        kind: UnitKind::Ship,
        position: DVec3::new(0.0, -5.0, -2000.0),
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
        heard(&mut r, 5.0),
        heard(&mut r, 20.0),
        heard(&mut r, 110.0),
        heard(&mut r, 200.0),
        heard(&mut r, 400.0),
    );
    println!("levels: 5 m {shallow:.4}, 20 m {full:.4}, 110 m {mid:.4}, 200 m {deep:.4}");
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
/// loss both her sinking noise and her hull in the headphones play on, until her wreck
/// comes to rest.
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
    // Resting on the bottom there: quiet within the window, both sounds.
    r.run(Listening::Interior, 10.5);
    assert!(r.audio.sinking_sounding().is_empty());
    assert!(r.audio.headphone_gains().is_empty());
}
