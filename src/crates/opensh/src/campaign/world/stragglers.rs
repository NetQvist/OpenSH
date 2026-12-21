//! The groups in play unit by unit (`documentation/campaign/layers.md`, "Streaming"): a
//! unit the player holds never leaves play, a unit that has fallen out of its group streams
//! on as a group of its own ([`Straggler`]), and a damaged unit keeps its damage while it is
//! out of play ([`world::CarriedDamage`]). Everything here is a pure function of the
//! simulation's state at the streaming update.

use opensh_campaign::world::{CarriedDamage, UnitDamage};
use opensh_campaign::{GroupKey, InPlay, StraggleRule, Streamer, UnitInPlay};
use opensh_sim::convoy::MemberState;
use opensh_sim::tunables::Tunable;

use super::*;

/// The groups in play as the patrol's streamer keeps them: key, name and unit ids.
pub type GroupsInPlay = BTreeMap<GroupKey, (String, Vec<UnitId>)>;

/// A unit split off its group in play ([`opensh_campaign::stragglers`]): it streams by its
/// own position until it leaves play, then comes back with its group.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Straggler {
    /// Its campaign group.
    pub group: GroupKey,
    /// Its name in the group.
    pub name: String,
    /// The unit.
    pub unit: UnitId,
}

/// The units a contact report of group `key` counts: those in play with the group, then its
/// stragglers still in the scene (a ship split off her convoy is still one of its ships;
/// the report keeps only the living ones).
pub fn report_units(
    state: &SimState,
    groups: &GroupsInPlay,
    stragglers: &[Straggler],
    key: GroupKey,
) -> Vec<UnitId> {
    let mut ids = groups
        .get(&key)
        .map(|(_, ids)| ids.clone())
        .unwrap_or_default();
    ids.extend(
        stragglers
            .iter()
            .filter(|s| s.group == key && !state.units[s.unit.index()].removed)
            .map(|s| s.unit),
    );
    ids
}

/// The groups with a unit in play: those in play and those only a straggler of is left in
/// the scene, in key order.
pub fn groups_with_units(groups: &GroupsInPlay, stragglers: &[Straggler]) -> BTreeSet<GroupKey> {
    groups
        .keys()
        .copied()
        .chain(stragglers.iter().map(|s| s.group))
        .collect()
}

/// The group unit `id` is one of: its group in play, or the group it straggled from.
pub fn group_of(groups: &GroupsInPlay, stragglers: &[Straggler], id: UnitId) -> Option<GroupKey> {
    groups
        .iter()
        .find(|(_, (_, ids))| ids.contains(&id))
        .map(|(k, _)| *k)
        .or_else(|| stragglers.iter().find(|s| s.unit == id).map(|s| s.group))
}

/// The living units the player holds now: a contact of the boat's lookouts, radar,
/// hydrophone or sonar, or a unit within the reach of her eyes, radar, hydrophone or sonar
/// ([`opensh_sim::sensors::sensor_ranges`], horizontal distance). None without a living
/// player.
pub fn held_units(state: &SimState) -> BTreeSet<UnitId> {
    let Some(player) = state.player().filter(|p| state.units[p.index()].alive) else {
        return BTreeSet::new();
    };
    let r = opensh_sim::sensors::sensor_ranges(state, player);
    let reach = r.visual.max(r.radar).max(r.hydrophone).max(r.sonar);
    let me = state.bodies[player.index()].position;
    let sensors = &state.sensors;
    state
        .ids()
        .filter(|&id| {
            let u = &state.units[id.index()];
            u.alive
                && !u.removed
                && !u.player
                && (horizontal_hypot(state.bodies[id.index()].position - me) <= reach
                    || sensors.holds(player, id)
                    || sensors.radar.holds(player, id)
                    || sensors.acoustic.hears(player, id)
                    || sensors.acoustic.sonar_fix(player, id).is_some())
        })
        .collect()
}

