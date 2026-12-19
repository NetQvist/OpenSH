//! The weapons screen's model ([`super::weapons_model`]) from the simulation's view.

use opensh_sim::snapshot::PlayerView;
use opensh_sim::weapons::{RestowView, StoresView, TransferView, TubeView, TubeWork};
use opensh_ui::hud::{SlotWork, SlotWorkKind, TubeModel};

use super::weapons_model;

/// Two bow tubes and a stern tube; the bow room has half its men, the stern room none.
fn view() -> PlayerView {
    let tube = |index: u8, stern: bool, type_index: Option<i32>| TubeView {
        index,
        stern,
        type_index,
        ..TubeView::default()
    };
    let transfer = |stern: bool, place: u8, left: f64, started: bool| TransferView {
        stern,
        outward: false,
        seconds_left: left,
        total: 400.0,
        place: Some(place),
        type_index: Some(3),
        started,
    };
    PlayerView {
        tubes: vec![
            tube(0, false, None),
            tube(1, false, Some(1)),
            tube(2, true, None),
        ],
        stores: StoresView {
            fore_reserve: vec![Some(0), None],
            aft_reserve: vec![None],
            fore_external: vec![Some(3), Some(3), None],
            aft_external: vec![Some(3)],
            tube_work: vec![
                Some(TubeWork {
                    type_index: Some(0),
                    unloading: false,
                    work_left: 60.0,
                    work_total: 120.0,
                    started: true,
                }),
                None,
                Some(TubeWork {
                    type_index: Some(2),
                    unloading: true,
                    work_left: 120.0,
                    work_total: 120.0,
                    started: false,
                }),
            ],
            transfers: vec![
                transfer(false, 1, 300.0, true),
                transfer(false, 0, 400.0, false),
                transfer(true, 0, 100.0, true),
            ],
            crew_pace: [0.5, 0.0],
            room_pace: [0.5, 0.0],
            ..StoresView::default()
        },
        surfaced: true,
        ..PlayerView::default()
    }
}

#[test]
fn tubes_and_containers_at_work_carry_their_progress_and_time() {
    let p = view();
    let lamps = vec![TubeModel::default(); p.tubes.len()];
    let w = weapons_model(&p, &lamps, 1, None);
    // Bow tube I: half loaded, 60 s of work at half pace: 120 s.
    assert_eq!(
        w.fore_tubes[0].work,
        Some(SlotWork {
            kind: SlotWorkKind::Loading,
            torpedo: Some(0),
            queued: false,
            seconds_left: Some(120.0),
            stern: false,
            done: 0.5,
        })
    );
    assert_eq!(w.fore_tubes[1].work, None);
    assert_eq!(w.fore_tubes[1].torpedo, Some(1));
    // The stern tube waits to be unloaded; nobody in the stern room: no time.
    let stern = w.aft_tubes[0].work.expect("unloading");
    assert_eq!(stern.kind, SlotWorkKind::Unloading);
    assert!(stern.queued && stern.seconds_left.is_none() && stern.done == 0.0);
    // Every ordered container shows its work: the bow ones a quarter done (600 s at half
    // pace) and waiting, the stern one without a time.
    let ext = &w.fore_external_work;
    assert_eq!(ext.len(), 3);
    let first = ext[1].expect("container 2 at work");
    assert_eq!(first.kind, SlotWorkKind::Moving);
    assert_eq!(first.torpedo, Some(3));
    assert_eq!(first.seconds_left, Some(600.0));
    assert!(!first.queued && (first.done - 0.25).abs() < 1e-6);
    let waiting = ext[0].expect("container 1 ordered");
    assert!(waiting.queued && waiting.done == 0.0);
    assert_eq!(ext[2], None);
    let aft = w.aft_external_work[0].expect("stern container at work");
    assert!(aft.stern && aft.seconds_left.is_none() && (aft.done - 0.75).abs() < 1e-6);
    // The torpedoes stay in their containers meanwhile.
    assert_eq!(w.fore_external, vec![Some(3), Some(3), None]);
    assert!(!w.submerged);
    // Nothing restowed, no damage.
    assert_eq!(w.fore_reserve_work, vec![None, None]);
    assert_eq!(w.aft_reserve_work, vec![None]);
    assert_eq!(w.room_damage, [0.0, 0.0]);
}

