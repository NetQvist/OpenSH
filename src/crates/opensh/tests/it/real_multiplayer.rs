//! Multiplayer (`opensh::net_game`, ADR 0025) over loopback on the stock data: a host and a
//! client, each with its own simulation thread in lockstep, play a multiplayer mission
//! with two seats; orders come from both sides; the state hashes stay equal and the
//! client's orders move its boat on both machines. A disturbed client resyncs. Ignored by
//! default; run from `src/` with `OPENSH_DATA`:
//! `cargo test -p opensh --profile realtest --test it -- --ignored real_multiplayer`.

use std::time::{Duration, Instant};

use opensh::net_game::battle::Prep;
use opensh::net_game::headless::{ClientLobby, HostLobby, Machine};
use opensh::net_game::{NetControl, NetStatus};
use opensh::sim_thread::SimControl;
use opensh_net::{GameMode, SessionSettings};
use opensh_sim::{Command, EngineOrder, Snapshot, Tick, UnitId};

/// The stock multiplayer mission played.
const MISSION: &str = "MorningWolfpack";
/// Game time played, seconds.
const SECONDS: u64 = 120;
/// Time compression asked by both.
const COMPRESSION: u32 = 8;

fn prep() -> Option<Prep> {
    let (_, vfs) = opensh_testkit::data_sets()
        .into_iter()
        .find(|(set, _)| *set == "stock")?;
    let vfs = (*vfs).clone();
    Some(Prep {
        rules: opensh::profile::SetRules::detect(&vfs),
        profile: opensh::profile::GameProfile::choose(&vfs, None, None),
        floor: None,
        vfs,
    })
}

/// A host and a joined client in the battle.
fn pair(prep: &Prep) -> (Machine, Machine) {
    let settings = SessionSettings {
        name: "test".into(),
        max_players: 2,
        mode: GameMode::Mission(MISSION.into()),
        ..SessionSettings::default()
    };
    let lobby = HostLobby::open(prep.clone(), "127.0.0.1:0", settings, "host").unwrap();
    let address = format!("127.0.0.1:{}", lobby.port());
    let client_prep = prep.clone();
    let client = std::thread::spawn(move || {
        let lobby = ClientLobby::join(client_prep, &address, "client", "").unwrap();
        let start = lobby.wait_start(Duration::from_secs(120)).unwrap();
        lobby.machine(&start, COMPRESSION).unwrap()
    });
    lobby.wait_ready(2, Duration::from_secs(60)).unwrap();
    let start = lobby.start("en", 7, 0).unwrap();
    assert_eq!(start.seats.len(), 2);
    let host = lobby.machine(&start, COMPRESSION).unwrap();
    let client = client.join().unwrap();
    assert_ne!(host.me, client.me, "each machine has its own boat");
    (host, client)
}

