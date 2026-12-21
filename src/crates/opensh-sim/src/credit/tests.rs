use glam::DVec3;

use super::*;
use crate::physics::ShipParams;
use crate::state::{Body, ClassParams, Side, UnitClass, UnitKind};
use crate::time::Tick;

/// The player's boat, an enemy merchant, a friendly ship, an escort, an AI boat and
/// the player's torpedo (all slots in one state).
struct Scene {
    state: SimState,
    player: UnitId,
    merchant: UnitId,
    friend: UnitId,
    escort: UnitId,
    ai_boat: UnitId,
    torpedo: UnitId,
}

fn scene() -> Scene {
    let mut state = SimState::new(1);
    let class = state.add_class(UnitClass {
        name: "ship".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams::default()),
    });
    let mut add = |name: &str, kind, side, player| {
        state.spawn(name, kind, side, class, player, Body::default())
    };
    let player = add("boat", UnitKind::Submarine, Side::Axis, true);
    let merchant = add("merchant", UnitKind::Ship, Side::Allies, false);
    let friend = add("friend", UnitKind::Ship, Side::Axis, false);
    let escort = add("escort", UnitKind::Ship, Side::Allies, false);
    let ai_boat = add("ai", UnitKind::Submarine, Side::Axis, false);
    let torpedo = add("torpedo", UnitKind::Torpedo, Side::Axis, false);
    Scene {
        state,
        player,
        merchant,
        friend,
        escort,
        ai_boat,
        torpedo,
    }
}

fn at(tick: u64, kind: SimEventKind) -> SimEvent {
    SimEvent {
        tick: Tick(tick),
        kind,
    }
}

/// The soak test's losses: a grounding, a mine, an escort ramming a merchant, a
/// friendly ship lost to a mine, another boat's torpedo: none is the player's.
#[test]
fn losses_to_the_sea_and_others_are_not_credited() {
    let s = scene();
    let mut c = PlayerCredit::default();
    let p = DVec3::ZERO;
    let events = [
        at(
            1,
            SimEventKind::SeabedContact {
                unit: s.merchant,
                speed: 3.0,
                damaged: true,
            },
        ),
        at(
            1,
            SimEventKind::MineDetonated {
                unit: s.escort,
                position: p,
            },
        ),
        at(
            1,
            SimEventKind::Collision {
                a: s.escort,
                b: s.merchant,
                speed: 4.0,
            },
        ),
        at(
            1,
            SimEventKind::MineDetonated {
                unit: s.friend,
                position: p,
            },
        ),
        at(
            1,
            SimEventKind::TorpedoFired {
                shooter: s.ai_boat,
                torpedo: s.torpedo,
                tube: 0,
                aimed: None,
            },
        ),
        at(
            2,
            SimEventKind::TorpedoHit {
                torpedo: s.torpedo,
                target: s.merchant,
                position: p,
            },
        ),
        at(3, SimEventKind::Sunk { unit: s.merchant }),
        at(3, SimEventKind::Sunk { unit: s.escort }),
        at(3, SimEventKind::Sunk { unit: s.friend }),
    ];
    c.note(&s.state, s.player, &events);
    for u in [s.merchant, s.friend, s.escort, s.ai_boat] {
        assert!(!c.hit(u), "{u:?}");
    }
}

/// The player's torpedo (fired in one batch, hitting in a later one), a shell whose
/// target burns and sinks much later, a ram and the friendly ship the player shelled.
#[test]
fn the_players_hits_are_credited() {
    let s = scene();
    let mut c = PlayerCredit::default();
    let p = DVec3::ZERO;
    c.note(
        &s.state,
        s.player,
        &[at(
            1,
            SimEventKind::TorpedoFired {
                shooter: s.player,
                torpedo: s.torpedo,
                tube: 1,
                aimed: None,
            },
        )],
    );
    c.note(
        &s.state,
        s.player,
        &[at(
            90,
            SimEventKind::TorpedoHit {
                torpedo: s.torpedo,
                target: s.merchant,
                position: p,
            },
        )],
    );
    assert!(c.hit(s.merchant));
    c.note(
        &s.state,
        s.player,
        &[
            at(
                100,
                SimEventKind::ShellHit {
                    shooter: s.player,
                    mount: 0,
                    target: s.escort,
                    position: p,
                },
            ),
            at(
                100,
                SimEventKind::ShellHit {
                    shooter: s.player,
                    mount: 0,
                    target: s.friend,
                    position: p,
                },
            ),
        ],
    );
    // Burning for an hour; nothing of the player's in between.
    c.note(
        &s.state,
        s.player,
        &[at(
            72_000,
            SimEventKind::Damaged {
                unit: s.escort,
                integrity: 0.0,
            },
        )],
    );
    c.note(
        &s.state,
        s.player,
        &[at(72_001, SimEventKind::Sunk { unit: s.escort })],
    );
    assert!(c.hit(s.escort));
    // A friendly ship the player hit stays the player's (the data's penalty applies).
    assert!(c.hit(s.friend));
    c.note(
        &s.state,
        s.player,
        &[at(
            72_100,
            SimEventKind::Collision {
                a: s.ai_boat,
                b: s.player,
                speed: 2.0,
            },
        )],
    );
    assert!(c.hit(s.ai_boat));
    assert!(!c.hit(s.player) && !c.hit(UnitId(99)));
}

/// Two player boats (multiplayer): each one's hits count, and a kill goes to the boat
/// whose hit came last; one boat alone is exactly `note`.
#[test]
fn several_boats_credit_the_last_hit() {
    let mut s = scene();
    // The AI boat becomes the second player boat.
    s.state.units[s.ai_boat.index()].player = true;
    s.state.refresh_player();
    let players = [s.player, s.ai_boat];
    let p = DVec3::ZERO;
    let mut c = PlayerCredit::default();
    c.note_all(
        &s.state,
        &players,
        &[
            at(
                1,
                SimEventKind::TorpedoFired {
                    shooter: s.ai_boat,
                    torpedo: s.torpedo,
                    tube: 0,
                    aimed: None,
                },
            ),
            at(
                2,
                SimEventKind::ShellHit {
                    shooter: s.player,
                    mount: 0,
                    target: s.merchant,
                    position: p,
                },
            ),
        ],
    );
    assert!(c.hit(s.merchant));
    assert_eq!(c.by(s.merchant), Some(s.player));
    c.note_all(
        &s.state,
        &players,
        &[at(
            50,
            SimEventKind::TorpedoHit {
                torpedo: s.torpedo,
                target: s.merchant,
                position: p,
            },
        )],
    );
    assert_eq!(
        c.by(s.merchant),
        Some(s.ai_boat),
        "the second boat's torpedo"
    );
    c.note_all(
        &s.state,
        &players,
        &[at(
            60,
            SimEventKind::Collision {
                a: s.escort,
                b: s.ai_boat,
                speed: 2.0,
            },
        )],
    );
    assert_eq!(c.by(s.escort), Some(s.ai_boat));
    assert!(!c.hit(s.friend));
    // One boat: the single-player bookkeeping, no boats named.
    let mut one = PlayerCredit::default();
    let mut two = PlayerCredit::default();
    let events = [at(
        3,
        SimEventKind::ShellHit {
            shooter: s.player,
            mount: 0,
            target: s.escort,
            position: p,
        },
    )];
    one.note(&s.state, s.player, &events);
    two.note_all(&s.state, &[s.player], &events);
    assert_eq!(one, two);
    assert!(two.by.is_empty());
}