/// While the room's work is held (its pace 0, as rigged for silent running) the time left
/// is counted at the crew's pace; dived, the screen says so.
#[test]
fn held_work_counts_at_the_crews_pace_and_dived_shows() {
    let mut p = view();
    p.stores.room_pace = [0.0, 0.0];
    p.stores.crew_pace = [0.25, 0.0];
    p.surfaced = false;
    let lamps = vec![TubeModel::default(); p.tubes.len()];
    let w = weapons_model(&p, &lamps, 1, None);
    // 60 s of work at a quarter pace.
    let first = w.fore_tubes[0].work.expect("loading");
    assert_eq!(first.seconds_left, Some(240.0));
    assert_eq!(first.done, 0.5);
    assert!(w.submerged);
    // No men in the room: no time, whatever the room's pace.
    p.stores.crew_pace = [0.0, 0.0];
    p.stores.room_pace = [0.5, 0.0];
    let w = weapons_model(&p, &lamps, 1, None);
    assert_eq!(w.fore_tubes[0].work.expect("loading").seconds_left, None);
    // A piece of work of unknown size counts as not begun.
    p.stores.tube_work[0].as_mut().unwrap().work_total = 0.0;
    let w = weapons_model(&p, &lamps, 1, None);
    assert_eq!(w.fore_tubes[0].work.expect("loading").done, 0.0);
}

#[test]
fn restowed_places_carry_their_work_and_the_rooms_their_damage() {
    let mut p = view();
    p.stores.fore_reserve = vec![Some(0), Some(4), Some(1), None];
    let restow = |from: u8, to: u8, from_type, to_type, left: f64| RestowView {
        stern: false,
        from,
        to,
        from_type,
        to_type,
        seconds_left: left,
        total: 120.0,
        started: left < 120.0,
    };
    // Place 0 swaps with place 2 (a quarter done); place 1 waits to go to the empty place 3.
    p.stores.restows = vec![
        restow(0, 2, Some(0), Some(1), 90.0),
        restow(1, 3, Some(4), None, 120.0),
    ];
    p.stores.room_damage = [0.7, 0.2];
    let lamps = vec![TubeModel::default(); p.tubes.len()];
    let w = weapons_model(&p, &lamps, 1, None);
    let r = &w.fore_reserve_work;
    assert_eq!(r.len(), 4);
    // The bow room works at half pace: 90 s of work, 180 s.
    let arriving = |torpedo| SlotWork {
        kind: SlotWorkKind::Arriving,
        torpedo: Some(torpedo),
        queued: false,
        seconds_left: Some(180.0),
        stern: false,
        done: 0.25,
    };
    assert_eq!(r[0], Some(arriving(1)), "the type 1 comes to place 0");
    assert_eq!(r[2], Some(arriving(0)), "the type 0 to place 2");
    let leaving = r[1].expect("place 1 empties");
    assert_eq!(leaving.kind, SlotWorkKind::Moving);
    assert_eq!(leaving.torpedo, Some(4));
    assert!(leaving.queued && leaving.done == 0.0);
    let coming = r[3].expect("place 3 fills");
    assert_eq!(
        (coming.kind, coming.torpedo, coming.queued),
        (SlotWorkKind::Arriving, Some(4), true)
    );
    // The stern room has none; the torpedoes stay in place.
    assert_eq!(w.aft_reserve_work, vec![None]);
    assert_eq!(w.fore_reserve, vec![Some(0), Some(4), Some(1), None]);
    assert_eq!(w.room_damage, [0.7, 0.2]);
}
