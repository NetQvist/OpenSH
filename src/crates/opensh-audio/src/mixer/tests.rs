use super::*;

fn buffer(rate: u32, channels: u16, samples: Vec<i16>) -> Arc<PcmBuffer> {
    Arc::new(PcmBuffer {
        sample_rate: rate,
        channels,
        samples,
    })
}

fn start(id: u64, buf: Arc<PcmBuffer>) -> VoiceStart {
    VoiceStart {
        id: VoiceId(id),
        buffer: buf,
        bus: Bus::Effects,
        gain: 1.0,
        pitch: 1.0,
        looping: false,
        delay_frames: 0,
        fade_in: 0.0,
        spatial: None,
        exterior: false,
        occlusion: 0.0,
        priority: 128,
    }
}

fn settings() -> MixerSettings {
    MixerSettings {
        sample_rate: 8000,
        max_voices: 4,
        queue_capacity: 64,
    }
}

fn finished(link: &mut MixerLink) -> Vec<u64> {
    let mut v = Vec::new();
    while let Ok(Event::Finished { id, .. }) = link.events.pop() {
        v.push(id.0);
    }
    v
}

#[test]
fn stereo_passthrough_and_end() {
    let (mut m, mut link) = Mixer::new(settings());
    let half = i16::MAX / 2;
    let b = buffer(8000, 2, [half, -half].repeat(100));
    link.commands.push(Command::Play(start(1, b))).unwrap();
    let mut out = vec![0.0; 2 * 300];
    m.render(&mut out, 2);
    // Same rate, unity gain: the input comes out unchanged, then silence.
    assert!((out[0] - 0.5).abs() < 1e-3 && (out[1] + 0.5).abs() < 1e-3);
    assert!((out[2 * 99] - 0.5).abs() < 1e-3);
    assert!(out[2 * 150..].iter().all(|&s| s == 0.0));
    assert_eq!(m.active_voices(), 0);
    assert_eq!(finished(&mut link), vec![1]);
}

#[test]
fn mono_centre_and_gain_sum() {
    let (mut m, mut link) = Mixer::new(settings());
    let b = buffer(8000, 1, vec![16384; 400]);
    link.commands
        .push(Command::Play(start(1, b.clone())))
        .unwrap();
    let mut s2 = start(2, b);
    s2.gain = 0.5;
    link.commands.push(Command::Play(s2)).unwrap();
    let mut out = vec![0.0; 2 * 100];
    m.render(&mut out, 2);
    let expect = 0.5 * 1.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!((out[10] - expect).abs() < 1e-4, "{}", out[10]);
    assert_eq!(out[10], out[11]);
    // Mono output averages the pair.
    let mut mono = vec![0.0; 50];
    m.render(&mut mono, 1);
    assert!((mono[5] - expect).abs() < 1e-4);
}

#[test]
fn looping_wraps_and_stop_fades() {
    let (mut m, mut link) = Mixer::new(settings());
    let b = buffer(8000, 1, (0..10).map(|i| i * 1000).collect());
    let mut s = start(7, b);
    s.looping = true;
    link.commands.push(Command::Play(s)).unwrap();
    let mut out = vec![0.0; 1000];
    m.render(&mut out, 1);
    // Period of 10 frames, still playing after 100 loops.
    for k in 0..20 {
        assert!((out[k] - out[k + 500]).abs() < 1e-6);
    }
    assert_eq!(m.active_voices(), 1);
    link.commands
        .push(Command::Stop {
            id: VoiceId(7),
            fade: 0.1,
        })
        .unwrap();
    let mut out = vec![0.0; 800];
    m.render(&mut out, 1);
    let early: f32 = out[..100].iter().map(|s| s.abs()).sum();
    let late: f32 = out[600..700].iter().map(|s| s.abs()).sum();
    assert!(late < early * 0.5, "fading: {early} -> {late}");
    m.render(&mut out, 1);
    assert_eq!(m.active_voices(), 0);
    assert_eq!(finished(&mut link), vec![7]);
}

