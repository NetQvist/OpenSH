use super::*;

/// `u32 len` + content.
pub(crate) fn item(content: &[u8]) -> Vec<u8> {
    let mut v = (content.len() as u32).to_le_bytes().to_vec();
    v.extend_from_slice(content);
    v
}

/// A named property item.
pub(crate) fn prop(name: &str, value: &[u8]) -> Vec<u8> {
    let mut c = name.as_bytes().to_vec();
    c.push(0);
    c.extend_from_slice(value);
    item(&c)
}

/// A whole type-6 body (after the 16 common bytes) for `class` with these properties.
pub(crate) fn body(class: &str, props: &[Vec<u8>]) -> Vec<u8> {
    let mut inner = class.as_bytes().to_vec();
    inner.push(0);
    for p in props {
        inner.extend_from_slice(p);
    }
    item(&item(&inner))
}

fn f(v: f32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

#[test]
fn strict_axis_rotation() {
    let angles = [prop("Min", &f(-30.0)), prop("Max", &f(45.0))].concat();
    let b = body(
        "AxisRotation",
        &[
            prop("RotationSpeed", &f(120.0)),
            prop("Angles", &angles),
            prop("Axe", &1i32.to_le_bytes()),
        ],
    );
    let t = decode_tree("AxisRotation", &b).unwrap();
    assert!(t.is_strict(), "{:?}", t.diagnostics);
    assert_eq!(t.class, "AxisRotation");
    assert_eq!(t.get("RotationSpeed").unwrap().as_f32(), Some(120.0));
    assert_eq!(t.get("Angles.Max").unwrap().as_f32(), Some(45.0));
    assert_eq!(t.get("Axe"), Some(&Value::Int(1)));
}

#[test]
fn arrays_lists_strings_and_alternatives() {
    // ParticleGenerator: BitmapParticles[].Name is `char[16] / string`, Color a list of
    // (f32, rgba) keys, EmissionArea f32[2].
    let mut name16 = b"smoke\0garbage\0\0\0".to_vec();
    name16.truncate(16);
    let color = [
        item(&[f(0.0), 0x8080_8000u32.to_le_bytes().to_vec()].concat()),
        item(&[f(1.0), 0xffff_ff00u32.to_le_bytes().to_vec()].concat()),
    ]
    .concat();
    let elem0 = [prop("Name", &name16), prop("Color", &color)].concat();
    let elem1 = prop("Name", b"Fog\0");
    let parts = [item(&elem0), item(&elem1)].concat();
    let b = body(
        "ParticleGenerator",
        &[
            prop("EmissionArea", &[f(1.0), f(90.0)].concat()),
            prop("BitmapParticles", &parts),
        ],
    );
    let t = decode_tree("ParticleGenerator", &b).unwrap();
    assert!(t.is_strict(), "{:?}", t.diagnostics);
    assert_eq!(t.get("EmissionArea").unwrap().as_vec2(), Some([1.0, 90.0]));
    let ps = t.get("BitmapParticles").unwrap().as_array().unwrap();
    assert_eq!(ps[0].get("Name").unwrap().as_str(), Some("smoke"));
    assert_eq!(ps[1].get("Name").unwrap().as_str(), Some("Fog"));
    let keys = ps[0].get("Color").unwrap().as_array().unwrap();
    assert_eq!(
        keys[1],
        Value::Tuple(vec![Value::Float(1.0), Value::Rgba(Rgba(0xffff_ff00))])
    );

    // List of strings with a one-byte empty element.
    let objs = [item(b"rudder\0"), item(b"\0")].concat();
    let rudders = prop("Objects", &objs);
    let b = body("unit_Ship", &[prop("Rudders", &rudders)]);
    let t = decode_tree("unit_Ship", &b).unwrap();
    assert!(t.is_strict(), "{:?}", t.diagnostics);
    let l: Vec<&str> = t
        .get("Rudders.Objects")
        .unwrap()
        .as_strings()
        .unwrap()
        .collect();
    assert_eq!(l, ["rudder", ""]);
}

#[test]
fn deviations_are_diagnosed_not_fatal() {
    let b = body(
        "AxisRotation",
        &[
            prop("RotationSpeed", &[1, 2]), // size mismatch
            prop("Bogus", &f(1.0)),         // unknown property
            prop("Angles", &[9, 9, 9]),     // not a struct
        ],
    );
    let t = decode_tree("AxisRotation", &b).unwrap();
    let kinds: Vec<_> = t
        .diagnostics
        .iter()
        .map(|d| (&d.path[..], &d.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            (
                "RotationSpeed",
                &DiagnosticKind::SizeMismatch {
                    expected: Some(4),
                    found: 2
                }
            ),
            ("Bogus", &DiagnosticKind::UnknownProperty),
            ("Angles", &DiagnosticKind::NotAStruct),
        ]
    );
    assert_eq!(t.get("RotationSpeed"), Some(&Value::Raw(vec![1, 2])));
    assert_eq!(t.get("Angles"), Some(&Value::Raw(vec![9, 9, 9])));
    assert_eq!(t.diagnostics[0].offset, 8 + 13 + 4 + 14);
}

#[test]
fn unknown_class_is_heuristic() {
    let inner = [prop("A", &f(1.0)), prop("B", b"text\0")].concat();
    let b = body(
        "NoSuchClass",
        &[
            prop("S", &inner),
            prop("L", &[item(b"ab\0"), item(&f(2.0))].concat()),
        ],
    );
    let t = decode_tree("NoSuchClass", &b).unwrap();
    assert_eq!(t.diagnostics[0].kind, DiagnosticKind::UnknownClass);
    assert_eq!(t.get("S.A"), Some(&Value::Raw(f(1.0))));
    assert_eq!(t.get("S.B").unwrap().as_str(), Some("text"));
    assert!(matches!(t.get("L"), Some(Value::Array(v)) if v.len() == 2));

    // Class header differs from the type-10 name.
    let t = decode_tree("Caustics", &body("Other", &[])).unwrap();
    assert!(
        matches!(&t.diagnostics[0].kind, DiagnosticKind::ClassMismatch { header } if header == "Other")
    );
}

#[test]
fn framing_and_garbage() {
    assert!(decode_tree("C", &[]).is_none());
    assert!(decode_tree("C", &[1, 0, 0, 0]).is_none());
    let mut b = body("Caustics", &[prop("FPS", &f(5.0))]);
    b.push(0);
    assert!(decode_tree("Caustics", &b).is_none());
    // Deeply nested garbage never overflows the stack.
    let mut v = b"x\0".to_vec();
    for _ in 0..200 {
        v = item(&v);
    }
    let t = decode_tree("Nope", &body("Nope", &[prop("D", &v)])).unwrap();
    assert!(!t.is_strict());
}

/// `body` with its total (`L0`) and inner length (`L1`) both raised by `over` bytes, the
/// records left as they are (a gun block that declares more than its chunk holds).
fn overrun(mut b: Vec<u8>, over: u32) -> Vec<u8> {
    for at in [0, 4] {
        let v = u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) + over;
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    b
}

fn cannon() -> Vec<u8> {
    body(
        "wpn_Cannon",
        &[
            prop("type", &1i32.to_le_bytes()),
            prop("shell_speed", &f(835.0)),
            prop("clip_size", &1000i32.to_le_bytes()),
        ],
    )
}

#[test]
fn a_total_two_bytes_past_its_chunk_is_bounded_by_the_chunk() {
    let strict = decode_tree("wpn_Cannon", &cannon()).unwrap();
    assert!(strict.is_strict(), "{:?}", strict.diagnostics);
    for over in [1, 2] {
        let b = overrun(cannon(), over);
        let t = decode_tree("wpn_Cannon", &b).unwrap();
        // One diagnostic naming the declared and the present total; the records decode.
        assert_eq!(
            t.diagnostics,
            [Diagnostic {
                path: String::new(),
                offset: 0,
                kind: DiagnosticKind::BadFraming {
                    declared: b.len() - 4 + over as usize,
                    actual: b.len() - 4,
                },
            }]
        );
        assert_eq!(t.properties, strict.properties);
        assert_eq!(t.get("shell_speed").unwrap().as_f32(), Some(835.0));
    }
    // Only the total over, the inner length right: still the one diagnostic.
    let mut b = cannon();
    let l0 = u32::from_le_bytes(b[0..4].try_into().unwrap()) + 2;
    b[0..4].copy_from_slice(&l0.to_le_bytes());
    let t = decode_tree("wpn_Cannon", &b).unwrap();
    assert_eq!(t.diagnostics.len(), 1, "{:?}", t.diagnostics);
}

#[test]
fn a_larger_overrun_or_a_record_past_the_chunk_is_refused() {
    assert!(decode_tree("wpn_Cannon", &overrun(cannon(), 3)).is_none());
    assert!(decode_tree("wpn_Cannon", &overrun(cannon(), 200)).is_none());
    // Two bytes over, but the last record declares more than the chunk holds.
    let mut b = cannon();
    let last = b.len() - (4 + "clip_size".len() + 1 + 4);
    let len = u32::from_le_bytes(b[last..last + 4].try_into().unwrap()) + 2;
    b[last..last + 4].copy_from_slice(&len.to_le_bytes());
    assert!(decode_tree("wpn_Cannon", &overrun(b, 2)).is_none());
    // A stray byte after the records, the total two bytes past the chunk.
    let mut b = cannon();
    b.push(7);
    assert!(decode_tree("wpn_Cannon", &overrun(b, 3)).is_none());
}
