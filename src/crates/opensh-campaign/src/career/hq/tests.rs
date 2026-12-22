use super::*;
use opensh_formats::menu::StringTable;

fn texts(lines: &[u8]) -> WorldTexts {
    let mut b = b"[STRINGS]\r\n4193=BdU\r\n".to_vec();
    b.extend_from_slice(lines);
    WorldTexts::from_table(StringTable::parse(&b))
}

/// A healthy boat with `tonnage` (no trouble at the default limits).
fn healthy(tonnage: f64) -> PatrolStanding {
    PatrolStanding {
        tonnage,
        hull: 1.0,
        fuel: 1.0,
    }
}

const LIMITS: (f64, f64) = (0.5, 0.25);

/// The share of `n` answers for `standing` under `rules` that `pick` accepts.
fn share(
    rules: &HqReplyRules,
    standing: PatrolStanding,
    n: u64,
    pick: impl Fn(StatusAnswer) -> bool,
) -> f64 {
    let hits = (0..n)
        .filter(|&k| pick(status_answer_kind(rules, LIMITS, standing, 11, k)))
        .count();
    hits as f64 / n as f64
}

const GWX: HqReplyRules = HqReplyRules {
    acknowledgement_one_in: 4,
    small_band_share: 0.5,
    hull_trouble: None,
    fuel_trouble: None,
};

#[test]
fn the_transmission_error_comes_one_in_sixteen() {
    let oae = HqReplyRules::default();
    let s = share(&oae, healthy(50_000.0), 20_000, |a| {
        a == StatusAnswer::TransmissionError
    });
    assert!((0.055..0.07).contains(&s), "{s}");
}

#[test]
fn the_trouble_line_comes_half_the_time_in_trouble() {
    let oae = HqReplyRules::default();
    // Hull below its limit: the hull line (about 15/16 x 1/2).
    let hull = PatrolStanding {
        hull: 0.3,
        ..healthy(50_000.0)
    };
    let s = share(&oae, hull, 20_000, |a| a == StatusAnswer::HullTrouble);
    assert!((0.44..0.50).contains(&s), "{s}");
    // Fuel only: the fuel line.
    let fuel = PatrolStanding {
        fuel: 0.1,
        ..healthy(50_000.0)
    };
    let s = share(&oae, fuel, 20_000, |a| a == StatusAnswer::FuelTrouble);
    assert!((0.44..0.50).contains(&s), "{s}");
    assert_eq!(
        share(&oae, fuel, 2_000, |a| a == StatusAnswer::HullTrouble),
        0.0
    );
    // At the limit is not below it.
    let at = PatrolStanding {
        hull: 0.5,
        fuel: 0.25,
        ..healthy(50_000.0)
    };
    assert_eq!(
        share(&oae, at, 2_000, |a| matches!(
            a,
            StatusAnswer::HullTrouble | StatusAnswer::FuelTrouble
        )),
        0.0
    );
}

#[test]
fn the_class_line_answers_from_twenty_thousand_tons() {
    let oae = HqReplyRules::default();
    for (t, class, id) in [
        (45_000.0, 3, 4839),
        (65_000.0, 4, 4840),
        (25_000.0, 2, 4838),
    ] {
        assert_eq!(tonnage_class(t), class);
        for k in 0..2_000 {
            let a = status_answer_kind(&oae, LIMITS, healthy(t), 5, k);
            assert!(
                a == StatusAnswer::TransmissionError || a == StatusAnswer::Class(class),
                "{t} t: {a:?}"
            );
        }
        assert_eq!(StatusAnswer::Class(class).ids(), id..=id);
    }
    assert_eq!(StatusAnswer::Class(6).ids(), 4842..=4842);
    for (t, class) in [
        (0.0, 0),
        (999.0, 0),
        (1_000.0, 1),
        (19_999.0, 1),
        (20_000.0, 2),
        (119_999.0, 6),
        (500_000.0, 6),
    ] {
        assert_eq!(tonnage_class(t), class, "{t}");
    }
}

