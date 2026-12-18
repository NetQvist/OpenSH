//! Composing the units of a spawned group: random instances and scripted groups.

use super::*;

/// One unit rolled present in a random group.
struct Pick<'a> {
    entry: usize,
    copy: u32,
    class: String,
    name: String,
    tmpl: &'a crate::layers::RandomUnit,
}

impl Campaign {
    /// Units of a random instance: each copy of each template rolled against its
    /// `SpawnProbability` (the command entry raised to at least one), classes chosen from the roster where the template names none,
    /// laid out in the formation; the command entry always has a unit. `None` if the group
    /// has no leader (no class of the command entry on the date).
    pub(super) fn compose_random(
        &self,
        g: &RandomGroup,
        placed: &Placed,
        t: CampaignTime,
        seed: u64,
    ) -> Option<SpawnGroup> {
        let key = placed.key;
        let ids = [
            key.layer.id(),
            u64::from(key.index),
            u64::from(key.instance),
        ];
        let spawn_date = placed.started.date_code();
        let now_date = t.date_code();
        let (mut picks, unresolved) = self.roll_picks(g, &ids, spawn_date, seed);
        if picks.is_empty() {
            return None;
        }
        // Command entry first (its first copy that came), then the other column ships,
        // escorts last.
        let leader_copy = picks
            .iter()
            .filter(|p| p.entry == g.command_entry)
            .map(|p| p.copy)
            .min();
        picks.sort_by_key(|p| {
            (
                p.tmpl.escort,
                !(p.entry == g.command_entry && Some(p.copy) == leader_copy),
                p.entry,
                p.copy,
            )
        });
        let m = placed.motion;
        let mut units = self.pick_units(picks, g, m, now_date);
        unique_names(&mut units);
        Some(SpawnGroup {
            key,
            name: g.name.clone(),
            standalone: false,
            category: g.category,
            started: placed.started,
            position: WorldPos::from_mission(m.east, m.north, g.height),
            course_deg: m.course_deg,
            speed_kn: m.speed_kn,
            state: m.state,
            command: 0,
            units,
            route: remaining_route(&placed.points, m.next, g.height),
            delete_on_last_waypoint: g.delete_on_last_waypoint,
            report_pos: (g.report_pos_min, g.report_pos_probability),
            unresolved_units: unresolved,
        })
    }

