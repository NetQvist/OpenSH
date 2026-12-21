use super::*;
use opensh_assets::{ModelNode, Turret};
use std::f64::consts::PI;
use std::sync::Arc;

fn node(name: &str, parent: Option<usize>, local: Mat4) -> ModelNode {
    ModelNode {
        name: name.into(),
        parent,
        local,
    }
}

/// A gun facing aft (its slot turned half round) 2 m to starboard: root, training
/// node, body with a camera 1 m behind the pivot (forward of it as the gun faces).
fn aft_gun() -> Model {
    Model {
        nodes: vec![
            node(
                "cfg#A01",
                None,
                Mat4::from_rotation_translation(
                    glam::Quat::from_rotation_y(std::f32::consts::PI),
                    Vec3::new(2.0, 5.0, 0.0),
                ),
            ),
            node("Gun_Rotation", Some(0), Mat4::IDENTITY),
            node("Gun_Body", Some(1), Mat4::from_translation(Vec3::Y)),
            node(
                "DMY_Gun_Camera",
                Some(2),
                Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0)),
            ),
            node("Other", Some(0), Mat4::IDENTITY),
        ],
        turrets: vec![Turret {
            name: "Gun".into(),
            root: 0,
            train: 1,
            barrel: Some(2),
            traverse: (0.0, 360.0),
            traverse_speed: 90.0,
            elevation: (-10.0, 75.0),
            elevation_speed: 45.0,
            muzzles: Vec::new(),
            fire: 2,
            muzzle_offsets: Vec::new(),
            wreck: None,
        }],
        ..Model::default()
    }
}

#[test]
fn rigs_rest_aft_and_lay_on_a_bearing() {
    let rig = &GunRig::of(&aft_gun(), &[])[0];
    assert_eq!(rig.train_nodes, 1..4);
    assert_eq!(rig.barrel_nodes, 2..4);
    // At rest it faces aft (model space), straight ahead of its turned slot.
    assert!(rig.rest_yaw.abs() < 1e-5, "{}", rig.rest_yaw);
    assert!((bearing_elevation(rig.bore).0 - PI).abs() < 1e-5);
    assert!(rig.arc.is_none());
    // Aft and level: no lay; abeam to starboard: a quarter turn back (anticlockwise).
    let lay = rig.lay_for(PI, 0.0);
    assert!(lay.train.abs() < 1e-6 && lay.elevation.abs() < 1e-6);
    let lay = rig.lay_for(0.5 * PI, 2.0);
    assert!((lay.train + 0.5 * PI).abs() < 1e-6);
    assert!((lay.elevation - 75f64.to_radians()).abs() < 1e-6);
}

#[test]
fn the_camera_rides_with_the_gun() {
    let model = aft_gun();
    let rig = &GunRig::of(&model, &[])[0];
    let world = opensh_fxdata::sinking::node_transforms(&model);
    let cam = world[3].transform_point3(Vec3::ZERO);
    // At rest the gun looks aft; the camera 1 m behind the pivot sits forward of it.
    assert!(cam.abs_diff_eq(Vec3::new(2.0, 6.0, -1.0), 1e-5), "{cam}");
    // Trained to starboard (from aft: 90° anticlockwise): the camera swings inboard.
    let lay = rig.lay_for(0.5 * PI, 0.0);
    let m = rig.transform_of(3, lay).unwrap();
    let p = m.transform_point3(cam);
    assert!(p.abs_diff_eq(Vec3::new(1.0, 6.0, 0.0), 1e-5), "{p}");
    // Elevated: the camera behind the trunnion drops.
    let up = rig
        .transform_of(
            3,
            Lay {
                train: 0.0,
                elevation: 0.3,
                ..Lay::default()
            },
        )
        .unwrap();
    assert!(up.transform_point3(cam).y < cam.y);
    // Nodes off the gun do not move.
    assert!(rig.transform_of(4, lay).is_none());
}

