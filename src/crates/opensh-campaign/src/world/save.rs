//! The world's patrol state in a patrol save (`saves.md`, `game.campaign`): the report
//! clock, the generated orders with their packs, the other boats' attacks and the resupply
//! state, each deriving its save (the rules, the sea and the cached contacts are left out
//! and kept from the rebuilt world). Air patrols save in `crate::air`. The contact reports themselves are transient (radio lines in the log).

#[cfg(test)]
mod tests {
    use super::super::orders::{InterceptOrder, Pack, PackBoat, RadioLine, WorldOrders};
    use super::super::reports::{ContactKind, ContactReports};
    use super::super::resupply::ResupplyState;
    use crate::time::CampaignTime;

    fn round_trip<T>(a: &T)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + Default + PartialEq + std::fmt::Debug,
    {
        let text = opensh_save::json::to_text(&opensh_save::to_value(a));
        let mut b = T::default();
        opensh_save::load_into(&mut b, &opensh_save::parse_value(&text).unwrap()).unwrap();
        assert_eq!(&b, a);
        assert_eq!(opensh_save::json::to_text(&opensh_save::to_value(&b)), text);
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
