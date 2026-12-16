//! A career's boat in the simulation (`documentation/game/patrols.md`, "Career patrols"): what the
//! career bought and arranged in base, put on the patrol's boat. One description of the fit
//! for everybody (`documentation/campaign/careers.md`, "Boat fit"): the career's
//! [`opensh_campaign::refit::BoatFit`] goes to [`SimState::fit`] (the snorkel reads it), its
//! sonar slot sets the boat's active sonar, and its radar, warning-receiver and decoy slots
//! go through the sensors' equipment tables ([`library::EquipmentTable`], the same
//! `Basic.cfg` string ids) to [`library::fit_unit`]. The torpedo load replaces the year's
//! default load in the boat's torpedo fit before the boat is built ([`apply_load`]), and
//! the crew is the career's men ([`career_crew`]: fresh, the wounded back at work).

use opensh_campaign::barracks::{Crewman, Group, Medal};
use opensh_campaign::career::{Career, CareerData};
use opensh_campaign::refit::{BoatFit, Catalogue, Slot};
use opensh_sim::crew::Crew;
use opensh_sim::crew::data::{BoatLayout, CrewRules};
use opensh_sim::sensors::acoustic::AcousticSet;
use opensh_sim::sensors::library::{self, Category, ElectronicsFit, EquipmentTable};
use opensh_sim::state::ClassParams;
use opensh_sim::tuning::CrewTuning;
use opensh_sim::weapons::load::SubmarineFit;
use opensh_sim::{SimState, UnitClass, UnitId};
use opensh_vfs::Vfs;

/// What a career patrol's boat sails with.
#[derive(Debug, Clone, PartialEq)]
pub struct Outfit {
    /// Boat type and version.
    pub boat: (usize, usize),
    /// The fit.
    pub fit: BoatFit,
    /// The torpedo load (type index, count): tubes and internal reserves.
    pub torpedoes: Vec<(usize, u32)>,
    /// The crew; empty = the data's roster for the boat.
    pub men: Vec<Crewman>,
    /// The boat's name (`U-2`; empty: the default player name).
    pub name: String,
}

impl Outfit {
    /// The outfit of a career's next patrol.
    pub fn of(career: &Career) -> Outfit {
        Outfit {
            boat: career.boat,
            fit: career.fit.clone(),
            torpedoes: career.torpedoes.clone(),
            men: career.barracks.men.clone(),
            name: career.hull.clone(),
        }
    }
}

fn torpedo_type(c: &UnitClass) -> Option<usize> {
    match &c.params {
        ClassParams::Torpedo(p) => usize::try_from(p.type_index).ok(),
        _ => None,
    }
}

/// Replaces the default load of a torpedo fit by `load` (type index, count) over the tubes
/// and the internal reserves (bow, extra, stern; the deck containers keep theirs): places
/// holding a type the load has fewer of take a type it has more of, in place order (tubes
/// first). `classes` are the data's torpedo classes (`weapons::load::load_torpedo_classes`);
/// a type without a class is skipped.
pub fn apply_load(fit: &mut SubmarineFit, classes: &[UnitClass], load: &[(usize, u32)]) {
    let type_of = |fit: &SubmarineFit, k: usize| fit.kinds.get(k).and_then(torpedo_type);
    // Current counts over the internal places.
    let mut places: Vec<(u8, usize)> = Vec::new(); // (store: 0 tube 1 fore 2 aft, index)
    places.extend(
        (0..fit.tubes.len())
            .filter(|i| fit.tubes[*i].is_some())
            .map(|i| (0, i)),
    );
    places.extend((0..fit.fore_reserve.len()).map(|i| (1, i)));
    places.extend((0..fit.aft_reserve.len()).map(|i| (2, i)));
    let kind_at = |fit: &SubmarineFit, (s, i): (u8, usize)| match s {
        0 => fit.tubes[i],
        1 => Some(fit.fore_reserve[i]),
        _ => Some(fit.aft_reserve[i]),
    };
    let mut have: Vec<(usize, i64)> = Vec::new();
    for &p in &places {
        if let Some(t) = kind_at(fit, p).and_then(|k| type_of(fit, k)) {
            match have.iter_mut().find(|(k, _)| *k == t) {
                Some((_, n)) => *n += 1,
                None => have.push((t, 1)),
            }
        }
    }
    let want = |t: usize| {
        load.iter()
            .find(|(k, _)| *k == t)
            .map_or(0, |(_, n)| i64::from(*n))
    };
    let count = |v: &[(usize, i64)], t: usize| v.iter().find(|(k, _)| *k == t).map_or(0, |x| x.1);
    // Types the load wants more of, one entry per torpedo.
    let mut missing: Vec<usize> = load
        .iter()
        .flat_map(|&(t, n)| {
            let extra = (i64::from(n) - count(&have, t)).max(0) as usize;
            std::iter::repeat_n(t, extra)
        })
        .collect();
    missing.reverse();
    for p in places {
        if missing.is_empty() {
            break;
        }
        let Some(t) = kind_at(fit, p).and_then(|k| type_of(fit, k)) else {
            continue;
        };
        if count(&have, t) <= want(t) {
            continue;
        }
        let Some(&new) = missing.last() else {
            break;
        };
        let Some(class) = classes.iter().find(|c| torpedo_type(c) == Some(new)) else {
            missing.pop();
            continue;
        };
        let k = match fit.kinds.iter().position(|c| torpedo_type(c) == Some(new)) {
            Some(k) => k,
            None => {
                fit.kinds.push(class.clone());
                fit.kinds.len() - 1
            }
        };
        match p.0 {
            0 => fit.tubes[p.1] = Some(k),
            1 => fit.fore_reserve[p.1] = k,
            _ => fit.aft_reserve[p.1] = k,
        }
        if let Some(h) = have.iter_mut().find(|(x, _)| *x == t) {
            h.1 -= 1;
        }
        match have.iter_mut().find(|(x, _)| *x == new) {
            Some(h) => h.1 += 1,
            None => have.push((new, 1)),
        }
        missing.pop();
    }
}

