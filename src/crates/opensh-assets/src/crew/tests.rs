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
