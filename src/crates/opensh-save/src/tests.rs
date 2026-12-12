//! Unit tests of the save framework on a made-up kind with three formats.

use super::*;

/// A synthetic schema exercising the chain: format 1 had no header (`[thing] Version`),
/// format 2 added the header, format 3
/// renamed `Old` to `New`.
fn step_1_to_2(doc: &mut SaveDoc, running: &SaveProfile) -> Result<(), SaveError> {
    doc.section_mut("thing").remove("Version");
    Header {
        format: 2,
        kind: Kind::Patrol,
        profile: running.clone(),
        build: "unknown".into(),
        written: String::new(),
    }
    .write(doc);
    Ok(())
}

fn step_2_to_3(doc: &mut SaveDoc, _: &SaveProfile) -> Result<(), SaveError> {
    let s = doc.section_mut("thing");
    let old = s.remove("Old").unwrap_or_default();
    s.set("New", old);
    doc.section_mut(HEADER_SECTION).set("Format", 3);
    Ok(())
}

const SCHEMA: Schema = Schema {
    kind: Kind::Patrol,
    oldest: 1,
    current: 3,
    steps: &[step_1_to_2, step_2_to_3],
    legacy_format: Some(("thing", "Version")),
};

fn stock() -> SaveProfile {
    SaveProfile::new("stock")
}

fn body() -> SaveDoc {
    let mut b = SaveDoc::new();
    b.section_mut("thing").set("New", "a b").set("Count", 3);
    b
}

#[test]
fn compose_and_load_round_trip() {
    let text = compose(&SCHEMA, &stock(), &body());
    assert!(text.starts_with("; OpenSH patrol save\n[save]\nFormat=3\nKind=patrol\n"));
    assert!(text.contains("\n[end]\nChecksum="));
    let l = load(&text, &SCHEMA, &stock()).unwrap();
    assert_eq!(l.doc, body());
    assert_eq!(l.header.build, BUILD);
    assert_eq!(l.upgraded_from, None);
    // CRLF line ends keep the same checksum.
    let crlf = text.replace('\n', "\r\n");
    assert_eq!(load(&crlf, &SCHEMA, &stock()).unwrap().doc, body());
}

#[test]
fn the_chain_runs_every_step_in_order() {
    let v1 = "[thing]\nVersion=1\nOld=x\nCount=3\n";
    let l = load(v1, &SCHEMA, &stock()).unwrap();
    assert_eq!(l.upgraded_from, Some(1));
    assert_eq!(l.header.format, 3);
    assert_eq!(l.header.profile, stock());
    let s = l.doc.section("thing").unwrap();
    assert_eq!(s.get("New"), Some("x"));
    assert_eq!(s.get("Old"), None);
    assert_eq!(s.get("Version"), None);
    // `upgrade` alone, from format 2.
    let mut d = SaveDoc::new();
    d.section_mut("thing").set("Old", "y");
    let d = upgrade(&SCHEMA, d, 2, &stock()).unwrap();
    assert_eq!(d.section("thing").unwrap().get("New"), Some("y"));
}

#[test]
fn newer_and_older_formats_are_refused() {
    let mut header = Header {
        format: 4,
        kind: Kind::Patrol,
        profile: stock(),
        build: BUILD.into(),
        written: String::new(),
    };
    let text = compose_with(&header, &body());
    let e = load(&text, &SCHEMA, &stock()).unwrap_err();
    assert!(matches!(
        e,
        SaveError::TooNew {
            format: 4,
            newest: 3,
            ..
        }
    ));
    assert!(e.to_string().contains("newer than this build reads (3)"));
    header.format = 0;
    let text = compose_with(&header, &body());
    assert!(matches!(
        load(&text, &SCHEMA, &stock()),
        Err(SaveError::TooOld { format: 0, .. })
    ));
}

#[test]
fn missing_and_bad_fields_are_named() {
    let mut s = DocSection::new("career");
    s.set("Renown", "abc").set("Empty", "");
    let e = s.parse::<u32>("Seed").unwrap_err();
    assert_eq!(e.to_string(), "save: missing `Seed` in [career]");
    assert!(matches!(s.require("Empty"), Err(SaveError::Missing { .. })));
    let e = s.parse::<f64>("Renown").unwrap_err();
    assert_eq!(
        e.to_string(),
        "save: bad value `abc` for `Renown` in [career]"
    );
    assert_eq!(s.parse_opt::<u32>("Empty").unwrap(), None);
    // A header without its profile.
    let mut h = Header {
        format: 3,
        kind: Kind::Patrol,
        profile: stock(),
        build: String::new(),
        written: String::new(),
    }
    .section();
    h.remove("Profile");
    let mut doc = SaveDoc::new();
    doc.push_section(h);
    let text = envelope::seal(doc.to_text());
    let e = load(&text, &SCHEMA, &stock()).unwrap_err();
    assert!(
        matches!(&e, SaveError::Missing { section, key } if section == "save" && key == "Profile"),
        "{e}"
    );
}

