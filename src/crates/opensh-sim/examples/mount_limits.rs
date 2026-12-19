//! Prints, for a ship model, where each gun mount stands and the bearings it may not fire at
//! (the data's arc and windows, and the shadow of the ship's own structure; ours). Read-only.
//!
//! ```text
//! cargo run --release -p opensh-sim --example mount_limits -- <data root> <model .dat> [date]
//! ```
//! `<model .dat>` is the virtual path of the ship's model (`data/Sea/<dir>/<name>.dat`); the
//! date (`YYYYMMDD`, default 19410527) picks the fit.

use std::path::PathBuf;

use opensh_sim::guns::GunLibrary;
use opensh_sim::guns::limits::class_limits;
use opensh_vfs::Vfs;

fn sectors(v: &[(u16, u16)]) -> String {
    if v.is_empty() {
        return "none".into();
    }
    v.iter()
        .map(|(a, b)| format!("{a}-{b}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(root), Some(model)) = (args.next().map(PathBuf::from), args.next()) else {
        eprintln!("usage: mount_limits <data root> <model .dat> [date]");
        std::process::exit(2);
    };
    let date = args
        .next()
        .and_then(|d| d.parse().ok())
        .unwrap_or(19_410_527);
    let vfs = Vfs::new([root]).expect("data root");
    let lib = GunLibrary::load(&vfs);
    let guns = lib.unit_guns(&vfs, &model, date, None);
    let Some(class) = class_limits(&vfs, &model, date, None, &guns) else {
        eprintln!("{model}: no model");
        std::process::exit(1);
    };
    for (i, (name, l, gun)) in class.turrets().enumerate() {
        println!(
            "#{i} {name}: pivot right {:.1} up {:.1} ahead {:.1} m, arc {:.0}..{:.0}, elevation {:.0}..{:.0}, {} windows\n    closed: {}\n    shadow: {}\n    low fire (needs over 5 deg): {}",
            l.offset.x,
            l.offset.y,
            -l.offset.z,
            gun.traverse.0,
            gun.traverse.1,
            gun.elevation.0,
            gun.elevation.1,
            gun.windows.len(),
            sectors(&l.closed_sectors()),
            sectors(&l.shadow_sectors(gun)),
            sectors(&l.needing_sectors(5.0)),
        );
        if std::env::var_os("MOUNT_LIMITS_CLEARANCE").is_some() {
            let row: Vec<String> = (0..360)
                .step_by(10)
                .map(|b| {
                    l.clearance_deg(f64::from(b))
                        .map_or("-".into(), |c| format!("{b}:{c:.0}"))
                })
                .collect();
            println!("    clearance (deg): {}", row.join(" "));
        }
    }
}