#[test]
fn the_grades_follow_the_tonnage_under_the_first_class() {
    let oae = HqReplyRules::default();
    for (t, grade) in [
        (17_000.0, StatusAnswer::Grade15k),
        (12_000.0, StatusAnswer::Grade10k),
        (6_000.0, StatusAnswer::Grade5k),
    ] {
        let g = share(&oae, healthy(t), 10_000, |a| a == grade);
        let ack = share(&oae, healthy(t), 10_000, |a| {
            a == StatusAnswer::Acknowledgement
        });
        // The 1-in-8 acknowledgement first, then the grade.
        assert!((0.79..0.85).contains(&g), "{t}: {g}");
        assert!((0.09..0.14).contains(&ack), "{t}: {ack}");
    }
    // Under 2 000 t: an acknowledgement.
    let s = share(&oae, healthy(1_500.0), 5_000, |a| {
        a == StatusAnswer::Acknowledgement
    });
    assert!(s > 0.9, "{s}");
}

#[test]
fn the_small_band_follows_each_packs_odds() {
    // 3 000 t: the 5 000 t grade's lines with the pack's share after its shortcut:
    // OAE 7/8 x 3/4, GWX 3/4 x 1/2 of the answers that are not the error.
    let grade = |rules: &HqReplyRules| {
        let all: Vec<StatusAnswer> = (0..40_000)
            .map(|k| status_answer_kind(rules, LIMITS, healthy(3_000.0), 3, k))
            .filter(|a| *a != StatusAnswer::TransmissionError)
            .collect();
        assert!(
            all.iter()
                .all(|a| matches!(a, StatusAnswer::Grade5k | StatusAnswer::Acknowledgement))
        );
        all.iter().filter(|a| **a == StatusAnswer::Grade5k).count() as f64 / all.len() as f64
    };
    let oae = grade(&HqReplyRules::default());
    let gwx = grade(&GWX);
    assert!((0.64..0.675).contains(&oae), "OAE {oae}");
    assert!((0.36..0.39).contains(&gwx), "GWX {gwx}");
}

#[test]
fn a_negative_patrol_is_reprimanded_and_no_gain_encouraged() {
    let oae = HqReplyRules::default();
    let neg = share(&oae, healthy(-3_000.0), 5_000, |a| {
        a == StatusAnswer::Reprimand
    });
    assert!((0.92..0.96).contains(&neg), "{neg}");
    // No tonnage, healthy: the encouragement 1 in 2 (class 0), else an acknowledgement.
    let enc = share(&oae, healthy(0.0), 20_000, |a| {
        a == StatusAnswer::Encouragement
    });
    assert!((0.44..0.50).contains(&enc), "{enc}");
    // In trouble with no gain: never the encouragement.
    let trouble = PatrolStanding {
        fuel: 0.1,
        ..healthy(0.0)
    };
    assert_eq!(
        share(&oae, trouble, 5_000, |a| a == StatusAnswer::Encouragement),
        0.0
    );
}