/// The career's men as the boat's crew: the data's rank rules and the boat type's layout;
/// every man rested (fatigue at his rank's floor; the observer, 2026-12-13: fatigue resets in
/// port), the wounded back at work; holders of the German Cross immune to fatigue and
/// holders of the Knight's Cross raising their compartment where the data set's `tuning`
/// says so.
pub fn career_crew(
    basic: &opensh_formats::ini::Ini,
    class: &str,
    men: &[Crewman],
    tuning: CrewTuning,
) -> Crew {
    let rules = CrewRules::from_ini(basic);
    let layout = BoatLayout::for_class(basic, class);
    let roster = men
        .iter()
        .map(|m| {
            let mut e = m.roster_entry(&rules);
            e.member.health = opensh_sim::crew::Health::Healthy;
            e.member.fatigue_immune = tuning.fatigue_immunity.is_some_and(|i| {
                m.medals.contains(&Medal::GermanCross)
                    && (!i.officers_only || m.group() == Group::Officer)
                    && (!i.qualified_only || m.fully_qualified())
            });
            if m.medals.contains(&Medal::KnightsCross) {
                e.member.compartment_boost = tuning.knights_cross_boost.unwrap_or(0.0);
            }
            e
        })
        .collect();
    Crew::new(rules, layout, roster)
}

/// The fit's speed and energy factors: the supercharger slot's `SpeedBoost` and the mean
/// `Energy` of the fitted battery slots (fore and aft; *ours*: the data gives each battery
/// item one factor and does not say how two combine), from the dockyard catalogue.
pub fn boost(catalogue: &Catalogue, fit: &BoatFit) -> opensh_sim::fit::Boost {
    let item = |s: Slot| fit.get(s).and_then(|id| catalogue.equip(id));
    let speed = item(Slot::SuperCharger)
        .and_then(|o| o.speed_boost)
        .unwrap_or(1.0);
    let energies: Vec<f64> = [Slot::Batteries, Slot::AftBatteries]
        .into_iter()
        .filter_map(|s| item(s).and_then(|o| o.energy))
        .collect();
    let energy = if energies.is_empty() {
        1.0
    } else {
        energies.iter().sum::<f64>() / energies.len() as f64
    };
    opensh_sim::fit::Boost::new(speed, energy)
}

/// The radar, warning receiver and decoys of a fit, by the sensors' set names.
pub fn electronics(table: &EquipmentTable, boat: (usize, usize), fit: &BoatFit) -> ElectronicsFit {
    let name = |cat: Category, slot: Slot| {
        let item = table.item(cat, fit.get(slot)?)?;
        item.name_for(boat)
            .or(item.fallback_name.as_deref())
            .map(str::to_string)
    };
    ElectronicsFit {
        radar: name(Category::Radar, Slot::Radar),
        warning: name(Category::Warning, Slot::RadarWarningReceiver),
        decoy: name(Category::Decoy, Slot::DecoyLauncher),
    }
}

