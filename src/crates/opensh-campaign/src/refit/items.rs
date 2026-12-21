//! Items as text, the fitted check and the systems parsed from the catalogue.

use super::*;

/// A short, data-neutral description of an item for the log (`boat 1,1`, `tower 6`,
/// `gun A01 6`, `torpedo 5`, `equip 1275`, `emblem 3`).
pub fn describe(item: Item) -> String {
    match item {
        Item::Boat((t, v)) => format!("boat {t},{v}"),
        Item::Tower(t) => format!("tower {t}"),
        Item::Gun(p, g) => format!("gun {} {g}", p.key()),
        Item::Torpedo(t) => format!("torpedo {t}"),
        Item::Equip(s) => format!("equip {s}"),
        Item::Emblem(e) => format!("emblem {e}"),
    }
}

/// The item of a [`describe`] text.
pub fn parse_item(text: &str) -> Option<Item> {
    let mut w = text.split_whitespace();
    let kind = w.next()?;
    let a = w.next()?;
    Some(match kind {
        "boat" => {
            let (t, v) = a.split_once(',')?;
            Item::Boat((t.parse().ok()?, v.parse().ok()?))
        }
        "tower" => Item::Tower(a.parse().ok()?),
        "gun" => Item::Gun(GunPos::from_key(a)?, w.next()?.parse().ok()?),
        "torpedo" => Item::Torpedo(a.parse().ok()?),
        "equip" => Item::Equip(a.parse().ok()?),
        "emblem" => Item::Emblem(a.parse().ok()?),
        _ => return None,
    })
}

pub(super) fn take_one(load: &mut Vec<(usize, u32)>, t: usize) {
    if let Some((_, n)) = load.iter_mut().find(|(k, _)| *k == t) {
        *n = n.saturating_sub(1);
    }
    load.retain(|(_, n)| *n > 0);
}

pub(super) fn add_one(load: &mut Vec<(usize, u32)>, t: usize) {
    match load.iter_mut().find(|(k, _)| *k == t) {
        Some((_, n)) => *n += 1,
        None => {
            load.push((t, 1));
            load.sort_unstable();
        }
    }
}

/// True when `item` is fitted on (or, for a torpedo type, loaded in) `career`'s boat.
pub fn fitted(career: &Career, item: Item) -> bool {
    match item {
        Item::Boat(b) => career.boat == b,
        Item::Tower(t) => career.fit.tower == Some(t),
        Item::Gun(p, g) => career.fit.guns.get(&p) == Some(&g),
        Item::Torpedo(t) => career.torpedoes.iter().any(|(k, n)| *k == t && *n > 0),
        Item::Equip(s) => career.fit.equipment.values().any(|v| *v == s),
        // Needs the catalogue: [`Catalogue::is_fitted`].
        Item::Emblem(_) => false,
    }
}

pub(super) fn equip_items(section: &str, s: &Section) -> Vec<EquipOffer> {
    let days = int(s, "DaysSpent").unwrap_or(0).max(0) as u32;
    let n = int(s, "Nb").unwrap_or(0).clamp(0, 64) as usize;
    (0..n)
        .filter_map(|k| {
            let string = u32::try_from(int(s, &format!("NameIdx{k}"))?).ok()?;
            let subs = int(s, &format!("NbSub{k}")).unwrap_or(0).clamp(0, 16);
            let mut fits = Vec::new();
            let mut models = Vec::new();
            for j in 0..subs {
                let Some(t) = int(s, &format!("Sub{k}{j}")).and_then(|t| usize::try_from(t).ok())
                else {
                    continue;
                };
                let v = int(s, &format!("Vers{k}{j}")).and_then(|v| usize::try_from(v).ok());
                if !fits.contains(&(t, v)) {
                    fits.push((t, v));
                }
                if let Some(m) = s.value(&format!("Name{k}{j}")) {
                    models.push((Some(t), m.to_string()));
                }
            }
            if let Some(m) = s.value(&format!("Name{k}")) {
                models.push((None, m.to_string()));
            }
            let slots = slots_of(section, string, &models);
            if slots.is_empty() {
                return None;
            }
            Some(EquipOffer {
                section: section.to_string(),
                item: k,
                string,
                slots,
                from: ym(s, &format!("Year{k}"), &format!("Month{k}")),
                fits,
                price: s.num(&format!("Renown{k}")).unwrap_or(0.0),
                models,
                speed_boost: s.num(&format!("SpeedBoost{k}")),
                energy: s.num(&format!("Energy{k}")),
                days,
            })
        })
        .collect()
}

/// The fit slots of a system: by its section, the snorkel by its string id or a snorkel
/// model name (`..._SNK`).
pub(super) fn slots_of(
    section: &str,
    string: u32,
    models: &[(Option<usize>, String)],
) -> Vec<Slot> {
    let snorkel = string == SNORKEL_STRING
        || models
            .iter()
            .any(|(_, m)| m.to_ascii_uppercase().ends_with("_SNK"));
    match section {
        "EQUIP0" if snorkel => vec![Slot::Snorkel],
        "EQUIP0" => vec![Slot::SuperCharger],
        "EQUIP1" => vec![Slot::Batteries, Slot::AftBatteries],
        "EQUIP2" => vec![Slot::Hydrophone],
        "EQUIP3" => vec![Slot::Sonar],
        "EQUIP4" => vec![Slot::Radar],
        "EQUIP5" => vec![Slot::RadarWarningReceiver],
        "EQUIP6" => vec![Slot::DecoyLauncher],
        "SPECIAL0" => vec![Slot::SonarCoatings],
        "SPECIAL1" => vec![Slot::RadarCoatings],
        _ => Vec::new(),
    }
}

/// The departure after a stay: the planned departure (`NbDaysInBase` and the hull repairs)
/// moved on by the days of this stay's purchases, at the planned time of day (the stock
/// patch readme: each change or purchase costs its days, the stay is at least the base
/// time "even with no damage or changes").
pub fn departure_after_refits(planned: CampaignTime, days: u32) -> CampaignTime {
    CampaignTime(planned.0 + i64::from(days) * MINUTES_PER_DAY)
}
