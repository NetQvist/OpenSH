use super::graph::GraphBranch;
use super::sample::{baked, branch, figure};
use super::*;
use opensh_formats::controllers::{MorphFrame, MorphKey, MorphTrack};
use opensh_formats::ini::Comments;

#[test]
fn roster_labels_from_model_paths() {
    assert_eq!(
        roster_label_of_model("data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat"),
        Some("VII")
    );
    assert_eq!(
        roster_label_of_model("data/Submarine/NSS_Uboat21/NSS_Uboat21.DAT"),
        Some("XXI")
    );
    assert_eq!(
        roster_label_of_model("data/Sea/NDD_Flower/NDD_Flower.dat"),
        None
    );
}

fn arm_x(f: &CrewFigure) -> f32 {
    f.part_transforms().next().unwrap().w_axis.x
}

#[test]
fn graph_figures_loop_idle_and_cross_fade_into_orders() {
    let mut f = figure(None, false);
    let calm = CrewCues::default();
    f.update(0.0, &calm, None);
    assert_eq!(f.playing(), Some("idle"));
    // The idle clip loops without a fade.
    for i in 1..=30 {
        f.update(f64::from(i) * 0.05, &calm, None);
    }
    assert_eq!(f.playing(), Some("idle"));
    assert!(f.fading().is_none());
    let before = arm_x(&f);
    // An order interrupts: the dive clip starts and the pose fades over.
    let order = CrewCues {
        orders: vec![CrewOrder {
            name: "CrashDive".into(),
            group: "AnyManeuver",
            value: None,
        }],
        ..CrewCues::default()
    };
    f.update(1.55, &order, None);
    assert_eq!(f.playing(), Some("dive"));
    let w = f.fading().expect("fades");
    assert!(w < 0.2, "{w}");
    // Shortly after the change the arm is still near where it was.
    assert!((arm_x(&f) - before).abs() < 0.2);
    // After the fade and the clip, back to idle.
    for i in 1..=20 {
        f.update(1.55 + f64::from(i) * 0.05, &calm, None);
    }
    assert!(f.fading().is_none() || f.playing() == Some("idle"));
    assert_eq!(f.playing(), Some("idle"));
}

#[test]
fn blends_interpolate_transforms_and_meshes() {
    let a = Mat4::from_translation(Vec3::ZERO);
    let b = Mat4::from_rotation_translation(Quat::from_rotation_z(1.0), Vec3::X * 2.0);
    let m = blend(a, b, 0.5);
    assert!((m.w_axis.x - 1.0).abs() < 1e-5);
    let (_, r, _) = m.to_scale_rotation_translation();
    assert!((r.angle_between(Quat::from_rotation_z(0.5))).abs() < 1e-4);
    assert_eq!(blend(a, b, 0.0), a);
    assert_eq!(blend(a, b, 1.0), b);
    assert_eq!(fade_weight(0.0), 0.0);
    assert_eq!(fade_weight(FADE_SECONDS), 1.0);
    // Poses quantise to 16 bits over their bounds.
    let poses = vec![
        vec![Vec3::ZERO, Vec3::new(1.0, 2.0, -1.0)],
        vec![Vec3::new(0.5, 0.5, 0.5), Vec3::ONE],
    ];
    let (frames, quant) = BakedClip::quantise(&poses);
    let clip = BakedClip {
        clip: Arc::new(Clip {
            name: "c".into(),
            source: "s".into(),
            tracks: vec![],
            morphs: vec![],
            unresolved: vec![],
        }),
        times: vec![0.0, 1.0],
        bodies: frames,
        quant,
        rest: None,
    };
    for (i, pose) in poses.iter().enumerate() {
        for (p, q) in clip.positions(i).unwrap().iter().zip(pose) {
            assert!(p.distance(*q) < 1e-4, "{p} {q}");
        }
    }
    assert_eq!(clip.bytes(), 24);
    // A rest body: built vertices map back to the stored positions; a posed mesh
    // takes the positions and the normals of the shape.
    use opensh_formats::scene::Face;
    let raw = Mesh {
        id: opensh_formats::container::ObjectId(0),
        unknown8: 0,
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ],
        faces: vec![
            Face {
                positions: [0, 1, 2],
                uvs: [0, 1, 2],
                material: 0,
            },
            Face {
                positions: [1, 3, 2],
                uvs: [3, 1, 2],
                material: 0,
            },
        ],
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [0.5, 0.5]],
        uv_channels: vec![],
        normals: None,
    };
    let rest = BodyRest::new(raw, 1).expect("rest");
    assert!(
        rest.mesh.positions.len() > rest.count(),
        "split at the UV seam"
    );
    let stored: Vec<Vec3> = rest
        .raw
        .positions
        .iter()
        .map(|&p| crate::frame::point(p))
        .collect();
    let m = rest.mesh_for(&stored).unwrap();
    assert_eq!(m.positions, rest.mesh.positions);
    let lifted: Vec<Vec3> = stored.iter().map(|p| *p + Vec3::Y).collect();
    let m = rest.mesh_for(&lifted).unwrap();
    assert!(
        m.positions
            .iter()
            .zip(&rest.mesh.positions)
            .all(|(a, b)| *a == *b + Vec3::Y)
    );
    assert!(m.normals.iter().all(|n| (n.length() - 1.0).abs() < 1e-4));
    assert!(rest.mesh_for(&lifted[..2]).is_none());
}

#[test]
fn loaders_play_the_firing_cycle_from_the_shot() {
    let d = Driver {
        min: 0.0,
        max: 20.0,
    };
    let mut f = figure(Some(d), true);
    f.update(0.0, &CrewCues::default(), Some(0.25));
    assert_eq!(f.playing(), Some("idle"));
    assert!((arm_x(&f) - 0.25).abs() < 1e-4);
    // No shot yet: the end of the cycle (ready).
    f.update(0.1, &CrewCues::default(), None);
    assert!((arm_x(&f) - 1.0).abs() < 1e-4);
}

/// A watch over the sector `left..right` (degrees) for a man facing `centre` at rest.
fn watch(centre: f32, left: f32, right: f32, start: f32) -> Watch {
    WatchMan {
        left,
        right,
        start,
        speed: 6.0,
        active: false,
    }
    .watch(centre.to_radians())
}

/// Heading of a figure's watch in degrees, `0..360`.
fn heading_deg(f: &CrewFigure) -> f32 {
    f.runner.heading.to_degrees().rem_euclid(360.0)
}

/// The sweep runs back and forth across the sector, reversing at its limits; the rest turn
/// brings him back to his rest heading.
#[test]
fn a_sector_sweep_reverses_at_the_edges() {
    let mut f = figure(None, false);
    f.runner.watch = Some(watch(135.0, 90.0, 180.0, 145.0));
    f.runner.sweep = Sweep::Sweep(30.0);
    let calm = CrewCues::default();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    let mut reversals = 0;
    let mut dir = 0.0;
    for i in 0..200 {
        f.update(f64::from(i) * 0.1, &calm, None);
        let h = heading_deg(&f);
        assert!((90.0 - 1e-3..=180.0 + 1e-3).contains(&h), "heading {h}");
        (lo, hi) = (lo.min(h), hi.max(h));
        if f.sweep_dir * dir < 0.0 {
            reversals += 1;
            // Only at a limit.
            assert!((h - 90.0).abs() < 1e-3 || (h - 180.0).abs() < 1e-3, "{h}");
        }
        dir = f.sweep_dir;
        // The yaw is the heading from the rest heading, counter-clockwise.
        assert!((f.yaw + (h - 135.0).to_radians()).abs() < 1e-3);
    }
    assert!(lo < 90.0 + 1e-3 && hi > 180.0 - 1e-3, "{lo}..{hi}");
    assert!(reversals >= 5, "reversed {reversals} times");
    f.runner.sweep = Sweep::Rest;
    for i in 200..210 {
        f.update(f64::from(i) * 0.1, &calm, None);
    }
    assert_eq!(f.yaw, 0.0);
    assert!(!f.runner.watch_active());
}