/// Where the game has the units `ids` of a group in play (mission frame `origin`): the mean
/// of the living ones, else of the wrecks, and whether the player holds one of them
/// (`held`, [`held_units`]); `None` when nothing of them is left.
pub fn in_play(
    state: &SimState,
    origin: WorldPos,
    ids: &[UnitId],
    held: &BTreeSet<UnitId>,
) -> Option<InPlay> {
    let mean = |alive: bool| {
        let at: Vec<DVec3> = ids
            .iter()
            .filter(|id| {
                let u = &state.units[id.index()];
                !u.removed && (u.alive || !alive)
            })
            .map(|id| state.bodies[id.index()].position)
            .collect();
        (!at.is_empty()).then(|| at.iter().copied().sum::<DVec3>() / at.len() as f64)
    };
    let (p, alive) = match mean(true) {
        Some(p) => (p, true),
        None => (mean(false)?, false),
    };
    Some(InPlay {
        position: origin.offset(p).wrapped(),
        alive,
        held: ids
            .iter()
            .any(|id| state.units[id.index()].alive && held.contains(id)),
    })
}

/// The run's straggle rule (the tunables `stream.straggle_distance`,
/// `stream.stopped_speed`, *ours*).
pub fn straggle_rule(state: &SimState) -> StraggleRule {
    StraggleRule {
        distance_m: state.tunables.get(Tunable::StreamStraggleDistance),
        stopped_ms: state.tunables.get(Tunable::StreamStoppedSpeed),
    }
}

/// Unit `id` as [`opensh_campaign::stragglers`] judges it (mission frame `origin`): out of
/// its formation when its convoy has it straggling or scattered; its station the one its
/// convoy keeps it on.
fn unit_in_play(state: &SimState, origin: WorldPos, id: UnitId) -> UnitInPlay {
    let b = &state.bodies[id.index()];
    UnitInPlay {
        position: origin.offset(b.position),
        alive: state.units[id.index()].alive,
        fallen_out: matches!(
            state.convoy.member_state(id),
            Some(MemberState::Straggling | MemberState::Scattered)
        ),
        speed: b.speed.abs(),
        station: state.convoy.station_position(id).map(|p| origin.offset(p)),
    }
}

/// `group` without the units now in play as stragglers of it (`stragglers`).
pub fn without_stragglers(group: SpawnGroup, stragglers: &[Straggler]) -> SpawnGroup {
    let out_of_it = |name: &str| {
        stragglers
            .iter()
            .any(|s| s.group == group.key && s.name == name)
    };
    match world::reports::living(&group, out_of_it) {
        std::borrow::Cow::Borrowed(_) => group,
        std::borrow::Cow::Owned(g) => g,
    }
}

impl WorldRun {
    /// The units in play as groups of their own.
    pub fn stragglers(&self) -> &[Straggler] {
        &self.stragglers
    }

    /// The damage kept of the units out of play.
    pub fn carried(&self) -> &CarriedDamage {
        &self.carried
    }

    /// Before the streamer's update at `t`: each straggler sunk since the last update is
    /// noted as its group's ship sunk (`Self::ship_sunk`), one removed by the simulation is
    /// forgotten, and the units of the `groups` in play that have fallen out of their group
    /// ([`opensh_campaign::stragglers`] by [`straggle_rule`]) become stragglers.
    pub fn split_stragglers(
        &mut self,
        state: &SimState,
        data: CampaignData,
        t: CampaignTime,
        groups: &mut GroupsInPlay,
    ) {
        for s in std::mem::take(&mut self.stragglers) {
            let u = &state.units[s.unit.index()];
            if u.removed {
                continue;
            }
            let k = pack_key(s.group);
            if !u.alive && !self.attacks.is_gone(k, &s.name) {
                self.ship_sunk(state, data.vfs, data.catalog, k, s.unit, t);
            }
            self.stragglers.push(s);
        }
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let rule = straggle_rule(state);
        for (key, (name, ids)) in groups.iter_mut() {
            let present: Vec<usize> = (0..ids.len())
                .filter(|&j| !state.units[ids[j].index()].removed)
                .collect();
            let units: Vec<UnitInPlay> = present
                .iter()
                .map(|&j| unit_in_play(state, origin, ids[j]))
                .collect();
            let split: Vec<usize> = opensh_campaign::stragglers(&units, &rule)
                .into_iter()
                .map(|k| present[k])
                .collect();
            for &j in &split {
                let unit = ids[j];
                let unit_name = state.units[unit.index()].name.clone();
                tracing::info!("campaign group {name}: {unit_name} streams on its own");
                self.stragglers.push(Straggler {
                    group: *key,
                    name: unit_name,
                    unit,
                });
            }
            for &j in split.iter().rev() {
                ids.remove(j);
            }
        }
    }

