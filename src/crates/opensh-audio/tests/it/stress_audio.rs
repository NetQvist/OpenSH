//! Mixer load test with synthetic sounds. Ignored by default; run with
//! `cargo test -p opensh-audio --release -- --ignored --nocapture stress_audio`.

use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use opensh_audio::pcm::{PcmBuffer, encode_wav};
use opensh_audio::{
    Audio, Environment, MemoryFiles, MixerSettings, PlayParams, SoundBank, SoundFiles,
};
use opensh_formats::sdl::{SoundRecord, SoundTable};

#[test]
#[ignore]
fn stress_audio_mixer_voices() {
    let mut files = MemoryFiles::default();
    let tone = PcmBuffer {
        sample_rate: 22_050,
        channels: 1,
        samples: (0..22_050 * 2)
            .map(|i| ((i as f32 * 0.05).sin() * 12_000.0) as i16)
            .collect(),
    };
    files.insert("data/Sound/tone.wav", encode_wav(&tone));
    let table = SoundTable::from_records(vec![SoundRecord {
        name: "Test.Loop".into(),
        wave_name: "tone.wav".into(),
        looping: true,
        is_3d: true,
        doppler_factor: 0.9,
        min_radius: 10.0,
        max_radius: 2000.0,
        ..SoundRecord::default()
    }]);
    let files: Arc<dyn SoundFiles> = Arc::new(files);
    let listing = files.list("data/Sound");
    let bank = Arc::new(SoundBank::with_table(table, files, listing));

    for voices in [16, 64, 96] {
        let settings = MixerSettings::default();
        let (mut audio, mut mixer) = Audio::offline(bank.clone(), settings);
        audio.set_environment(Environment {
            exterior_cutoff_hz: 900.0,
            ..Environment::default()
        });
        for i in 0..voices {
            let a = i as f32 * 0.7;
            let p = Vec3::new(a.cos(), 0.0, a.sin()) * (20.0 + 10.0 * i as f32);
            audio
                .play(
                    "Test.Loop",
                    PlayParams {
                        velocity: Vec3::new(5.0, 0.0, 0.0),
                        occlusion: 0.3,
                        ..PlayParams::at(p)
                    },
                )
                .unwrap();
        }
        let seconds = 5;
        let mut out = vec![0.0f32; 2 * 512];
        let t = Instant::now();
        for _ in 0..(seconds * settings.sample_rate as usize / 512) {
            mixer.render(&mut out, 2);
        }
        let took = t.elapsed();
        let load = took.as_secs_f64() / seconds as f64 * 100.0;
        println!(
            "{voices} looping 3D voices (Doppler, low-pass, resampling): {seconds} s in {took:?} \
             = {load:.2} % of one core"
        );
        assert_eq!(mixer.active_voices(), voices);
    }
}