/// A deck gun as on the VIIC's casing, 8 m forward of the tower (at z = 0): slot on the
/// deck facing the bow, training node, elevating body 0.85 m up, the barrel's tip
/// 2.75 m forward of the trunnions; a flak mount on the tower behind it.
fn deck_gun_and_flak() -> Model {
    let slot = Vec3::new(0.0, 1.75, -8.05);
    Model {
        nodes: vec![
            node("cfg#M01", None, Mat4::from_translation(slot)),
            node("Deck_Rotation", Some(0), Mat4::IDENTITY),
            node("Deck_Body", Some(1), Mat4::from_translation(0.85 * Vec3::Y)),
            node(
                "cfg#F01",
                None,
                Mat4::from_translation(Vec3::new(0.0, 3.8, 1.3)),
            ),
            node("Flak_Rotation", Some(3), Mat4::IDENTITY),
        ],
        turrets: vec![
            Turret {
                name: "88mm_Deck".into(),
                root: 0,
                train: 1,
                barrel: Some(2),
                traverse: (0.0, 360.0),
                traverse_speed: 10.0,
                elevation: (-10.0, 30.0),
                elevation_speed: 10.0,
                muzzles: vec![slot + Vec3::new(0.0, 0.85, -2.75)],
                fire: 2,
                muzzle_offsets: Vec::new(),
                wreck: None,
            },
            Turret {
                name: "20mm_Flak".into(),
                root: 3,
                train: 4,
                barrel: None,
                traverse: (0.0, 360.0),
                traverse_speed: 30.0,
                elevation: (-10.0, 90.0),
                elevation_speed: 30.0,
                muzzles: vec![Vec3::new(-0.1, 3.8, 0.3), Vec3::new(0.1, 3.8, 0.3)],
                fire: 4,
                muzzle_offsets: Vec::new(),
                wreck: None,
            },
        ],
        ..Model::default()
    }
}

#[test]
fn the_deck_gun_fires_from_its_barrel_tip_forward_of_the_tower() {
    let rigs = GunRig::of(&deck_gun_and_flak(), &[]);
    // The simulation lists the flak first: its mount 1 is the deck gun's rig 0.
    let gun = |name: &str| MountTarget {
        unit: UnitId(3),
        gun: Arc::new(GunParams {
            name: name.into(),
            ..GunParams::stand_in_deck_gun()
        }),
        target: None,
        wrecked: false,
        limits: None,
    };
    let targets = [gun("20mm_flak"), gun("88mm_Deck")];
    assert_eq!(mount_rig(&rigs, &targets, UnitId(3), 1), Some(0));
    assert_eq!(mount_rig(&rigs, &targets, UnitId(3), 0), Some(1));
    assert_eq!(mount_rig(&rigs, &targets, UnitId(4), 0), None);
    let pose = UnitPose {
        id: UnitId(3),
        position: DVec3::new(100.0, 0.0, 200.0),
        heading: 0.5 * PI,
        pitch: 0.0,
        roll: 0.0,
    };
    let at = |lay: Lay| {
        let (p, d) = rigs[0].muzzle(lay, 0).unwrap();
        let turn = pose_rotation(pose.heading, pose.pitch, pose.roll);
        (pose_point(&pose, p), (turn * d).as_dvec3())
    };
    let near = |a: DVec3, b: DVec3| a.abs_diff_eq(b, 1e-4);
    // At rest, heading east: 10.8 m ahead of the boat's centre (the tower), 2.6 m up,
    // the bore along the bow.
    let (p, d) = at(Lay::default());
    assert!(near(p, DVec3::new(110.8, 2.6, 200.0)), "{p}");
    assert!(near(d, DVec3::X), "{d}");
    // Trained abeam to starboard: the tip swings 2.75 m to the boat's right, south.
    let (p, _) = at(rigs[0].lay_for(0.5 * PI, 0.0));
    assert!(near(p, DVec3::new(108.05, 2.6, 202.75)), "{p}");
    // Elevated 30°: the tip rises about the trunnions.
    let (p, d) = at(rigs[0].lay_for(0.0, 30f64.to_radians()));
    let (s, c) = 30f64.to_radians().sin_cos();
    assert!(
        near(p, DVec3::new(108.05 + 2.75 * c, 2.6 + 2.75 * s, 200.0)),
        "{p}"
    );
    assert!((d.y - s).abs() < 1e-5, "{d}");
    // The flak's two barrels fire in turn.
    let a = rigs[1].muzzle(Lay::default(), 0).unwrap().0;
    let b = rigs[1].muzzle(Lay::default(), 1).unwrap().0;
    assert!((a.x + 0.1).abs() < 1e-6 && (b.x - 0.1).abs() < 1e-6);
    assert_eq!(rigs[1].muzzle(Lay::default(), 2).unwrap().0, a);
}