    /// After the streamer's update, the player's boat at `centre`: each straggler that no
    /// longer stays in play ([`Streamer::split_stays`]: not held, beyond the leave radius)
    /// leaves; a damaged one keeps its damage with its group ([`Self::carry_out`]). Returns
    /// the units removed.
    pub fn stream_stragglers(
        &mut self,
        state: &mut SimState,
        streamer: &Streamer,
        centre: GeoPos,
        held: &BTreeSet<UnitId>,
    ) -> usize {
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let mut gone = Vec::new();
        for s in std::mem::take(&mut self.stragglers) {
            let stays = in_play(state, origin, &[s.unit], held)
                .is_some_and(|p| streamer.split_stays(centre, &p));
            if stays {
                self.stragglers.push(s);
            } else {
                gone.push(s);
            }
        }
        for s in &gone {
            self.carry_out(state, s.group, &[s.unit]);
            tracing::info!("campaign straggler left: {}", s.name);
        }
        let ids: Vec<UnitId> = gone
            .iter()
            .map(|s| s.unit)
            .filter(|id| !state.units[id.index()].removed)
            .collect();
        mission::remove_units(state, &ids);
        ids.len()
    }

    /// The group `key` leaves play with its units `ids` (before they are removed): the
    /// damage of each damaged one afloat is kept with the group ([`UnitDamage::of`]).
    pub fn carry_out(&mut self, state: &SimState, key: GroupKey, ids: &[UnitId]) {
        let k = pack_key(key);
        for &id in ids {
            if let Some(d) = UnitDamage::of(state, id) {
                self.carried.keep(k, &state.units[id.index()].name, d);
            }
        }
    }

    /// The group `g` as it comes into play: without its ships sunk
    /// (`world::BoatAttacks::strip`; the damage they kept is dropped) and without its units
    /// still in play as stragglers.
    pub fn entering(&mut self, g: &SpawnGroup) -> SpawnGroup {
        let k = pack_key(g.key);
        for u in &g.units {
            if self.attacks.is_gone(k, &u.name) {
                self.carried.take(k, &u.name);
            }
        }
        without_stragglers(self.attacks.strip(g), &self.stragglers)
    }