#[test]
fn resampling_rate_and_pitch() {
    // A 4000 Hz source played at 8000 Hz output lasts twice as many frames.
    let (mut m, mut link) = Mixer::new(settings());
    let b = buffer(4000, 1, vec![10000; 100]);
    link.commands
        .push(Command::Play(start(1, b.clone())))
        .unwrap();
    let mut out = vec![0.0; 400];
    m.render(&mut out, 1);
    let len = out.iter().position(|&s| s == 0.0).unwrap();
    assert_eq!(len, 200);
    let mut s = start(2, b);
    s.pitch = 2.0;
    link.commands.push(Command::Play(s)).unwrap();
    m.render(&mut out, 1);
    assert_eq!(out.iter().position(|&s| s == 0.0).unwrap(), 100);
}

#[test]
fn set_pitch_ramps_the_playback_rate() {
    // 8000 Hz output, a 0.1 s ramp = 800 frames.
    let (mut m, mut link) = Mixer::new(settings());
    let b = buffer(8000, 1, vec![10000; 100]);
    let mut s = start(1, b);
    s.looping = true;
    s.pitch = 0.5;
    link.commands.push(Command::Play(s)).unwrap();
    let mut out = vec![0.0; 400];
    m.render(&mut out, 1);
    assert_eq!(m.voice_pitch(VoiceId(1)), Some(0.5));
    link.commands
        .push(Command::SetPitch {
            id: VoiceId(1),
            pitch: 1.0,
            ramp: 0.1,
        })
        .unwrap();
    m.render(&mut out, 1);
    let mid = m.voice_pitch(VoiceId(1)).unwrap();
    assert!(mid > 0.55 && mid < 0.95, "half way: {mid}");
    m.render(&mut out, 1);
    m.render(&mut out, 1);
    assert_eq!(m.voice_pitch(VoiceId(1)), Some(1.0));
    assert_eq!(m.voice_pitch(VoiceId(9)), None);
}

#[test]
fn delay_and_voice_stealing() {
    let (mut m, mut link) = Mixer::new(settings());
    let b = buffer(8000, 1, vec![10000; 4000]);
    let mut s = start(1, b.clone());
    s.delay_frames = 300;
    link.commands.push(Command::Play(s)).unwrap();
    let mut out = vec![0.0; 400];
    m.render(&mut out, 1);
    assert_eq!(out.iter().position(|&s| s != 0.0), Some(300));
    // Fill up (4 voices), then a 5th low-priority voice is refused, a high one steals.
    for id in 2..=4 {
        link.commands
            .push(Command::Play(start(id, b.clone())))
            .unwrap();
    }
    let mut low = start(5, b.clone());
    low.priority = 1;
    link.commands.push(Command::Play(low)).unwrap();
    m.render(&mut out, 1);
    assert_eq!(m.active_voices(), 4);
    assert_eq!(finished(&mut link), vec![5]);
    let mut high = start(6, b);
    high.priority = 200;
    link.commands.push(Command::Play(high)).unwrap();
    m.render(&mut out, 1);
    assert_eq!(m.active_voices(), 4);
    assert_eq!(finished(&mut link).len(), 1);
}

#[test]
fn buses_master_and_ramps() {
    let (mut m, mut link) = Mixer::new(settings());
    let b = buffer(8000, 2, vec![16384; 2 * 8000]);
    link.commands.push(Command::Play(start(1, b))).unwrap();
    link.commands
        .push(Command::SetBusGain {
            bus: Bus::Effects,
            gain: 0.5,
            ramp: 0.0,
        })
        .unwrap();
    link.commands
        .push(Command::SetMasterGain {
            gain: 0.5,
            ramp: 0.0,
        })
        .unwrap();
    let mut out = vec![0.0; 2 * 512];
    m.render(&mut out, 2);
    assert!((out[2 * 400] - 0.125).abs() < 1e-4, "{}", out[800]);
    link.commands
        .push(Command::SetGain {
            id: VoiceId(1),
            gain: 0.0,
            ramp: 0.064, // 512 frames
        })
        .unwrap();
    m.render(&mut out, 2);
    // Monotonic decrease over the ramp, ending near silence.
    assert!(out[2 * 100] > out[2 * 300] && out[2 * 300] > out[2 * 511]);
    assert!(out[2 * 511].abs() < 0.01);
}

