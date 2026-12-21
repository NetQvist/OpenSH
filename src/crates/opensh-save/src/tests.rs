//! Unit tests of the save framework on a made-up kind with three formats.

use serde_json::{Value, json};

use super::*;

/// A synthetic schema exercising the chain: format 2 renamed `old` to `new`, format 3
/// made `count` a list.
fn step_1_to_2(doc: &mut SaveDoc, _: &SaveProfile) -> Result<(), SaveError> {
    if let Some(Value::Object(t)) = doc.get_mut("thing") {
        let old = t.remove("old").unwrap_or(Value::Null);
        t.insert("new".into(), old);
    }
    Ok(())
}

fn step_2_to_3(doc: &mut SaveDoc, _: &SaveProfile) -> Result<(), SaveError> {
    if let Some(Value::Object(t)) = doc.get_mut("thing")
        && let Some(n) = t.remove("count")
    {
        t.insert("count".into(), Value::Array(vec![n]));
    }
    Ok(())
}

const SCHEMA: Schema = Schema {
    kind: Kind::Patrol,
    oldest: 1,
    current: 3,
    steps: &[step_1_to_2, step_2_to_3],
};

fn stock() -> SaveProfile {
    SaveProfile::new("stock")
}

fn body() -> SaveDoc {
    let mut b = SaveDoc::new();
    b.put_value("thing", json!({"new": "a b", "count": [3]}));
    b
}

fn header(format: u32) -> Header {
    Header {
        format,
        kind: Kind::Patrol,
        profile: stock(),
        build: "test".into(),
        written: String::new(),
    }
}

#[test]
fn compose_and_load_round_trip() {
    let text = compose(&SCHEMA, &stock(), &body());
    assert!(text.starts_with("{\n  \"build\": \"OpenSH "), "{text}");
    assert!(text.contains("\n  \"format\": 3,\n  \"kind\": \"patrol\",\n"));
    let l = load(&text, &SCHEMA, &stock()).unwrap();
    assert_eq!(l.doc, body());
    assert_eq!(l.header.build, BUILD);
    assert_eq!(l.upgraded_from, None);
    // CRLF line ends read the same.
    let crlf = text.replace('\n', "\r\n");
    assert_eq!(load(&crlf, &SCHEMA, &stock()).unwrap().doc, body());
}

#[test]
fn the_chain_runs_every_step_in_order() {
    let mut v1 = SaveDoc::new();
    v1.put_value("thing", json!({"old": "x", "count": 3}));
    let text = compose_with(&header(1), &v1);
    let l = load(&text, &SCHEMA, &stock()).unwrap();
    assert_eq!(l.upgraded_from, Some(1));
    assert_eq!(l.header.format, 3);
    assert_eq!(l.doc.get("thing"), Some(&json!({"new": "x", "count": [3]})));
    // `upgrade` alone, from format 2.
    let mut d = SaveDoc::new();
    d.put_value("thing", json!({"count": 1}));
    let d = upgrade(&SCHEMA, d, 2, &stock()).unwrap();
    assert_eq!(d.get("thing"), Some(&json!({"count": [1]})));
}

#[test]
fn newer_and_older_formats_are_refused() {
    let text = compose_with(&header(4), &body());
    assert!(matches!(
        load(&text, &SCHEMA, &stock()),
        Err(SaveError::TooNew { format: 4, .. })
    ));
    let old = Schema {
        oldest: 2,
        steps: &[step_2_to_3],
        ..SCHEMA
    };
    let text = compose_with(&header(1), &body());
    assert!(matches!(
        load(&text, &old, &stock()),
        Err(SaveError::TooOld { format: 1, .. })
    ));
}

#[test]
fn other_kinds_profiles_and_damage_are_refused() {
    let career = Header {
        kind: Kind::Career,
        ..header(3)
    };
    let text = compose_with(&career, &body());
    assert!(matches!(
        load(&text, &SCHEMA, &stock()),
        Err(SaveError::WrongKind { .. })
    ));
    let text = compose(&SCHEMA, &stock(), &body());
    let oae = SaveProfile {
        layers: vec!["extra".into()],
        ..SaveProfile::new("oae")
    };
    let e = load(&text, &SCHEMA, &oae).unwrap_err().to_string();
    assert_eq!(
        e,
        "this save was made with the stock data; the game is running the oae data with layers extra"
    );
    // Cut off anywhere: refused.
    for cut in [text.len() / 3, text.len() - 3] {
        assert!(matches!(
            load(&text[..cut], &SCHEMA, &stock()),
            Err(SaveError::Truncated)
        ));
    }
    assert!(matches!(
        load("{\"format\": 3, \"kind\": \"patrol\" x}", &SCHEMA, &stock()),
        Err(SaveError::Syntax(_))
    ));
    assert!(matches!(
        load("{\"thing\": 1}", &SCHEMA, &stock()),
        Err(SaveError::NotASave(Kind::Patrol))
    ));
}

