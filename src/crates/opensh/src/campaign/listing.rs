//! What the career menus list (`documentation/game/front-end.md`, career pages): the
//! selectable starts of the flotilla table and the saved careers, made from
//! `opensh-campaign`'s parsed values for the interface's plain models
//! ([`CareerStart`], [`SavedCareer`]; the interface asks through its `CareerDesk`).
//! Saves are read with the save framework: the header, the checksum and the data profile
//! are checked, so a damaged save or one of other data is not listed.

use std::path::Path;

use opensh_campaign::CampaignTime;
use opensh_campaign::career::{Career, CareerRules, KillKind};
use opensh_campaign::flotilla::FlotillaTable;
use opensh_campaign::save::{self, SaveProfile};
use opensh_ui::screens::career::{CareerStart, SavedCareer, SavedPatrol};
use opensh_vfs::Vfs;

/// The boat named when the table's type and version are not in `Basic.cfg`.
const FALLBACK_BOAT: &str = "VIIC";

/// The selectable career starts of the data set (`Flotilla.cfg` with the boat names of
/// `Basic.cfg`), in file order.
pub fn load_starts(vfs: &Vfs) -> Vec<CareerStart> {
    starts(&FlotillaTable::load(vfs), &CareerRules::load(vfs))
}

/// The starts of `table`: the entries marked `Starting` of its first `NbStartingFlotilla`
/// flotillas, with the boat of the entry, the base in use in the start month (its
/// departure point and heading) and the first row of the start month's patrol pool.
pub fn starts(table: &FlotillaTable, rules: &CareerRules) -> Vec<CareerStart> {
    let mut out = Vec::new();
    for fl in table.flotillas.iter().take(table.starting) {
        for (entry, e) in fl.entries.iter().enumerate() {
            if !e.starting {
                continue;
            }
            let (year, month) = (e.from.div_euclid(12), e.from.rem_euclid(12) as u32 + 1);
            let boat = rules
                .boats
                .get(e.boat.0)
                .and_then(|b| b.versions.get(e.boat.1))
                .cloned()
                .unwrap_or_else(|| FALLBACK_BOAT.to_string());
            let base = fl.base_at(e.from);
            // The row of the boat's type family (4.13).
            let pool = e.pools[month as usize - 1]
                .get(e.boat.0)
                .cloned()
                .unwrap_or_default();
            out.push(CareerStart {
                flotilla: fl.index,
                flotilla_string: fl.string,
                entry,
                year,
                month,
                class: opensh_campaign::career::class_of(&boat),
                boat,
                base_string: base.map_or(0, |b| b.string),
                base_name: base.map_or_else(String::new, |b| b.name.clone()),
                departure: base.map_or((0.0, 0.0), |b| b.departure),
                heading: base.map_or(0.0, |b| b.heading),
                grid: pool.first().cloned(),
                pool,
                renown: e.renown,
                ironman: false,
            });
        }
    }
    out
}

fn ymd(t: CampaignTime) -> (i32, u32, u32) {
    let (y, m, d, ..) = t.ymd_hm();
    (y, m, d)
}

