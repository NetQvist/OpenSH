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
        assert_eq!(*read_cameras(&vfs).ship.zoom_levels, [1.0]);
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
        assert_eq!(*read_cameras(&vfs).ship.zoom_levels, [1.0, 2.0, 3.0, 4.0]);
        let rest = unimplemented(&vfs, &a);
        eprintln!("oae: {} not implemented: {rest:?}", rest.len());
    }
    if let Some((vfs, a)) = vfs("OPENSH_DATA_GWX") {
        assert_eq!(*read_cameras(&vfs).ship.zoom_levels, [1.0, 2.0, 3.0, 4.0]);
        let rest = unimplemented(&vfs, &a);
        eprintln!("gwx: {} not implemented: {rest:?}", rest.len());
    }
}

/// The set's keyed commands OpenSH still does not implement (lower case).
fn keyed_unimplemented(vfs: &Vfs, a: &PackKeys) -> Vec<String> {
    unimplemented(vfs, a)
        .into_iter()
        .filter(|(_, keys)| !keys.is_empty())
        .map(|(n, _)| n.to_ascii_lowercase())
        .collect()
}

#[test]
#[ignore]
fn real_keys_last_keyed_commands() {
    let op = |o| Resolved::Op(o);
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some((vfs, a)) = vfs(var) else {
            continue;
        };
        let m = KeyMap::load(&vfs, "en", &a, None);
        let stock = var == "OPENSH_DATA";
        let oae = var == "OPENSH_DATA_OAE";
        let gwx = var == "OPENSH_DATA_GWX";
        // Every set: V focuses the event camera (the handler's V).
        assert_eq!(
            m.resolve(K::KeyV, false, false, false),
            key(K::KeyV, false, false),
            "{var}"
        );
        // The packs' numpad 0: back to the station before; stock has no key.
        let back = m.resolve(K::Numpad0, false, false, false);
        if stock {
            assert_eq!(back, key(K::Numpad0, false, false));
        } else {
            assert_eq!(back, op(KeyOp::PreviousCamera), "{var}");
        }
        // OAE's propulsion modes, weather and nearest visual contact, the radar wheel.
        let oae_keys = [
            ((K::KeyE, true, false), KeyOp::Propulsion(true)),
            ((K::KeyE, false, true), KeyOp::Propulsion(false)),
            ((K::KeyW, false, true), KeyOp::ReportWeather),
            ((K::KeyQ, false, true), KeyOp::NearestVisual),
        ];
        for ((code, shift, ctrl), o) in oae_keys {
            let r = m.resolve(code, shift, ctrl, false);
            assert_eq!(r == op(o), oae, "{var} {code:?}: {r:?}");
        }
        assert_eq!(m.wheel_bound("radar_rotate", false, false), oae, "{var}");
        // GWX's weapons officer identifies the target on Shift+L.
        let l = m.resolve(K::KeyL, true, false, false);
        assert_eq!(l == op(KeyOp::IdentifyTarget), gwx, "{var}: {l:?}");
        // What is left keyed: the observation periscope's Insert / Delete (OpenSH's own
        // there), and Space / the wheel done by OpenSH's handling.
        let mut rest = keyed_unimplemented(&vfs, &a);
        rest.sort();
        eprintln!("{var}: keyed, not implemented: {rest:?}");
        for n in &rest {
            assert!(
                opensh::keymap::UNHANDLED.iter().any(|(u, _)| u == n),
                "{var}: {n} has a key but no function"
            );
        }
        assert!(!rest.contains(&"console".to_string()), "{var}");
    }
}

