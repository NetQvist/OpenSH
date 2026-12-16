use super::*;

#[test]
fn mood_turns_a_calm_face() {
    assert_eq!(
        mood_expression("expressionnormal", None),
        "expressionnormal"
    );
    assert_eq!(
        mood_expression("expressionnormal", Some(0.1)),
        "expressionscared"
    );
    assert_eq!(
        mood_expression("expressionnormal", Some(1.0)),
        "expressionnormal"
    );
    assert_eq!(
        mood_expression("expressionnormal", Some(0.6)),
        "expressionnormal"
    );
    // The graph's own expression stays.
    assert_eq!(
        mood_expression("expressionangry", Some(0.1)),
        "expressionangry"
    );
    assert_eq!(tired_lids(0.0), 0.0);
    assert_eq!(tired_lids(TIRED_FROM), 0.0);
    assert!((tired_lids(1.0) - TIRED_LIDS).abs() < 1e-6);
    assert_eq!(tired_lids(f32::NAN), 0.0);
}
use opensh_formats::controllers::MorphKey;

fn masked(rest: &[[f32; 3]], frames: &[(f32, f32, Vec<i16>)], set: &[usize]) -> Vec<u8> {
    let mut raw = Vec::new();
    raw.extend((frames.len() as u32).to_le_bytes());
    raw.extend((set.len() as u32).to_le_bytes());
    for (s, o, vals) in frames {
        raw.extend(s.to_le_bytes());
        raw.extend(o.to_le_bytes());
        for v in vals {
            raw.extend(v.to_le_bytes());
        }
    }
    let mut mask = vec![0u8; (rest.len() * 3).div_ceil(8)];
    for &c in set {
        mask[c / 8] |= 1 << (c % 8);
    }
    raw.extend(mask);
    raw
}

#[test]
fn masked_frames_keep_unmasked_coordinates() {
    let rest = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]];
    // Coordinates 1 (y of vertex 0) and 8 (z of vertex 2).
    let raw = masked(
        &rest,
        &[(0.5, 1.0, vec![2, -4]), (1.0, 0.0, vec![0, 3])],
        &[1, 8],
    );
    let (frames, v) = masked_frames(&raw, &rest).expect("decodes");
    assert_eq!(v, 2);
    assert_eq!(
        frames[0],
        [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, -1.0]]
    );
    assert_eq!(
        frames[1],
        [[1.0, 0.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 3.0]]
    );
    // A mask that does not match the mesh is refused.
    assert!(masked_frames(&raw, &rest[..2]).is_none());
    let track = MorphTrack {
        keys: vec![
            MorphKey {
                time: 0.0,
                frame: 0,
            },
            MorphKey {
                time: 0.04,
                frame: 1,
            },
        ],
        frames: MorphFrames::Raw(raw),
    };
    let m = decode_morph(&track, &rest).expect("morph");
    assert_eq!(m.frames.len(), 2);
    assert_eq!(m.sample(0.04)[0], [1.0, 0.0, 3.0]);
}

#[test]
fn blinks_close_and_open_the_eyes() {
    let b = Blink::default();
    let samples: Vec<f32> = (0..2000)
        .map(|i| b.closed_at(i as f64 * 0.005, 9))
        .collect();
    assert!(samples.iter().all(|c| (0.0..=1.0).contains(c)));
    // About one blink per 3.25 s slot: some closed samples, mostly open.
    let closed = samples.iter().filter(|&&c| c > 0.99).count();
    let open = samples.iter().filter(|&&c| c == 0.0).count();
    assert!(closed >= 2 && open > 1800, "{closed} {open}");
    // Stateless: the same time gives the same value.
    assert_eq!(b.closed_at(4.321, 9), b.closed_at(4.321, 9));
    assert_eq!(b.closed_at(f64::NAN, 9), 0.0);
}

#[test]
fn face_adds_expression_and_mouth_changes() {
    let rest = vec![[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];
    let mut rig = FaceRig {
        node: "Face".into(),
        mesh: Mesh {
            id: opensh_formats::container::ObjectId(0),
            unknown8: 0,
            positions: rest.clone(),
            faces: Vec::new(),
            uvs: Vec::new(),
            uv_channels: Vec::new(),
            normals: None,
        },
        slots: 1,
        expressions: HashMap::new(),
        speech: HashMap::new(),
        blink: Blink::default(),
        eyes: Vec::new(),
    };
    rig.expressions.insert(
        "expressionangry".into(),
        [
            vec![[0.0, 0.1, 0.0], [1.0, 1.0, 1.0]],
            vec![[0.0, 0.1, 0.0], [1.0, 0.5, 1.0]],
        ],
    );
    rig.speech.insert(
        "speechnormal".into(),
        BodyMorph {
            // Keys 0..=2: shape s → key s.
            keys: vec![(0.0, 0), (0.04, 0), (0.08, 1)],
            frames: vec![rest, vec![[0.0, -0.2, 0.0], [1.0, 1.0, 1.0]]],
        },
    );
    let state = |closed, a, b, f| FaceState {
        expression: "expressionangry".into(),
        lips: "speechnormal".into(),
        closed,
        mouth: MouthPose { a, b, f },
    };
    let p = rig.positions(&state(0.0, 8, 8, 0.0));
    assert_eq!(p, [[0.0, 0.1, 0.0], [1.0, 1.0, 1.0]]);
    let p = rig.positions(&state(1.0, 8, 8, 0.0));
    assert_eq!(p[1], [1.0, 0.5, 1.0]);
    // Shape 2 → key 2 → frame 1 (the open mouth) on top of the expression.
    let p = rig.positions(&state(0.0, 8, 2, 1.0));
    assert!((p[0][1] - (-0.1)).abs() < 1e-6);
    // An unknown set falls back to the normal shapes.
    let mut s = state(0.0, 2, 2, 0.0);
    s.lips = "speechodd".into();
    assert!((rig.positions(&s)[0][1] - (-0.1)).abs() < 1e-6);
}
