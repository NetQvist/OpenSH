//! The key tables of the three data sets' keyboard files (`opensh::keymap`) on the real
//! data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`, relative roots
//! against `src/`): the language file with its English fallback, the free camera from the
//! table, the packs' keys. Run with `python tools/test.py area keys`.

use std::collections::HashSet;
use std::path::PathBuf;

use opensh::controls::Action;
use opensh::keymap::{KeyMap, KeyOp, PackKeys, Resolved, aliases, data_language};
use opensh::sonar_watch::SonarOrder;
use opensh_app::profile::{self, ProfileSettings};
use opensh_sim::fittings::Fitting;
use opensh_sim::sensors::periscope::Scope;
use opensh_vfs::Vfs;
use winit::keyboard::KeyCode as K;

fn vfs(var: &str) -> Option<(Vfs, PackKeys)> {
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

fn fit(f: Fitting, up: bool) -> Resolved {
    Resolved::Orders(vec![Action::Fitting(f, up)])
}

/// The packs' officer keys by letter (OAE's comments, GWX's help file): D crew on deck,
/// H the interior hatches, F flag, V the aerial, O the observation periscope all the way.
fn assert_officer_keys(m: &KeyMap) {
    for (code, f) in [
        (K::KeyD, Fitting::CrewOnDeck),
        (K::KeyH, Fitting::Hatches),
        (K::KeyF, Fitting::Flag),
        (K::KeyV, Fitting::Aerial),
    ] {
        assert_eq!(
            m.resolve(code, true, false, false),
            fit(f, true),
            "{code:?}"
        );
        assert_eq!(
            m.resolve(code, false, true, false),
            fit(f, false),
            "{code:?}"
        );
    }
    assert_eq!(
        m.resolve(K::KeyO, true, false, false),
        Resolved::Orders(vec![Action::Periscope {
            scope: Scope::Observation,
            step: 1.0
        }])
    );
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
        // The hydrophone operator's keys and the TDC's auto update.
        assert_eq!(
            m.resolve(K::KeyS, true, false, false),
            Resolved::Op(KeyOp::Sonar(SonarOrder::Sweep))
        );
        assert_eq!(
            m.resolve(K::KeyC, true, false, false),
            Resolved::Op(KeyOp::Sonar(SonarOrder::Follow { warship: false }))
        );
        assert_eq!(
            m.resolve(K::KeyW, true, false, false),
            Resolved::Op(KeyOp::Sonar(SonarOrder::Follow { warship: true }))
        );
        assert_eq!(
            m.resolve(K::KeyT, false, true, false),
            Resolved::Orders(vec![Action::TdcAutoUpdate(None)])
        );
        assert_officer_keys(&m);
        // The pack's fixed keys (the profile's `[KEYS] Fixed`): Shift+M the new grid
        // request, Shift+N the compression minimum; Shift+K stays the flak's target.
        assert_eq!(
            m.resolve(K::KeyM, true, false, false),
            Resolved::Op(KeyOp::NewGrid)
        );
        assert_eq!(
            m.resolve(K::KeyN, true, false, false),
            Resolved::Op(KeyOp::MinimumCompression)
        );
        assert!(matches!(
            m.resolve(K::KeyK, true, false, false),
            Resolved::Orders(_)
        ));
        // Its help file's pennants, on Ctrl+Shift+K (ours).
        assert_eq!(
            m.resolve(K::KeyK, true, true, false),
            Resolved::Op(KeyOp::Pennants)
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
        assert_officer_keys(&m);
        let en = KeyMap::load(&vfs, "en", &a, None);
        assert_officer_keys(&en);
        // Shift+N fixed; Shift+M not (the file keeps the grid request without a key).
        assert_eq!(
            en.resolve(K::KeyN, true, false, false),
            Resolved::Op(KeyOp::MinimumCompression)
        );
        assert_eq!(
            en.resolve(K::KeyM, true, false, false),
            key(K::KeyM, true, false)
        );
    }
    if let Some((vfs, a)) = vfs("OPENSH_DATA") {
        // Stock: no fixed keys.
        let m = KeyMap::load(&vfs, "en", &a, None);
        assert_eq!(
            m.resolve(K::KeyN, true, false, false),
            key(K::KeyN, true, false)
        );
    }
}

/// The commands of a set's English keyboard file OpenSH does not implement (neither
/// itself nor through the profile's aliases), with their keys' help labels.
fn unimplemented(vfs: &Vfs, a: &PackKeys) -> Vec<(String, Vec<String>)> {
    let bytes = vfs.read("data/Cfg/Commands_en.cfg").expect("keyboard file");
    let text = String::from_utf8_lossy(&bytes);
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix("Name=") {
            out.push((name.trim().to_string(), Vec::new()));
        } else if let (Some(key), Some(last)) = (line.strip_prefix("Key"), out.last_mut()) {
            let label = key.split('"').nth(1).unwrap_or("").to_string();
            last.1.push(label);
        }
    }
    let aliased = |n: &str| {
        a.aliases
            .iter()
            .any(|(from, _)| from.eq_ignore_ascii_case(n))
    };
    out.retain(|(n, _)| !opensh::keymap::implemented(&n.to_ascii_lowercase()) && !aliased(n));
    out
}

#[test]
#[ignore]
fn real_keys_zoom_and_view_commands() {
    use opensh::station_eye::read_cameras;
    if let Some((vfs, a)) = vfs("OPENSH_DATA") {
        let m = KeyMap::load(&vfs, "en", &a, None);
        // `+` / `-` of the main block: course to the view, the view to the heading.
        assert_eq!(
            m.resolve(K::Equal, false, false, false),
            Resolved::Orders(vec![Action::CourseToView])
        );
        assert_eq!(
            m.resolve(K::Minus, false, false, false),
            Resolved::Op(KeyOp::ViewToHeading)
        );
        assert_eq!(
            m.resolve(K::Semicolon, false, false, false),
            Resolved::Orders(vec![Action::Snorkel(Some(true))])
        );
        assert_eq!(read_cameras(&vfs).ship.zoom_levels, &[1.0]);
        let rest = unimplemented(&vfs, &a);
        eprintln!("stock: {} not implemented: {rest:?}", rest.len());
    }
    if let Some((vfs, a)) = vfs("OPENSH_DATA_OAE") {
        let m = KeyMap::load(&vfs, "en", &a, None);
        assert_eq!(
            m.resolve(K::Equal, false, true, false),
            Resolved::Op(KeyOp::Zoom(1))
        );
        assert_eq!(
            m.resolve(K::Minus, false, true, false),
            Resolved::Op(KeyOp::Zoom(-1))
        );
        // The pack's ship camera zooms in four steps.
        assert_eq!(read_cameras(&vfs).ship.zoom_levels, &[1.0, 2.0, 3.0, 4.0]);
        let rest = unimplemented(&vfs, &a);
        eprintln!("oae: {} not implemented: {rest:?}", rest.len());
    }
    if let Some((vfs, a)) = vfs("OPENSH_DATA_GWX") {
        assert_eq!(read_cameras(&vfs).ship.zoom_levels, &[1.0, 2.0, 3.0, 4.0]);
        let rest = unimplemented(&vfs, &a);
        eprintln!("gwx: {} not implemented: {rest:?}", rest.len());
    }
}