#[test]
fn cut_off_and_damaged_files_are_refused() {
    let text = compose(&SCHEMA, &stock(), &body());
    // Cut anywhere before the checksum's last digit.
    for cut in [text.len() / 2, text.find("[end]").unwrap() + 6] {
        assert!(
            matches!(
                load(&text[..cut], &SCHEMA, &stock()),
                Err(SaveError::Truncated)
            ),
            "cut at {cut}"
        );
    }
    let short = &text[..text.len() - 2];
    assert!(matches!(
        load(short, &SCHEMA, &stock()),
        Err(SaveError::Damaged { .. })
    ));
    let changed = text.replace("Count=3", "Count=4");
    assert!(matches!(
        load(&changed, &SCHEMA, &stock()),
        Err(SaveError::Damaged { .. })
    ));
    // A hand-edited file says so and loads.
    let at = changed.find("Checksum=").unwrap();
    let hand = format!("{}Checksum=none\n", &changed[..at]);
    let l = load(&hand, &SCHEMA, &stock()).unwrap();
    assert_eq!(l.doc.section("thing").unwrap().get("Count"), Some("4"));
}

#[test]
fn other_profiles_and_kinds_are_refused() {
    let text = compose(&SCHEMA, &SaveProfile::new("oae"), &body());
    let e = load(&text, &SCHEMA, &stock()).unwrap_err();
    assert_eq!(
        e.to_string(),
        "this save was made with the oae data; the game is running the stock data"
    );
    let layered = SaveProfile {
        id: "stock".into(),
        layers: vec!["MyMod".into()],
    };
    let text = compose(&SCHEMA, &layered, &body());
    assert!(matches!(
        load(&text, &SCHEMA, &stock()),
        Err(SaveError::ProfileMismatch { .. })
    ));
    let same = SaveProfile {
        id: "STOCK".into(),
        layers: vec!["mymod".into()],
    };
    assert!(load(&text, &SCHEMA, &same).is_ok());
    let career = Schema {
        kind: Kind::Career,
        ..SCHEMA
    };
    assert!(matches!(
        load(&text, &career, &same),
        Err(SaveError::WrongKind { .. })
    ));
    assert!(matches!(
        load("[other]\nx=1\n", &SCHEMA, &stock()),
        Err(SaveError::NotASave(Kind::Patrol))
    ));
}

#[test]
fn atomic_write_replaces_whole_files() {
    let dir = std::env::temp_dir().join(format!("opensh-save-test-{}", std::process::id()));
    let path = dir.join("nested").join("a.career");
    write_atomic(&path, "first\n").unwrap();
    write_atomic(&path, "second\n").unwrap();
    assert_eq!(read_text(&path).unwrap(), "second\n");
    let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(
        names,
        vec![std::ffi::OsString::from("a.career")],
        "no temp file left"
    );
    // A target that cannot be replaced (a folder) leaves no temp file either.
    let blocked = dir.join("blocked");
    std::fs::create_dir_all(blocked.join("inner")).unwrap();
    assert!(write_atomic(&blocked, "x").is_err());
    assert!(!dir.join("blocked.tmp").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn utc_time_text() {
    assert_eq!(time::utc_iso(0), "1970-01-01T00:00:00Z");
    assert_eq!(time::utc_iso(951_782_400 + 3661), "2000-02-29T01:01:01Z");
    assert_eq!(utc_now().len(), 20);
}

#[test]
fn headerless_files_without_a_legacy_format_are_old_builds() {
    let base = Schema {
        oldest: 1,
        current: 1,
        steps: &[],
        legacy_format: None,
        ..SCHEMA
    };
    let e = load("[patrol]\nFormat=1\nx=1\n", &base, &stock()).unwrap_err();
    assert!(matches!(e, SaveError::OldDevelopmentBuild(Kind::Patrol)));
    assert_eq!(
        e.to_string(),
        "this patrol save is from an older development build and cannot be loaded"
    );
    assert!(matches!(
        load("[other]\nx=1\n", &base, &stock()),
        Err(SaveError::NotASave(Kind::Patrol))
    ));
    // The base version round-trips.
    let text = compose(&base, &stock(), &body());
    assert_eq!(load(&text, &base, &stock()).unwrap().doc, body());
}