#[test]
fn old_text_saves_are_refused_by_name() {
    let old = "; OpenSH patrol save\n[save]\nFormat=1\nKind=patrol\n";
    assert!(matches!(
        load(old, &SCHEMA, &stock()),
        Err(SaveError::OldFormat(Kind::Patrol))
    ));
    assert!(matches!(
        load("[career]\nCaptain=x\n", &SCHEMA, &stock()),
        Err(SaveError::OldFormat(_))
    ));
}

#[test]
fn layers_and_optional_header_members() {
    let profile = SaveProfile {
        layers: vec!["a".into(), "b c".into()],
        ..SaveProfile::new("gwx")
    };
    let text = compose(&SCHEMA, &profile, &body());
    let l = load(&text, &SCHEMA, &profile).unwrap();
    assert_eq!(l.header.profile, profile);
    // A hand-written save without build, time and layers.
    let bare = "{\"format\": 3, \"kind\": \"patrol\", \"profile\": \"stock\", \"thing\": {}}";
    let l = load(bare, &SCHEMA, &stock()).unwrap();
    assert_eq!(l.header.build, "");
    assert_eq!(l.doc.get("thing"), Some(&json!({})));
}

#[test]
fn layer_fingerprints_round_trip_and_name_the_changed_roots() {
    let profile = SaveProfile {
        layers: vec!["mod".into()],
        prints: vec!["00112233445566aa".into(), "ffeeddccbbaa9988".into()],
        ..SaveProfile::new("stock")
    };
    let text = compose(&SCHEMA, &profile, &body());
    assert!(
        text.contains("\"prints\": [\n    \"00112233445566aa\",\n    \"ffeeddccbbaa9988\"\n  ]"),
        "{text}"
    );
    // Other fingerprints of the same layers still load: the loader decides what follows.
    let changed = SaveProfile {
        prints: vec!["00112233445566AA".into(), "0000000000000000".into()],
        ..profile.clone()
    };
    let l = load(&text, &SCHEMA, &changed).unwrap();
    assert_eq!(l.header.profile, profile);
    assert!(
        l.doc.get("prints").is_none(),
        "a header member, not a section"
    );
    assert_eq!(l.header.profile.changed_roots(&changed), vec![1]);
    assert_eq!(
        l.header.profile.changed_roots(&profile),
        Vec::<usize>::new()
    );
    assert_eq!(profile.root_name(0), "the base data");
    assert_eq!(profile.root_name(1), "layer `mod`");
    // Nothing to compare without fingerprints on either side; another count: all changed.
    let bare = SaveProfile {
        prints: Vec::new(),
        ..profile.clone()
    };
    assert!(bare.changed_roots(&profile).is_empty() && profile.changed_roots(&bare).is_empty());
    let short = SaveProfile {
        prints: vec!["00112233445566aa".into()],
        ..profile.clone()
    };
    assert_eq!(short.changed_roots(&profile), vec![0, 1]);
    // A profile without fingerprints writes no member; a bad one is refused by name.
    assert!(!compose(&SCHEMA, &stock(), &body()).contains("prints"));
    let bad = text.replace("ffeeddccbbaa9988", "not hex");
    let e = load(&bad, &SCHEMA, &profile).unwrap_err().to_string();
    assert!(e.contains("prints"), "{e}");
}

#[test]
fn atomic_write_replaces_and_reads_back() {
    let dir = std::env::temp_dir().join(format!("opensh-save-test-{}", std::process::id()));
    let path = dir.join("sub").join("a.patrol");
    write_atomic(&path, "one").unwrap();
    write_atomic(&path, "two").unwrap();
    assert_eq!(read_text(&path).unwrap(), "two");
    assert!(!dir.join("sub").join("a.patrol.tmp").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn checksum_ignores_carriage_returns() {
    assert_eq!(checksum("a\r\nb"), checksum("a\nb"));
    assert_ne!(checksum("a"), checksum("b"));
}
