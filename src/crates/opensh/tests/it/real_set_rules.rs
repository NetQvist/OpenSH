//! The data set's values live in their owners, not in process globals (ADR 0010): stock and
//! the packs, opened at once on threads of their own (as the real-data tests run), each see
//! their own profile, report rules, living-world switches, optics and station cameras.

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
        let (_, patrol) = opensh::campaign::patrol_scenario(vfs, &start, 3, rules.world).unwrap();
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
            opensh::profile::read_optics(vfs),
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