#[test]
fn the_answer_is_one_seeded_line_and_the_hull_line_falls_back() {
    let t = texts(
        b"4836=Error.\r\n4837=Start return!\r\n4839=Commended.\r\n4835=Hostile only.\r\n\
          4851=Received.\r\n4197=More!\r\n4198=Well done.\r\n",
    );
    let oae = HqReplyRules::default();
    let a = status_answer(&t, &oae, LIMITS, healthy(45_000.0), 9, 4);
    assert_eq!(a, status_answer(&t, &oae, LIMITS, healthy(45_000.0), 9, 4));
    assert!(
        matches!(a.as_deref(), Some("BdU: Commended.") | Some("BdU: Error.")),
        "{a:?}"
    );
    // The hull line (4834) is in neither pack: the fuel line stands in.
    let hull = PatrolStanding {
        hull: 0.1,
        ..healthy(45_000.0)
    };
    let k = (0..200)
        .find(|&k| status_answer_kind(&oae, LIMITS, hull, 9, k) == StatusAnswer::HullTrouble)
        .unwrap();
    assert_eq!(
        status_answer(&t, &oae, LIMITS, hull, 9, k).as_deref(),
        Some("BdU: Start return!")
    );
    // A line the set lacks altogether: stock's answer.
    let k = (0..200)
        .find(|&k| {
            status_answer_kind(&oae, LIMITS, healthy(12_000.0), 9, k) == StatusAnswer::Grade10k
        })
        .unwrap();
    assert_eq!(
        status_answer(&t, &oae, LIMITS, healthy(12_000.0), 9, k).as_deref(),
        Some("BdU: Well done.")
    );
    assert_eq!(
        stock_status_answer(&t, StockAnswer::NoTonnage).as_deref(),
        Some("BdU: More!")
    );
    assert!(stock_status_answer(&WorldTexts::default(), StockAnswer::Tonnage).is_none());
}

#[test]
fn the_patrol_tonnage_counts_wrong_sinkings_against_it() {
    let t = patrol_tonnage([
        (KillSide::Allied, 5_000.0),
        (KillSide::Neutral, 2_000.0),
        (KillSide::Axis, 4_000.0),
    ]);
    assert_eq!(t, -1_000.0);
    assert_eq!(patrol_tonnage([]), 0.0);
}

#[test]
fn the_trouble_limits_come_from_the_run_the_profile_or_the_registry() {
    let none = Tunables::default();
    assert_eq!(HqReplyRules::default().trouble_limits(&none), (0.5, 0.25));
    let profile = HqReplyRules {
        hull_trouble: Some(0.4),
        fuel_trouble: Some(0.2),
        ..HqReplyRules::default()
    };
    assert_eq!(profile.trouble_limits(&none), (0.4, 0.2));
    let mut run = Tunables::default();
    run.set(Tunable::HqHullTrouble, 0.3).unwrap();
    assert_eq!(profile.trouble_limits(&run), (0.3, 0.2));
}

#[test]
fn weather_reply_only_where_the_set_has_the_line() {
    let t = texts(b"4853=Weather noted.\r\n");
    // A plain log entry, no sender.
    assert_eq!(weather_reply(&t).as_deref(), Some("Weather noted."));
    assert!(weather_reply(&WorldTexts::default()).is_none());
}

#[test]
fn sinking_replies_follow_the_grades() {
    let t = texts(
        b"4835=Enemies only.\r\n4838=Results noted (c).\t; 20000- 40000t\r\n\
          4843=Results noted (d).\r\n4844=Results noted (e).\r\n",
    );
    assert_eq!(
        replies(&t, 1, 0, 9000.0, 15_000.0, 24_000.0, false),
        vec!["BdU: Results noted (c).".to_string()]
    );
    assert_eq!(replies(&t, 1, 0, 16_000.0, 0.0, 16_000.0, false).len(), 1);
    assert!(replies(&t, 1, 0, 1_000.0, 0.0, 1_000.0, false).is_empty());
    assert_eq!(
        replies(&t, 1, 0, 1.0, 0.0, 1.0, true),
        vec!["BdU: Enemies only.".to_string()]
    );
    assert!(replies(&WorldTexts::default(), 1, 0, 30_000.0, 0.0, 30_000.0, false).is_empty());
}

