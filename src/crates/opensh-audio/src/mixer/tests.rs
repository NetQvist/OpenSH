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
        category: Category::Effects,
        gain: 1.0,
        pitch: 1.0,
        looping: false,
        delay_frames: 0,
        fade_in: 0.0,
        spatial: None,
        exterior: false,
        occlusion: 0.0,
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
fn delay_holds_the_start() {
    let (mut m, mut link) = Mixer::new(settings());
    let b = buffer(8000, 1, vec![10000; 4000]);
    let mut s = start(1, b);
    s.delay_frames = 300;
    link.commands.push(Command::Play(s)).unwrap();
    let mut out = vec![0.0; 400];
    m.render(&mut out, 1);
    assert_eq!(out.iter().position(|&s| s != 0.0), Some(300));
    assert_eq!(finished(&mut link), Vec::<u64>::new());
}

#[test]
fn the_quietest_voice_is_stolen() {
    let (mut m, mut link) = Mixer::new(settings());
    let b = buffer(8000, 1, vec![10000; 4000]);
    // Fill up with four voices at gains 1, 0.2, 0.5 and 0.8.
    for (id, gain) in [(1, 1.0), (2, 0.2), (3, 0.5), (4, 0.8)] {
        let mut s = start(id, b.clone());
        s.gain = gain;
        link.commands.push(Command::Play(s)).unwrap();
    }
    let mut out = vec![0.0; 400];
    m.render(&mut out, 1);
    assert_eq!(m.active_voices(), 4);
    // A fifth quieter than all of them is refused ...
    let mut faint = start(5, b.clone());
    faint.gain = 0.1;
    link.commands.push(Command::Play(faint)).unwrap();
    m.render(&mut out, 1);
    assert_eq!(finished(&mut link), vec![5]);
    // ... a louder one takes the quietest voice's place (voice 2 at 0.2), whatever the
    // table's priority.
    let mut new = start(6, b.clone());
    new.gain = 0.3;
    link.commands.push(Command::Play(new)).unwrap();
    m.render(&mut out, 1);
    assert_eq!(m.active_voices(), 4);
    assert_eq!(finished(&mut link), vec![2]);
    // A voice beyond its range is silent, so it goes first.
    let mut far = start(7, b);
    far.looping = true;
    far.spatial = Some(Spatial {
        position: Vec3::new(0.0, 0.0, -20.0),
        velocity: Vec3::ZERO,
        min_radius: 10.0,
        max_radius: 1000.0,
        doppler: 0.0,
    });
    link.commands.push(Command::Play(far)).unwrap();
    m.render(&mut out, 1);
    assert_eq!(finished(&mut link), vec![6]);
    link.commands
        .push(Command::SetPosition {
            id: VoiceId(7),
            position: Vec3::new(0.0, 0.0, -5000.0),
            velocity: Vec3::ZERO,
        })
        .unwrap();
    m.render(&mut out, 1);
    let mut loud = start(8, buffer(8000, 1, vec![10000; 4000]));
    loud.gain = 0.4;
    link.commands.push(Command::Play(loud)).unwrap();
    m.render(&mut out, 1);
    assert_eq!(finished(&mut link), vec![7]);
    // A new voice that starts silent (here beyond its range) pushes out no one.
    let mut silent = start(9, buffer(8000, 1, vec![10000; 4000]));
    silent.looping = true;
    silent.spatial = Some(Spatial {
        position: Vec3::new(0.0, 0.0, -5000.0),
        velocity: Vec3::ZERO,
        min_radius: 10.0,
        max_radius: 1000.0,
        doppler: 0.0,
    });
    link.commands.push(Command::Play(silent)).unwrap();
    m.render(&mut out, 1);
    assert_eq!(finished(&mut link), vec![9]);
    assert_eq!(m.active_voices(), 4);
}

#[test]
fn a_bed_started_silent_gets_a_place_and_keeps_it() {
    let (mut m, mut link) = Mixer::new(settings());
    let b = buffer(8000, 1, vec![10000; 4000]);
    // Full of voices, two of them loops held silent beyond their range.
    for id in 1..=4 {
        let mut s = start(id, b.clone());
        s.looping = true;
        if id <= 2 {
            s.spatial = Some(Spatial {
                position: Vec3::new(0.0, 0.0, -5000.0),
                velocity: Vec3::ZERO,
                min_radius: 10.0,
                max_radius: 1000.0,
                doppler: 0.0,
            });
        }
        link.commands.push(Command::Play(s)).unwrap();
    }
    let mut out = vec![0.0; 400];
    m.render(&mut out, 1);
    assert_eq!(m.active_voices(), 4);
    // A bed starts at volume 0 and is raised by its switch: it takes a silent voice's place.
    let mut bed = start(10, b.clone());
    bed.bus = Bus::Ambience;
    bed.category = Category::Ambience;
    bed.looping = true;
    bed.gain = 0.0;
    link.commands.push(Command::Play(bed)).unwrap();
    m.render(&mut out, 1);
    assert_eq!(finished(&mut link), vec![1]);
    // Still silent, it is the quietest voice, but a louder newcomer takes another place.
    let mut loud = start(11, b);
    loud.looping = true;
    loud.gain = 0.5;
    link.commands.push(Command::Play(loud)).unwrap();
    m.render(&mut out, 1);
    assert_eq!(finished(&mut link), vec![2]);
    assert_eq!(m.active_voices(), 4);
    link.commands
        .push(Command::SetGain {
            id: VoiceId(10),
            gain: 1.0,
            ramp: 0.0,
        })
        .unwrap();
    m.render(&mut out, 1);
    assert!(out.iter().any(|s| *s != 0.0));
    assert!(finished(&mut link).is_empty());
}