/// The start heading lies in the sector; a man outside his sector comes back in at the
/// sweep speed and is at its margin until then.
#[test]
fn the_start_heading_is_clamped_and_a_man_outside_comes_back() {
    let w = watch(45.0, 0.0, 90.0, 120.0);
    assert!((w.start_heading().to_degrees() - 90.0).abs() < 1e-4);
    assert!((watch(45.0, 0.0, 90.0, 300.0).start_heading()).abs() < 1e-4);
    let mut r = GraphRunner::new(1);
    r.watch = Some(w);
    r.heading = 120f32.to_radians();
    r.sweep = Sweep::Sweep(6.0);
    assert!(r.at_margin() && r.watch_active());
    let mut dir = 0.0;
    r.step_watch(1.0, &mut dir);
    assert!((r.heading.to_degrees() - 114.0).abs() < 1e-3);
    for _ in 0..4 {
        r.step_watch(1.0, &mut dir);
    }
    assert!(!r.at_margin());
    assert!((r.heading.to_degrees() - 90.0).abs() < 1e-3);
    // Back in, he sweeps on the way he came.
    r.step_watch(1.0, &mut dir);
    assert!((r.heading.to_degrees() - 84.0).abs() < 1e-3);
}

/// Turns to a contact and back to rest run at 50 times the sweep speed: 300°/s after
/// `StartRotate 6`, 350°/s on a man's own 7°/s.
#[test]
fn the_turn_rate_is_fifty_times_the_sweep() {
    assert_eq!(WATCH_TURN_FACTOR, 50.0);
    let mut r = GraphRunner::new(1);
    r.watch = Some(watch(0.0, 0.0, 90.0, 0.0));
    r.start_watch();
    assert_eq!(r.sweep_speed(), 6.0);
    r.sweep = Sweep::Target(170f32.to_radians());
    let mut dir = 0.0;
    r.step_watch(0.1, &mut dir);
    assert!((r.heading.to_degrees() - 30.0).abs() < 1e-3);
    assert!(r.watch_active());
    for _ in 0..5 {
        r.step_watch(0.1, &mut dir);
    }
    assert!((r.heading.to_degrees() - 170.0).abs() < 1e-3);
    // There, with no turn left: no longer active; outside his sector: at its margin.
    assert!(!r.watch_active() && r.at_margin());
    let mut r = GraphRunner::new(1);
    r.watch = Some(
        WatchMan {
            left: 0.0,
            right: 360.0,
            start: 21.0,
            speed: 7.0,
            active: true,
        }
        .watch(0.0),
    );
    r.start_watch();
    assert_eq!(r.sweep, Sweep::Sweep(7.0));
    r.sweep = Sweep::Rest;
    r.step_watch(0.01, &mut dir);
    assert!((r.heading.to_degrees() - 17.5).abs() < 1e-3);
}

/// A turn from 350° to 10° goes the short way, across north.
#[test]
fn a_turn_from_350_to_10_goes_across_north() {
    let mut r = GraphRunner::new(1);
    r.watch = Some(watch(0.0, 270.0, 360.0, 350.0));
    r.start_watch();
    assert!((heading_deg_of(r.heading) - 350.0).abs() < 1e-3);
    r.sweep = Sweep::Target(10f32.to_radians());
    let mut dir = 0.0;
    let mut seen = Vec::new();
    for _ in 0..10 {
        r.step_watch(0.01, &mut dir);
        seen.push(heading_deg_of(r.heading));
    }
    // 3° a step clockwise: 353, 356, 359, 2, … 10.
    assert!((seen[0] - 353.0).abs() < 1e-3, "{seen:?}");
    assert!((seen[3] - 2.0).abs() < 1e-3, "{seen:?}");
    assert!((seen[9] - 10.0).abs() < 1e-3, "{seen:?}");
    assert!(!r.watch_active());
}

fn heading_deg_of(h: f32) -> f32 {
    h.to_degrees().rem_euclid(360.0)
}

#[test]
fn sockets_map_to_stations() {
    let s = |n: &str| CrewSocket::new(0, n, None, None).map(|s| (s.station, s.alternate));
    assert_eq!(s("DMY_Soclu_HA"), Some((Station::HelmAft, false)));
    assert_eq!(s("DMY_Soclu_N"), Some((Station::Navigator, false)));
    assert_eq!(s("DMY_Soclu_POS_NE"), Some((Station::Lookout, false)));
    assert_eq!(s("DMY_Soclu_POSR_SW"), Some((Station::Lookout, true)));
    assert_eq!(s("DMY_Soclu_UZOR"), Some((Station::WatchOfficer, true)));
    assert_eq!(s("DMY_Soclu_XYZ"), None);
    assert_eq!(s("DMY_Other"), None);
    use std::f32::consts::FRAC_PI_2;
    // Both sets' sockets of a post share its number; the storm one is marked.
    let mut ne = CrewSocket::new(0, "DMY_Soclu_POS_NE", None, None).unwrap();
    let mut ne_storm = CrewSocket::new(1, "DMY_Soclu_POSR_NE", None, None).unwrap();
    let uzo = CrewSocket::new(2, "DMY_Soclu_UZOR", None, None).unwrap();
    assert_eq!(ne.post().as_deref(), Some("pos_ne"));
    assert_eq!(ne_storm.post(), ne.post());
    assert_eq!(uzo.post().as_deref(), Some("uzo"));
    assert!(ne.watch().is_none(), "no record, no watch");
    let record = WatchMan {
        left: 0.0,
        right: 90.0,
        start: 38.0,
        speed: 6.0,
        active: true,
    };
    ne.watch_man = Some(record);
    ne_storm.watch_man = Some(record);
    let (a, b) = (ne.watch().unwrap(), ne_storm.watch().unwrap());
    assert_eq!(a.post, b.post);
    assert!(a.post != 0 && !a.storm && b.storm);
    assert!((a.right - FRAC_PI_2).abs() < 1e-6 && (a.start.to_degrees() - 38.0).abs() < 1e-4);
    let d = Driver {
        min: 0.0,
        max: 20.0,
    };
    let gun =
        |c: &str| CrewSocket::new(0, "DMY_Soclu01_x", None, Some((c.into(), d))).map(|s| s.station);
    assert_eq!(gun("POS_88_vert"), Some(Station::DeckGun));
    assert_eq!(gun("POS_AA_oriz"), Some(Station::Flak));
    assert!(Station::Chief.officer() && !Station::Pump.officer());
    assert_eq!(Station::Sonar.compartment(), 1);
    assert!(Station::Radio.headset() && Station::Radio.interior());
    assert!(!Station::Lookout.interior());
}

fn roster_text() -> &'static str {
    "[CREW_MEMBER_0]\nName=a\nType=2\nIndex=5\nNrComp=0\nHeadIdx=1\nHasHelmet=Yes\n\
     [CREW_MEMBER_1]\nName=\nType=0\nNrComp=2\n\
     [CREW_MEMBER_2]\nName=b\nType=2\nIndex=3\nNrComp=2\nHeadIdx=0\nBodyTgaIdx=1\n\
     [CREW_MEMBER_3]\nName=c\nType=0\nNrComp=2\nHeadIdx=4\n\
     [CREW_MEMBER_4]\nName=d\nType=1\nNrComp=0\nHeadIdx=2\n"
}

#[test]
fn roster_reads_named_members_and_looks() {
    let r = roster(&Ini::parse_str(roster_text(), Comments::Inline));
    assert_eq!(r.len(), 4);
    assert_eq!(r[0].look.set, FigureSet::Officer);
    assert!(r[0].look.helmet && r[0].post == 5 && r[0].compartment == 0);
    assert_eq!(r[1].look.skin, 1);
    assert_eq!(r[3].look.set, FigureSet::Sailor);
    assert_eq!(r[3].crew_type, 1);
    assert_eq!(roster_label("7"), Some("VII"));
    assert_eq!(roster_path("VII", 1), "data/Cfg/crew_config_VII_1.cfg");
}

