//! Multiplayer (`opensh::net_game`) over loopback on the stock data: a host and a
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

/// The session of the mission test: two players on [`MISSION`].
fn mission_settings() -> SessionSettings {
    SessionSettings {
        name: "test".into(),
        max_players: 2,
        mode: GameMode::Mission(MISSION.into()),
        ..SessionSettings::default()
    }
}

/// A host and a joined client in the battle of `settings`, both asking for `compression`.
fn pair(prep: &Prep, settings: SessionSettings, compression: u32) -> (Machine, Machine) {
    let lobby = HostLobby::open(prep.clone(), "127.0.0.1:0", settings, "host").unwrap();
    let address = format!("127.0.0.1:{}", lobby.port());
    let client_prep = prep.clone();
    let client = std::thread::spawn(move || {
        let lobby = ClientLobby::join(client_prep, &address, "client", "").unwrap();
        let start = lobby.wait_start(Duration::from_secs(120)).unwrap();
        lobby.machine(&start, compression).unwrap()
    });
    lobby.wait_ready(2, Duration::from_secs(60)).unwrap();
    let start = lobby.start("en", 7, 0).unwrap();
    assert_eq!(start.seats.len(), 2);
    let host = lobby.machine(&start, compression).unwrap();
    let client = client.join().unwrap();
    assert_ne!(host.me, client.me, "each machine has its own boat");
    (host, client)
}

/// What [`run_both`] saw.
struct Run {
    /// Both machines' end statuses.
    status: [NetStatus; 2],
    /// Both machines' last snapshots.
    snaps: [Snapshot; 2],
    /// Wall time from the start to both machines at the end.
    wall: Duration,
    /// The wall time the host's compressions ask for: each stretch between two of its
    /// snapshots at the compression it ran at the first (0 when it was paused).
    asked_wall: Duration,
    /// The lowest compression the host ran at.
    lowest: u32,
}

impl Run {
    /// The compression run over the whole battle (game time over wall time).
    fn effective(&self, ticks: u64) -> f64 {
        ticks as f64 / 20.0 / self.wall.as_secs_f64()
    }
}