#[test]
fn a_land_site_lays_its_gun_on_the_boat_and_fires_from_the_tip() {
    let rigs = GunRig::of(&deck_gun_and_flak(), &[]);
    let gun = Arc::new(GunParams {
        name: "88mm_Deck".into(),
        ..GunParams::stand_in_deck_gun()
    });
    let mounts = [SiteMount {
        site: 4,
        gun: gun.clone(),
        target: Some(UnitId(0)),
    }];
    assert_eq!(site_rig(&rigs, &mounts, 4, 0), Some(0));
    assert_eq!(site_rig(&rigs, &mounts, 5, 0), None);
    // A site facing north on a 20 m cliff, the boat 3 km due east.
    let site = LandSiteView {
        site: 4,
        position: DVec3::new(0.0, 20.0, 0.0),
        ..LandSiteView::default()
    };
    let pose = site_pose(&site);
    let boat = UnitPose {
        id: UnitId(0),
        position: DVec3::new(3000.0, 0.0, 0.0),
        heading: 0.0,
        pitch: 0.0,
        roll: 0.0,
    };
    let input = AimInput {
        units: &[],
        poses: &[],
        targets: &[],
        player: None,
        sim_seconds: None,
        wall_seconds: None,
        time: 0.0,
        sites: &[],
        site_mounts: &[],
    };
    let mut lays = Vec::new();
    lay_rigs(
        &rigs,
        &mut lays,
        (&mut Vec::new(), &mut Vec::new(), &mut Vec::new()),
        &pose,
        &[(
            &*gun,
            Some((boat, false)),
            false,
            None,
            MountMotion::default(),
        )],
        None,
        &input,
    );
    let (p, d) = posed_muzzle(&rigs[0], lays[0], 0, &pose).unwrap();
    // Trained abeam to the east (from the mount, a few metres off the site's origin: a
    // few milliradians of bearing), elevated by the range table, the tip on the cliff.
    assert!(d.x > 0.9 && d.z.abs() < 5e-3 && d.y > 0.0, "{d}");
    assert!((p.y - 22.6).abs() < 0.5, "{p}");
    // The flak, with no mount of its name, stays at rest.
    assert_eq!(lays[1], Lay::default());
}

#[test]
fn a_mount_on_a_sloping_deck_lays_where_it_is_told() {
    // The deck gun's slot pitched 5° bow-down (the sheer): it trains about its own
    // tilted axis, so the lay makes up for the slope.
    let mut model = deck_gun_and_flak();
    model.nodes[0].local = Mat4::from_translation(Vec3::new(0.0, 1.75, -8.05))
        * Mat4::from_rotation_x(-5f32.to_radians());
    let rig = &GunRig::of(&model, &[])[0];
    for (bearing, elevation) in [(0.0, 0.0), (PI, 0.0), (0.5 * PI, 0.3), (4.0, 0.1)] {
        let (_, dir) = rig.muzzle(rig.lay_for(bearing, elevation), 0).unwrap();
        let (b, e) = bearing_elevation(dir);
        assert!(wrap(b - bearing).abs() < 1e-4, "{bearing}: {b}");
        assert!((e - elevation).abs() < 1e-4, "{elevation}: {e}");
    }
}

