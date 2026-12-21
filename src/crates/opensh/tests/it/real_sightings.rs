//! Real-data group `real_sightings`: how often the watch officer's sighting reports and the
//! contact dialog come at the start of each set's single missions
//! (`documentation/game/hud.md`, "Contact dialog"; `documentation/game/event-log.md`).
//! `#[ignore]`; roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`. Run from
//! `src/` with `cargo test -p opensh --profile realtest --test it real_sightings --
//! --ignored --nocapture`.

use opensh::combat::CombatView;
use opensh::session::{Session, load_scenario_as};
use opensh::spotting::{GunGate, Reaction, Spotting, kind_of};
use opensh_assets::AssetCache;
use opensh_gamesound::events::EventLog;
use opensh_gamesound::messages::Messages;
use opensh_gamesound::speech::Report;
use opensh_sim::sensors::acoustic::hostile;
use opensh_sim::{SimEventKind, Snapshot, TICKS_PER_SECOND};
use opensh_testkit::{par_map, par_sets};
use opensh_ui::hud::{SpottingAnswer, SpottingChoice};
use opensh_ui::missions::list_single_missions;

/// The watch officer's rest after a report comes from his own graph and clips in every set.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_sightings_the_watch_officer_rests_after_a_report() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::default();
        let graph = cache.state_graph(vfs, "UzoOfficer").expect("his graph");
        let clips: Vec<(String, f64)> = graph
            .clips_after_report()
            .map(|c| {
                let clip = cache
                    .anm_clip(vfs, c)
                    .unwrap_or_else(|| panic!("{set}: {c}"));
                (c.to_string(), clip.duration())
            })
            .collect();
        let rest: f64 = clips.iter().map(|c| c.1).sum();
        println!("{set}: {clips:?} = {rest:.2} s");
        assert!(
            !clips.is_empty() && (1.0..30.0).contains(&rest),
            "{set}: {rest}"
        );
    });
}

/// Game seconds each mission runs.
const SECONDS: u64 = 120;
/// Simulation ticks per second.
const TPS: u64 = TICKS_PER_SECOND as u64;

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_sightings_at_the_start_of_every_mission() {
    par_sets(|set, vfs| {
        let missions = list_single_missions(vfs, "en");
        let lines = par_map(&missions, |m| {
            let scenario = load_scenario_as(vfs, Some(&m.path), "slice", 1, None).unwrap();
            let mut s = Session::new(scenario).unwrap();
            s.log = EventLog::new(Messages::load(vfs, "en"), Default::default());
            s.set_data(vfs.clone());
            let mut spotting = Spotting::new(Default::default());
            let (mut reports, mut boxes) = (Vec::new(), Vec::new());
            let mut answered = false;
            // Per unit: how often the lookouts gained it, and when they last lost it.
            let mut gains: std::collections::BTreeMap<_, u32> = Default::default();
            let mut lost: std::collections::BTreeMap<_, Vec<(f64, f64)>> = Default::default();
            let mut sides: std::collections::BTreeMap<String, u32> = Default::default();
            for t in 0..SECONDS * TPS {
                let from = s.events.len();
                s.run(&[], 1, |_| 0.0);
                let events = s.events[from..].to_vec();
                let now = t as f64 / TPS as f64;
                for (_, r) in s.log.take_spoken() {
                    if matches!(r, Report::Spotted { .. } | Report::SmokeOnHorizon) {
                        reports.push(now);
                    }
                }
                // Another kind may have waited for the last answer.
                if events.is_empty() && !std::mem::take(&mut answered) {
                    continue;
                }
                let snap = Snapshot::capture(&s.state);
                // The kinds of enemy ship in sight before this tick's sightings.
                let gained = |id| {
                    events.iter().any(|e| {
                        matches!(e.kind, SimEventKind::ContactGained { target, .. } if target == id)
                    })
                };
                let me = snap.player.as_ref().map(|p| p.id);
                for e in &events {
                    match e.kind {
                        SimEventKind::ContactGained { observer, target }
                            if Some(observer) == me =>
                        {
                            *gains.entry(target).or_default() += 1;
                            if let Some(u) = snap.unit(target) {
                                *sides
                                    .entry(format!("{:?} {:?}", u.side, u.kind))
                                    .or_default() += 1;
                            }
                            if let Some(l) = lost.get_mut(&target).and_then(|l| l.last_mut()) {
                                l.1 = now;
                            }
                        }
                        SimEventKind::ContactLost { observer, target } if Some(observer) == me => {
                            lost.entry(target).or_default().push((now, f64::NAN));
                        }
                        _ => {}
                    }
                }
                let side = me.and_then(|m| snap.unit(m)).map(|u| u.side);
                let held: Vec<_> = snap
                    .contacts
                    .iter()
                    .filter(|c| !gained(c.target))
                    .filter_map(|c| snap.unit(c.target))
                    .filter(|u| u.alive && side.is_some_and(|s| hostile(s, u.side)))
                    .filter_map(kind_of)
                    .collect();
                let gate = GunGate::of(&snap, &CombatView::capture(&s.state, &events));
                for r in spotting.on_events(&events, &snap, gate) {
                    if let Reaction::Ask { unit, kind, .. } = r {
                        assert!(
                            !gained(unit) || !held.contains(&kind),
                            "{set} {}: a box for a {kind:?} with one in sight at {now:.0} s",
                            m.name
                        );
                        boxes.push((now, kind));
                        answered = true;
                        spotting.answer(&SpottingAnswer {
                            kind,
                            choice: SpottingChoice::Maintain,
                            set_default: false,
                        });
                    }
                }
            }
            assert!(
                reports.len() <= gains.values().sum::<u32>() as usize,
                "{set} {}: more sighting lines than sightings",
                m.name
            );
            // One line per ship: a second only after the contact ran out (60 s unseen).
            for (u, times) in lost.iter().filter(|(u, _)| gains[*u] > 1) {
                assert!(
                    gains[u] as usize <= times.len() + 1,
                    "{set} {}: {u:?}",
                    m.name
                );
            }
            let times: Vec<String> = reports.iter().map(|t| format!("{t:.0}")).collect();
            format!(
                "{:28} units {} {sides:?} regained {:?} reports {:2} [{}] boxes {:2} {:?}",
                m.name,
                gains.len(),
                gains
                    .iter()
                    .filter(|g| *g.1 > 1)
                    .map(|(u, n)| (*n, lost[u].clone()))
                    .collect::<Vec<_>>(),
                reports.len(),
                times.join(" "),
                boxes.len(),
                boxes
                    .iter()
                    .map(|(t, k)| (*t as u32, *k))
                    .collect::<Vec<_>>()
            )
        });
        println!("{set}:\n  {}", lines.join("\n  "));
    });
}