/// Puts the outfit on the player's boat of a built scenario: the fit on the state, the
/// sonar, the electronics and the crew (the torpedo load is applied when the scenario is
/// built, [`apply_load`]).
pub fn equip_player(vfs: &Vfs, data: &CareerData, state: &mut SimState, outfit: &Outfit) {
    let Some(player) = state.player() else {
        return;
    };
    state.fit = Some(outfit.fit.clone());
    // Active sonar: the boat's set when the slot holds one.
    let hydrophone = state.sensors.acoustic.hydrophone(player).cloned();
    let sonar = outfit.fit.has(Slot::Sonar).then(AcousticSet::boat_sonar);
    state.sensors.acoustic.set_sets(player, hydrophone, sonar);
    // Radar, warning receiver, decoys: the sensors' own fitting.
    if let Some(lib) = state.sensors.electronics.clone() {
        let table = EquipmentTable::parse(&data.basic);
        let e = electronics(&table, outfit.boat, &outfit.fit);
        tracing::info!(
            "career: fitted radar {:?}, warning {:?}, decoys {:?}, snorkel {}",
            e.radar,
            e.warning,
            e.decoy,
            outfit.fit.has(Slot::Snorkel)
        );
        library::fit_unit(state, player, &lib, &e);
    }
    // The career's tower and guns replace the class's (`guns::fitted`); the diesel and
    // battery upgrades' factors go on the boat.
    let mounts = opensh_sim::guns::fitted::fit_player(state, player, &data.basic, &outfit.fit);
    state.boost = boost(&data.catalogue, &outfit.fit);
    tracing::info!(
        "career: {mounts} gun mounts from the fit, boost {:?}",
        state.boost
    );
    if !outfit.men.is_empty() {
        let class = state.class_of(player).name.clone();
        let crew = career_crew(&data.basic, &class, &outfit.men, state.tuning.crew);
        state.crew.assign(player, crew);
    }
    // The places at the guns follow the fitted guns.
    opensh_sim::guns::fitted::fit_crew_places(state, player);
    let _ = vfs;
}

/// The single mission's chosen boat ([`opensh_sim::mission::PlayerBoat`]) of a menu
/// choice: the version's unit class (the career's rule, [`opensh_campaign::career::class_of`]),
/// type and version, and year.
pub fn player_boat(choice: &opensh_ui::missions::BoatChoice) -> opensh_sim::mission::PlayerBoat {
    opensh_sim::mission::PlayerBoat {
        class: opensh_campaign::career::class_of(&choice.name),
        boat: choice.boat,
        year: choice.year,
    }
}

/// The speed and energy factors of a mission's chosen boat (its fit, as the simulation set
/// it: [`boost`] with the dockyard catalogue of `Basic.cfg`), as a career's boat sails with.
pub fn mission_boost(vfs: &Vfs, state: &mut SimState) {
    let Some(fit) = state.fit.clone() else {
        return;
    };
    let Ok(bytes) = vfs.read(opensh_sim::weapons::load::BASIC_CFG) else {
        return;
    };
    let basic = opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::Inline);
    state.boost = boost(&Catalogue::parse(&basic), &fit);
}

/// How the men came back from a patrol: (career id, health) for every man of the boat's
/// crew (the simulation's roster slot is the career id).
pub fn crew_health(
    state: &SimState,
    player: Option<UnitId>,
) -> Vec<(u32, opensh_sim::crew::Health)> {
    let Some(crew) = player.and_then(|p| state.crew.get(p)) else {
        return Vec::new();
    };
    crew.members
        .iter()
        .map(|m| (m.roster_slot, m.health))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::weapons::load::StoreSlots;

    fn torpedo(t: i32) -> UnitClass {
        UnitClass {
            name: format!("type{t}"),
            model: String::new(),
            params: ClassParams::Torpedo(opensh_sim::weapons::TorpedoParams {
                type_index: t,
                ..Default::default()
            }),
        }
    }

    #[test]
    fn a_bought_load_replaces_the_default() {
        let classes = vec![torpedo(0), torpedo(2), torpedo(5)];
        let mut fit = SubmarineFit {
            unit: "boat".into(),
            class_name: "boat".into(),
            fore_tubes: 4,
            aft_tubes: 1,
            kinds: vec![torpedo(2), torpedo(0)],
            tubes: vec![Some(0), Some(0), Some(0), Some(1), None],
            fore_reserve: vec![0, 1],
            aft_reserve: vec![1],
            fore_external: vec![0],
            aft_external: Vec::new(),
            fore_reload_seconds: 1.0,
            aft_reload_seconds: 1.0,
            transfer_seconds: 1.0,
            eject_seconds: opensh_sim::weapons::EJECT_SECONDS,
            salvos: Vec::new(),
            slots: StoreSlots::default(),
        };
        // 4 T II + 3 T I before; the career bought two type 5 for two T II.
        apply_load(&mut fit, &classes, &[(0, 3), (2, 2), (5, 2)]);
        let types = |v: Vec<usize>| -> Vec<usize> {
            v.into_iter()
                .map(|k| torpedo_type(&fit.kinds[k]).unwrap())
                .collect()
        };
        let tubes = types(fit.tubes.iter().flatten().copied().collect());
        assert_eq!(tubes, vec![5, 5, 2, 0]);
        assert_eq!(types(fit.fore_reserve.clone()), vec![2, 0]);
        assert_eq!(types(fit.fore_external.clone()), vec![2]);
    }
}
