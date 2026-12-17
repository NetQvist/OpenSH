//! `Persist` for the world's patrol state (`saves.md`, "[game campaign]"): the report
//! clock, the generated orders with their packs, the other boats' attacks and the resupply
//! state. Air patrols persist
//! in `crate::air`. The contact reports themselves are transient (radio lines in the log).

use opensh_save::{persist_enum, persist_newtype, persist_struct};

use super::attacks::{BoatAttacks, SunkShip};
use super::orders::{InterceptOrder, Pack, PackBoat, RadioLine, WorldOrders};
use super::reports::{ContactKind, ContactReports};
use super::resupply::ResupplyState;
use crate::time::CampaignTime;

persist_newtype!(CampaignTime);
persist_enum!(ContactKind {
    Convoy as "convoy",
    TaskForce as "task force",
    Ships as "ships",
});
persist_struct!(ContactReports { seed, slots, made } [skip: contacts]);
persist_struct!(PackBoat { name, arrives, lost [if_saved], place [if_saved] });
persist_struct!(Pack { boats, assembled, failed [if_saved] });
persist_struct!(RadioLine { due, text });
persist_struct!(InterceptOrder {
    group,
    issued,
    expires,
    kind,
    grid,
    last_known,
    done,
    failed,
    pack,
    last_report [if_saved],
    player_holds [if_saved],
    updated [if_saved],
});
persist_struct!(WorldOrders {
    seed,
    orders,
    pending [if_saved "n"],
    sent [if_saved],
} [skip: contacts, intercept, packs, rules, sea, conditions]);
persist_struct!(SunkShip {
    boat,
    group,
    name,
    class,
    tonnage,
    at,
});
persist_struct!(BoatAttacks {
    seed,
    kills,
    gone,
    last,
    attacks,
} [skip: rules]);
persist_struct!(ResupplyState {
    seed,
    last_tanker,
    supplies,
    docked_at,
    alongside,
    operation [if_saved],
} [skip: asked_beside]);

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_save::{Persist, SaveDoc};

    fn round_trip<T: Persist + Default + PartialEq + std::fmt::Debug>(a: &T) {
        let mut doc = SaveDoc::default();
        a.save(doc.section_mut("w"), "x");
        let mut b = T::default();
        b.load(doc.section("w").unwrap(), "x").unwrap();
        assert_eq!(&b, a);
    }

    #[test]
    fn world_state_round_trips() {
        let t = CampaignTime::from_codes(19420601, 1230).unwrap();
        let mut r = ContactReports::new(9);
        r.slots.insert(77, 3);
        r.made = 4;
        round_trip(&r);
        let o = WorldOrders {
            seed: 9,
            orders: vec![InterceptOrder {
                group: 77,
                issued: t,
                expires: t.plus_minutes(60.0),
                kind: ContactKind::TaskForce,
                grid: "AN 1234".into(),
                last_known: glam::DVec3::new(1.0, 0.0, -2.5),
                done: Some(t),
                failed: false,
                pack: Pack {
                    boats: vec![PackBoat {
                        name: "U-99".into(),
                        arrives: t,
                        lost: true,
                        place: glam::DVec3::new(5.0, 0.0, -7.0),
                    }],
                    assembled: true,
                    failed: true,
                },
                last_report: t,
                player_holds: true,
                updated: t.plus_minutes(5.0),
            }],
            pending: vec![RadioLine {
                due: t.plus_minutes(12.0),
                text: "Pack is on the way.".into(),
            }],
            sent: 3,
            ..Default::default()
        };
        round_trip(&o);
        let s = ResupplyState {
            seed: 9,
            last_tanker: Some(t),
            supplies: 2,
            docked_at: Some("Cadiz".into()),
            alongside: Some(("Cadiz".into(), t)),
            operation: Some(("Cadiz".into(), t.plus_minutes(30.0))),
            ..Default::default()
        };
        round_trip(&s);
    }
}