/// Runs both machines to `end`, calling `act(is_host, machine, snapshot)` on every new
/// snapshot of each (the statuses asked every 20 ms).
fn run_both(
    host: &mut Machine,
    client: &mut Machine,
    end: Tick,
    compression: u32,
    mut act: impl FnMut(bool, &Machine, &Snapshot),
) -> Run {
    host.send(SimControl::Net(NetControl::StopAt(end)));
    client.send(SimControl::Net(NetControl::StopAt(end)));
    let ticks = end.0.saturating_sub(host.start.0);
    let t0 = Instant::now();
    let deadline = t0 + Duration::from_secs(ticks / 20 / u64::from(compression) * 6 + 120);
    let mut seen = [None, None];
    // The host's stretches: (tick, compression) at its last snapshot.
    let (mut last, mut asked, mut lowest) = (None::<(u64, u32)>, 0.0f64, u32::MAX);
    loop {
        for (i, m) in [&mut *host, &mut *client].into_iter().enumerate() {
            if let Some(s) = m.latest()
                && seen[i] != Some(s.tick)
            {
                seen[i] = Some(s.tick);
                if i == 0 {
                    let c = m.compression();
                    if let Some((k, c0)) = last
                        && c0 > 0
                    {
                        asked += (s.tick.0.min(end.0) - k) as f64 / 20.0 / f64::from(c0);
                    }
                    last = Some((s.tick.0.min(end.0), c));
                    if c > 0 && s.tick.0 < end.0 {
                        lowest = lowest.min(c);
                    }
                }
                act(i == 0, m, &s);
            }
        }
        let (h, c) = (host.status().unwrap(), client.status().unwrap());
        if h.tick >= end.0 && c.tick >= end.0 {
            let wall = t0.elapsed();
            // The last publishes, at the end tick.
            std::thread::sleep(Duration::from_millis(100));
            let hs = host.latest().unwrap();
            let cs = client.latest().unwrap();
            if let Some((k, c0)) = last
                && c0 > 0
            {
                asked += end.0.saturating_sub(k) as f64 / 20.0 / f64::from(c0);
            }
            return Run {
                status: [h, c],
                snaps: [(*hs).clone(), (*cs).clone()],
                wall,
                asked_wall: Duration::from_secs_f64(asked),
                lowest,
            };
        }
        assert!(
            Instant::now() < deadline,
            "host at {}, client at {} of {}",
            h.tick,
            c.tick,
            end.0
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The machine's first publish (its thread may not have published yet).
fn first_snapshot(m: &mut Machine) -> std::sync::Arc<Snapshot> {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(s) = m.latest() {
            return s;
        }
        assert!(Instant::now() < end, "no first snapshot");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn unit(s: &Snapshot, id: UnitId) -> &opensh_sim::snapshot::UnitView {
    s.unit(id).unwrap()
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
    let (mut host, mut client) = pair(&prep, mission_settings(), COMPRESSION);
    println!("multiplayer: both machines ready in {:.1?}", t.elapsed());
    let t = Instant::now();
    let (host_boat, client_boat) = (host.me.unwrap(), client.me.unwrap());
    let end = Tick(host.start.0 + SECONDS * 20);
    let start_heading = unit(&first_snapshot(&mut host), client_boat).heading;
    let (mut given, mut fired, mut raised) = ([false; 2], false, [false; 2]);
    let run = run_both(&mut host, &mut client, end, COMPRESSION, |is_host, m, s| {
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
        // The launch dropped the host to the data's limit for it (×1, as in single play);
        // both players ask for ×8 again once it ran on a while.
        let i = usize::from(!is_host);
        if fired && !raised[i] && at >= 900 {
            m.send(SimControl::Compression(COMPRESSION));
            raised[i] = true;
        }
    });
    let [h, c] = run.status;
    println!(
        "multiplayer: {} ticks in {:.1?} (×{:.1} run; the host's compressions ask for \
         {:.1?}, lowest ×{}); host {h:?}; client {c:?}",
        SECONDS * 20,
        t.elapsed(),
        run.effective(SECONDS * 20),
        run.asked_wall,
        run.lowest
    );
    // The battle runs at the compression the host runs: ×8 until the client's torpedo
    // launch asks for attention (the data's limit, as in single play), ×1 until both ask
    // for ×8 again. The lockstep adds at most a quarter to the time those ask for.
    assert_eq!(run.lowest, 1, "the launch asked for attention");
    assert!(
        run.wall.as_secs_f64() <= run.asked_wall.as_secs_f64() * 1.25 + 1.0,
        "{:.1?} for {:.1?} asked",
        run.wall,
        run.asked_wall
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
    for s in &run.snaps {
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
    let snaps = &run.snaps;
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
    let (mut host, mut client) = pair(&prep, mission_settings(), COMPRESSION);
    let client_boat = client.me.unwrap();
    let end = Tick(host.start.0 + 90 * 20);
    let mut disturbed = false;
    let run = run_both(&mut host, &mut client, end, COMPRESSION, |is_host, m, s| {
        if !is_host && !disturbed && s.tick.0 - m.start.0 >= 300 {
            m.send(SimControl::Net(NetControl::Disturb(client_boat)));
            disturbed = true;
        }
    });
    let [h, c] = run.status;
    println!("resync: host {h:?}; client {c:?}");
    assert!(c.mismatches >= 1, "the disturbance was found");
    assert!(
        c.resyncs >= 1 && h.resyncs >= 1,
        "a save was sent and loaded"
    );
    assert_eq!(h.full_hash, c.full_hash, "in step again at the end");
}

/// A generated battle at long range (25 km, no escorts, no air cover: nothing in reach to
/// ask for attention) runs at the asked compression on two machines over loopback, at ×64
/// and at ×256: the host never drops below it and both stay in step with no mismatch or
/// resync. The pace reached (game time over wall time) is printed only: tests never assert
/// on wall-clock time (`instructions/test-speed.md`); alone it reached ×64.0 and ×252.0.
#[test]
#[ignore]
fn real_multiplayer_runs_at_the_asked_compression() {
    let Some(prep) = prep() else {
        return;
    };
    for (compression, seconds) in [(64u32, 900u64), (256, 2400)] {
        let mut choices = opensh::net_game::lobby::default_generated(7);
        choices.range = 2;
        choices.escort_size = 0;
        choices.air_cover = 0;
        // The preset's long range puts the seats 25 km from the convoy, out of sight for the
        // run (the search's long range is 4.7-6 km, where a contact asks for attention).
        let settings = SessionSettings {
            name: "pace".into(),
            max_players: 2,
            mode: GameMode::Generated(choices),
            rules: opensh_net::GameRules {
                switches: vec![("generated_mission_preset".into(), true)],
                ..opensh_net::GameRules::default()
            },
            ..SessionSettings::default()
        };
        let (mut host, mut client) = pair(&prep, settings, compression);
        let end = Tick(host.start.0 + seconds * 20);
        let run = run_both(&mut host, &mut client, end, compression, |_, _, _| {});
        let [h, c] = run.status;
        let effective = run.effective(seconds * 20);
        println!(
            "pace ×{compression}: {seconds} s in {:.2?}: ×{effective:.1} run, lowest ×{}; \
             host {h:?}; client {c:?}",
            run.wall, run.lowest
        );
        assert_eq!(run.lowest, compression, "nothing asked for attention");
        assert_eq!(h.full_hash, c.full_hash, "in step");
        assert!(
            h.mismatches == 0 && c.mismatches == 0 && h.resyncs == 0 && c.resyncs == 0,
            "no mismatch or resync"
        );
    }
}
