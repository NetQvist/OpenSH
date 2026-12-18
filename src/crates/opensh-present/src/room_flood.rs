//! The flooding a walk-around room shows (`documentation/rendering/interiors.md`, "Flood
//! water"): the share and the leak mark of the room's compartment as the damage screen
//! reports them (`opensh_sim::damage::CompartmentView`), never more. The control room is
//! the `CommandRoom` compartment, the radio room the `CommunicationsRoom`; the conning
//! tower is no compartment of the simulation and stays dry.

use opensh_assets::interior::Room;
use opensh_render::RoomFlood;
use opensh_sim::damage::CompartmentView;

/// The damage zone (`Zones.cfg` section) of a room's compartment, if it has one.
pub fn room_zone(room: Room) -> Option<&'static str> {
    match room {
        Room::Command => Some("CommandRoom"),
        Room::Radio => Some("CommunicationsRoom"),
        Room::ConningTower => None,
    }
}

/// The flooding of `room` from the boat's compartments (the damage screen's rows); dry when
/// the boat has no such compartment.
pub fn room_flood(room: Room, compartments: &[CompartmentView]) -> RoomFlood {
    room_zone(room)
        .and_then(|zone| compartments.iter().find(|c| c.name == zone))
        .map_or_else(RoomFlood::default, |c| RoomFlood {
            share: c.flooding.clamp(0.0, 1.0) as f32,
            leaking: c.leaking,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each room shows its own compartment's figures, the conning tower none.
    #[test]
    fn rooms_show_their_compartments_flooding() {
        let row = |name, flooding, leaking| CompartmentView {
            name,
            flooding,
            damage: 0.0,
            leaking,
            destroyed: false,
        };
        let boat = [
            row("Quarters2", 0.9, true),
            row("CommandRoom", 0.4, true),
            row("CommunicationsRoom", 0.1, false),
        ];
        assert_eq!(
            room_flood(Room::Command, &boat),
            RoomFlood {
                share: 0.4,
                leaking: true
            }
        );
        assert_eq!(room_flood(Room::Radio, &boat).share, 0.1);
        assert!(!room_flood(Room::Radio, &boat).leaking);
        assert_eq!(room_flood(Room::ConningTower, &boat), RoomFlood::default());
        assert_eq!(room_flood(Room::Command, &[]), RoomFlood::default());
    }
}