#[test]
fn assign_puts_officers_and_men_on_their_stations() {
    let r = roster(&Ini::parse_str(roster_text(), Comments::Inline));
    let sock = |n: &str, i| CrewSocket::new(i, n, None, None).unwrap();
    let on_watch = |n: &str, i| {
        let mut s = sock(n, i);
        s.watch_man = Some(WatchMan {
            left: 0.0,
            right: 360.0,
            start: 21.0,
            speed: 7.0,
            active: true,
        });
        s
    };
    let sockets = vec![
        sock("DMY_Soclu_HA", 0),
        sock("DMY_Soclu_CH", 1),
        sock("DMY_Soclu_N", 2),
        on_watch("DMY_Soclu_UZO", 3),
        on_watch("DMY_Soclu_UZOR", 4),
        sock("DMY_Soclu_POS_NE", 5),
        sock("DMY_Soclu_POS_NW", 6),
        sock("DMY_Soclu_POSR_NE", 7),
    ];
    // Fill the interior only.
    let a = assign(&sockets, &r, |s| s.station.interior());
    let looks: HashMap<usize, CrewLook> = a.into_iter().collect();
    // The command room officer (roster b) is the chief; the navigator is a default.
    assert_eq!(looks[&1].head, 0);
    assert_eq!(looks[&1].skin, 1);
    assert_eq!(looks[&2], CrewLook::default_for(true, 2));
    // Sailor c at the aft planes; officer a on the watch; petty officer d a lookout.
    assert_eq!(looks[&0].head, 4);
    assert_eq!(looks[&3].head, 1);
    assert_eq!(looks[&5].head, 2);
    // The storm socket of the watch officer's post has his look; the unmanned lookout post
    // stays empty, and so does a storm socket without a watch record (it could not change
    // over and would stand beside its post's man).
    assert_eq!(looks[&4], looks[&3]);
    assert!(!looks.contains_key(&6));
    assert!(!looks.contains_key(&7));
}

#[test]
fn morph_frames_decode_as_scaled_signed_positions() {
    let frame = |scale: f32, vals: [i16; 6]| MorphFrame {
        header: {
            let mut h = [0u8; 8];
            h[..4].copy_from_slice(&scale.to_le_bytes());
            h[4..].copy_from_slice(&0.5f32.to_le_bytes());
            h
        },
        data: vals.iter().map(|&v| v as u16).collect(),
    };
    let track = MorphTrack {
        keys: vec![
            MorphKey {
                time: 0.0,
                frame: 0,
            },
            MorphKey {
                time: 1.0,
                frame: 1,
            },
        ],
        frames: MorphFrames::Frames {
            vertex_count: 6,
            frames: vec![
                frame(0.5, [2, -2, 0, 4, 4, 4]),
                frame(1.0, [2, -2, 0, -4, 0, 2]),
            ],
        },
    };
    let m = BodyMorph::decode(&track, 2).expect("decodes");
    // i16 × scale + offset (offset 0.5).
    assert_eq!(m.frames[0], [[1.5, -0.5, 0.5], [2.5, 2.5, 2.5]]);
    assert_eq!(m.sample(-1.0), m.frames[0]);
    assert_eq!(m.sample(0.5)[0], [2.0, -1.0, 0.5]);
    assert_eq!(m.sample(0.5)[1], [-0.5, 1.5, 2.5]);
    assert_eq!(m.sample(9.0), m.frames[1]);
    // A vertex count that does not fit the mesh is refused.
    assert!(BodyMorph::decode(&track, 3).is_none());
}

#[test]
fn baked_frames_are_picked_by_time() {
    let clip = Arc::new(Clip {
        name: "c".into(),
        source: "s".into(),
        tracks: vec![{
            let mut t = crate::anim::NodeTrack::new("n");
            t.positions = vec![
                crate::anim::Key {
                    time: 0.0,
                    value: Vec3::ZERO,
                },
                crate::anim::Key {
                    time: 2.0,
                    value: Vec3::X,
                },
            ];
            t
        }],
        morphs: vec![],
        unresolved: vec![],
    });
    let b = BakedClip {
        clip,
        times: vec![0.0, 0.5, 1.0, 1.5, 2.0],
        bodies: vec![],
        quant: (Vec3::ZERO, Vec3::ZERO),
        rest: None,
    };
    assert_eq!(b.frame_at(0.0), 0);
    assert_eq!(b.frame_at(0.7), 1);
    assert_eq!(b.frame_at(1.9), 4);
    assert_eq!(b.frame_at(5.0), 4);
    assert_eq!(b.frame_at(f64::NAN), 0);
    assert_eq!(b.frames_around(0.0), (0, 0, 0.0));
    assert_eq!(b.frames_around(0.75), (1, 2, 0.5));
    assert_eq!(b.frames_around(0.5625), (1, 2, 0.125));
    assert_eq!(b.frames_around(2.0), (4, 4, 0.0));
    assert_eq!(b.frames_around(9.0), (4, 4, 0.0));
    // Frames at the morph's own key times, unevenly apart: the weight is the share of
    // the span between the two around `t`.
    let keyed = BakedClip {
        times: vec![0.0, 0.04, 0.2, 1.0],
        ..b
    };
    assert_eq!(keyed.frames_around(0.02), (0, 1, 0.5));
    assert_eq!(keyed.frames_around(0.6), (2, 3, 0.5));
    let (i, j, w) = keyed.frames_around(0.1);
    assert_eq!((i, j), (1, 2));
    assert!((w - 0.375).abs() < 1e-6, "{w}");
    assert_eq!(keyed.frame_at(0.03), 1);
    assert_eq!(keyed.frame_at(0.5), 2);
}

