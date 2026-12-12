//! Loading pictures of the stock, OAE and GWX data (`#[ignore]`; `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`): every mission picture shows an empty bar frame that
//! the detector finds.

use std::path::PathBuf;

use opensh::loading::{LOADING_DIR, detect_frame};
use opensh::session::open_vfs;
use opensh_formats::tga;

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

/// Prints the frame of every loading picture of one data set and returns how many of the
/// mission pictures (the single missions', the museum's and the map) had none. The start-up
/// picture is no mission picture: the OAE one has tick marks in its bar and finds none.
fn check(var: &str) -> usize {
    let Some(root) = root(var) else {
        eprintln!("{var} not set; skipped");
        return 0;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let mut missing = 0;
    for e in vfs.files_in(LOADING_DIR) {
        let Ok(img) = tga::decode(&vfs.read(&e.path).unwrap()) else {
            continue;
        };
        let frame = detect_frame(&img.rgba, img.width, img.height);
        println!(
            "{var} {} {}x{}: {frame:?}",
            e.path.rsplit('/').next().unwrap_or(""),
            img.width,
            img.height
        );
        let name = e.path.to_ascii_lowercase();
        let mission = ["singlemissions.tga", "museum.tga", "map.tga"]
            .iter()
            .any(|n| name.ends_with(n));
        if mission && frame.is_none() {
            missing += 1;
        }
    }
    missing
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_stock_loading_pictures_have_frames() {
    assert_eq!(check("OPENSH_DATA"), 0);
}

#[test]
#[ignore = "needs OPENSH_DATA_OAE"]
fn real_oae_loading_pictures_have_frames() {
    assert_eq!(check("OPENSH_DATA_OAE"), 0);
}

#[test]
#[ignore = "needs OPENSH_DATA_GWX"]
fn real_gwx_loading_pictures_have_frames() {
    assert_eq!(check("OPENSH_DATA_GWX"), 0);
}
