//! Host and clients over loopback.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use opensh_net::client::{Client, ClientEvent, JoinError};
use opensh_net::host::{Host, HostConfig, HostEvent, LeaveReason};
use opensh_net::*;

const WAIT: Duration = Duration::from_secs(5);

fn check() -> Hello {
    Hello {
        protocol: PROTOCOL_VERSION,
        build: "test-build".into(),
        profile: "stock".into(),
        layers: vec!["base".into()],
        fingerprint: 42,
        name: String::new(),
        password: String::new(),
    }
}

fn hello(name: &str) -> Hello {
    Hello {
        name: name.into(),
        ..check()
    }
}

fn open(max: u8, password: &str) -> Host {
    Host::open(HostConfig {
        bind: "127.0.0.1:0".parse().unwrap(),
        settings: SessionSettings {
            name: "test".into(),
            password: password.into(),
            max_players: max,
            ..SessionSettings::default()
        },
        host_name: "Host".into(),
        check: check(),
    })
    .unwrap()
}

fn addr(h: &Host) -> String {
    h.local_addr().to_string()
}

fn join(h: &Host, name: &str) -> Client {
    Client::connect(&addr(h), hello(name), WAIT).unwrap()
}

/// Waits for a client message the predicate picks.
fn client_wait<T>(c: &Client, mut f: impl FnMut(&ToClient) -> Option<T>) -> T {
    let end = Instant::now() + WAIT;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match c.events().recv_timeout(left) {
            Ok(ClientEvent::Message(m)) => {
                if let Some(t) = f(&m) {
                    return t;
                }
            }
            Ok(ClientEvent::Lost(w)) => panic!("lost: {w}"),
            Err(_) => panic!("timed out waiting for a message"),
        }
    }
}

fn host_wait<T>(h: &Host, mut f: impl FnMut(&HostEvent) -> Option<T>) -> T {
    let end = Instant::now() + WAIT;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match h.events().recv_timeout(left) {
            Ok(e) => {
                if let Some(t) = f(&e) {
                    return t;
                }
            }
            Err(_) => panic!("timed out waiting for an event"),
        }
    }
}

fn lobby_where(c: &Client, f: impl Fn(&[PlayerInfo]) -> bool) -> Vec<PlayerInfo> {
    client_wait(c, |m| match m {
        ToClient::Lobby { players, .. } if f(players) => Some(players.clone()),
        _ => None,
    })
}

fn refusal(h: &Host, hello: Hello) -> Refusal {
    match Client::connect(&addr(h), hello, WAIT) {
        Err(JoinError::Refused(r)) => r,
        Err(e) => panic!("{e}"),
        Ok(_) => panic!("joined"),
    }
}

#[test]
fn two_clients_join_and_see_the_lobby() {
    let host = open(4, "");
    let a = join(&host, "Anna");
    assert_eq!(a.you(), PlayerId(1));
    assert_eq!(a.settings().name, "test");
    let b = join(&host, "Bert");
    assert_eq!(b.you(), PlayerId(2));
    let seen = lobby_where(&a, |p| p.len() == 3);
    assert_eq!(seen[0].id, PlayerId(0));
    assert_eq!(seen[0].name, "Host");
    assert_eq!(seen[2].name, "Bert");
    lobby_where(&b, |p| p.len() == 3);
    assert_eq!(host.players().len(), 3);
    host_wait(&host, |e| matches!(e, HostEvent::Joined(_)).then_some(()));
    a.close();
    b.close();
    host.close();
}

#[test]
fn ready_boat_crew_and_settings_reach_everyone() {
    let host = open(4, "");
    let a = join(&host, "Anna");
    let b = join(&host, "Bert");
    lobby_where(&a, |p| p.len() == 3);
    a.send(&ToHost::Ready(true));
    a.send(&ToHost::Boat("SSTypeIX".into()));
    a.send(&ToHost::Crew(2));
    let p = lobby_where(&b, |p| {
        p[1].ready && p[1].boat == "SSTypeIX" && p[1].crew == 2
    });
    assert!(!p[2].ready);
    host.set_own(true, "SSTypeVIIC".into(), 0);
    let p = lobby_where(&b, |p| p[0].ready);
    assert_eq!(p[0].boat, "SSTypeVIIC");
    assert_eq!(p[0].crew, 0);
    host.set_settings(SessionSettings {
        name: "renamed".into(),
        max_players: 20,
        ..host.settings()
    });
    assert_eq!(host.settings().max_players, MAX_PLAYERS);
    client_wait(&a, |m| match m {
        ToClient::Lobby { settings, .. } if settings.name == "renamed" => Some(()),
        _ => None,
    });
    // The game also hears the lobby messages.
    host_wait(&host, |e| {
        matches!(e, HostEvent::Message(PlayerId(1), ToHost::Ready(true))).then_some(())
    });
    a.close();
    b.close();
    host.close();
}

#[test]
fn chat_is_relayed_to_all() {
    let host = open(4, "");
    let a = join(&host, "Anna");
    let b = join(&host, "Bert");
    a.send(&ToHost::Chat("hi all".into()));
    for c in [&a, &b] {
        let (from, text) = client_wait(c, |m| match m {
            ToClient::Chat { from, text } => Some((*from, text.clone())),
            _ => None,
        });
        assert_eq!((from, text.as_str()), (PlayerId(1), "hi all"));
    }
    host.chat("from host");
    let (from, _) = client_wait(&b, |m| match m {
        ToClient::Chat { from, text } if text == "from host" => Some((*from, ())),
        _ => None,
    });
    assert_eq!(from, PlayerId(0));
    a.close();
    b.close();
    host.close();
}

