use super::*;

fn set() -> Arc<StreamSet> {
    let node = |diving: bool, precise: bool| StreamNode {
        position: Vec3::new(-2.5, 1.5, -10.0),
        rotation: Quat::IDENTITY,
        emitter: 0,
        level: 0.0,
        diving,
        precise,
        attached: true,
    };
    Arc::new(StreamSet {
        spray: opensh_render::HullSprayId(0),
        // Out of the calm sea, out of the waves, under the calm sea.
        nodes: vec![node(false, false), node(false, true), node(true, false)],
        reach: 5.0,
    })
}

fn boat(y: f64) -> (UnitView, UnitPose) {
    let u = UnitView {
        kind: opensh_sim::UnitKind::Submarine,
        position: DVec3::new(0.0, y, 0.0),
        ..UnitView::default()
    };
    let pose = UnitPose {
        id: u.id,
        position: DVec3::new(0.0, y, 0.0),
        heading: 0.0,
        pitch: 0.0,
        roll: 0.0,
    };
    (u, pose)
}

fn runs(out: &[opensh_render::HullStream], k: usize) -> Option<[f32; 2]> {
    // (The nodes all sit at the same place; their seeds tell them apart.)
    let seed = (k as u32).wrapping_mul(0x85eb_ca77);
    out.iter().find(|s| s.seed == seed).map(|s| s.runs)
}

#[test]
fn a_pitched_bow_drains_on_the_first_frame_after_emerging() {
    let set = set();
    let mut m = StreamMemory::default();
    let (mut u, pose) = boat(0.0);
    u.pitch = -0.25;
    m.observe(0.0, &u, &set);
    u.pitch = 0.0;
    m.observe(1.0, &u, &set);
    let mut out = Vec::new();
    m.step(
        1.0,
        &u,
        &pose,
        &set,
        DVec3::ZERO,
        &|_| 0.0,
        None,
        None,
        &mut out,
    );
    let age = runs(&out, 1).expect("bow slot rose through the sea")[0];
    assert!((age - 0.6).abs() < 0.02, "{age}");
    assert!(runs(&out, 0).is_none());
}

#[test]
fn a_node_starts_its_generator_as_it_crosses() {
    let set = set();
    let mut m = StreamMemory::default();
    let flat = |_: DVec3| 0.0;
    let mut out = Vec::new();
    // Rising through the calm sea, seen once a second: the calm node starts when it
    // crossed (between two snapshots), the diving one does not.
    for (t, y) in [(0.0, -5.0), (1.0, -3.0), (2.0, -1.0), (3.0, 0.0)] {
        m.observe(t, &boat(y).0, &set);
    }
    // The first frame (a still): the waves' node looks back over the boat's rise.
    let (u, pose) = boat(0.0);
    let hull = opensh_render::HullWater {
        position: Vec3::new(0.0, 0.0, -100.0),
        heading: 0.0,
        speed: 0.0,
        length: 10.0,
        beam: 2.0,
        deck: 1.0,
        rise_rate: 1.0,
        crossing_age: 10.0,
        tower: 0.0,
        tower_height: 0.0,
        seed: 0,
        wash: 0.0,
        pitch: 0.0,
        roll: 0.0,
        cut: None,
    };
    m.step(
        3.0,
        &u,
        &pose,
        &set,
        DVec3::ZERO,
        &flat,
        None,
        Some(&hull),
        &mut out,
    );
    let calm = runs(&out, 0).expect("the calm node");
    assert!((calm[0] - 1.25).abs() < 1e-5, "{calm:?}");
    let waves = runs(&out, 1).expect("the waves' node");
    assert!((waves[0] - 1.375).abs() < 0.2, "{waves:?}");
    assert!(runs(&out, 2).is_none());
    // A wave over the node of the surfaced boat, frame by frame: it starts again as the
    // wave falls away.
    let wave = |h: f64| move |_: DVec3| h;
    for (t, h) in [(4.0, 0.0), (4.5, 2.0), (5.0, 0.0)] {
        out.clear();
        m.step(
            t,
            &u,
            &pose,
            &set,
            DVec3::ZERO,
            &wave(h),
            None,
            None,
            &mut out,
        );
    }
    assert_eq!(runs(&out, 1).unwrap()[0], 0.375);
    // Going under: the diving node starts.
    m.observe(5.9, &boat(0.0).0, &set);
    let (u, pose) = boat(-5.0);
    m.observe(6.0, &u, &set);
    out.clear();
    m.step(
        6.0,
        &u,
        &pose,
        &set,
        DVec3::ZERO,
        &flat,
        None,
        None,
        &mut out,
    );
    assert!(runs(&out, 2).unwrap()[0] < 0.1, "{out:?}");
    // Long after: nothing left.
    out.clear();
    m.step(
        16.0,
        &u,
        &pose,
        &set,
        DVec3::ZERO,
        &flat,
        None,
        None,
        &mut out,
    );
    assert!(out.is_empty());
}