/// A source at `x` m on the right, 10..100 m radii.
fn placed(id: u64, x: f32, looping: bool) -> VoiceStart {
    let mut s = start(id, buffer(8000, 1, vec![16384; 4000]));
    s.looping = looping;
    s.spatial = Some(Spatial {
        position: Vec3::new(x, 0.0, 0.0),
        velocity: Vec3::ZERO,
        min_radius: 10.0,
        max_radius: 100.0,
        doppler: 0.0,
    });
    s
}

fn right_level(out: &[f32]) -> f32 {
    out.chunks_exact(2).map(|f| f[1].abs()).fold(0.0, f32::max)
}

#[test]
fn a_one_shot_beyond_its_range_is_never_heard() {
    let (mut m, mut link) = Mixer::new(settings());
    // At the far radius it is heard by the law (10 / 100), with no taper.
    link.commands
        .push(Command::Play(placed(1, 100.0, false)))
        .unwrap();
    let mut out = vec![0.0; 2 * 256];
    m.render(&mut out, 2);
    assert!(
        (right_level(&out) - 0.5 * 0.1).abs() < 1e-3,
        "{}",
        right_level(&out)
    );
    // Just beyond it: stopped at once, even when the listener comes close later.
    link.commands
        .push(Command::Play(placed(2, 100.5, false)))
        .unwrap();
    link.commands
        .push(Command::Stop {
            id: VoiceId(1),
            fade: 0.0,
        })
        .unwrap();
    m.render(&mut out, 2);
    m.render(&mut out, 2);
    assert_eq!(finished(&mut link), vec![1, 2]);
    link.commands
        .push(Command::SetListener(Listener {
            position: Vec3::new(90.0, 0.0, 0.0),
            ..Listener::default()
        }))
        .unwrap();
    m.render(&mut out, 2);
    assert!(out.iter().all(|s| *s == 0.0));
    // A playing one-shot carried out of range is cut and does not come back.
    link.commands
        .push(Command::Play(placed(3, 95.0, false)))
        .unwrap();
    m.render(&mut out, 2);
    assert!(right_level(&out) > 0.1);
    link.commands
        .push(Command::SetListener(Listener {
            position: Vec3::new(-10.0, 0.0, 0.0),
            ..Listener::default()
        }))
        .unwrap();
    m.render(&mut out, 2);
    assert_eq!(finished(&mut link), vec![3]);
    link.commands
        .push(Command::SetListener(Listener {
            position: Vec3::new(90.0, 0.0, 0.0),
            ..Listener::default()
        }))
        .unwrap();
    m.render(&mut out, 2);
    assert!(out.iter().all(|s| *s == 0.0));
    assert_eq!(m.active_voices(), 0);
}

#[test]
fn a_loop_is_heard_again_when_it_comes_back_in_range() {
    let (mut m, mut link) = Mixer::new(settings());
    link.commands
        .push(Command::Play(placed(1, 150.0, true)))
        .unwrap();
    let mut out = vec![0.0; 2 * 256];
    m.render(&mut out, 2);
    assert!(out.iter().all(|s| *s == 0.0), "silent beyond its range");
    assert_eq!(m.active_voices(), 1);
    // The listener closes to 40 m: the loop sounds again, rising from silence.
    link.commands
        .push(Command::SetListener(Listener {
            position: Vec3::new(110.0, 0.0, 0.0),
            ..Listener::default()
        }))
        .unwrap();
    m.render(&mut out, 2);
    assert!(out[1].abs() < 0.02, "starts from silence: {}", out[1]);
    m.render(&mut out, 2);
    assert!(
        (right_level(&out) - 0.5 * 0.25).abs() < 1e-3,
        "{}",
        right_level(&out)
    );
    assert_eq!(finished(&mut link), Vec::<u64>::new());
}

#[test]
fn a_channels_level_multiplies_the_voices_level() {
    let (mut m, mut link) = Mixer::new(settings());
    let b = buffer(8000, 2, vec![16384; 2 * 8000]);
    let mut s = start(1, b.clone());
    s.gain = crate::bank::level_gain(0.9);
    link.commands.push(Command::Play(s)).unwrap();
    let mut other = start(2, b);
    other.category = Category::SecondaryEffects;
    link.commands.push(Command::Play(other)).unwrap();
    link.commands
        .push(Command::SetCategoryLevel {
            category: Category::Effects,
            level: 0.5,
            ramp: 0.0,
        })
        .unwrap();
    link.commands
        .push(Command::SetMasterLevel {
            level: 0.8,
            ramp: 0.0,
        })
        .unwrap();
    let mut out = vec![0.0; 2 * 512];
    m.render(&mut out, 2);
    // Voice 1: 90 × 0.5 × 0.8 = 36 on the table's scale; voice 2 (the secondary effects
    // channel at full) at 100 × 0.8 = 80.
    let want = 0.5 * (crate::bank::level_gain(0.36) + crate::bank::level_gain(0.8));
    assert!((out[2 * 400] - want).abs() < 1e-4, "{} vs {want}", out[800]);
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
