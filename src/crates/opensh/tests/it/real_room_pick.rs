//! The rooms' clickable objects on the stock, OAE and GWX data (`#[ignore]`, `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; each set skipped if unset).
//!
//! Every room of every boat type (`data/Interior`): each `.cam` `Focusable3DObj` with a
//! command, active at a fixed eye the player stands at (the command room's 3 and 4, the
//! radio room's 8; OAE's 4 is a free camera), leads somewhere (`room_pick::target_of_command`;
//! stock all, the packs' switches OpenSH does not work are listed); an eye point a click
//! leads to exists in the boat's rooms; and rays from those eyes through the object's centre
//! and eight points round it pick it or an object in front of it (most objects are picked
//! by some ray; those wholly behind others are printed). The objects per set, room and
//! camera are printed.

use std::path::PathBuf;

use glam::{Quat, Vec3};
use opensh::room_pick::{SAME_DEPTH, Target, pick, room_click, target_of_command};
use opensh_assets::AssetCache;
use opensh_assets::interior::{self, HullAttitude, Interior, Room};
use opensh_render::Camera;
use opensh_vfs::Vfs;

fn root(var: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os(var)?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

/// The fixed eyes the player stands at whose objects must all lead somewhere.
const STANDING_EYES: [i32; 3] = [3, 4, 8];

/// A camera at `eye` looking at `at`.
fn looking(eye: Vec3, at: Vec3) -> Camera {
    let dir = (at - eye).normalize();
    Camera {
        position: eye,
        rotation: Quat::from_rotation_arc(Vec3::NEG_Z, dir),
        fov_y: 1.3,
        near: 0.05,
        far: 150.0,
    }
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_every_room_object_leads_somewhere() {
    let mut checked = 0;
    let mut hidden = Vec::new();
    let mut undone = std::collections::BTreeSet::new();
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("{var} not set; skipped");
            continue;
        };
        let vfs = Vfs::new([root]).unwrap();
        let mut cache = AssetCache::new();
        let boats = interior::boat_types(&vfs);
        assert!(!boats.is_empty(), "{var}: no interiors");
        for boat in &boats {
            let rooms: Vec<Interior> = interior::rooms_of(&vfs, boat)
                .into_iter()
                .map(|r| Interior::load(&vfs, &mut cache, boat, r).unwrap())
                .collect();
            let eye_cameras: Vec<i32> = rooms
                .iter()
                .flat_map(|r| r.eyes.iter().map(|e| e.camera))
                .collect();
            for room in &rooms {
                let clicks: Vec<_> = room.clickables.iter().filter_map(room_click).collect();
                for c in &room.clickables {
                    let f = &c.focusable;
                    if f.command.is_empty() {
                        continue;
                    }
                    let target = target_of_command(&f.command);
                    println!(
                        "{var} {boat} {:?}: {:?} at {:?} on {} -> {target:?}",
                        room.room, f.command, f.cameras, room.model.nodes[f.node].name
                    );
                    let standing: Vec<i32> = STANDING_EYES
                        .into_iter()
                        .filter(|e| f.cameras.contains(e))
                        .filter(|&e| room.eye_by_camera(e).is_some_and(|i| !room.eyes[i].free))
                        .collect();
                    if standing.is_empty() {
                        continue;
                    }
                    // Stock: everything leads somewhere. The packs also put switches OpenSH
                    // does not work (a tube's door by its `Param`, the radar's range and
                    // sweep, the sonar's ping) at these eyes: listed.
                    let Some(target) = target else {
                        assert!(
                            var != "OPENSH_DATA",
                            "{var} {boat} {:?}: {:?} at {standing:?} leads nowhere",
                            room.room,
                            f.command
                        );
                        undone.insert(f.command.to_ascii_lowercase());
                        continue;
                    };
                    if let Target::Camera(cam) = &target {
                        assert!(
                            eye_cameras.contains(cam),
                            "{var} {boat}: {:?} leads to camera {cam}, not in the rooms",
                            f.command
                        );
                    }
                    // From the standing eyes, rays through the centre of the object and
                    // through eight points between it and its corners: each picks it or an
                    // object in front of it (which a click there would hit first), and at
                    // least one picks it.
                    let rc = room_click(c).unwrap();
                    let (centre, half) =
                        (rc.bounds.center(), (rc.bounds.max - rc.bounds.min) * 0.5);
                    let mut seen = false;
                    let mut picked = Vec::new();
                    for e in &standing {
                        let eye = room.eyes[room.eye_by_camera(*e).unwrap()].position();
                        for k in 0..9 {
                            let corner = Vec3::new(
                                if k & 1 == 0 { -0.6 } else { 0.6 },
                                if k & 2 == 0 { -0.6 } else { 0.6 },
                                if k & 4 == 0 { -0.6 } else { 0.6 },
                            );
                            let at = if k == 8 {
                                centre
                            } else {
                                centre + half * corner
                            };
                            let dir = (at - eye).normalize();
                            let Some(t) = rc.bounds.ray_hit(eye, dir) else {
                                continue;
                            };
                            let got = pick(
                                &clicks,
                                &looking(eye, at),
                                HullAttitude::default(),
                                Some(*e),
                                (400.0, 300.0),
                                (800, 600),
                            );
                            // (At the same depth: a smaller one. For an officer, his box a
                            // guess: an object of the data behind him.)
                            let in_front = clicks.iter().any(|o| {
                                Some(&o.target) == got.as_ref()
                                    && o.active_at(Some(*e))
                                    && o.bounds.ray_hit(eye, dir).is_some_and(|u| {
                                        u <= t + SAME_DEPTH || (rc.figure && !o.figure)
                                    })
                            });
                            assert!(
                                got.as_ref() == Some(&target) || in_front,
                                "{var} {boat} {:?}: {:?} from camera {e}: picked {got:?}",
                                room.room,
                                f.command
                            );
                            seen |= got.as_ref() == Some(&target);
                            picked.push(got);
                        }
                    }
                    // Never picked: wholly behind other objects from every eye (type 2's log
                    // book and attack map behind the weapons officer, its aft hatch behind
                    // the periscope from camera 3).
                    if !seen {
                        hidden.push(format!("{var} {boat} {:?} {:?}", room.room, f.command));
                        println!("  hidden from {standing:?} behind {picked:?}");
                    }
                    checked += 1;
                }
            }
        }
        // The stock control rooms: the stations the brief names are all there.
        if var == "OPENSH_DATA" {
            for boat in ["2", "7", "9"] {
                let room = Interior::load(&vfs, &mut cache, boat, Room::Command).unwrap();
                let targets: Vec<Target> = room
                    .clickables
                    .iter()
                    .filter_map(room_click)
                    .map(|c| c.target)
                    .collect();
                for want in [
                    Target::Station(opensh_ui::hud::Station::NavigationMap),
                    Target::Station(opensh_ui::hud::Station::AttackMap),
                    Target::Station(opensh_ui::hud::Station::Crew),
                    Target::Station(opensh_ui::hud::Station::CaptainsLog),
                    Target::Camera(opensh::room_pick::CAMERA_CONNING_TOWER),
                    Target::Camera(opensh::room_pick::CAMERA_INTERIOR_AFT),
                    Target::Station(opensh_ui::hud::Station::RadioRoom),
                ] {
                    assert!(
                        targets.contains(&want),
                        "stock type {boat} control room: no {want:?}"
                    );
                }
            }
        }
    }
    assert!(checked > 0);
    // Most objects are in sight of their eye.
    assert!(hidden.len() * 10 < checked, "hidden: {hidden:?}");
    println!(
        "{checked} objects picked from their eyes; {} wholly behind others: {hidden:?}; \
         the packs' commands not done: {undone:?}",
        hidden.len()
    );
}