/// Every command of every keyboard file of every set (all languages) maps to a handler:
/// implemented, reached through the profile's aliases, or in the documented list of
/// commands left without a function (`keymap::UNHANDLED`, each with its reason).
#[test]
#[ignore]
fn real_keys_every_command_handled() {
    use opensh::keymap::{UNHANDLED, file_commands, implemented};
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some((vfs, a)) = vfs(var) else {
            continue;
        };
        let mut files = 0;
        for lang in ["en", "de", "fr"] {
            let Ok(bytes) = vfs.read(&format!("data/Cfg/Commands_{lang}.cfg")) else {
                continue;
            };
            files += 1;
            let text = opensh_formats::text::decode_cp1252(&bytes);
            let commands = file_commands(&text);
            assert!(commands.len() > 250, "{var} {lang}: {}", commands.len());
            let aliased = |n: &str| {
                a.aliases
                    .iter()
                    .any(|(from, _)| from.eq_ignore_ascii_case(n))
            };
            let missing: Vec<&str> = commands
                .iter()
                .map(|c| c.name.as_str())
                .filter(|n| !implemented(n) && !aliased(n))
                .filter(|n| !UNHANDLED.iter().any(|(u, _)| u == n))
                .collect();
            assert!(
                missing.is_empty(),
                "{var} {lang}: no handler for {missing:?}"
            );
        }
        assert!(files > 0, "{var}: no keyboard file");
        // The skip list holds only commands some set has, each with a reason.
        for (name, why) in UNHANDLED {
            assert!(!why.is_empty() && !implemented(name), "{name}");
        }
        // The officers' root menus: OAE's Shift+O stays the observation periscope's, GWX's
        // Shift+U the UZO's.
        let m = KeyMap::load(&vfs, "en", &a, None);
        let menu = |o| Resolved::Op(KeyOp::OfficerMenu(o));
        assert!(
            ![K::KeyO, K::KeyU].into_iter().any(|k| matches!(
                m.resolve(k, true, false, false),
                Resolved::Op(KeyOp::OfficerMenu(_))
            )),
            "{var}"
        );
        // Stock binds none of the new commands: Scroll Lock is the console everywhere.
        assert_eq!(
            m.resolve(K::ScrollLock, false, false, false),
            Resolved::Op(KeyOp::Console),
            "{var}"
        );
        // The commands without a key reach their operations.
        for (name, want) in [
            (
                "Maneuver_officer",
                menu(Some(opensh_ui::hud::Officer::ChiefEngineer)),
            ),
            ("Sonar_operator_end", menu(None)),
            ("Set_course", Resolved::Op(KeyOp::DialEntry("set_course"))),
            (
                "Depth_changing",
                Resolved::Op(KeyOp::DialEntry("set_depth")),
            ),
            (
                "Report_nearest_radio_contact",
                Resolved::Op(KeyOp::NearestRadioContact),
            ),
            ("Camera_on_unit", Resolved::Op(KeyOp::CameraOnUnit)),
            ("Cam_tight_toggle", Resolved::Op(KeyOp::TightCamera)),
            ("Final_page", Resolved::Op(KeyOp::FinalPage)),
        ] {
            assert_eq!(
                opensh::keymap::command_resolved(name),
                Some(want),
                "{var} {name}"
            );
        }
        // Every value command has a dial in the set's dial file that sends it.
        let dials = String::from_utf8_lossy(&vfs.read("data/Menu/cfg/Dials.cfg").expect("dials"))
            .to_ascii_lowercase();
        for cmd in [
            "set_course",
            "set_depth",
            "set_rudder",
            "set_speed",
            "set_telegraph_by_off",
            "set_tgt_sel_value",
        ] {
            assert!(
                dials.contains(&format!("cmd={cmd}")),
                "{var}: no dial sends {cmd}"
            );
        }
    }
}

/// The periscope station's keys of the stock key file, in every set (the observer,
/// 2026-12-14: align them with the file, PgUp / PgDn and Insert / Delete kept).
#[test]
#[ignore]
fn real_keys_periscope_station() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some((vfs, a)) = vfs(var) else {
            continue;
        };
        let m = KeyMap::load(&vfs, "en", &a, None);
        for (code, shift, ctrl) in [
            (K::PageUp, false, false),
            (K::PageDown, false, false),
            (K::PageUp, false, true),
            (K::PageDown, false, true),
            (K::Tab, false, false),
            (K::KeyL, false, false),
            (K::Enter, false, false),
            (K::KeyQ, false, false),
            (K::KeyW, false, false),
            (K::KeyY, false, false),
            (K::KeyY, true, false),
            (K::KeyY, false, true),
            (K::KeyN, false, false),
            (K::KeyI, false, false),
            (K::KeyP, false, false),
            (K::F3, false, false),
            (K::KeyO, false, false),
        ] {
            let r = m.resolve(code, shift, ctrl, false);
            // The packs move some of them (OAE's Enter: normal time); stock has them all.
            if var == "OPENSH_DATA" {
                assert_eq!(r, key(code, shift, ctrl), "{code:?} s{shift} c{ctrl}");
            } else if r != key(code, shift, ctrl) {
                eprintln!("{var} {code:?} s{shift} c{ctrl}: {r:?}");
            }
        }
        // `=` Heading_to_view, `-` View_to_heading.
        assert_eq!(
            m.resolve(K::Equal, false, false, false),
            Resolved::Orders(vec![opensh::controls::Action::CourseToView]),
            "{var}"
        );
        assert_eq!(
            m.resolve(K::Minus, false, false, false),
            Resolved::Op(KeyOp::ViewToHeading),
            "{var}"
        );
        // The arrows turn the optics: plain, Shift fast, Ctrl slow.
        for code in [K::ArrowLeft, K::ArrowRight, K::ArrowUp, K::ArrowDown] {
            for (shift, ctrl) in [(false, false), (true, false), (false, true)] {
                assert!(
                    m.optic_key(code, shift, ctrl),
                    "{var} {code:?} s{shift} c{ctrl}"
                );
            }
        }
        let held: std::collections::HashSet<K> = [K::ArrowRight].into();
        let (plain, _) = m.optic_turn(&held, false, false);
        let (fast, _) = m.optic_turn(&held, true, false);
        let (slow, _) = m.optic_turn(&held, false, true);
        assert!(slow > 0.0 && slow < plain && plain < fast, "{var}");
    }
}