#[test]
fn slewing_keeps_to_the_speeds_and_the_short_way() {
    let rig = &GunRig::of(&aft_gun(), &[])[0];
    let from = Lay {
        train: 170f64.to_radians(),
        elevation: 0.0,
        ..Lay::default()
    };
    let to = Lay {
        train: -170f64.to_radians(),
        elevation: 1.0,
        ..Lay::default()
    };
    let one = rig.slew(from, to, Some(0.1));
    // 9° of training (90°/s) across ±180°, 4.5° of elevation.
    assert!(
        (one.train - 179f64.to_radians()).abs() < 1e-9,
        "{}",
        one.train
    );
    assert!((one.elevation - 4.5f64.to_radians()).abs() < 1e-9);
    assert_eq!(rig.slew(from, to, None), to);
}

#[test]
fn limited_arcs_clamp_to_the_nearer_edge() {
    let mut model = aft_gun();
    model.turrets[0].traverse = (30.0, 330.0);
    model.nodes[0].local = Mat4::IDENTITY;
    let rig = &GunRig::of(&model, &[])[0];
    assert!(rig.rest_yaw.abs() < 1e-6 || (rig.rest_yaw - TAU).abs() < 1e-6);
    let lay = rig.lay_for(10f64.to_radians(), 0.0);
    assert!((lay.train - 30f64.to_radians()).abs() < 1e-6);
    let lay = rig.lay_for(-10f64.to_radians(), 0.0);
    assert!((wrap(lay.train) - wrap(330f64.to_radians())).abs() < 1e-6);
}

#[test]
fn a_sector_through_the_bow_is_drawn_inside_and_never_swapped() {
    // A director that may not train aft: 210..150 is the forward sector (the pair was once
    // sorted into the aft one, 150..210).
    let mut model = aft_gun();
    model.turrets[0].traverse = (210.0, 150.0);
    model.nodes[0].local = Mat4::IDENTITY;
    let rig = &GunRig::of(&model, &[])[0];
    let inside = |deg: f64| {
        let d = deg.rem_euclid(360.0);
        d >= 210.0 || d <= 150.0
    };
    // Forward and abeam are held as asked; aft is held at the nearer edge.
    for want in [0.0_f64, 100.0, 215.0, 300.0] {
        let b = (rig.rest_yaw + rig.lay_for(want.to_radians(), 0.0).train).to_degrees();
        assert!(
            (b - want)
                .rem_euclid(360.0)
                .min((want - b).rem_euclid(360.0))
                < 0.01,
            "{want} {b}"
        );
    }
    let b = (rig.rest_yaw + rig.lay_for(190f64.to_radians(), 0.0).train).to_degrees();
    assert!((b.rem_euclid(360.0) - 210.0).abs() < 0.01, "{b}");
    // Slewing from forward to 215 stays in the sector all the way.
    let (mut lay, to) = (Lay::default(), rig.lay_for(215f64.to_radians(), 0.0));
    for _ in 0..200 {
        lay = rig.slew(lay, to, Some(0.1));
        assert!(inside((rig.rest_yaw + lay.train).to_degrees()), "{lay:?}");
    }
}

#[test]
fn a_limited_mount_trains_round_a_dead_zone_it_would_cross() {
    use opensh_sim::guns::limits::MountLimits;
    let mut model = aft_gun();
    model.nodes[0].local = Mat4::IDENTITY;
    let rig = &GunRig::of(&model, &[])[0];
    // Dead from 80 to 100 degrees (a shadow needing 70 degrees of a 40-degree gun).
    let mut shadow = vec![-1.5707964_f32; 360];
    for s in &mut shadow[80..=100] {
        *s = 1.2;
    }
    let gun = GunParams::stand_in_ship_gun();
    let limits = MountLimits::new(&gun, Vec3::ZERO, &shadow);
    assert!(!limits.is_free() && !limits.open(90.0));
    let mut lay = rig.lay_for_in(60f64.to_radians(), 0.0, Some(&limits), rig.elevation);
    let to = rig.lay_for_in(120f64.to_radians(), 0.0, Some(&limits), rig.elevation);
    for _ in 0..1000 {
        lay = rig.slew_in(lay, to, Some(0.1), Some(&limits));
        let b = (rig.rest_yaw + lay.train).to_degrees().rem_euclid(360.0);
        assert!(!(80.5..99.5).contains(&b), "through the dead zone: {b}");
    }
    let b = (rig.rest_yaw + lay.train).to_degrees().rem_euclid(360.0);
    assert!((b - 120.0).abs() < 0.5, "{b}");
    // Asked to point into the zone it is held at the edge.
    let held = rig.lay_for_in(90f64.to_radians(), 0.0, Some(&limits), rig.elevation);
    let b = (rig.rest_yaw + held.train).to_degrees().rem_euclid(360.0);
    assert!(b <= 80.6 || b >= 99.4, "{b}");
}

