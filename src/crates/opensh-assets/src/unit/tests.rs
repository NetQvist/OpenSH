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
fn equipment_changes_only_on_its_days() {
    let days = equipment_days(EQP.as_bytes());
    assert_eq!(days, [19380101, 19421232, 19430101, 19451232]);
    let on = |date| {
        links(&UnitOptions {
            date: Some(date),
            ..UnitOptions::default()
        })
    };
    for (first, inside) in [(19380101, 19410601), (19430101, 19451231)] {
        assert_eq!(on(first), on(inside));
    }
    assert_ne!(on(19421231), on(19430101));
}

#[test]
fn an_entry_fills_every_free_mount_of_its_name() {
    let mount = |name: &str, node| MountPoint {
        name: name.into(),
        node,
        transform: Mat4::IDENTITY,
    };
    let mounts = [
        mount("cfg#M01_Hull", 1),
        mount("cfg#M01_Hull", 2),
        mount("cfg#m01", 3),
        mount("cfg#M011_Hull", 4),
        mount("cfg#S01_Hull", 5),
    ];
    // Both repeated mounts and the exact name; not a longer id, not another node.
    assert_eq!(free_mounts(&mounts, &[], "M01"), [0, 1, 2]);
    // A mount filled once is not filled again.
    assert_eq!(free_mounts(&mounts, &[1], "m01"), [0, 2]);
    assert!(free_mounts(&mounts, &[0, 1, 2], "M01").is_empty());
}

#[test]
fn the_mount_count_follows_the_mount_rule() {
    use opensh_formats::container::ObjectId;
    use opensh_formats::scene::{Node, NodeKind, Scene};
    let mut scene = Scene::default();
    for (i, name) in [
        "cfg#M01_A",
        "cfg#m01_B",
        "cfg#M01",
        "cfg#M011_A",
        "cfg#S01_A",
        "M01_x",
    ]
    .into_iter()
    .enumerate()
    {
        let id = ObjectId(i as u64 + 1);
        scene.nodes.push(Node {
            id,
            sub: 100,
            parent: ObjectId::NONE,
            mesh: ObjectId::NONE,
            flags: 0,
            visible: true,
            translation: [0.0; 3],
            rotation: [0.0; 3],
            materials: Vec::new(),
            vertex_colors: Vec::new(),
            kind: NodeKind::Plain,
        });
        scene.names.insert(id, name.into());
    }
    assert_eq!(mount_count(&scene, "M01"), 3);
    assert_eq!(mount_count(&scene, "S01"), 1);
    assert_eq!(mount_count(&scene, "Z01"), 0);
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