/// A 12 s idle (data units: a slow sway, keys 0.16 s apart) with a quick fidget at 6 s
/// (keys 0.04 s apart, the hand 8 cm out and back), as a body morph of two vertices.
fn long_idle_with_a_fidget() -> BodyMorph {
    let mut times: Vec<f32> = (0..=75).map(|i| i as f32 * 0.16).collect();
    times.extend((1..5).map(|i| 6.0 + i as f32 * 0.04));
    times.sort_by(f32::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    let at = |t: f32| {
        let bump = if (6.0..=6.2).contains(&t) {
            0.08 * (1.0 - ((t - 6.1) / 0.1).abs())
        } else {
            0.0
        };
        let u = crate::frame::UNIT_METRES;
        vec![
            [(0.02 * t.sin() + bump) / u, 1.0 / u, 0.0],
            [0.0, 0.5 / u, 0.01 * t.cos() / u],
        ]
    };
    BodyMorph {
        keys: times.iter().enumerate().map(|(i, &t)| (t, i)).collect(),
        frames: times.iter().map(|&t| at(t)).collect(),
    }
}

/// A clip baked from `morph` at `times`.
fn baked_at(morph: &BodyMorph, times: Vec<f64>) -> BakedClip {
    let poses: Vec<Vec<Vec3>> = times
        .iter()
        .map(|&t| {
            morph
                .sample(t)
                .into_iter()
                .map(crate::frame::point)
                .collect()
        })
        .collect();
    let (bodies, quant) = BakedClip::quantise(&poses);
    BakedClip {
        clip: Arc::new(Clip {
            name: "idle".into(),
            source: "s".into(),
            tracks: vec![],
            morphs: vec![],
            unresolved: vec![],
        }),
        times,
        bodies,
        quant,
        rest: None,
    }
}

/// The largest distance (m) between a baked clip as shown and the morph itself, every
/// 1/240 s over `duration`.
fn bake_error(morph: &BodyMorph, baked: &BakedClip, duration: f64) -> f32 {
    let mut worst = 0.0f32;
    for k in 0..=(duration * 240.0) as usize {
        let t = k as f64 / 240.0;
        let want = morph.sample(t).into_iter().map(crate::frame::point);
        let got = baked.stored_at(t).expect("a body");
        for (a, b) in want.zip(got) {
            worst = worst.max(a.distance(b));
        }
    }
    worst
}

#[test]
fn a_long_idle_keeps_its_fidget_frames() {
    let morph = long_idle_with_a_fidget();
    let times = morph.bake_times(12.0);
    // Every key inside the clip is a baked frame, with the clip's start and end.
    assert_eq!(times.first(), Some(&0.0));
    assert_eq!(times.last(), Some(&12.0));
    for &(t, _) in &morph.keys {
        let t = f64::from(t);
        if t > 0.0 && t < 12.0 - 1e-3 {
            assert!(
                times.iter().any(|&b| (b - t).abs() < 1e-9),
                "key {t} not baked"
            );
        }
    }
    assert!(times.windows(2).all(|w| w[1] > w[0]));
    let baked = baked_at(&morph, times);
    let err = bake_error(&morph, &baked, 12.0);
    assert!(err < 0.005, "the baked idle is {err} m off the morph");
    // Spread over 64 even frames the fidget is lost (about 5 frames a second).
    let even = baked_at(
        &morph,
        (0..64).map(|i| 12.0 * f64::from(i) / 63.0).collect(),
    );
    assert!(bake_error(&morph, &even, 12.0) > 0.01);
    // A clip shorter than its keys and one of no length still bake two frames.
    assert_eq!(morph.bake_times(0.1), vec![0.0, 0.1]);
    assert_eq!(morph.bake_times(0.0), vec![0.0, 0.0]);
}

/// The sample figure under the cues `quick` (the time compression above `CharacterAnim`).
fn quick(on: bool) -> CrewCues {
    CrewCues {
        quick: on,
        ..CrewCues::default()
    }
}

fn crash_dive(quick: bool) -> CrewCues {
    CrewCues {
        orders: vec![CrewOrder {
            name: "CrashDive".into(),
            group: "AnyManeuver",
            value: None,
        }],
        quick,
        ..CrewCues::default()
    }
}

#[test]
fn above_character_anim_the_clip_plays_out_and_none_starts() {
    let mut f = figure(None, false);
    for i in 0..=2 {
        f.update(f64::from(i) * 0.1, &quick(false), None);
    }
    assert_eq!(f.playing(), Some("idle"));
    assert!(f.clip_time < 0.5);
    // From 0.3 s above the threshold, an order at 0.5 s: the idle clip runs to its end
    // (1 s) and holds; the order's interrupt and the loop's next idle count as done.
    for i in 3..=30 {
        let cues = if i == 5 {
            crash_dive(true)
        } else {
            quick(true)
        };
        f.update(f64::from(i) * 0.1, &cues, None);
        assert_eq!(f.playing(), Some("idle"), "tick {i}");
        assert!(f.fading().is_none(), "tick {i}");
    }
    assert!((arm_x(&f) - 1.0).abs() < 1e-4, "arm at {}", arm_x(&f));
    assert!(f.take_said().is_empty());
    // Between ticks the pose holds too.
    f.pose(3.05, &quick(true));
    assert!((arm_x(&f) - 1.0).abs() < 1e-4);
    // Back at or below it: the graph's next clip starts from the pose he holds.
    f.update(3.1, &quick(false), None);
    assert_eq!(f.playing(), Some("idle"));
    assert!(f.fading().is_some());
    assert!(f.clip_time < 0.2);
}

#[test]
fn above_character_anim_a_man_placed_says_nothing() {
    // A graph that says a line with the clip it starts: placed above the threshold the
    // man takes the clip (never the bare rest body) but the line counts as said.
    let cheer = |seed: u64| {
        let mut f = figure(None, false);
        f.graph = Some(Arc::new(StateGraph {
            name: "c".into(),
            states: vec![graph::GraphState {
                id: 0,
                name: "Stalker_Idle".into(),
                branches: vec![branch(
                    graph::KIND_POLL,
                    &["true"],
                    &[("PlayPhrase", "Cheer"), ("PlayAnim", "idle")],
                )],
            }],
        }));
        f.runner = GraphRunner::new(seed);
        f
    };
    let mut f = cheer(1);
    f.update(0.0, &quick(true), None);
    assert_eq!(f.playing(), Some("idle"));
    assert!(f.take_said().is_empty());
    let mut f = cheer(1);
    f.update(0.0, &quick(false), None);
    assert_eq!(f.take_said(), vec!["Cheer".to_string()]);
}

#[test]
fn above_character_anim_an_order_moves_the_graph_without_its_clip() {
    let mut f = figure(None, false);
    f.update(0.0, &quick(false), None);
    f.update(0.1, &crash_dive(true), None);
    assert_eq!(f.playing(), Some("idle"));
    assert!(f.runner.skipped);
    // At x1 the same order interrupts with the dive.
    f.update(0.2, &crash_dive(false), None);
    assert_eq!(f.playing(), Some("dive"));
}

/// The sample figure with a two-state graph whose states wait on their clips' ends: from
/// `Stalker_Idle` half the time to `Stalker_Look` (the dive clip), else idle again; from
/// `Stalker_Look` back with the idle clip.
fn wanderer(seed: u64) -> CrewFigure {
    let mut f = figure(None, false);
    let to = |mut b: GraphBranch, to: i32| {
        b.to = to;
        b
    };
    f.graph = Some(Arc::new(StateGraph {
        name: "w".into(),
        states: vec![
            graph::GraphState {
                id: 0,
                name: "Stalker_Idle".into(),
                branches: vec![
                    to(
                        branch(
                            graph::KIND_POLL,
                            &["random", "0.5"],
                            &[("PlayAnim", "dive")],
                        ),
                        1,
                    ),
                    to(
                        branch(graph::KIND_POLL, &["true"], &[("PlayAnim", "idle")]),
                        0,
                    ),
                ],
            },
            graph::GraphState {
                id: 1,
                name: "Stalker_Look".into(),
                branches: vec![to(
                    branch(graph::KIND_POLL, &["true"], &[("PlayAnim", "idle")]),
                    0,
                )],
            },
        ],
    }));
    f.runner = GraphRunner::new(seed);
    f
}

/// Runs a one-man crew through 2 s at x1, 6 s above `CharacterAnim` and 2 s at x1, the
/// game recorded every 0.05 s and the crew brought up to the game's time at `drawn`
/// (seconds); the man's state at each tick while above it.
fn run_wanderer(seed: u64, drawn: &[f64]) -> (CrewFigure, Vec<usize>) {
    let mut set = CrewSet {
        figures: vec![wanderer(seed)],
    };
    let mut timeline = CrewTimeline::default();
    let mut states = Vec::new();
    for k in 0..=200 {
        let t = f64::from(k) * 0.05;
        let cues = quick((2.0..8.0).contains(&t));
        timeline.record(t, &cues, &[true]);
        if drawn.iter().any(|d| (d - t).abs() < 1e-9) {
            timeline.catch_up(&mut set, t, |_| Some(Vec3::ZERO), None, |_| None);
            if cues.quick {
                states.push(set.figures[0].runner.state);
            }
        }
    }
    (set.figures.remove(0), states)
}

#[test]
fn above_character_anim_graphs_walk_one_branch_a_tick_and_land_alike() {
    let every: Vec<f64> = (0..=200).map(|k| f64::from(k) * 0.05).collect();
    let (seen, states) = run_wanderer(7, &every);
    // The graph moves on while above the threshold (both states visited), one branch a
    // tick at most: never round its loop without end, and the clip on show holds.
    assert!(states.contains(&0) && states.contains(&1));
    let changes = states.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(changes > 5 && changes < states.len(), "{changes} changes");
    // Drawn every frame or only at three moments: the same man at x1 again.
    let (late, _) = run_wanderer(7, &[1.0, 5.0, 10.0]);
    assert_eq!(seen.runner.state, late.runner.state);
    assert_eq!(seen.playing(), late.playing());
    assert!((seen.clip_time - late.clip_time).abs() < 1e-9);
    // The walk is the man's own: another seed takes another path.
    let (_, other) = run_wanderer(8, &every);
    assert_ne!(states, other);
}

/// A lookout's graph as the data has it (`POSWatch`, cut down): scanning, a contact turns
/// him to it, he resumes scanning after.
fn lookout(rest: Mat4) -> CrewFigure {
    let to = |mut b: GraphBranch, to: i32| {
        b.to = to;
        b
    };
    let state = |id: i32, name: &str, branches: Vec<GraphBranch>| graph::GraphState {
        id,
        name: name.into(),
        branches,
    };
    let graph = StateGraph {
        name: "POSWatch".into(),
        states: vec![
            state(
                0,
                "Stalker_Idle",
                vec![
                    to(
                        branch(
                            graph::KIND_EVENT,
                            &["IsContactTarget"],
                            &[
                                ("StopRotate", ""),
                                ("RotateToTarget", ""),
                                ("PlayAnimIntr", "dive"),
                            ],
                        ),
                        1,
                    ),
                    branch(graph::KIND_POLL, &["true"], &[("PlayAnim", "idle")]),
                ],
            ),
            state(
                1,
                "Stalker_Target",
                vec![to(
                    branch(graph::KIND_POLL, &["true"], &[("PlayAnim", "idle")]),
                    2,
                )],
            ),
            state(
                2,
                "Stalker_Resume_Looking",
                vec![branch(
                    graph::KIND_POLL,
                    &["true"],
                    &[("PlayAnim", "dive"), ("StartRotate", "6,0")],
                )],
            ),
        ],
    };
    let mut f = figure(None, false);
    f.station = Station::Lookout;
    f.graph = Some(Arc::new(graph));
    // His quarter about the way he faces, starting at its middle.
    let centre = Watch::facing(rest).to_degrees();
    f.runner.watch = Some(watch(centre, centre - 45.0, centre + 45.0, centre));
    f
}

/// World bearing (radians, clockwise from north = −Z) of a horizontal direction.
fn world_bearing(d: Vec3) -> f32 {
    d.x.atan2(-d.z).rem_euclid(std::f32::consts::TAU)
}

/// The turn's direction checked through the whole chain: the stock conning tower's
/// lookout sockets (rest transforms as the data has them: the bow and starboard-beam
/// lookouts), the boat's world rotation (as `opensh_sim::pose::pose_rotation`: about +Y by
/// −heading) and the figure's yaw. A contact on the starboard beam turns both lookouts to
/// face +90° from the bow in world space (his sector does not limit the turn), quickly
/// (300°/s); losing the contact sends both back to scanning.
#[test]
fn starboard_contact_turns_the_lookouts() {
    use std::f32::consts::FRAC_PI_2;
    let socket = |x: Vec3, y: Vec3| {
        Mat4::from_cols(
            x.extend(0.0),
            y.extend(0.0),
            Vec3::NEG_Y.extend(0.0),
            Vec3::new(0.4, 3.3, -0.8).extend(1.0),
        )
    };
    let starboard = socket(Vec3::Z, Vec3::NEG_X);
    let bow = socket(Vec3::X, Vec3::Z);
    assert!((Watch::facing(starboard) - FRAC_PI_2).abs() < 1e-5);
    assert!(Watch::facing(bow).abs() < 1e-5);
    let heading = 30f32.to_radians();
    let boat = Mat4::from_rotation_y(-heading);
    let held = CrewCues {
        watched: Some(Sighting {
            bearing: FRAC_PI_2,
            air: false,
        }),
        ..CrewCues::default()
    };
    for rest in [starboard, bow] {
        let mut f = lookout(rest);
        f.update(0.0, &CrewCues::default(), None);
        f.update(0.05, &held, None);
        assert!(matches!(f.runner.sweep, Sweep::Target(_)));
        // 90° at 300°/s: there within a third of a second.
        for i in 2..=8 {
            f.update(f64::from(i) * 0.05, &held, None);
        }
        let want = heading + FRAC_PI_2;
        let got = world_bearing(f.facing(boat * rest));
        assert!(
            (got - want).abs() < 1e-3,
            "facing {:.2}° want {:.2}°",
            got.to_degrees(),
            want.to_degrees()
        );
        // The contact is lost: the resume state, scanning again.
        f.update(1.35, &CrewCues::default(), None);
        assert_eq!(f.runner.sweep, Sweep::Sweep(6.0));
    }
}

/// A contact dead ahead (bearing 0) is a contact: the lookouts turn to it.
#[test]
fn a_contact_at_bearing_0_is_looked_at() {
    let starboard = Mat4::from_cols(
        Vec3::Z.extend(0.0),
        Vec3::NEG_X.extend(0.0),
        Vec3::NEG_Y.extend(0.0),
        Vec3::new(0.4, 3.3, -0.8).extend(1.0),
    );
    let mut f = lookout(starboard);
    f.update(0.0, &CrewCues::default(), None);
    let ahead = CrewCues {
        watched: Some(Sighting {
            bearing: 0.0,
            air: false,
        }),
        ..CrewCues::default()
    };
    for i in 1..=8 {
        f.update(f64::from(i) * 0.05, &ahead, None);
    }
    assert_eq!(f.runner.contact, Some(0.0));
    assert_eq!(f.runner.sweep, Sweep::Target(0.0));
    assert!(heading_deg(&f).min(360.0 - heading_deg(&f)) < 1e-3);
    // Facing the bow: a quarter turn counter-clockwise from his starboard rest heading.
    assert!((f.yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
}

/// The watch officer's graph in the `Stalker` mood (`UzoOfficer`, cut down as the data has
/// it): `StartRotate 6,0` sets him sweeping at 6°/s, on watch in the same update; an
/// order to the watch turns him back to rest (`RotateToRest`) into the "accomplish rest"
/// state, whose `IsWatchActive` branch plays `UO_idle1` while that turn is under way; at
/// rest, with no turn left, the branch does not hold and he goes on to pass the order.
#[test]
fn after_a_stalker_order_the_officer_plays_uo_idle1_until_he_is_at_rest() {
    let to = |mut b: GraphBranch, to: i32| {
        b.to = to;
        b
    };
    let state = |id: i32, name: &str, branches: Vec<GraphBranch>| graph::GraphState {
        id,
        name: name.into(),
        branches,
    };
    let graph = StateGraph {
        name: "UzoOfficer".into(),
        states: vec![
            state(
                0,
                "Stalker_WaitToFinish",
                vec![to(
                    branch(graph::KIND_POLL, &["true"], &[("StartRotate", "6,0")]),
                    1,
                )],
            ),
            state(
                1,
                "Stalker_Idle",
                vec![
                    to(
                        branch(
                            graph::KIND_EVENT,
                            &["Order", "AnyWatch"],
                            &[("RotateToRest", ""), ("PlayAnimIntr", "UO_cs_d")],
                        ),
                        2,
                    ),
                    to(
                        branch(graph::KIND_POLL, &["true"], &[("PlayAnim", "UO_cs_bin180")]),
                        1,
                    ),
                ],
            ),
            state(
                2,
                "Stalker_UO_AcomplishRest",
                vec![
                    to(
                        branch(
                            graph::KIND_POLL,
                            &["IsWatchActive"],
                            &[("PlayAnimIntr", "UO_idle1")],
                        ),
                        2,
                    ),
                    to(
                        branch(graph::KIND_POLL, &["true"], &[("StopRotate", "")]),
                        3,
                    ),
                ],
            ),
            state(
                3,
                "Stalker_UO_Rev_TalkToMega",
                vec![to(
                    branch(graph::KIND_POLL, &["true"], &[("PlayAnim", "UO_ps_d")]),
                    3,
                )],
            ),
        ],
    };
    let mut r = GraphRunner::new(1);
    // At rest facing 90° (his socket); his record's 0–360° from 21° at 7°/s, not active.
    r.watch = Some(watch(90.0, 0.0, 360.0, 21.0));
    r.start_watch();
    assert_eq!(r.sweep, Sweep::Hold);
    assert!(!r.watch_active());
    let calm = CrewCues::default();
    let out = r.update(&graph, &calm, Station::WatchOfficer, true);
    assert_eq!(out.clips, ["UO_cs_bin180"]);
    assert_eq!((r.sweep, r.sweep_speed()), (Sweep::Sweep(6.0), 6.0));
    assert!(r.watch_active());
    // The order: back to rest (69° away at 300°/s), the idle clip while he turns.
    let order = CrewCues {
        orders: vec![CrewOrder {
            name: "Watch_crew".into(),
            group: "AnyWatch",
            value: None,
        }],
        ..CrewCues::default()
    };
    let out = r.update(&graph, &order, Station::WatchOfficer, false);
    assert_eq!(out.clips, ["UO_cs_d"]);
    assert_eq!(r.sweep, Sweep::Rest);
    let out = r.update(&graph, &calm, Station::WatchOfficer, true);
    assert_eq!(out.clips, ["UO_idle1"]);
    let mut dir = 0.0;
    r.step_watch(0.1, &mut dir);
    assert!(r.watch_active(), "30° of 69° turned");
    let out = r.update(&graph, &calm, Station::WatchOfficer, true);
    assert_eq!(out.clips, ["UO_idle1"]);
    for _ in 0..2 {
        r.step_watch(0.1, &mut dir);
    }
    assert!((r.heading.to_degrees() - 90.0).abs() < 1e-3);
    // At rest with no turn left: on to pass the order.
    assert!(!r.watch_active());
    let out = r.update(&graph, &calm, Station::WatchOfficer, true);
    assert_eq!(out.clips, ["UO_ps_d"]);
    assert_eq!(r.sweep, Sweep::Hold);
}

/// Without a sweep speed (none in his record, no `StartRotate` yet) a man's turn to rest
/// is done at once, so a graph waiting on `IsWatchActive` never stands still for good.
#[test]
fn a_man_without_a_sweep_speed_turns_at_once() {
    let mut r = GraphRunner::new(1);
    let mut w = watch(90.0, 0.0, 360.0, 21.0);
    w.speed = 0.0;
    r.watch = Some(w);
    r.start_watch();
    r.sweep = Sweep::Rest;
    assert!(r.watch_active());
    let mut dir = 0.0;
    r.step_watch(0.1, &mut dir);
    assert!((r.heading.to_degrees() - 90.0).abs() < 1e-4);
    assert!(!r.watch_active());
}

/// The watch officer sweeps his whole circle (the data's 0–360° sector): from his start
/// heading to 360°, back to 0°, reversing at each end, and never jumps across north.
#[test]
fn the_watch_officer_sweeps_his_whole_circle() {
    let mut f = lookout(Mat4::IDENTITY);
    f.station = Station::WatchOfficer;
    f.runner.watch = Some(
        WatchMan {
            left: 0.0,
            right: 360.0,
            start: 21.0,
            speed: 7.0,
            active: true,
        }
        .watch(90f32.to_radians()),
    );
    let calm = CrewCues::default();
    let mut last: Option<f32> = None;
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for i in 0..1400 {
        f.update(f64::from(i) * 0.1, &calm, None);
        // Kept unwrapped within the limits while he sweeps.
        let h = f.runner.heading.to_degrees();
        assert!((-1e-3..=360.0 + 1e-3).contains(&h), "{h}");
        if let Some(p) = last {
            assert!((h - p).abs() <= 0.7 + 1e-3, "{p} → {h}");
        }
        last = Some(h);
        (lo, hi) = (lo.min(h), hi.max(h));
    }
    assert!(lo < 1e-3 && hi > 360.0 - 1e-3, "{lo}..{hi}");
}

/// One bridge post's two figures: the normal socket's (0) and the storm socket's (1).
fn storm_post() -> CrewSet {
    let mut set = CrewSet {
        figures: vec![figure(None, false), figure(None, false)],
    };
    for (k, f) in set.figures.iter_mut().enumerate() {
        f.socket = k;
        f.station = Station::Lookout;
        let mut w = watch(0.0, -45.0, 45.0, 0.0);
        w.post = 7;
        w.storm = k == 1;
        f.runner.watch = Some(w);
    }
    set
}

/// In a storm each bridge post's man moves to his storm socket at the end of a clip, and
/// back when it passes; one man per post is shown throughout, the post counts once among
/// the men, and a crew brought up to the game's time later changes at the same tick.
#[test]
fn the_storm_moves_the_watch_to_its_storm_sockets_at_a_clip_boundary() {
    let seat = |f: &CrewFigure| Some(Vec3::X * f.socket as f32);
    let calm = CrewCues::default();
    let one_man = CrewCues {
        men: vec![(0, 1)],
        ..CrewCues::default()
    };
    let (mut seen, mut late) = (storm_post(), storm_post());
    assert_eq!(seen.manned(&one_man), [true, true]);
    assert!(seen.figures[0].runner.on_duty() && !seen.figures[1].runner.on_duty());
    let (mut timeline, mut late_timeline) = (CrewTimeline::default(), CrewTimeline::default());
    let mut changes = Vec::new();
    for i in 0..=70 {
        let t = f64::from(i) * 0.1;
        let storm = (2.1..4.05).contains(&t);
        for (set, tl) in [(&mut seen, &mut timeline), (&mut late, &mut late_timeline)] {
            set.set_storm(storm, t);
            let wanted = set.manned(&calm);
            tl.record(t, &calm, &wanted);
        }
        timeline.catch_up(&mut seen, t, seat, None, |_| None);
        let shown: Vec<bool> = seen.figures.iter().map(|f| f.walk.shown()).collect();
        assert_eq!(
            shown.iter().filter(|&&s| s).count(),
            1,
            "at {t} s: {shown:?}"
        );
        let on = seen.figures[1].runner.on_duty();
        assert_eq!(on, shown[1]);
        if changes.last().map_or(on, |&(_, o)| o != on) {
            changes.push((t, on));
        }
    }
    // On the storm socket from the first clip end at or after 2.1 s (the idle loop is
    // 1 s), back from the first one at or after 4.05 s.
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert!(
        (2.1..3.15).contains(&changes[0].0) && changes[0].1,
        "{changes:?}"
    );
    assert!(
        (4.05..5.15).contains(&changes[1].0) && !changes[1].1,
        "{changes:?}"
    );
    late_timeline.catch_up(&mut late, 7.0, seat, None, |_| None);
    for (a, b) in seen.figures.iter().zip(&late.figures) {
        assert_eq!(a.runner.on_duty(), b.runner.on_duty());
        assert_eq!(a.walk, b.walk);
        assert_eq!(a.playing(), b.playing());
    }
}

/// A man leaving his seat plays the walking clip (faded in from his station pose), turns
/// to the way he walks, and on coming back fades into the station's clip and turns to the
/// seat's way again.
#[test]
fn walking_men_play_the_walk_clip_and_face_the_path() {
    let mut f = figure(None, false);
    let walk = baked("walk", 2.0);
    let b = ClipBinding::new(&f.figure.model, walk.clip.clone(), 0, None).unwrap();
    f.clips.push((walk, b));
    f.stride.clip = Some(f.clips.len() - 1);
    let mut set = CrewSet { figures: vec![f] };
    set.face_watch(&[Mat4::IDENTITY]);
    let calm = lively();
    let entry = Some(Vec3::new(3.0, 0.0, 0.0));
    let seat = |_: &CrewFigure| Some(Vec3::ZERO);
    let mut t = 0.0;
    let mut tick = |set: &mut CrewSet, wanted: bool, dt: f64| {
        t += dt;
        set.walk(dt, &[wanted], seat, entry);
        set.update(t, &calm, |_| None);
    };
    tick(&mut set, true, 0.0);
    assert_eq!(set.figures[0].playing(), Some("idle"));
    // He leaves toward +X: the walking clip fades in, he turns that way.
    tick(&mut set, false, 0.1);
    let f = &set.figures[0];
    assert_eq!(f.playing(), Some("walk"));
    assert!(f.fading().is_some());
    for _ in 0..5 {
        tick(&mut set, false, 0.1);
    }
    let f = &set.figures[0];
    assert!(matches!(f.walk, Walk::Moving { .. }));
    let facing = f.facing(Mat4::IDENTITY);
    assert!(facing.distance(Vec3::X) < 1e-3, "{facing}");
    // Called back: he walks to the seat facing −X, then the station clip fades back in
    // and he turns to the seat's way.
    tick(&mut set, true, 0.5);
    for _ in 0..3 {
        tick(&mut set, true, 0.1);
    }
    let facing = set.figures[0].facing(Mat4::IDENTITY);
    assert!(facing.distance(Vec3::NEG_X) < 1e-3, "{facing}");
    for _ in 0..30 {
        tick(&mut set, true, 0.1);
    }
    let f = &set.figures[0];
    assert_eq!(f.walk, Walk::Here);
    assert_eq!(f.playing(), Some("idle"));
    assert!(f.turn().abs() < 1e-3);
}

/// The first cues that know the crew place the men at once: the radio and sound man share
/// a compartment, both seats count as manned while the game has no crew yet (a mission's
/// first frames), and the one the crew does not man goes at once, never walking off.
#[test]
fn the_first_known_crew_places_men_without_walking() {
    let mut set = CrewSet {
        figures: vec![figure(None, false), figure(None, false)],
    };
    set.figures[0].station = Station::Radio;
    set.figures[1].station = Station::Sonar;
    let seat = |f: &CrewFigure| {
        Some(if f.station == Station::Radio {
            Vec3::ZERO
        } else {
            Vec3::X * 3.0
        })
    };
    let mut timeline = CrewTimeline::default();
    let unknown = lively();
    let known = CrewCues {
        men: vec![(1, 1)],
        ..lively()
    };
    for (i, cues) in [&unknown, &unknown, &known, &known, &known]
        .into_iter()
        .enumerate()
    {
        let t = i as f64 * 0.25;
        let wanted = set.manned(cues);
        timeline.record(t, cues, &wanted);
        timeline.catch_up(&mut set, t, seat, None, |_| None);
        assert!(
            set.figures
                .iter()
                .all(|f| !matches!(f.walk, Walk::Moving { .. })),
            "someone walks at {t} s"
        );
    }
    assert_eq!(set.figures[0].walk, Walk::Here);
    assert_eq!(set.figures[1].walk, Walk::Away);
    // Later changes walk as before: the radio man's seat taken again, he comes in.
    let both = CrewCues {
        men: vec![(1, 2)],
        ..lively()
    };
    timeline.record(1.5, &both, &set.manned(&both));
    timeline.catch_up(&mut set, 1.5, seat, None, |_| None);
    assert!(matches!(set.figures[1].walk, Walk::Moving { .. }));
}

/// A clip whose position track starts from the current pose (the data's flag bit 7): key 0
/// far off at x = 5, key 1 at 0.2 s, key 2 at 0.5 s.
fn from_pose_clip(name: &str) -> Arc<BakedClip> {
    let mut t = crate::anim::NodeTrack::new("Arm");
    t.position_flags = crate::anim::TrackFlags::from_byte(0x80);
    t.positions = [(0.0, Vec3::X * 5.0), (0.2, Vec3::Y), (0.5, Vec3::Y * 2.0)]
        .into_iter()
        .map(|(time, value)| crate::anim::Key { time, value })
        .collect();
    let clip = Arc::new(Clip {
        name: name.into(),
        source: "s".into(),
        tracks: vec![t],
        morphs: vec![],
        unresolved: vec![],
    });
    Arc::new(BakedClip {
        clip,
        times: vec![0.0, 0.25, 0.5],
        bodies: vec![],
        quant: (Vec3::ZERO, Vec3::ZERO),
        rest: None,
    })
}

#[test]
fn clips_with_the_flag_start_from_the_pose_without_a_fade() {
    let mut f = figure(None, false);
    let dive = from_pose_clip("dive");
    let binding = ClipBinding::new(&f.figure.model, dive.clip.clone(), 0, None).unwrap();
    f.clips[1] = (dive, binding);
    let calm = CrewCues::default();
    for i in 0..=30 {
        f.update(f64::from(i) * 0.05, &calm, None);
    }
    let before = f.part_transforms().next().unwrap().w_axis.truncate();
    let order = CrewCues {
        orders: vec![CrewOrder {
            name: "CrashDive".into(),
            group: "AnyManeuver",
            value: None,
        }],
        ..CrewCues::default()
    };
    f.update(1.55, &order, None);
    assert_eq!(f.playing(), Some("dive"));
    // No cross-fade: the clip runs from where the arm was to key 1 over 0.2 s (it is
    // 0.05 s in after the tick that started it); key 0 (x = 5) never shows.
    assert!(f.fading().is_none());
    assert!(f.starting_from_pose());
    let arm = f.part_transforms().next().unwrap().w_axis.truncate();
    let want = before.lerp(Vec3::Y, 0.25);
    assert!(arm.abs_diff_eq(want, 1e-4), "{arm} vs {want}");
    // From key 1 on the clip's own keys, and the start state is over.
    for i in 1..=4 {
        f.update(1.55 + f64::from(i) * 0.05, &calm, None);
    }
    let arm = f.part_transforms().next().unwrap().w_axis.truncate();
    assert!(arm.abs_diff_eq(Vec3::Y * (1.0 + 0.05 / 0.3), 1e-4), "{arm}");
    f.update(1.8, &calm, None);
    assert!(!f.starting_from_pose());
}

#[test]
fn clips_without_the_flag_keep_the_cross_fade() {
    let clip = super::sample::baked("idle", 1.0);
    assert!(!clip.clip.starts_from_current());
    assert_eq!(clip.clip.start_span(), 0.0);
    let flagged = from_pose_clip("x");
    assert!(flagged.clip.starts_from_current());
    assert!((flagged.clip.start_span() - 0.2).abs() < 1e-6);
}

/// Calm cues with crew life on (walks, tired pace, mood faces).
fn lively() -> CrewCues {
    CrewCues {
        life: true,
        ..CrewCues::default()
    }
}

/// The sample figure with a walking clip and a face.
fn walker() -> CrewFigure {
    let mut f = figure(None, false);
    let walk = baked("walk", 2.0);
    let b = ClipBinding::new(&f.figure.model, walk.clip.clone(), 0, None).unwrap();
    f.clips.push((walk, b));
    f.stride.clip = Some(f.clips.len() - 1);
    let mut model = (*f.figure).clone();
    model.face = Some(Arc::new(FaceRig::bare()));
    f.figure = Arc::new(model);
    f
}

/// Without crew life a man leaving his seat is gone at once and one called comes at once
/// (no walk), a worn-out man plays his clips at speed 1 and his face follows his graph
/// alone; with it he walks, plays slower and looks scared and tired.
#[test]
fn crew_life_gates_walks_tired_pace_and_mood_faces() {
    let worn = |life: bool| CrewCues {
        moods: vec![CompartmentMood {
            compartment: Station::Chief.compartment(),
            fatigue: 1.0,
            morale: 0.1,
        }],
        life,
        ..CrewCues::default()
    };
    for life in [false, true] {
        let cues = worn(life);
        let mut set = CrewSet {
            figures: vec![walker()],
        };
        set.face_watch(&[Mat4::IDENTITY]);
        let seat = |_: &CrewFigure| Some(Vec3::ZERO);
        let entry = Some(Vec3::X * 3.0);
        set.walk(0.0, &[true], seat, entry);
        set.update(0.0, &cues, |_| None);
        // A tick of 0.1 s: the idle clip runs 0.1 s, or 20 % less when tired with life.
        set.walk(0.1, &[true], seat, entry);
        set.update(0.1, &cues, |_| None);
        let f = &set.figures[0];
        let want = if life { 0.08 } else { 0.1 };
        assert!(
            (f.clip_time - want).abs() < 1e-9,
            "life {life}: {}",
            f.clip_time
        );
        let face = f.face_state().expect("a face");
        let scared = face.expression == "expressionscared";
        assert_eq!(scared, life, "life {life}: {}", face.expression);
        assert_eq!(
            face.closed >= face::TIRED_LIDS - 1e-6,
            life,
            "{}",
            face.closed
        );
        // He leaves: with life he walks off in the walking clip, without it he is gone.
        set.walk(1.0, &[false], seat, entry);
        set.update(1.1, &cues, |_| None);
        let f = &set.figures[0];
        if life {
            assert!(matches!(f.walk, Walk::Moving { .. }));
            assert_eq!(f.playing(), Some("walk"));
        } else {
            assert_eq!(f.walk, Walk::Away);
            assert_ne!(f.playing(), Some("walk"));
        }
        // Called back: here at once without life.
        set.walk(0.1, &[true], seat, entry);
        set.update(1.2, &cues, |_| None);
        assert_eq!(set.figures[0].walk == Walk::Here, !life);
    }
}

/// A graph that turns the man to the viewer while he is looked at (`Camera on`, the eyes
/// on the viewer) and back when he is not (`Camera off`, the eyes ahead).
fn camera_figure() -> CrewFigure {
    let mut f = figure(None, false);
    let mut on = branch(
        graph::KIND_EVENT,
        &["Camera", "on"],
        &[("EyeballSetTarget", "CrtCamera"), ("PlayAnimIntr", "dive")],
    );
    on.to = 1;
    let poll = branch(graph::KIND_POLL, &["true"], &[("PlayAnim", "idle")]);
    let mut off = branch(
        graph::KIND_EVENT,
        &["Camera", "off"],
        &[("EyeballSetTarget", ""), ("PlayAnimIntr", "idle")],
    );
    off.to = 0;
    let mut hold = branch(graph::KIND_POLL, &["true"], &[("PlayAnim", "dive")]);
    hold.to = 1;
    f.graph = Some(Arc::new(StateGraph {
        name: "cam".into(),
        states: vec![
            graph::GraphState {
                id: 0,
                name: "Stalker_Idle".into(),
                branches: vec![on, poll],
            },
            graph::GraphState {
                id: 1,
                name: "Stalker_Camera".into(),
                branches: vec![off, hold],
            },
        ],
    }));
    f
}

/// The viewer 4.5 m off along the figure's way, looking at him (or away).
fn viewer(looking: bool) -> eyes::Viewer {
    eyes::Viewer {
        eye: Vec3::new(0.0, -4.5, 0.0),
        forward: if looking { Vec3::Y } else { Vec3::NEG_Y },
    }
}

/// `Camera on` holds while the viewer looks at the man and `Camera off` once he looks
/// away; without attention (`None`) nobody is looked at.
#[test]
fn the_camera_condition_follows_the_view() {
    let mut set = CrewSet {
        figures: vec![camera_figure()],
    };
    let calm = CrewCues::default();
    let mut t = 0.0;
    let mut frame = |set: &mut CrewSet, v: Option<eyes::Viewer>| {
        t += 0.1;
        set.update(t, &calm, |_| None);
        set.attend(t, |_| v);
    };
    frame(&mut set, None);
    frame(&mut set, None);
    assert_eq!(set.figures[0].playing(), Some("idle"));
    assert!(!set.figures[0].runner.attention.looked_at);
    frame(&mut set, Some(viewer(false)));
    frame(&mut set, Some(viewer(false)));
    assert_eq!(set.figures[0].playing(), Some("idle"), "looked past");
    frame(&mut set, Some(viewer(true)));
    assert!(set.figures[0].runner.attention.looked_at);
    frame(&mut set, Some(viewer(true)));
    let f = &set.figures[0];
    assert_eq!(f.playing(), Some("dive"), "turns to the viewer");
    assert_eq!(f.runner.attention.target, eyes::EyeTarget::Viewer);
    frame(&mut set, Some(viewer(false)));
    frame(&mut set, Some(viewer(false)));
    let f = &set.figures[0];
    assert_eq!(f.playing(), Some("idle"), "turns back");
    assert_eq!(f.runner.attention.target, eyes::EyeTarget::Ahead);
    // Attention off: never looked at, `Camera off` holds.
    frame(&mut set, None);
    frame(&mut set, None);
    assert!(!set.figures[0].runner.attention.looked_at);
    assert_eq!(set.figures[0].playing(), Some("idle"));
}

/// The sample figure with an eye node (a small part 1.6 m up, looking along the figure's
/// way, −Y) and the stock eye limits.
fn eyed() -> CrewFigure {
    let mut f = figure(None, false);
    let mut model = (*f.figure).clone();
    model.model.nodes.push(crate::ModelNode {
        name: "<Eye_L>".into(),
        parent: Some(0),
        local: Mat4::from_translation(Vec3::new(0.03, 0.0, -1.6)),
    });
    let mut part = model.model.parts[0].clone();
    part.name = "eye".into();
    part.node = 2;
    model.model.parts.push(part);
    model.eyes = vec![(
        2,
        eyes::EyeBall {
            node: "Eye_L".into(),
            up: 7f32.to_radians(),
            down: 7f32.to_radians(),
            side: 18f32.to_radians(),
            shift: 0.4,
        },
    )];
    f.pose = Pose::new(&model.model);
    f.figure = Arc::new(model);
    f
}

/// The eye's look now (socket space): its part's turn of the figure's way (−Y).
fn eye_look(f: &CrewFigure) -> Vec3 {
    let m = f.part_transforms().nth(1).unwrap();
    m.transform_vector3(Vec3::NEG_Y).normalize()
}

/// The eye turns to the viewer over `TargetToTarget` (0.4 s) and never past its limits.
#[test]
fn eyes_turn_to_the_viewer_within_their_limits() {
    let mut f = eyed();
    let calm = CrewCues::default();
    let eye = Vec3::new(0.03, 0.0, -1.6);
    // A viewer ahead, a little to the side and above (within the limits).
    let at = eye + Vec3::new(0.3, -3.0, -0.2);
    let v = eyes::Viewer {
        eye: at,
        forward: (eye - at).normalize(),
    };
    f.update(5.0, &calm, None);
    f.attend(5.0, Some(v));
    assert!(eye_look(&f).distance(Vec3::NEG_Y) < 1e-5, "starts ahead");
    f.update(5.2, &calm, None);
    f.attend(5.2, Some(v));
    let half = f.runner.attention.gaze()[0];
    f.update(5.4, &calm, None);
    f.attend(5.4, Some(v));
    let full = f.runner.attention.gaze()[0];
    assert!(half.distance(full * 0.5) < 1e-5, "{half} {full}");
    let want = (at - eye).normalize();
    assert!(
        eye_look(&f).distance(want) < 1e-3,
        "{} vs {want}",
        eye_look(&f)
    );
    // A viewer far off to the side and below: the eye stops at its limits.
    let low = eye + Vec3::new(-3.0, -1.0, 2.0);
    let v = eyes::Viewer {
        eye: low,
        forward: (eye - low).normalize(),
    };
    for k in 1..=10 {
        let t = 5.4 + f64::from(k) * 0.1;
        f.update(t, &calm, None);
        f.attend(t, Some(v));
        let g = f.runner.attention.gaze()[0];
        assert!(
            g.x.abs() <= 18f32.to_radians() + 1e-5 && g.y.abs() <= 7f32.to_radians() + 1e-5,
            "{g}"
        );
    }
    let g = f.runner.attention.gaze()[0];
    assert!((g.x.abs() - 18f32.to_radians()).abs() < 1e-4, "{g}");
    assert!((g.y.abs() - 7f32.to_radians()).abs() < 1e-4, "{g}");
    // Attention off: back to straight ahead over 0.4 s.
    f.attend(7.0, None);
    f.attend(7.4, None);
    assert!(eye_look(&f).distance(Vec3::NEG_Y) < 1e-5);
}

/// The viewer attention is never recorded: two crews recording the same game, one looked
/// at every frame and one never, keep the same timeline (the cues and the work).
#[test]
fn attention_leaves_the_recorded_timeline_alone() {
    let seat = |_: &CrewFigure| Some(Vec3::ZERO);
    let mut runs: Vec<(CrewSet, CrewTimeline)> = (0..2)
        .map(|_| {
            (
                CrewSet {
                    figures: vec![camera_figure()],
                },
                CrewTimeline::default(),
            )
        })
        .collect();
    for i in 0..40 {
        let t = f64::from(i) * 0.05;
        let mut cues = lively();
        if i == 20 {
            cues.shock = Some(70.0);
        }
        for (k, (set, timeline)) in runs.iter_mut().enumerate() {
            let wanted = set.manned(&cues);
            timeline.record(t, &cues, &wanted);
            timeline.catch_up(set, t, seat, None, |_| None);
            timeline.pose(set, t, &cues);
            set.attend(t, |_| (k == 0).then(|| viewer(true)));
        }
    }
    assert_eq!(runs[0].0.figures[0].playing(), Some("dive"), "looked at");
    assert_eq!(runs[1].0.figures[0].playing(), Some("idle"));
    assert_eq!(format!("{:?}", runs[0].1), format!("{:?}", runs[1].1));
}

#[test]
fn socket_keys_leave_out_the_body_number() {
    for (node, key) in [
        ("<01_DMY_Head>", HEAD_SOCKET),
        ("<02_DMY_Head>", HEAD_SOCKET),
        ("02_DMY_Helmet", HELMET_SOCKET),
        ("<DMY_Binocular01>", BINOCULAR_SOCKET),
        ("<DMY_Binocular02>", BINOCULAR_SOCKET),
        ("DMY_HBinocular02", HANGING_BINOCULAR_SOCKET),
    ] {
        assert_eq!(socket_key(node), key, "{node}");
    }
    assert_eq!(socket_key("_DMY_x"), "_DMY_x");
}