#[test]
fn refusals() {
    let host = open(2, "secret");
    let mut h = hello("x");
    h.protocol = 99;
    assert_eq!(refusal(&host, h), Refusal::Protocol);
    let mut h = hello("x");
    h.build = "other".into();
    assert_eq!(refusal(&host, h), Refusal::Build);
    let mut h = hello("x");
    h.fingerprint = 7;
    assert_eq!(refusal(&host, h), Refusal::Data);
    let mut h = hello("x");
    h.layers.clear();
    assert_eq!(refusal(&host, h), Refusal::Data);
    assert_eq!(refusal(&host, hello("x")), Refusal::Password);
    let mut good = hello("Anna");
    good.password = "secret".into();
    let a = Client::connect(&addr(&host), good.clone(), WAIT).unwrap();
    // Host and one client fill two seats.
    assert_eq!(refusal(&host, good.clone()), Refusal::Full);
    a.close();
    host_wait(&host, |e| matches!(e, HostEvent::Left(..)).then_some(()));
    // A seat is free again; then the session locks.
    let b = Client::connect(&addr(&host), good.clone(), WAIT).unwrap();
    assert_eq!(b.you(), PlayerId(2), "ids are not reused");
    b.close();
    host_wait(&host, |e| {
        matches!(e, HostEvent::Left(PlayerId(2), _)).then_some(())
    });
    host.lock(30);
    assert_eq!(refusal(&host, good), Refusal::Started);
    host.close();
}

#[test]
fn kick_and_leave_and_close() {
    let host = open(4, "");
    let a = join(&host, "Anna");
    let b = join(&host, "Bert");
    let c = join(&host, "Cora");
    lobby_where(&c, |p| p.len() == 4);

    host.kick(PlayerId(1));
    client_wait(&a, |m| matches!(m, ToClient::Kicked).then_some(()));
    host_wait(&host, |e| {
        matches!(e, HostEvent::Left(PlayerId(1), LeaveReason::Kicked)).then_some(())
    });
    let p = lobby_where(&c, |p| p.len() == 3);
    assert!(p.iter().all(|x| x.id != PlayerId(1)));

    b.close();
    host_wait(&host, |e| {
        matches!(e, HostEvent::Left(PlayerId(2), LeaveReason::Left)).then_some(())
    });

    c.send(&ToHost::Ack(5));
    host_wait(&host, |e| {
        matches!(e, HostEvent::Message(PlayerId(3), ToHost::Ack(5))).then_some(())
    });
    host.close();
    client_wait(&c, |m| matches!(m, ToClient::Closed).then_some(()));
    a.close();
}

#[test]
fn locked_is_broadcast_and_ack_tracks_slowest() {
    let host = open(4, "");
    assert_eq!(host.slowest_ack(), None);
    let a = join(&host, "Anna");
    let b = join(&host, "Bert");
    a.send(&ToHost::Ack(100));
    host_wait(&host, |e| {
        matches!(e, HostEvent::Message(_, ToHost::Ack(100))).then_some(())
    });
    assert_eq!(host.slowest_ack(), Some(0), "Bert has not acked");
    b.send(&ToHost::Ack(40));
    host_wait(&host, |e| {
        matches!(e, HostEvent::Message(_, ToHost::Ack(40))).then_some(())
    });
    assert_eq!(host.slowest_ack(), Some(40));
    host.lock(30);
    client_wait(&a, |m| matches!(m, ToClient::Locked(30)).then_some(()));
    a.close();
    b.close();
    host.close();
}

#[test]
fn large_start_arrives_intact() {
    let host = open(4, "");
    let a = join(&host, "Anna");
    let save: String = (0..5_000_000u32)
        .map(|i| char::from(b'a' + (i % 26) as u8))
        .collect();
    let start = Start {
        mission: "m".into(),
        save,
        tick: 77,
        seats: vec![Seat {
            player: PlayerId(1),
            unit: 3,
        }],
    };
    host.send(PlayerId(1), &ToClient::Start(start.clone()));
    let got = client_wait(&a, |m| match m {
        ToClient::Start(s) => Some(s.clone()),
        _ => None,
    });
    assert_eq!(got, start);
    a.close();
    host.close();
}

#[test]
fn orders_and_ticks_keep_their_order() {
    let host = open(4, "");
    let mut a = join(&host, "Anna");
    for i in 0..50u64 {
        host.broadcast(&ToClient::Ticks(Ticks {
            from: i * 10,
            to: i * 10 + 10,
            orders: vec![TickOrders {
                tick: i * 10 + 1,
                orders: vec![format!("order {i}")],
            }],
            hashes: vec![(i * 10, i as u32)],
            compression: 1,
        }));
    }
    let rx = a.take_events();
    let mut i = 0u64;
    while i < 50 {
        match rx.recv_timeout(WAIT).unwrap() {
            ClientEvent::Message(ToClient::Ticks(t)) => {
                assert_eq!(t.from, i * 10);
                assert_eq!(t.orders[0].orders[0], format!("order {i}"));
                i += 1;
            }
            ClientEvent::Message(ToClient::Lobby { .. }) => {}
            other => panic!("{other:?}"),
        }
    }
    a.send(&ToHost::Order("rudder 5".into()));
    a.send(&ToHost::Compression(8));
    let ev = host_wait(&host, |e| match e {
        HostEvent::Message(p, ToHost::Order(s)) => Some((*p, s.clone())),
        _ => None,
    });
    assert_eq!(ev, (PlayerId(1), "rudder 5".to_string()));
    host_wait(&host, |e| {
        matches!(e, HostEvent::Message(_, ToHost::Compression(8))).then_some(())
    });
    a.close();
    host.close();
}
