//! Real-data tests of the background beds (stock sound table, offline mixer): the
//! equal-power cross-fade between places, the radio room's own bed, the wind's threshold
//! and gusts, the hydrophone bed under the headphones.

use glam::{DVec3, Vec3};
use opensh_gamesound::ambience::{BED_FADE, RADIO_ROOM_BED, WIND_BED};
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
        let output = Output::Offline {
            path: None,
            sample_rate: 22_050,
        };
        let options = AudioOptions {
            music: 0.0,
            ..AudioOptions::default()
        };
        let audio = GameAudio::open(&[root.to_path_buf()], &output, options, 3)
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
    // The radio room adds its own bed.
    r.audio.set_radio_room(true);
    let radio = r.run(Listening::Interior, BED_FADE + 0.5);
    assert!(gain(radio.last().unwrap(), RADIO_ROOM_BED) > 0.3);
    // The headphones: the station's background instead of the room's.
    r.audio.set_headphones(Some(Headphones {
        bearing: 0.0,
        volume: 0.8,
    }));
    let phones = r.run(Listening::Interior, BED_FADE + 0.5);
    let end = phones.last().unwrap();
    assert!(gain(end, "Ambient.Hydrophone") > 0.5, "{end:?}");
    assert_eq!(gain(end, "Ambient.Interior"), 0.0, "{end:?}");
    assert_eq!(gain(end, RADIO_ROOM_BED), 0.0, "{end:?}");
}

#[test]
#[ignore]
fn real_sound_wind_gusts_in_steps_above_five_metres() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let mut levels = Vec::new();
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
        println!("wind {wind} m/s: gain {lo:.3}..{hi:.3}");
        assert!(lo > 0.0 && hi > 1.6 * lo, "gusts come and go: {lo}..{hi}");
        levels.push(hi);
    }
    assert!(levels[1] > 2.0 * levels[0], "louder in steps: {levels:?}");
}