#[test]
fn a_wrecked_guns_intact_model_vanishes_at_once() {
    assert_eq!(sunk_share(false), 0.0, "whole, or repaired: whole again");
    assert_eq!(sunk_share(true), 1.0);
}

#[test]
fn a_gun_without_a_wreck_drops_through_the_deck_and_is_removed() {
    // Falling from rest, at most 6 m/s (7.4 (A)).
    assert_eq!(fallen(0.0), 0.0);
    assert!((fallen(0.5) - 0.5 * 9.81 * 0.25).abs() < 1e-5);
    let (t1, t2) = (fallen(2.0), fallen(3.0));
    assert!((t2 - t1 - 6.0).abs() < 1e-4, "terminal speed {}", t2 - t1);
    // A rig 1.2 m deep to fall: its mount destroyed, it sinks over the steps, lay frozen.
    let mut rig = GunRig::of(&aft_gun(), &[]).remove(0);
    rig.drop_depth = 1.2;
    let gun = Arc::new(GunParams::stand_in_deck_gun());
    let pose = UnitPose {
        id: UnitId(0),
        position: DVec3::ZERO,
        heading: 0.0,
        pitch: 0.0,
        roll: 0.0,
    };
    let mut input = AimInput {
        units: &[],
        poses: &[],
        targets: &[],
        player: None,
        sim_seconds: Some(0.2),
        wall_seconds: None,
        time: 0.0,
        sites: &[],
        site_mounts: &[],
    };
    let (mut lays, mut sunk, mut fall, mut reloads) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut step = |destroyed: bool, input: &AimInput<'_>| {
        let mut rigs = [rig.clone()];
        rigs[0].name = gun.name.to_ascii_lowercase();
        let mounts = [(&*gun, None, destroyed, None, MountMotion::default())];
        let drops = (&mut sunk, &mut fall, &mut reloads);
        lay_rigs(&rigs, &mut lays, drops, &pose, &mounts, None, input);
        sunk[0]
    };
    assert_eq!(step(false, &input), 0.0);
    let (a, b) = (step(true, &input), step(true, &input));
    assert!(0.0 < a && a < b && b < 1.0, "{a} {b}");
    for _ in 0..10 {
        step(true, &input);
    }
    assert_eq!(step(true, &input), 1.0, "removed at the bottom");
    // Repaired: whole again.
    assert_eq!(step(false, &input), 0.0);
    // A still has it fallen already.
    input.sim_seconds = None;
    assert_eq!(step(true, &input), 1.0);
}

/// The deck gun of [`deck_gun_and_flak`] with a recoil of 0.4 m over 0.8 s and its loader's
/// reload clip on `DMY_Loader`.
fn recoiling_gun() -> GunParams {
    GunParams {
        name: "88mm_Deck".into(),
        recoil_dist: 0.4,
        recoil_time: 0.8,
        reload_anim: Some("DMY_Loader".into()),
        ..GunParams::stand_in_deck_gun()
    }
}

#[test]
fn the_recoil_runs_back_at_the_round_and_returns_over_the_recoil_time() {
    let gun = recoiling_gun();
    let shot = Some(Tick(100));
    let at = |time: f64| recoil_at(&gun, shot, time);
    let near = |r: Recoil, share: f64, back: f64| {
        (r.share - share).abs() < 1e-9 && (r.back - back).abs() < 1e-9
    };
    // The round at 5 s: back by the whole 0.4 m, half way home at 5.4 s, at rest from 5.8 s.
    assert!(near(at(5.0), 1.0, 0.4), "{:?}", at(5.0));
    assert!(near(at(5.4), 0.5, 0.2), "{:?}", at(5.4));
    assert_eq!(at(5.81), Recoil::default());
    assert_eq!(at(4.99), Recoil::default(), "not before the round");
    assert_eq!(recoil_at(&gun, None, 5.0), Recoil::default());
    let still = GunParams {
        recoil_time: 0.0,
        ..recoiling_gun()
    };
    assert_eq!(recoil_at(&still, shot, 5.0), Recoil::default());
}