/// The menus' view of a career saved at `path`.
pub fn saved_career(path: &Path, c: &Career) -> SavedCareer {
    let next = c.orders.as_ref().map(|o| {
        let (year, month, _) = ymd(o.start);
        CareerStart {
            flotilla: c.flotilla,
            flotilla_string: c.flotilla_string,
            entry: 0,
            year,
            month,
            boat: o.boat_name.clone(),
            class: o.class(),
            base_string: o.base_string,
            base_name: o.base_name.clone(),
            departure: o.departure,
            heading: o.heading,
            grid: Some(o.grid.clone()),
            pool: Vec::new(),
            renown: c.renown,
            ironman: c.ironman,
        }
    });
    let patrols = c
        .patrols
        .iter()
        .map(|p| {
            let mut sp = SavedPatrol {
                number: p.number,
                start: ymd(p.start),
                end: ymd(p.end),
                grid: p.grid.clone(),
                base: p.base.clone(),
                boat: p.boat.clone(),
                hull: p.hull,
                renown: p.renown,
                objectives: p.objectives,
                warship_types: p.warship_types(),
                ..SavedPatrol::default()
            };
            // Merchants and warships only: a submarine is no ship sunk (`Kill::counted`).
            for kill in &p.kills {
                let slot = match kill.kind {
                    KillKind::Merchant => &mut sp.merchants,
                    KillKind::Warship => &mut sp.warships,
                    KillKind::Submarine | KillKind::Other => continue,
                };
                slot.0 += 1;
                slot.1 += kill.tonnage;
            }
            sp
        })
        .collect();
    SavedCareer {
        path: path.to_path_buf(),
        captain: c.captain.clone(),
        rank: c.rank,
        renown: c.renown,
        boat: c.boat_name.clone(),
        flotilla_string: c.flotilla_string,
        date: ymd(c.date),
        patrols,
        next,
        ended: save::end_name(c.ended.as_ref()).to_string(),
    }
}

/// The career save at `path` made with the `running` data (`None`, logged: missing,
/// damaged, newer or of other data).
pub fn read_saved(path: &Path, running: &SaveProfile) -> Option<SavedCareer> {
    match save::read(path, running) {
        Ok(c) => Some(saved_career(path, &c)),
        Err(e) => {
            tracing::warn!("career save {} not listed: {e}", path.display());
            None
        }
    }
}

