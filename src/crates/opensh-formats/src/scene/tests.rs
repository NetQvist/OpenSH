use super::*;
use crate::container::SIGNATURE;
use crate::container::tests::push;

pub(crate) fn le32(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

pub(crate) fn id(v: u64) -> [u8; 8] {
    v.to_le_bytes()
}

pub(crate) fn f(v: f32) -> [u8; 4] {
    v.to_le_bytes()
}

/// A one-triangle mesh with a TMAP channel 2.
pub(crate) fn mesh_payload() -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&id(0x10));
    p.push(4);
    p.extend_from_slice(&le32(3));
    for v in [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for c in v {
            p.extend_from_slice(&f(c));
        }
    }
    p.extend_from_slice(&le32(1));
    for i in [0u16, 1, 2, 0, 1, 2] {
        p.extend_from_slice(&i.to_le_bytes());
    }
    p.push(0);
    p.extend_from_slice(&le32(3));
    for uv in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]] {
        for c in uv {
            p.extend_from_slice(&f(c));
        }
    }
    p.extend_from_slice(b"TMAP");
    p.push(1);
    p.push(2);
    for i in [2u16, 1, 0] {
        p.extend_from_slice(&i.to_le_bytes());
    }
    p
}

pub(crate) fn material_payload(name: &str) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&id(0x20));
    p.extend_from_slice(&[255, 95, 95, 95, 0, 0xE5, 0xE5, 0xE5, 38, 25, 0, 0]);
    p.extend_from_slice(&le32(0x8002));
    p.extend_from_slice(&le32(4));
    p.extend_from_slice(&le32(0xABCD));
    p.extend_from_slice(&le32(0));
    p.extend_from_slice(name.as_bytes());
    p.push(0);
    p
}

pub(crate) fn node_payload(node: u64, parent: u64, mesh: u64, materials: &[u64]) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&id(node));
    p.extend_from_slice(&id(parent));
    p.extend_from_slice(&id(mesh));
    p.extend_from_slice(&[0, 1]);
    for c in [1.0, 2.0, 3.0, 0.0, 0.5, 0.0] {
        p.extend_from_slice(&f(c));
    }
    p.extend_from_slice(&le32(materials.len() as u32));
    if materials.is_empty() {
        p.extend_from_slice(&id(0));
    }
    for m in materials {
        p.extend_from_slice(&id(*m));
    }
    p.extend_from_slice(&le32(0));
    p
}

pub(crate) fn name_payload(obj: u64, name: &str) -> Vec<u8> {
    let mut p = id(obj).to_vec();
    p.extend_from_slice(name.as_bytes());
    p.push(0);
    p
}

