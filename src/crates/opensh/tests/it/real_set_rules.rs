//! The data set's values live in their owners, not in process globals: stock and
//! the packs, opened at once on threads of their own (as the real-data tests run), each see
//! their own profile, report rules, living-world switches, optics and station cameras; and
//! each set's time-compression rules for campaign news and later contact dialogs, and its
//! CAM ships.

use opensh::campaign::PatrolStart;
use opensh::profile::{GameProfile, SetRules};
use opensh_app::profile::{self, ProfileSettings};
use opensh_formats::menu::StringTable;
use opensh_gamesound::events::EventLog;
use opensh_gamesound::messages::Messages;

#[test]
#[ignore = "needs OPENSH_DATA and a pack"]
fn real_set_rules_parallel_sets_keep_their_own() {
    let seen = opensh_testkit::par_sets(|label, vfs| {
        let found = profile::detect(vfs);
        let chosen = GameProfile {
            settings: ProfileSettings::built_in(found.id),
            profile: found,
            mod_options: Default::default(),
            mod_applied: Vec::new(),
        };
        let rules = SetRules::of(vfs, &chosen);
        // What the owners hold, made after every set's rules exist.
        let log = EventLog::new(
            Messages::from_table(StringTable::default()),
            rules.reports.clone(),
        );
        let start = PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "SSTypeVIIC", 50.0).unwrap();
        let (_, patrol) =
            opensh::campaign::patrol_scenario(vfs, &start, 3, rules.world.clone()).unwrap();
        let saves = opensh::campaign::career::save_profile(vfs, rules.profile);
        assert_eq!(
            log.rules(),
            &rules.reports,
            "{label}: the log's report rules"
        );
        assert_eq!(
            patrol.world().rules(),
            &rules.world,
            "{label}: the world's switches"
        );
        assert_eq!(
            saves.id,
            rules.profile.as_str(),
            "{label}: the saves' profile"
        );
        assert_eq!(
            *rules.optics,
            opensh::profile::read_optics(vfs)
                .with_engine_reticle(opensh::profile::engine_reticle(&chosen.settings)),
            "{label}: optics"
        );
        println!("{label}: {:?} world {:?}", rules.profile, rules.world);
        rules
    });
    for (i, a) in seen.iter().enumerate() {
        for b in &seen[i + 1..] {
            assert_ne!(a.profile, b.profile, "each set its own profile");
            assert_ne!(
                a.world, b.world,
                "stock and the packs differ in the living world"
            );
        }
    }
}

/// Each set's news and dialog rules with its data's limits: a campaign news message drops
/// stock to ×1 and leaves the packs' compression alone; later ship dialogs keep compression
/// in GWX (6 game hours), are capped at ×128 in OAE, and every dialog drops in stock.
#[test]
#[ignore = "needs OPENSH_DATA and a pack"]
fn real_set_rules_news_and_later_dialogs() {
    use opensh::profile::{CompressionLimits, NO_CAP};
    use opensh_app::profile::ProfileId;
    opensh_testkit::par_sets(|label, vfs| {
        let id = profile::detect(vfs).id;
        let l = CompressionLimits::load(vfs, &ProfileSettings::built_in(id));
        let dialog = l.dialog.map(|d| (d.later_cap, d.reset_seconds));
        println!(
            "{label}: news {:?}, dialog {dialog:?}, radio report {}",
            l.news_cap(),
            l.radio_report
        );
        match id {
            ProfileId::Stock => {
                assert_eq!(l.news_cap(), Some(1), "{label}");
                assert_eq!(dialog, None, "{label}");
            }
            ProfileId::Oae => {
                assert_eq!(l.news_cap(), None, "{label}");
                assert_eq!(dialog, Some((128, 6 * 3600)), "{label}");
            }
            ProfileId::Gwx => {
                assert_eq!(l.news_cap(), None, "{label}");
                assert_eq!(dialog, Some((NO_CAP, 6 * 3600)), "{label}");
            }
            ProfileId::Unknown => panic!("{label}: profile not detected"),
        }
    });
}

/// Each set's CAM ships (`AirCover::is_cam_ship`: one aircraft in every air group): the
/// catapult merchant classes, never a fleet or escort carrier; their one flight per
/// mission only in GWX (`[CAMPAIGN WORLD] CamOneFlight`).
#[test]
#[ignore = "needs OPENSH_DATA and a pack"]
fn real_set_rules_cam_ships() {
    use opensh_campaign::Campaign;
    use opensh_campaign::air::AirCover;
    opensh_testkit::par_sets(|label, vfs| {
        let cover = AirCover::load(vfs, &Campaign::load(vfs).expect("campaign loads"));
        let cam: Vec<&String> = cover
            .carriers
            .keys()
            .filter(|c| cover.is_cam_ship(c))
            .collect();
        println!(
            "{label}: CAM ships {cam:?} of {} carriers",
            cover.carriers.len()
        );
        assert!(
            cover.carriers.len() > cam.len(),
            "{label}: carriers stay carriers"
        );
        let id = profile::detect(vfs).id;
        let one_flight =
            opensh::profile::world_rules(&ProfileSettings::built_in(id)).cam_one_flight;
        println!("{label}: one flight per mission {one_flight}");
        assert_eq!(
            one_flight,
            id == opensh_app::profile::ProfileId::Gwx,
            "{label}"
        );
        match id {
            opensh_app::profile::ProfileId::Stock => assert!(cam.is_empty(), "{label}"),
            _ => assert_eq!(cam.len(), 1, "{label}: the pack's catapult merchant"),
        }
    });
}