/// The career saves in `dir` the `running` data can read, newest first.
pub fn list_saved(dir: &Path, running: &SaveProfile) -> Vec<SavedCareer> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(std::time::SystemTime, SavedCareer)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case(save::SAVE_EXTENSION))
        })
        .filter_map(|p| {
            let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
            Some((t, read_saved(&p, running)?))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
    found.into_iter().map(|(_, c)| c).collect()
}

#[cfg(test)]
mod tests {
    use opensh_formats::ini::{Comments, Ini};

    use super::*;

    const BASIC: &str = "[SUBMARINE0]\r\nName0=IIA\r\nName1=IID\r\n[SUBMARINE1]\r\nName0=VIIB\r\n\
        Name1=VIIC\r\nName2=VIIC/41\r\n";
    const FLOTILLA: &str = "[Flotilla]\r\nNbFlotilla=2\r\nNbStartingFlotilla=1\r\n\
        Flotilla0=902\r\nNbDate0=2\r\nNbBases0=2\r\nBase0_0=752;Home\r\nDate0_0_0=1939\r\n\
        Month0_0_0=6\r\nDate0_0_1=1940\r\nMonth0_0_1=7\r\nDeparturePointLong0_0=979726.0\r\n\
        DeparturePointLat0_0=6426436.0\r\nHeading0_0=65.99\r\nBase0_1=751;Away\r\n\
        Date0_1_0=1940\r\nMonth0_1_0=8\r\nDate0_1_1=1944\r\nMonth0_1_1=9\r\n\
        DeparturePointLong0_1=-534234.0\r\nDeparturePointLat0_1=5805791.0\r\nHeading0_1=180\r\n\
        Date00=1939\r\nMonth00=9\r\nStarting00=Yes\r\nTypeSub00=0; IIA\r\nVersionSub00=0\r\n\
        PlayerStartRenown00=500\r\nSept0000=AN47\r\nSept0001=0\r\nSept0004=AN16\r\nSept0010=BE96\r\n\
        Date01=1941\r\nMonth01=3\r\nStarting01=Yes\r\nTypeSub01=1; VIIC\r\nVersionSub01=2\r\n\
        March0100=0\r\n\
        Flotilla1=903\r\nNbDate1=1\r\nDate10=1939\r\nMonth10=9\r\nStarting10=Yes\r\n";

    #[test]
    fn starts_from_the_flotilla_table() {
        let table = FlotillaTable::parse(&Ini::parse(FLOTILLA.as_bytes(), Comments::LineOnly));
        let rules = CareerRules::parse(&Ini::parse(BASIC.as_bytes(), Comments::Inline));
        let s = starts(&table, &rules);
        assert_eq!(s.len(), 2, "only the starting flotilla");
        assert_eq!((s[0].year, s[0].month, s[0].entry), (1939, 9, 0));
        assert_eq!(
            (s[0].boat.as_str(), s[0].class.as_str()),
            ("IIA", "SSTypeIIA")
        );
        assert_eq!((s[0].base_string, s[0].base_name.as_str()), (752, "Home"));
        assert_eq!(s[0].grid.as_deref(), Some("AN47"));
        assert_eq!(
            s[0].pool,
            vec!["AN47", "AN16"],
            "the first row, without the empty"
        );
        assert_eq!(s[0].renown, 500.0);
        let (lon, lat) = s[0].departure_degrees();
        assert!((lon - 8.164).abs() < 1e-3 && (lat - 53.554).abs() < 1e-3);
        assert_eq!(s[1].base_name, "Away", "1941 uses the second base");
        assert_eq!(
            (s[1].boat.as_str(), s[1].class.as_str()),
            ("VIIC/41", "SSTypeVIIC")
        );
        assert_eq!(s[1].grid, None);
    }

    #[test]
    fn saved_careers_for_display() {
        let body = r#"{ "career": {
            "captain": "Otto", "flotilla": 0, "flotilla_string": 902,
            "started": "1939-09-01T08:00", "date": "1939-09-29T08:00",
            "boat": [0, 0], "boat_name": "IIA", "renown": 1300.0, "rank": 1,
            "crew": { "officers": 4, "petty": 6, "seamen": 15 },
            "orders": { "number": 2, "start": "1939-09-29T08:00", "grid": "AM24",
                "base_string": 752, "base_name": "Home", "departure": [979726.0, 6426436.0],
                "heading": 66.0, "boat": [0, 0], "boat_name": "IIA" },
            "patrols": [{ "number": 1, "start": "1939-09-01T08:00",
                "end": "1939-09-20T10:00", "grid": "AN47", "base": "Home", "boat": "IIA",
                "objectives": [true, false], "renown": 800.0, "hull": 0.5,
                "kills": [
                    { "time": "1939-09-05T10:00", "class": "NKLC", "name": "SS A",
                      "kind": "merchant", "side": "allied", "tonnage": 5000.0,
                      "renown_awarded": 300.0 },
                    { "time": "1939-09-06T10:00", "class": "DDV", "name": "HMS B",
                      "kind": "warship", "side": "allied", "tonnage": 1200.0,
                      "renown_awarded": 400.0 }
                ] }]
        } }"#;
        let career = save::from_doc(&opensh_save::SaveDoc::parse(body).unwrap()).unwrap();
        let c = saved_career(Path::new("x.career"), &career);
        assert_eq!((c.captain.as_str(), c.rank, c.renown), ("Otto", 1, 1300.0));
        assert_eq!(
            (c.date, c.flotilla_string, c.ended.as_str()),
            ((1939, 9, 29), 902, "")
        );
        let n = c.next.unwrap();
        assert_eq!(
            (n.year, n.month, n.grid.as_deref()),
            (1939, 9, Some("AM24"))
        );
        assert_eq!(
            (n.class.as_str(), n.base_name.as_str()),
            ("SSTypeIIA", "Home")
        );
        let p = &c.patrols[0];
        assert_eq!((p.merchants, p.warships), ((1, 5000.0), (1, 1200.0)));
        assert_eq!(
            (p.objectives, p.hull, p.end),
            ((true, false), 0.5, (1939, 9, 20))
        );
    }
}