    /// Rolls each copy of each template of the group: present or not, its class and name.
    /// The leader always comes (twoteam/behaviour_spec_two_team.md 9.1 (A)): the command
    /// entry is raised to at least one unit when all its copies fail their roll, and a
    /// group whose command entry has no class free on the date has no leader, so no unit
    /// at all (the instance is not made).
    fn roll_picks<'a>(
        &self,
        g: &'a RandomGroup,
        ids: &[u64; 3],
        spawn_date: u32,
        seed: u64,
    ) -> (Vec<Pick<'a>>, usize) {
        let mut picks: Vec<Pick> = Vec::new();
        let mut unresolved = 0;
        for (j, u) in g.units.iter().enumerate() {
            let command = j == g.command_entry;
            let before = picks.len();
            for c in 0..u.count {
                let uid = [ids[0], ids[1], ids[2], j as u64, u64::from(c)];
                if !Roll::new(seed, Purpose::UnitPresent, &uid).chance(u.spawn_probability, 0) {
                    continue;
                }
                match self.pick_of(j, c, u, &uid, spawn_date, seed) {
                    Some(p) => picks.push(p),
                    None => unresolved += 1,
                }
            }
            if command && picks.len() == before && u.count > 0 {
                // Raised to one unit: the first copy comes whatever its roll said.
                let uid = [ids[0], ids[1], ids[2], j as u64, 0];
                match self.pick_of(j, 0, u, &uid, spawn_date, seed) {
                    Some(p) => picks.push(p),
                    None => unresolved += 1,
                }
            }
            if command && picks.len() == before {
                // No class free on the date for the leader: no leader, no instance.
                return (Vec::new(), unresolved);
            }
        }
        (picks, unresolved)
    }

    /// Copy `c` of template `j` as a unit: its class (the template's, else one the roster
    /// has for its type and origin, one on sale on the date if any) and its name; `None`
    /// when the roster has no class for it.
    fn pick_of<'a>(
        &self,
        j: usize,
        c: u32,
        u: &'a crate::layers::RandomUnit,
        uid: &[u64; 5],
        spawn_date: u32,
        seed: u64,
    ) -> Option<Pick<'a>> {
        let class = match &u.class {
            Some(c) => c.clone(),
            None => {
                let all: Vec<_> = self.roster.of_type(&u.origin, u.type_code).collect();
                let live: Vec<_> = all
                    .iter()
                    .copied()
                    .filter(|c| c.available(spawn_date))
                    .collect();
                let pool = if live.is_empty() { &all } else { &live };
                if pool.is_empty() {
                    return None;
                }
                let r = Roll::new(seed, Purpose::Class, uid).u64(0);
                pool[(r % pool.len() as u64) as usize].class_name.clone()
            }
        };
        let name = self.hull_name(&u.origin, &class, spawn_date, seed, uid);
        Some(Pick {
            entry: j,
            copy: c,
            class,
            name,
            tmpl: u,
        })
    }

    /// The units of the picks at their formation stations, on the group's motion.
    fn pick_units(
        &self,
        picks: Vec<Pick<'_>>,
        g: &RandomGroup,
        m: crate::route::Motion,
        now_date: u32,
    ) -> Vec<SpawnUnit> {
        let escorts = picks.iter().filter(|p| p.tmpl.escort).count();
        let stations = formation(picks.len() - escorts, escorts, g.columns, g.spacing_m);
        picks
            .into_iter()
            .zip(stations)
            .map(|(p, station)| {
                let (de, dn) = rotate(station, m.course_deg);
                SpawnUnit {
                    name: p.name,
                    class: p.class,
                    type_code: p.tmpl.type_code,
                    kind: UnitKind::from_type(p.tmpl.type_code),
                    origin: p.tmpl.origin.clone(),
                    side: self
                        .roster
                        .side_of(&p.tmpl.origin, now_date)
                        .unwrap_or(p.tmpl.side),
                    file_side: p.tmpl.side,
                    escort: p.tmpl.escort,
                    docked: false,
                    position: WorldPos::from_mission(m.east + de, m.north + dn, g.height),
                    heading_deg: m.course_deg,
                    speed_kn: m.speed_kn,
                    crew_rating: p.tmpl.crew_rating,
                    cfg_date: p.tmpl.cfg_date,
                    cargo_ext: p.tmpl.cargo_ext,
                    cargo_int: p.tmpl.cargo_int,
                    loadout: p.tmpl.loadout.clone(),
                    station,
                }
            })
            .collect()
    }

    /// A hull name of `class` in service on `date`, else `<display name or class>#<n>`.
    pub(super) fn hull_name(
        &self,
        origin: &str,
        class: &str,
        date: u32,
        seed: u64,
        uid: &[u64],
    ) -> String {
        let r = Roll::new(seed, Purpose::Hull, uid).u64(0);
        if let Some(c) = self.roster.class(origin, class) {
            let hulls: Vec<_> = c.hulls_on(date).filter(|h| !h.name.is_empty()).collect();
            // A single "pseudo hull" is a generic class (bunkers, fishing boats): no name.
            if c.hulls.len() > 1 && !hulls.is_empty() {
                return hulls[(r % hulls.len() as u64) as usize].name.clone();
            }
            if !c.display_name.is_empty() {
                return format!("{}#{}", c.display_name, 1 + r % 99);
            }
        }
        format!("{class}#{}", 1 + r % 99)
    }

    /// Units of an active scripted or land group (the command unit's window decides: the
    /// members are not checked one by one, twoteam/behaviour_spec_two_team.md 9.4 (A), round
    /// 5), followers without a path keeping their start offset from the command unit.
    pub(super) fn compose_scripted(
        &self,
        g: &ScriptedGroup,
        placed: &Placed,
        t: CampaignTime,
    ) -> Option<SpawnGroup> {
        let m = placed.motion;
        let leader = g.leader();
        let now_date = t.date_code();
        let mut units = Vec::new();
        let mut command = 0;
        for (i, su) in g.units.iter().enumerate() {
            let u = &su.unit;
            if i == g.command {
                command = units.len();
            }
            let (east, north, heading, speed) = if i == g.command {
                (m.east, m.north, m.course_deg, m.speed_kn)
            } else {
                // Same rule as the sim's loader: a fixed offset from the leader.
                (
                    m.east + (u.long - placed.start.0),
                    m.north + (u.lat - placed.start.1),
                    if m.state == MotionState::Moving {
                        m.course_deg
                    } else {
                        u.heading_deg
                    },
                    m.speed_kn,
                )
            };
            units.push(SpawnUnit {
                name: u.name.clone(),
                class: u.class.clone(),
                type_code: u.type_code,
                kind: UnitKind::from_type(u.type_code),
                origin: u.origin.clone(),
                side: self.roster.side_of(&u.origin, now_date).unwrap_or(u.side),
                file_side: u.side,
                escort: false,
                docked: su.extras.docked,
                position: WorldPos::from_mission(east, north, u.height),
                heading_deg: heading,
                speed_kn: speed,
                crew_rating: u.crew_rating,
                cfg_date: su.extras.cfg_date,
                cargo_ext: su.extras.cargo_ext,
                cargo_int: su.extras.cargo_int,
                loadout: su.extras.loadout.clone(),
                station: (0.0, 0.0),
            });
        }
        if units.is_empty() {
            return None;
        }
        Some(SpawnGroup {
            key: placed.key,
            name: g.name.clone(),
            standalone: g.standalone,
            category: g.category,
            started: placed.started,
            position: WorldPos::from_mission(m.east, m.north, leader.unit.height),
            course_deg: m.course_deg,
            speed_kn: m.speed_kn,
            state: m.state,
            command,
            units,
            route: remaining_route(&placed.points, m.next, leader.unit.height),
            delete_on_last_waypoint: leader.unit.delete_on_last_waypoint,
            report_pos: (
                leader.extras.report_pos_min,
                leader.extras.report_pos_probability,
            ),
            unresolved_units: 0,
        })
    }
}