/// On a synthetic mount laid by the snapshot's motion: at the round's tick the drawn
/// barrel stands back by `recoil_dist` along its bore (and kicked up), after the recoil
/// time it is at rest again; the lay, the muzzle and the station eyes never move with it.
/// The reload clip starts at the reload's end tick on the socket the gun names.
#[test]
fn a_laid_mount_recoils_from_its_round_and_starts_the_reload_clip_at_the_reload_end() {
    let rigs = [GunRig::of(&deck_gun_and_flak(), &[]).remove(0)];
    let gun = recoiling_gun();
    let pose = UnitPose {
        id: UnitId(0),
        position: DVec3::ZERO,
        heading: 0.0,
        pitch: 0.0,
        roll: 0.0,
    };
    let motion = MountMotion {
        shot: Some(Tick(200)),
        reloaded: Some(Tick(260)),
    };
    let (mut lays, mut sunk, mut fall, mut reloads) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut lay_at = |time: f64| {
        let input = AimInput {
            units: &[],
            poses: &[],
            targets: &[],
            player: None,
            sim_seconds: Some(0.05),
            wall_seconds: None,
            time,
            sites: &[],
            site_mounts: &[],
        };
        let mounts = [(&gun, None, false, None, motion)];
        let kept = (&mut sunk, &mut fall, &mut reloads);
        lay_rigs(&rigs, &mut lays, kept, &pose, &mounts, None, &input);
        (lays[0], reloads[0].clone())
    };
    let rig = &rigs[0];
    let tip = rig.muzzles[0];
    // At rest the gun points along the bow (−z); the round at tick 200 (10 s).
    let (lay, _) = lay_at(10.0);
    assert_eq!(
        (lay.train, lay.elevation),
        (0.0, 0.0),
        "the lay is untouched"
    );
    assert!((lay.recoil.back - 0.4).abs() < 1e-9 && (lay.recoil.share - 1.0).abs() < 1e-9);
    let (_, barrel) = rig.drawn_transforms(lay);
    let drawn = barrel.transform_point3(tip);
    // Kicked up 2.5° about the trunnions, then 0.4 m back along the kicked bore.
    let (s, c) = MOUNT_KICK_DEGREES.to_radians().sin_cos();
    let reach = 2.75 - 0.4;
    let want = tip + Vec3::new(0.0, (reach * s) as f32, (2.75 - reach * c) as f32);
    assert!(drawn.abs_diff_eq(want, 1e-4), "{drawn} {want}");
    assert_eq!(
        rig.muzzle(lay, 0),
        rig.muzzle(Lay::default(), 0),
        "flash at the lay"
    );
    // Drawn: the barrel's instances take the recoil, the training's do not.
    let (train, _) = rig.drawn_transforms(lay);
    assert_eq!(train, rig.transforms(lay).0);
    // After the recoil time it is back at rest.
    let (lay, _) = lay_at(10.8);
    assert_eq!(lay, Lay::default());
    assert_eq!(rig.drawn_transforms(lay), rig.transforms(Lay::default()));
    // The reload clip: none before the reload's end (13 s), from its start there.
    let (_, reload) = lay_at(12.0);
    assert_eq!(reload.node.as_deref(), Some("DMY_Loader"));
    assert_eq!(reload.seconds("dmy_loader", 12.0), None);
    assert_eq!(reload.seconds("dmy_loader", 13.0), Some(0.0));
    assert_eq!(reload.seconds("DMY_Loader", 14.5), Some(1.5));
    assert_eq!(reload.seconds("DMY_Gunner", 14.5), None, "another socket");
    let none = ReloadClip {
        node: None,
        at: Some(13.0),
    };
    assert_eq!(none.seconds("DMY_Loader", 14.5), None, "no reload clip");
}
