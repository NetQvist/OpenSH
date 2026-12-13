//! The key tables of the three data sets' keyboard files (`opensh::keymap`) on the real
//! data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`, relative roots
//! against `src/`): the language file with its English fallback, the free camera from the
//! table, the packs' keys. Run with `python tools/test.py area keys`.

use std::collections::HashSet;
use std::path::PathBuf;

use opensh::keymap::{KeyMap, KeyOp, Resolved, aliases, data_language};
use opensh_app::profile::{self, ProfileSettings};
use opensh_vfs::Vfs;
use winit::keyboard::KeyCode as K;

fn vfs(var: &str) -> Option<(Vfs, Vec<(String, String)>)> {
    let Some(root) = std::env::var_os(var).map(PathBuf::from) else {
        eprintln!("skipped: {var} not set");
        return None;
    };
    let root = if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    };
    let vfs = Vfs::new([root]).expect("data root readable");
    let id = profile::detect(&vfs).id;
    let a = aliases(&ProfileSettings::built_in(id));
    Some((vfs, a))
}

fn key(code: K, shift: bool, ctrl: bool) -> Resolved {
    Resolved::Key(opensh::keymap::Chord { code, shift, ctrl })
}

#[test]
#[ignore]
fn real_keys_tables() {
    if let Some((vfs, a)) = vfs("OPENSH_DATA") {
        assert_eq!(data_language(&vfs), None, "stock has no Main.cfg");
        let en = KeyMap::load(&vfs, "en", &a, None);
        let de = KeyMap::load(&vfs, "de", &a, None);
        // French: no stock file, the English one.
        let fr = KeyMap::load(&vfs, "fr", &a, None);
        assert_eq!(fr.rows(), en.rows());
        assert_eq!(de.rows().len(), en.rows().len());
        // Free camera: Up forward, Shift+Up fast, Left turns, captured Left strafes.
        let held: HashSet<K> = [K::ArrowUp].into();
        assert_eq!(en.free_move(&held, false, false, false).forward, 1.0);
        assert_eq!(en.free_move(&held, true, false, false).speed, 5.0);
        let left: HashSet<K> = [K::ArrowLeft].into();
        assert_eq!(en.free_move(&left, false, false, false).turn, -1.0);
        assert_eq!(en.free_move(&left, false, false, true).strafe, -1.0);
        assert_eq!(
            en.resolve(K::Enter, false, false, false),
            key(K::Enter, false, false)
        );
        assert_eq!(
            en.resolve(K::KeyU, false, false, false),
            key(K::KeyU, false, false)
        );
    }
    if let Some((vfs, a)) = vfs("OPENSH_DATA_OAE") {
        assert_eq!(data_language(&vfs), Some("en"));
        let m = KeyMap::load(&vfs, "en", &a, None);
        // UZO up on the watch officer's Shift+U (the profile's alias); plain U unbound.
        assert_eq!(
            m.resolve(K::KeyU, true, false, false),
            key(K::KeyU, false, false)
        );
        assert_eq!(m.resolve(K::KeyU, false, false, false), Resolved::Drop);
        assert_eq!(
            m.resolve(K::Enter, false, true, false),
            key(K::Enter, false, false)
        );
        assert!(matches!(
            m.resolve(K::Enter, false, false, false),
            Resolved::Screen(_, r) if *r == Resolved::Op(KeyOp::CompressionNormal)
        ));
        assert!(matches!(
            m.resolve(K::KeyR, false, false, false),
            Resolved::Then(_, c) if c.code == K::KeyR
        ));
        assert_eq!(
            m.resolve(K::KeyJ, false, true, false),
            key(K::KeyJ, false, true)
        );
    }
    if let Some((vfs, a)) = vfs("OPENSH_DATA_GWX") {
        let m = KeyMap::load(&vfs, "fr", &a, None);
        assert_eq!(
            m.resolve(K::KeyC, false, true, false),
            Resolved::Op(KeyOp::DepthUnderKeel)
        );
        assert_eq!(
            m.resolve(K::KeyU, true, false, false),
            key(K::KeyU, false, false)
        );
        assert_eq!(
            m.resolve(K::KeyU, false, true, false),
            key(K::F4, false, false)
        );
        assert_eq!(
            m.resolve(K::KeyL, false, true, false),
            Resolved::Op(KeyOp::OfficerSolution)
        );
    }
}
