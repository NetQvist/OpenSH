use super::*;

#[test]
fn muzzles_sit_at_the_barrel_tip() {
    use crate::model::{MeshAsset, ModelNode, Part};
    // A body 0.85 m up turned to face aft; its barrel hangs 0.3 m in front of the
    // trunnions and reaches 2.5 m forward of its own origin (half a metre behind it).
    let body = Mat4::from_rotation_translation(
        glam::Quat::from_rotation_y(std::f32::consts::PI),
        Vec3::new(0.0, 0.85, -8.0),
    );
    let barrel_local = Mat4::from_translation(Vec3::new(0.0, 0.0, -0.3));
    let barrel_world = body * barrel_local;
    let mesh = Arc::new(MeshAsset {
        positions: vec![Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.0, 0.0, -2.5)],
        bounds: opensh_core::bounds::Aabb::new(Vec3::new(0.0, 0.0, -2.5), Vec3::new(0.0, 0.0, 0.5)),
        ..MeshAsset::default()
    });
    let node = |name: &str, parent, local| ModelNode {
        name: String::from(name),
        parent,
        local,
    };
    let model = Model {
        nodes: vec![
            node("body", None, body),
            node("barrel", Some(0), barrel_local),
        ],
        parts: vec![Part {
            name: "barrel".into(),
            node: 1,
            transform: barrel_world,
            mesh,
        }],
        ..Model::default()
    };
    let tip = muzzles_of(&model, 1, 0, &[]);
    assert_eq!(tip.len(), 1);
    // Aft: the tip lies 2.8 m behind the trunnions (+z).
    assert!(
        tip[0].abs_diff_eq(Vec3::new(0.0, 0.85, -8.0 + 2.8), 1e-5),
        "{}",
        tip[0]
    );
    // Two barrels side by side; an offset tens of metres long is not taken.
    let two = muzzles_of(
        &model,
        1,
        0,
        &[Vec3::new(-0.1, 0.0, 0.0), Vec3::new(0.0, -23.0, 0.0)],
    );
    assert!(
        two[0].abs_diff_eq(Vec3::new(0.1, 0.85, -5.2), 1e-5),
        "{}",
        two[0]
    );
    assert!(two[1].abs_diff_eq(tip[0], 1e-5), "{}", two[1]);
    // No geometry (a gun dummy): the node's origin.
    let bare = Model {
        parts: Vec::new(),
        ..model
    };
    let origin = muzzles_of(&bare, 1, 0, &[]);
    assert!(
        origin[0].abs_diff_eq(Vec3::new(0.0, 0.85, -7.7), 1e-5),
        "{}",
        origin[0]
    );
}

const EQP: &str = "[Equipment 1]\r\nNodeName=B01\r\nLinkName=GunA\r\n\
    StartDate=19380101\r\nEndDate=19421231\r\n\
    [Equipment 2]\r\nNodeName=B01\r\nLinkName=GunB\r\nStartDate=19430101\r\nEndDate=19451231\r\n\
    [Equipment 3]\r\nNodeName=Z01\r\nLinkName=data/objects/Tower_1\r\n\
    [Equipment 4]\r\nNodeName=Z01\r\nLinkName=data/objects/Tower_2\r\nLoadout=Late\r\n\
    [Equipment 5]\r\nNodeName=M01\r\nLinkName=NULL\r\n";

fn links(options: &UnitOptions) -> Vec<String> {
    select_equipment(EQP.as_bytes(), options)
        .into_iter()
        .map(|e| format!("{}={}", e.node, e.link))
        .collect()
}

#[test]
fn dates_and_loadouts() {
    let early = UnitOptions {
        date: Some(19410601),
        ..UnitOptions::default()
    };
    assert_eq!(links(&early), ["B01=GunA", "Z01=data/objects/Tower_1"]);
    let late = UnitOptions {
        date: Some(19440101),
        loadout: Some("late".into()),
        ..UnitOptions::default()
    };
    assert_eq!(links(&late), ["B01=GunB", "Z01=data/objects/Tower_2"]);
    // No date: the last entry per node wins.
    assert_eq!(
        links(&UnitOptions::default()),
        ["B01=GunB", "Z01=data/objects/Tower_1"]
    );
}

#[test]
fn fitted_entries_replace_the_dated_ones() {
    let entry = |node: &str, link: &str| EquipmentEntry {
        node: node.into(),
        link: link.into(),
    };
    let fitted = UnitOptions {
        date: Some(19410601),
        fitted: vec![
            entry("Z01", "data/objects/Tower_2"),
            entry("B01", "NULL"),
            entry("S02", "Quad"),
        ],
        ..UnitOptions::default()
    };
    assert_eq!(links(&fitted), ["Z01=data/objects/Tower_2", "S02=Quad"]);
}