#[test]
fn spatial_pan_attenuation_and_lowpass() {
    let (mut m, mut link) = Mixer::new(settings());
    let b = buffer(8000, 1, vec![16384; 8000]);
    let mut s = start(1, b);
    s.spatial = Some(Spatial {
        position: Vec3::new(40.0, 0.0, 0.0), // right, 4 × min radius
        velocity: Vec3::ZERO,
        min_radius: 10.0,
        max_radius: 1000.0,
        doppler: 0.0,
    });
    link.commands.push(Command::Play(s)).unwrap();
    let mut out = vec![0.0; 2 * 256];
    m.render(&mut out, 2);
    assert!(out[2 * 100].abs() < 1e-6, "left silent");
    assert!((out[2 * 100 + 1] - 0.5 * 0.25).abs() < 1e-3, "{}", out[201]);

    // A listener under water: the same source falls off more slowly with distance,
    // 10 / (10 + 0.7 × 30) at 40 m.
    let (mut m, mut link) = Mixer::new(settings());
    let mut s = start(1, buffer(8000, 1, vec![16384; 8000]));
    s.spatial = Some(Spatial {
        position: Vec3::new(40.0, 0.0, 0.0),
        velocity: Vec3::ZERO,
        min_radius: 10.0,
        max_radius: 1000.0,
        doppler: 0.0,
    });
    link.commands.push(Command::Play(s)).unwrap();
    link.commands
        .push(Command::SetEnvironment(Environment {
            rolloff: crate::spatial::ROLLOFF_WATER,
            ..Environment::default()
        }))
        .unwrap();
    m.render(&mut out, 2);
    let want = 0.5 * 10.0 / 31.0;
    assert!((out[2 * 100 + 1] - want).abs() < 1e-3, "{}", out[201]);

    // Environment low-pass on an exterior voice smooths a square wave.
    let (mut m, mut link) = Mixer::new(settings());
    let square: Vec<i16> = (0..8000)
        .map(|i| if i % 2 == 0 { 16000 } else { -16000 })
        .collect();
    let mut s = start(1, buffer(8000, 1, square));
    s.exterior = true;
    link.commands.push(Command::Play(s)).unwrap();
    link.commands
        .push(Command::SetEnvironment(Environment {
            exterior_cutoff_hz: 200.0,
            ..Environment::default()
        }))
        .unwrap();
    m.render(&mut out, 2);
    let amp = out[2 * 200..2 * 256]
        .iter()
        .fold(0.0f32, |a, s| a.max(s.abs()));
    assert!(amp < 0.1, "filtered amplitude {amp}");
}

#[test]
fn deterministic() {
    let run = || {
        let (mut m, mut link) = Mixer::new(settings());
        let b = buffer(
            11025,
            1,
            (0..5000)
                .map(|i| ((i * 37) % 2000 - 1000) as i16 * 16)
                .collect(),
        );
        let mut s = start(1, b.clone());
        s.looping = true;
        s.spatial = Some(Spatial {
            position: Vec3::new(30.0, 0.0, -20.0),
            velocity: Vec3::new(-5.0, 0.0, 0.0),
            min_radius: 10.0,
            max_radius: 500.0,
            doppler: 0.9,
        });
        link.commands.push(Command::Play(s)).unwrap();
        link.commands.push(Command::Play(start(2, b))).unwrap();
        let mut out = vec![0.0; 2 * 5000];
        m.render(&mut out, 2);
        out
    };
    let a = run();
    let b = run();
    assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()));
    assert!(a.iter().any(|&s| s != 0.0));
}
