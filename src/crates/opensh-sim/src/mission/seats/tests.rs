use super::*;
use crate::data::DataError;
use crate::mission::{BuildOptions, build_scenario, build_scenario_with};
use crate::physics::{ShipParams, SubmarineParams};
use crate::state::{ClassParams, UnitClass};

/// A multiplayer mission of our own: an escorted merchant and three seats (single units
/// 1..3, each with a waypoint), CRLF line ends; seat 2 sits between the other two in the
/// file but its index (`Unit 3`) puts it last.
const MP: &str = "[Mission]\r
Title=Seats\r
Year=1942\r
Month=3\r
Day=1\r
Hour=10\r
Minute=0\r
\r
[Group 1]\r
GroupName=Convoy\r
\r
[Group 1.Unit 1]\r
Name=Merchant#1\r
Class=Freighter\r
Type=102\r
Side=1\r
Commander=0\r
Long=100000.000000\r
Lat=7000000.000000\r
\r
[Unit 1]\r
Name=Boat#1\r
Class=SubA\r
Type=200\r
Side=2\r
Commander=1\r
Long=101000.000000\r
Lat=7010000.000000\r
\r
[Unit 1.Waypoint 1]\r
Long=101500.000000\r
Lat=7010500.000000\r
\r
[Unit 3]\r
Name=Boat#3\r
Class=SubA\r
Type=200\r
Side=2\r
Commander=1\r
Long=103000.000000\r
Lat=7010000.000000\r
\r
[Unit 3.Waypoint 1]\r
Long=103500.000000\r
Lat=7010500.000000\r
\r
[Unit 2]\r
Name=Boat#2\r
Class=SubA\r
Type=200\r
Side=2\r
Commander=1\r
Long=102000.000000\r
Lat=7010000.000000\r
\r
[Unit 2.Waypoint 1]\r
Long=102500.000000\r
Lat=7010500.000000\r
\r
[Unit 4]\r
Name=Escort#1\r
Class=Freighter\r
Type=10\r
Side=1\r
Commander=1\r
Long=100500.000000\r
Lat=7000500.000000\r
";

fn class(name: &str) -> Result<UnitClass, DataError> {
    let params = match name {
        "Freighter" => ClassParams::Ship(ShipParams::default()),
        "SubA" | "SubB" => ClassParams::Submarine(SubmarineParams::default()),
        _ => return Err(DataError::NotFound(name.to_string())),
    };
    Ok(UnitClass {
        name: name.to_string(),
        model: String::new(),
        params,
    })
}

fn seat(seat: usize, class: Option<&str>) -> SeatChoice {
    SeatChoice {
        seat,
        class: class.map(str::to_string),
    }
}

#[test]
fn seats_are_the_commander_submarines_in_spawn_order() {
    // A commander ship (`Unit 4`, Type 10) is no seat.
    assert_eq!(seat_count(MP), 3);
    let s = seats(MP).unwrap();
    let names: Vec<&str> = s.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Boat#1", "Boat#2", "Boat#3"]);
    assert_eq!(seat_classes(MP), ["SubA"; 3]);
    assert_eq!(seat_count("no mission"), 0);
}

#[test]
fn apply_seats_keeps_the_chosen_and_swaps_classes() {
    let text = apply_seats(MP, &[seat(2, None), seat(0, Some("SubB"))]).unwrap();
    // Seat 1 (`Unit 2`) and its waypoint are gone; the rest is kept as it was.
    assert!(!text.contains("Boat#2") && !text.contains("[Unit 2.Waypoint 1]"));
    assert!(text.contains("[Unit 3.Waypoint 1]\r\nLong=103500.000000\r\n"));
    assert!(text.contains("Name=Boat#1\r\nClass=SubB\r\n"));
    assert!(text.contains("Name=Boat#3\r\nClass=SubA\r\n"));
    assert!(text.contains("Name=Escort#1\r\nClass=Freighter\r\n"));
    assert!(text.starts_with("[Mission]\r\nTitle=Seats\r\n"));
    assert_eq!(seat_count(&text), 2);
    assert_eq!(seat_classes(&text), ["SubB", "SubA"]);
    // All seats, no class: the text unchanged.
    let all: Vec<SeatChoice> = (0..3).map(|i| seat(i, None)).collect();
    assert_eq!(apply_seats(MP, &all).unwrap(), MP);
}

#[test]
fn apply_seats_refuses_bad_choices() {
    assert_eq!(apply_seats(MP, &[]), Err(SeatError::Empty));
    assert_eq!(
        apply_seats(MP, &[seat(3, None)]),
        Err(SeatError::NoSuchSeat { seat: 3, count: 3 })
    );
    assert_eq!(
        apply_seats(MP, &[seat(1, None), seat(1, None)]),
        Err(SeatError::Duplicate(1))
    );
    assert_eq!(
        apply_seats(MP, &[seat(0, Some("SubA\r\n[Unit 9]"))]),
        Err(SeatError::BadClass("SubA\r\n[Unit 9]".into()))
    );
    assert!(matches!(
        apply_seats("Title=x", &[seat(0, None)]),
        Err(SeatError::Mission(_))
    ));
}

#[test]
fn seated_missions_spawn_every_seat_as_a_player_boat() {
    let choice = [seat(0, None), seat(2, Some("SubB"))];
    let text = apply_seats(MP, &choice).unwrap();
    let file = mis::parse(text.as_bytes()).unwrap();
    let seated = build_scenario_with(&file, 4, class, |_| None, BuildOptions { seated: true });
    let players: Vec<UnitId> = seated.state.players().collect();
    assert_eq!(players.len(), 2);
    let map = seat_units(&seated.state, &choice).unwrap();
    assert_eq!(map, [(0, players[0]), (2, players[1])]);
    assert_eq!(seated.state.units[players[0].index()].name, "Boat#1");
    assert_eq!(seated.state.units[players[1].index()].name, "Boat#3");
    assert_eq!(seated.state.class_of(players[1]).name, "SubB");
    // The commander ship is no player; unseated, only the first seat plays.
    let single = build_scenario(&file, 4, class, |_| None);
    assert_eq!(single.state.players().count(), 1);
    assert_eq!(
        seat_units(&single.state, &choice),
        Err(SeatError::NotSpawned {
            expected: 2,
            found: 1
        })
    );
}