#[test]
fn parses_synthetic_scene() {
    let mut file = Vec::new();
    push(&mut file, SIGNATURE, 2, &[]);
    push(&mut file, kind::MARKER, 0, &[]);
    push(&mut file, kind::MESH, 101, &mesh_payload());
    push(&mut file, kind::MATERIAL, 0, &material_payload("hull.tga"));
    push(&mut file, kind::TEXTURE, 0, b"TGA!");
    push(&mut file, kind::NAME, 0, &name_payload(0x20, "HullMat"));
    push(
        &mut file,
        kind::NODE,
        100,
        &node_payload(0x30, 0, 0x10, &[0x20]),
    );
    push(&mut file, kind::NAME, 0, &name_payload(0x30, "Hull"));
    push(
        &mut file,
        kind::NODE,
        100,
        &node_payload(0x31, 0x30, 0, &[]),
    );
    let mut light = node_payload(0x32, 0x30, 0, &[]);
    light.extend_from_slice(&le32(2));
    light.extend_from_slice(&[1, 2, 3, 4]);
    light.extend_from_slice(&f(1.5));
    light.extend_from_slice(&f(20.0));
    push(&mut file, kind::NODE, 2, &light);
    let mut ctl = id(0x40).to_vec();
    ctl.extend_from_slice(&id(0x30));
    ctl.push(0);
    ctl.extend_from_slice(b"WaterReflection\0");
    push(&mut file, kind::CONTROLLER, 0xFFFF_FFFF, &ctl);
    let mut data = id(0x40).to_vec();
    data.extend_from_slice(&[0; 8]);
    data.extend_from_slice(&[7, 7]);
    push(&mut file, kind::CONTROLLER_DATA, 0, &data);
    push(&mut file, 999, 0, &[1, 2, 3]);
    push(&mut file, kind::MARKER, 1, &[]);
    let mut cam = Vec::new();
    for c in [1.0, 2.0, 3.0, 0.1, 0.2, 0.0] {
        cam.extend_from_slice(&f(c));
    }
    push(&mut file, kind::CAMERA, 0, &cam);

    let s = Scene::parse(&file).unwrap();
    assert_eq!(s.variant, 2);
    let mesh = s.mesh(ObjectId(0x10)).unwrap();
    assert_eq!(mesh.positions.len(), 3);
    assert_eq!(mesh.faces[0].uvs, [0, 1, 2]);
    assert_eq!(mesh.uv_channels[0].channel, 2);
    assert_eq!(mesh.uv_channels[0].faces[0], [2, 1, 0]);
    let mat = s.material(ObjectId(0x20)).unwrap();
    assert_eq!(mat.diffuse, [95, 95, 95]);
    assert!(mat.alpha_is_gloss() && !mat.alpha_cutout());
    let holes = |texture_flags: u32, opacity: u8| {
        Material {
            texture_flags,
            opacity,
            ..mat.clone()
        }
        .alpha_cutout()
    };
    // Colour keyed: always. Two-sided and blended: unless the alpha is a gloss mask. A
    // two-sided solid surface: never.
    assert!(holes(0x25a, 255) && holes(0x258, 255) && holes(0x825a, 255));
    assert!(holes(0x51f, 255) && holes(0x21a, 128) && !holes(0x851f, 255));
    assert!(!holes(0x21a, 255) && !holes(0x51d, 255));
    let tex = mat.texture.as_ref().unwrap();
    assert_eq!(tex.name, "hull.tga");
    assert_eq!(tex.embedded.as_deref(), Some(&b"TGA!"[..]));
    let hull = s.node_by_name("HULL").unwrap();
    assert_eq!(hull.translation, [1.0, 2.0, 3.0]);
    assert_eq!(hull.materials, [ObjectId(0x20)]);
    assert_eq!(s.roots().count(), 1);
    assert_eq!(s.children(ObjectId(0x30)).count(), 2);
    assert!(s.node(ObjectId(0x31)).unwrap().materials.is_empty());
    match s.node(ObjectId(0x32)).unwrap().kind {
        NodeKind::Light(l) => assert_eq!(l.range, Some(20.0)),
        ref k => panic!("expected light, got {k:?}"),
    }
    assert_eq!(s.controllers[0].class, "WaterReflection");
    assert_eq!(s.controllers[0].data[0].body, [7, 7]);
    assert_eq!(s.camera.unwrap()[0], 1.0);
    assert_eq!(s.warnings.len(), 1); // the unknown type 999

    // The names alone, the same as the whole parse's.
    let names = Scene::parse_names(&file).unwrap();
    assert_eq!(names.names, s.names);
    assert!(names.nodes.is_empty() && names.meshes.is_empty());
    assert_eq!(names.name(ObjectId(0x30)), Some("Hull"));
}

#[test]
fn rejects_malformed_known_records() {
    let mut file = Vec::new();
    push(&mut file, SIGNATURE, 2, &[]);
    let mut m = mesh_payload();
    m.extend_from_slice(b"XXXX");
    push(&mut file, kind::MESH, 101, &m);
    assert!(Scene::parse(&file).is_err());

    let mut file = Vec::new();
    push(&mut file, SIGNATURE, 2, &[]);
    let mut n = name_payload(1, "a");
    n.push(5);
    push(&mut file, kind::NAME, 0, &n);
    assert!(Scene::parse(&file).is_err());
}
