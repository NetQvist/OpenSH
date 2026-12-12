//! Prints the simulation's class parameters as loaded from a data set (for research and
//! reviews: what the data gives per class). Read-only.
//!
//! ```text
//! cargo run --release -p opensh-sim --example units -- ../assets/stock [name filter]
//! ```
//! The first argument is the data root (or set `OPENSH_DATA`); the optional second one keeps
//! only classes whose class id or folder contains it (case-insensitive).

use std::path::PathBuf;

use opensh_sim::data::UnitCatalog;
use opensh_vfs::Vfs;

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args
        .next()
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("OPENSH_DATA").map(PathBuf::from));
    let Some(root) = root else {
        eprintln!("usage: units <data root> [filter]  (or set OPENSH_DATA)");
        std::process::exit(2);
    };
    let filter = args.next().map(|f| f.to_ascii_lowercase());
    let vfs = match Vfs::new([root]) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("data root: {e}");
            std::process::exit(1);
        }
    };
    let catalog = UnitCatalog::build(&vfs);
    for entry in catalog.entries() {
        if let Some(f) = &filter {
            let hit = entry.class_name.to_ascii_lowercase().contains(f)
                || entry.folder.to_ascii_lowercase().contains(f);
            if !hit {
                continue;
            }
        }
        match catalog.load(&vfs, &entry.class_name) {
            Ok(class) => println!(
                "== {} ({:?}, {})\nmodel {}\n{:#?}\n",
                entry.class_name, entry.kind, entry.folder, class.model, class.params
            ),
            Err(e) => println!("== {} ({:?}): error: {e}\n", entry.class_name, entry.kind),
        }
    }
}