/// Runs both machines to `end`, calling `act(is_host, machine, snapshot)` on every new
/// snapshot of each; their end statuses and last snapshots.
fn run_both(
    host: &mut Machine,
    client: &mut Machine,
    end: Tick,
    mut act: impl FnMut(bool, &Machine, &Snapshot),
) -> ([NetStatus; 2], [Snapshot; 2]) {
    host.send(SimControl::Net(NetControl::StopAt(end)));
    client.send(SimControl::Net(NetControl::StopAt(end)));
    let deadline = Instant::now() + Duration::from_secs(SECONDS / u64::from(COMPRESSION) * 6 + 120);
    let mut seen = [None, None];
    loop {
        for (i, m) in [&mut *host, &mut *client].into_iter().enumerate() {
            if let Some(s) = m.latest()
                && seen[i] != Some(s.tick)
            {
                seen[i] = Some(s.tick);
                act(i == 0, m, &s);
            }
        }
        let (h, c) = (host.status().unwrap(), client.status().unwrap());
        if h.tick >= end.0 && c.tick >= end.0 {
            // The last publishes, at the end tick.
            std::thread::sleep(Duration::from_millis(100));
            let hs = host.latest().unwrap();
            let cs = client.latest().unwrap();
            return ([h, c], [(*hs).clone(), (*cs).clone()]);
        }
        assert!(
            Instant::now() < deadline,
            "host at {}, client at {} of {}",
            h.tick,
            c.tick,
            end.0
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn unit(s: &Snapshot, id: UnitId) -> &opensh_sim::snapshot::UnitView {
    &s.units[id.index()]
}

/// Two minutes at ×8: a speed and course change from each side and a torpedo from the
/// client, the hashes compared every 600 ticks and the whole state at the end.
#[test]
#[ignore]
fn real_multiplayer_two_players_stay_in_step() {
    let Some(prep) = prep() else {
        return;
    };
    let t = Instant::now();
    let (mut host, mut client) = pair(&prep);
    println!("multiplayer: both machines ready in {:.1?}", t.elapsed());
    let t = Instant::now();
    let (host_boat, client_boat) = (host.me.unwrap(), client.me.unwrap());
    let end = Tick(host.start.0 + SECONDS * 20);
    let start_heading = host
        .latest()
        .map(|s| unit(&s, client_boat).heading)
        .unwrap();
    let (mut given, mut fired) = ([false; 2], false);
    let (status, snaps) = run_both(&mut host, &mut client, end, |is_host, m, s| {
        let at = s.tick.0 - m.start.0;
        if is_host && !given[0] && at >= 200 {
            m.order(Command::Telegraph(EngineOrder::Standard));
            m.order(Command::Course(1.0));
            given[0] = true;
        }
        if !is_host && !given[1] && at >= 100 {
            m.order(Command::Telegraph(EngineOrder::Full));
            m.order(Command::Course(2.5));
            given[1] = true;
        }
        if !is_host && !fired && at >= 600 {
            m.order(Command::Fire {
                tube: 0,
                course: unit(s, client_boat).heading,
                depth: 4.0,
                speed_setting: 0,
            });
            fired = true;
        }
    });
    let [h, c] = status;
    println!(
        "multiplayer: {} ticks in {:.1?}; host {h:?}; client {c:?}",
        SECONDS * 20,
        t.elapsed()
    );
    assert_eq!(h.tick, c.tick);
    assert_eq!(h.state_hash, c.state_hash, "the state hashes at the end");
    assert_eq!(h.full_hash, c.full_hash, "the whole state at the end");
    assert!(
        c.checked >= (SECONDS * 20 / 600) as u32,
        "{} hashes compared",
        c.checked
    );
    assert_eq!(c.mismatches, 0);
    assert_eq!(c.resyncs, 0);
    // The client's orders moved its boat on both machines, the same.
    for s in &snaps {
        // Ordered to 2.5 rad from about 5.4 rad: turning to port.
        let b = unit(s, client_boat);
        assert!(
            start_heading - b.heading > 0.5,
            "heading {} from {start_heading}",
            b.heading
        );
        assert!(
            s.units
                .iter()
                .any(|u| u.alive && u.launcher == Some(client_boat)),
            "the client's torpedo runs"
        );
    }
    let (a, b) = (unit(&snaps[0], client_boat), unit(&snaps[1], client_boat));
    assert_eq!((a.position, a.heading), (b.position, b.heading));
    let (a, b) = (unit(&snaps[0], host_boat), unit(&snaps[1], host_boat));
    assert_eq!((a.position, a.heading), (b.position, b.heading));
    // Each machine sees from its own boat.
    assert_eq!(snaps[0].player.as_ref().map(|p| p.id), Some(host_boat));
    assert_eq!(snaps[1].player.as_ref().map(|p| p.id), Some(client_boat));
    // Both build the same results.
    assert_eq!(host.results().unwrap(), client.results().unwrap());
}

/// A client knocked out of step (its boat moved a metre on its machine only) finds out at
/// the next hash, asks for a resync, loads the host's save in place and ends in step.
#[test]
#[ignore]
fn real_multiplayer_resync_brings_a_client_back_in_step() {
    let Some(prep) = prep() else {
        return;
    };
    let (mut host, mut client) = pair(&prep);
    let client_boat = client.me.unwrap();
    let end = Tick(host.start.0 + 90 * 20);
    let mut disturbed = false;
    let (status, _) = run_both(&mut host, &mut client, end, |is_host, m, s| {
        if !is_host && !disturbed && s.tick.0 - m.start.0 >= 300 {
            m.send(SimControl::Net(NetControl::Disturb(client_boat)));
            disturbed = true;
        }
    });
    let [h, c] = status;
    println!("resync: host {h:?}; client {c:?}");
    assert!(c.mismatches >= 1, "the disturbance was found");
    assert!(
        c.resyncs >= 1 && h.resyncs >= 1,
        "a save was sent and loaded"
    );
    assert_eq!(h.full_hash, c.full_hash, "in step again at the end");
}
