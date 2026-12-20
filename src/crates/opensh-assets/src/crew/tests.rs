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

#[test]
fn sweeps_turn_back_and_forth_and_return_to_rest() {
    let mut f = figure(None, false);
    f.runner.sweep = Sweep::Sweep(30.0);
    let calm = CrewCues::default();
    let mut max = 0.0f32;
    for i in 0..200 {
        f.update(f64::from(i) * 0.1, &calm, None);
        max = max.max(f.yaw.abs());
    }
    assert!((max - SWEEP_HALF_DEGREES.to_radians()).abs() < 1e-3);
    f.runner.sweep = Sweep::Rest;
    for i in 200..300 {
        f.update(f64::from(i) * 0.1, &calm, None);
    }
    assert_eq!(f.yaw, 0.0);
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
    let sockets = vec![
        sock("DMY_Soclu_HA", 0),
        sock("DMY_Soclu_CH", 1),
        sock("DMY_Soclu_N", 2),
        sock("DMY_Soclu_UZO", 3),
        sock("DMY_Soclu_UZOR", 4),
        sock("DMY_Soclu_POS_NE", 5),
        sock("DMY_Soclu_POS_NW", 6),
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
    // The alternate socket and the unmanned lookout post stay empty.
    assert!(!looks.contains_key(&4) && !looks.contains_key(&6));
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
    f.runner.watch = Some(Watch {
        centre: Watch::facing(rest),
        half: LOOKOUT_SECTOR_HALF_DEGREES.to_radians(),
        scan: 0.0,
    });
    f
}

/// World bearing (radians, clockwise from north = −Z) of a horizontal direction.
fn world_bearing(d: Vec3) -> f32 {
    d.x.atan2(-d.z).rem_euclid(std::f32::consts::TAU)
}

/// The turn's direction checked through the whole chain: the stock conning tower's
/// lookout sockets (rest transforms as the data has them: the bow and starboard-beam
/// lookouts), the boat's world rotation (as `opensh_sim::pose::pose_rotation`: about +Y by
/// −heading) and the figure's yaw. A contact on the starboard beam turns the starboard
/// lookout to face +90° from the bow in world space; the bow lookout turns to the edge of
/// his sector (+45°); losing the contact sends both back to scanning.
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
    for (rest, turn) in [(starboard, 90f32), (bow, 45.0)] {
        let mut f = lookout(rest);
        f.update(0.0, &CrewCues::default(), None);
        f.update(0.05, &held, None);
        assert!(matches!(f.runner.sweep, Sweep::Target(_)));
        // Faster than the scan (6°/s), not a snap: a few degrees in two frames, there
        // within a second or two (the starboard man already faces the beam).
        f.update(0.1, &held, None);
        assert!(f.yaw.abs() < 0.1);
        assert_eq!(f.yaw.abs() > 0.05, turn < 90.0);
        // Before the graph's hold clips (0.5 + 1 s) have played.
        for i in 3..=26 {
            f.update(f64::from(i) * 0.05, &held, None);
        }
        let want = heading + turn.to_radians();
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

/// The watch officer scans out over his side of the bridge: on the stock type VIIC his
/// socket stands to port of the centre line facing starboard (toward the UZO and the
/// captain's place); placed while scanning he already faces port, sweeps about the port
/// beam and never turns his back to it; `RotateToRest` brings him round to the socket's
/// heading the short way.
#[test]
fn the_watch_officer_scans_outboard() {
    use std::f32::consts::{FRAC_PI_2, PI};
    let rest = Mat4::from_cols(
        Vec3::Z.extend(0.0),
        Vec3::NEG_X.extend(0.0),
        Vec3::NEG_Y.extend(0.0),
        Vec3::new(-0.53, 3.8, -2.7).extend(1.0),
    );
    assert!((Watch::facing(rest) - FRAC_PI_2).abs() < 1e-5);
    assert!((Watch::outboard(FRAC_PI_2, -0.53).abs() - PI).abs() < 1e-5);
    assert!(Watch::outboard(FRAC_PI_2, 0.35).abs() < 1e-5);
    let mut f = lookout(rest);
    f.station = Station::WatchOfficer;
    f.socket = 0;
    f.runner.watch = Station::WatchOfficer.watch("DMY_Soclu_UZO");
    f.runner.sweep = Sweep::Sweep(6.0);
    let mut set = CrewSet { figures: vec![f] };
    set.face_watch(&[rest]);
    let calm = CrewCues::default();
    let half = SWEEP_HALF_DEGREES.to_radians();
    let mut seen = (f32::MAX, f32::MIN);
    for i in 0..600 {
        set.update(f64::from(i) * 0.1, &calm, |_| None);
        let b = world_bearing(set.figures[0].facing(rest));
        let off = b - 1.5 * PI;
        assert!(off.abs() <= half + 1e-3, "bearing {:.1}°", b.to_degrees());
        seen = (seen.0.min(off), seen.1.max(off));
    }
    // The whole sweep is used.
    assert!(seen.0 < -half + 0.05 && seen.1 > half - 0.05, "{seen:?}");
    let f = &mut set.figures[0];
    f.runner.sweep = Sweep::Rest;
    for i in 600..700 {
        f.update(f64::from(i) * 0.1, &calm, None);
    }
    let b = world_bearing(f.facing(rest));
    assert!((b - FRAC_PI_2).abs() < 1e-3, "{:.1}°", b.to_degrees());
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
    let calm = CrewCues::default();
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
    let unknown = CrewCues::default();
    let known = CrewCues {
        men: vec![(1, 1)],
        ..CrewCues::default()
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
        ..CrewCues::default()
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