    /// The group `key` came into play with its units `ids`: each takes back the damage it
    /// left play with ([`world::CarriedDamage`]).
    pub fn carry_in(&mut self, state: &mut SimState, key: GroupKey, ids: &[UnitId]) {
        let k = pack_key(key);
        for &id in ids {
            let name = state.units[id.index()].name.clone();
            if let Some(d) = self.carried.take(k, &name) {
                d.apply(state, id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::physics::{ShipParams, SubmarineParams};
    use opensh_sim::state::{Body, UnitClass};

    fn state_with_ships(at: &[f64]) -> (SimState, Vec<UnitId>) {
        let mut state = SimState::new(1);
        let boat = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let cargo = state.add_class(UnitClass {
            name: "cargo".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams {
                unit_type: 102,
                ..ShipParams::default()
            }),
        });
        let body = |x: f64| Body {
            position: DVec3::new(x, 0.0, 0.0),
            speed: 4.0,
            ..Body::default()
        };
        state.spawn("U", UnitKind::Submarine, Side::Axis, boat, true, body(0.0));
        let ships = at
            .iter()
            .enumerate()
            .map(|(k, &x)| {
                state.spawn(
                    format!("Merchant {k}"),
                    UnitKind::Ship,
                    Side::Allies,
                    cargo,
                    false,
                    body(x),
                )
            })
            .collect();
        (state, ships)
    }

    #[test]
    fn the_player_holds_what_lies_in_his_sensors_reach() {
        let (mut state, ships) = state_with_ships(&[500.0, 400_000.0]);
        let reach = {
            let r = opensh_sim::sensors::sensor_ranges(&state, state.player().unwrap());
            r.visual.max(r.radar).max(r.hydrophone).max(r.sonar)
        };
        assert!(reach > 500.0, "{reach}");
        let held = held_units(&state);
        assert!(held.contains(&ships[0]), "within the reach of her sensors");
        assert!(!held.contains(&ships[1]), "far beyond any sensor");
        // A group holding one of them is held; its position is its living units' mean.
        let p = in_play(&state, WorldPos::ORIGIN, &ships, &[ships[1]].into()).unwrap();
        assert!(p.held && p.alive);
        assert!((p.position.0.x - 200_250.0).abs() < 1e-6);
        // A wreck is held by nobody; a dead player holds nothing.
        state.units[ships[1].index()].alive = false;
        let p = in_play(&state, WorldPos::ORIGIN, &ships[1..], &[ships[1]].into()).unwrap();
        assert!(!p.held && !p.alive);
        let player = state.player().unwrap();
        state.units[player.index()].alive = false;
        assert!(held_units(&state).is_empty());
    }

    /// A merchant taken out of her convoy streams on her own; once out of reach she leaves
    /// play with her damage kept, and comes back with her group so.
    #[test]
    fn a_straggler_leaves_alone_and_comes_back_damaged() {
        let (mut state, ships) = state_with_ships(&[1000.0, 1600.0, 2200.0]);
        opensh_sim::convoy::form(&mut state, &ships, ships[0], 19_410_601).expect("a convoy");
        let mut events = Vec::new();
        assert!(opensh_sim::convoy::leave(&mut state, ships[2], &mut events));
        assert!(state.damage.script_damage(ships[2], 0.4));
        let vfs = opensh_vfs::Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        let campaign =
            Campaign::from_layers(Vec::new(), opensh_campaign::roster::Roster::default());
        let catalog = UnitCatalog::build(&vfs);
        let mut world = WorldRun::new(&vfs, &campaign, 1, "en", Default::default());
        let key = GroupKey {
            layer: opensh_campaign::Layer::Random,
            index: 3,
            instance: 1,
        };
        let mut groups: GroupsInPlay = [(key, ("HX".to_string(), ships.clone()))].into();
        let data = CampaignData {
            campaign: &campaign,
            vfs: &vfs,
            catalog: &catalog,
        };
        let t = CampaignTime::from_codes(19410601, 1200).unwrap();
        world.split_stragglers(&state, data, t, &mut groups);
        assert_eq!(groups[&key].1, ships[..2]);
        assert_eq!(world.stragglers().len(), 1);
        // Her convoy's reports still count her, and a boat shadowing her names her convoy.
        let counted = report_units(&state, &groups, world.stragglers(), key);
        assert_eq!(counted, ships);
        let report = crate::campaign::group_report(
            &state,
            key,
            &counted,
            t,
            opensh_campaign::world::Reporter::Boat("U".into()),
            &Default::default(),
        )
        .expect("a report");
        assert_eq!(report.ships, 3);
        assert_eq!(group_of(&groups, world.stragglers(), ships[2]), Some(key));
        assert_eq!(groups_with_units(&groups, world.stragglers()), [key].into());
        assert_eq!(
            (
                world.stragglers()[0].unit,
                world.stragglers()[0].name.as_str()
            ),
            (ships[2], "Merchant 2")
        );
        // Beside the boat she stays; 100 km off, out of every sensor's reach, she leaves.
        let streamer = Streamer::new(50_000.0, 1);
        let centre = GeoPos::new(0.0, 0.0, 0.0);
        let held = held_units(&state);
        assert_eq!(
            world.stream_stragglers(&mut state, &streamer, centre, &held),
            0
        );
        state.bodies[ships[2].index()].position.x = 100_000.0;
        let held = held_units(&state);
        assert_eq!(
            world.stream_stragglers(&mut state, &streamer, centre, &held),
            1
        );
        assert!(world.stragglers().is_empty() && state.units[ships[2].index()].removed);
        let k = pack_key(key);
        assert!(world.carried().get(k, "Merchant 2").is_some());
        // Her group comes into play again with her: she takes her damage back.
        let cargo = state.units[ships[0].index()].class;
        let back = state.spawn(
            "Merchant 2",
            UnitKind::Ship,
            Side::Allies,
            cargo,
            false,
            Body::default(),
        );
        world.carry_in(&mut state, key, &[back]);
        assert!(world.carried().is_empty());
        let left = 1.0 - state.damage.hull_damage(back).expect("damaged").damage;
        assert!((left - 0.6).abs() < 1e-9, "{left}");
    }
}
