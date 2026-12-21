use super::*;
use crate::spotting::Spotting;
use opensh_app::profile::ProfileId;
use opensh_ui::hud::SpottedKind;

/// The limits of a built-in profile without data (the profile's keys and the defaults).
fn limits(id: ProfileId) -> CompressionLimits {
    let dir = std::env::temp_dir().join(format!("opensh-compression-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let vfs = Vfs::new([&dir]).unwrap();
    CompressionLimits::load(&vfs, &ProfileSettings::built_in(id))
}

/// The compression after a campaign news message comes in at `now`.
fn after_news(l: &CompressionLimits, now: u32) -> u32 {
    l.news_cap().map_or(now, |c| c.min(now))
}

#[test]
fn news_drops_to_one_in_stock_and_not_in_the_packs() {
    assert_eq!(after_news(&limits(ProfileId::Stock), 256), 1);
    assert_eq!(after_news(&limits(ProfileId::Oae), 256), 256);
    assert_eq!(after_news(&limits(ProfileId::Gwx), 256), 256);
    // Without the key (a set OpenSH does not know): stock's drop.
    assert_eq!(after_news(&limits(ProfileId::Unknown), 256), 1);
    // The packs' nearby contact reports keep their own cap.
    assert_eq!(
        limits(ProfileId::Oae).radio_report,
        CompressionLimits::default().radio_report
    );
}

#[test]
fn drop_rules_read_numbers_and_none() {
    let read = |text: &str| {
        let mut s = ProfileSettings::built_in(ProfileId::Unknown);
        s.add_user_layer(std::path::PathBuf::from("test.ini"), text.as_bytes());
        drop_rule(&s, "RadioMessage")
    };
    assert_eq!(
        read("[COMPRESSION RULES]\nRadioMessage=16\n"),
        DropRule::To(16)
    );
    assert_eq!(
        read("[COMPRESSION RULES]\nRadioMessage= None \n"),
        DropRule::NoDrop
    );
    assert_eq!(
        read("[COMPRESSION RULES]\nRadioMessage=\n"),
        DropRule::Missing
    );
    assert_eq!(
        read("[COMPRESSION RULES]\nRadioMessage=0\n"),
        DropRule::Missing
    );
    assert_eq!(
        read("[COMPRESSION RULES]\nRadioMessage=x\n"),
        DropRule::Missing
    );
    assert_eq!(read(""), DropRule::Missing);
}

#[test]
fn later_ship_dialogs_keep_compression_in_gwx() {
    let gwx = limits(ProfileId::Gwx).dialog;
    assert_eq!(
        gwx,
        Some(DialogRule {
            later_cap: NO_CAP,
            reset_seconds: 6 * 3600
        })
    );
    let mut s = Spotting::default();
    // The first ship dialog drops to ×1; a second within 6 h keeps ×256; an aircraft
    // dialog drops; after 6 h a ship dialog drops again.
    let cap = |s: &mut Spotting, kind, h: f64| s.dialog_cap(kind, h * 3600.0, gwx).min(256);
    assert_eq!(cap(&mut s, SpottedKind::Merchant, 0.0), 1);
    assert_eq!(cap(&mut s, SpottedKind::Warship, 2.0), 256);
    assert_eq!(cap(&mut s, SpottedKind::Aircraft, 3.0), 1);
    assert_eq!(cap(&mut s, SpottedKind::Merchant, 6.5), 1);
    assert_eq!(cap(&mut s, SpottedKind::Merchant, 7.0), 256);
    // OAE keeps its cap; stock has no rule.
    assert_eq!(
        limits(ProfileId::Oae).dialog.map(|d| d.later_cap),
        Some(128)
    );
    assert_eq!(limits(ProfileId::Stock).dialog, None);
}

/// GWX's Shift+M asks for a new grid (the profile's fixed key; its keyboard file leaves
/// the command without one).
#[test]
fn gwx_shift_m_requests_a_new_grid() {
    use crate::keymap::{KeyMap, KeyOp, Resolved, aliases};
    use winit::keyboard::KeyCode as K;
    let file = "[Cmd1]\nName=Request_New_grid\n";
    for (id, bound) in [
        (ProfileId::Gwx, true),
        (ProfileId::Oae, true),
        (ProfileId::Stock, false),
    ] {
        let m = KeyMap::build_with(file, &aliases(&ProfileSettings::built_in(id)), None);
        assert_eq!(
            m.resolve(K::KeyM, true, false, false) == Resolved::Op(KeyOp::NewGrid),
            bound,
            "{id:?}"
        );
    }
}

/// OAE's fixed forward radar beside the rotating one comes with its optional tower mod:
/// only while that option's folder is laid over the data.
#[test]
fn the_fixed_front_radar_comes_with_the_tower_option() {
    let base = std::env::temp_dir().join(format!("opensh-tower-{}", std::process::id()));
    let data = base.join("data-root");
    let tower = base.join("MODS").join("ANVART_STIEBLER_TURMSR01R02");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&tower).unwrap();
    let limits = CompressionLimits::default();
    let front =
        |vfs: &Vfs, id| load_tuning(vfs, &ProfileSettings::built_in(id), &limits).fixed_front_radar;
    let mut vfs = Vfs::new([&data]).unwrap();
    assert!(
        !front(&vfs, ProfileId::Oae),
        "the pack's default: no option"
    );
    vfs.add_root(tower).unwrap();
    assert!(front(&vfs, ProfileId::Oae));
    assert!(!front(&vfs, ProfileId::Stock));
    assert!(!front(&vfs, ProfileId::Gwx));
    let _ = std::fs::remove_dir_all(base);
}
