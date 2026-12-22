//! Real-data test for the mark on the sea over a dived boat (`opensh_fxdata::surface_mark`,
//! `notes/formats/cam.md`): every boat of the three sets carries one, 4 m square, shown in
//! full 10 m down; the stock picture shows something and the packs' nothing. Ignored by
//! default; run with `cargo test -p opensh-fxdata --test it real_surface_mark:: -- --ignored`.

use glam::Vec2;
use opensh_fxdata::surface_mark;
use opensh_vfs::Vfs;

#[test]
#[ignore]
fn real_surface_mark_of_every_boat() {
    for (var, shows) in [
        ("OPENSH_DATA", true),
        ("OPENSH_DATA_OAE", false),
        ("OPENSH_DATA_GWX", false),
    ] {
        let Some(root) = opensh_testkit::data_root(var) else {
            eprintln!("skipped: {var} not set");
            continue;
        };
        let vfs = Vfs::new([root]).expect("data root readable");
        let mut boats = 0;
        for e in vfs.files_with_extension("dat") {
            if !e
                .path
                .to_ascii_lowercase()
                .starts_with("data/submarine/nss_uboat")
            {
                continue;
            }
            let mark = surface_mark::read(&vfs, &e.path);
            let Some(mark) = mark else {
                println!("{var}: no mark in {}", e.path);
                continue;
            };
            boats += 1;
            assert_eq!(mark.size, Vec2::splat(4.0), "{}", e.path);
            assert_eq!(mark.depth, 10.0, "{}", e.path);
            let picture = surface_mark::picture(&vfs, &mark);
            assert_eq!(picture.is_some(), shows, "{var} {}", e.path);
        }
        println!("{var}: {boats} boats with a mark");
        assert!(boats >= 8, "{var}: {boats}");
    }
}