#[test]
fn contact_replies_come_from_eleven_minutes_and_by_six_hours() {
    let t0 = CampaignTime(10_000);
    let d: Vec<(f64, bool)> = (0..4000u64).map(|s| contact_reply_delay(s, t0)).collect();
    assert!(d.iter().all(|&(m, _)| (11.0..=361.0).contains(&m)));
    let mut m: Vec<f64> = d.iter().map(|x| x.0).collect();
    m.sort_by(f64::total_cmp);
    // Half within about 35 minutes past the first check; the mean about 52.
    let median = m[m.len() / 2];
    let mean = m.iter().sum::<f64>() / m.len() as f64;
    assert!((40.0..52.0).contains(&median), "{median}");
    assert!((50.0..62.0).contains(&mean), "{mean}");
    // The forced reply is rare (about 1 in 1000) and always at the six-hour limit.
    let forced = d.iter().filter(|x| x.1).count();
    assert!(forced < 20, "{forced}");
    assert!(d.iter().filter(|x| x.1).all(|x| x.0 >= 360.0));
    assert_eq!(contact_reply_delay(3, t0), contact_reply_delay(3, t0));
}

#[test]
fn status_answers_come_from_ten_minutes_and_by_the_hour() {
    let t0 = CampaignTime(10_000);
    let d: Vec<(f64, bool)> = (0..4000u64).map(|s| status_reply_delay(s, t0)).collect();
    let check = STATUS_REPLY_CHECK_S / 60.0;
    assert!(d.iter().all(|&(m, _)| (10.0..=60.0 + check).contains(&m)));
    let mut m: Vec<f64> = d.iter().map(|x| x.0).collect();
    m.sort_by(f64::total_cmp);
    let median = m[m.len() / 2];
    assert!((24.0..31.0).contains(&median), "{median}");
    // Forced at the hour about 1 in 8 (0.94 to the 33 checks between).
    let forced = d.iter().filter(|x| x.1).count() as f64 / d.len() as f64;
    assert!((0.10..0.16).contains(&forced), "{forced}");
    assert!(d.iter().filter(|x| x.1).all(|x| x.0 >= 60.0));
    assert!(d.iter().filter(|x| !x.1).all(|x| x.0 < 60.0));
    assert_eq!(status_reply_delay(3, t0), status_reply_delay(3, t0));
}

#[test]
fn a_status_report_gets_one_answer_and_one_per_two_hours() {
    let mut s = StatusReplies::default();
    let t0 = CampaignTime(10_000);
    assert!(s.sent(t0, 7, StockAnswer::Tonnage));
    let due = s.due.unwrap();
    assert!((10..=61).contains(&(due.0 - t0.0)), "{}", due.0 - t0.0);
    assert!(
        !s.sent(t0.plus_minutes(5.0), 7, StockAnswer::Tonnage),
        "one answer waits"
    );
    assert!(!s.take_due(t0.plus_minutes(5.0)));
    assert!(s.take_due(due));
    assert!(!s.take_due(due.plus_minutes(1.0)), "exactly one answer");
    // Within two hours of the last report: no new answer.
    assert!(!s.sent(t0.plus_minutes(119.0), 7, StockAnswer::Tonnage));
    assert!(s.sent(t0.plus_minutes(120.0), 7, StockAnswer::Tonnage));
    assert!(s.due.is_some());
}

/// Stock's answer is fixed as the report is sent: out of torpedoes she is called home, whatever
/// she has sunk; else the tonnage decides.
#[test]
fn a_boat_without_torpedoes_is_called_home() {
    assert_eq!(StockAnswer::of(0, true), StockAnswer::NoTorpedoes);
    assert_eq!(StockAnswer::of(0, false), StockAnswer::NoTorpedoes);
    assert_eq!(StockAnswer::of(1, true), StockAnswer::Tonnage);
    assert_eq!(StockAnswer::of(14, false), StockAnswer::NoTonnage);
    let t0 = CampaignTime(10_000);
    let mut s = StatusReplies::default();
    assert!(s.sent(t0, 7, StockAnswer::NoTorpedoes));
    // A second report before the answer changes nothing.
    assert!(!s.sent(t0.plus_minutes(1.0), 7, StockAnswer::Tonnage));
    assert_eq!(s.stock, StockAnswer::NoTorpedoes);
}
