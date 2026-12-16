//! The equipment table: the items each boat may fit, by date and class.

use super::*;

impl EquipmentTable {
    /// Reads `Basic.cfg` (empty when missing, logged).
    pub fn load(vfs: &Vfs) -> Self {
        Self::parse(&basic_or_default(vfs))
    }

    /// From a parsed `Basic.cfg`.
    pub fn parse(basic: &Ini) -> Self {
        let mut t = Self::default();
        for cat in Category::ALL {
            let Some(s) = basic.section(cat.section()) else {
                continue;
            };
            let nb = s.num("Nb").unwrap_or(0.0) as usize;
            for k in 0..nb.min(16) {
                let Some(name_id) = s.num(&format!("NameIdx{k}")) else {
                    continue;
                };
                let year = s.num(&format!("Year{k}")).unwrap_or(1939.0) as i32;
                let month = s.num(&format!("Month{k}")).unwrap_or(1.0) as u32;
                let subs = s.num(&format!("NbSub{k}")).unwrap_or(0.0) as usize;
                let common = s.value(&format!("Name{k}")).map(str::to_string);
                let mut boats = Vec::new();
                for j in 0..subs.min(16) {
                    let Some(ty) = s.num(&format!("Sub{k}{j}")) else {
                        continue;
                    };
                    let vers = s.num(&format!("Vers{k}{j}")).map(|v| v as usize);
                    let name = s
                        .value(&format!("Name{k}{j}"))
                        .map(str::to_string)
                        .or_else(|| common.clone());
                    if let Some(name) = name {
                        boats.push((ty as usize, vers, name));
                    }
                }
                t.items.push(EquipItem {
                    category: cat,
                    name_id: name_id as u32,
                    available: (year, month),
                    boats,
                    fallback_name: common
                        .or_else(|| s.value(&format!("Name{k}0")).map(str::to_string)),
                });
            }
        }
        t.boats = (0..16)
            .map_while(|n| basic.section(&format!("SUBMARINE{n}")))
            .map(|s| {
                (0..16)
                    .map_while(|v| s.value(&format!("Name{v}")).map(str::to_string))
                    .collect()
            })
            .collect();
        t
    }

    /// The item of `category` with string id `name_id`.
    pub fn item(&self, category: Category, name_id: u32) -> Option<&EquipItem> {
        self.items
            .iter()
            .find(|i| i.category == category && i.name_id == name_id)
    }

    /// The set names of a boat's fit: each slot's string id → its item → the set for this
    /// boat (else the item's only name).
    pub fn resolve(&self, fit: &BoatFit, boat: Boat) -> ElectronicsFit {
        let name = |cat: Category| {
            let item = self.item(cat, fit.get(cat.slot())?)?;
            item.name_for(boat)
                .or(item.fallback_name.as_deref())
                .or_else(|| item.boats.first().map(|b| b.2.as_str()))
                .map(str::to_string)
        };
        ElectronicsFit {
            radar: name(Category::Radar),
            warning: name(Category::Warning),
            decoy: name(Category::Decoy),
        }
    }

    /// The snorkel head's warning receiver a boat gets with its snorkel on `date`
    /// (`YYYYMMDD`): the latest `[EQUIP5]` item available by then whose set for this boat
    /// works on the snorkel (`warning::on_snorkel`: the packs' FuMB 37 sets, from October
    /// 1944). Stock's tables have none.
    pub fn snorkel_receiver(&self, boat: Boat, date: u32) -> Option<&str> {
        let now = ((date / 10_000) as i32, date / 100 % 100);
        self.items
            .iter()
            .filter(|i| i.category == Category::Warning && date > 0 && i.available <= now)
            .filter_map(|i| Some((i.available, i.name_for(boat)?)))
            .filter(|(_, n)| super::super::warning::on_snorkel(n))
            .max_by_key(|(when, _)| *when)
            .map(|(_, n)| n)
    }

    /// The fixed forward radars a boat could carry on `date`: `[EQUIP4]` items available
    /// by then, newest first, as set names for this boat.
    pub fn radars_by_date(&self, boat: Boat, date: u32) -> Vec<&str> {
        let now = ((date / 10_000) as i32, date / 100 % 100);
        let mut v: Vec<((i32, u32), &str)> = self
            .items
            .iter()
            .filter(|i| i.category == Category::Radar && (date == 0 || i.available <= now))
            .filter_map(|i| Some((i.available, i.name_for(boat)?)))
            .collect();
        v.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
        v.into_iter().map(|(_, n)| n).collect()
    }

    /// The boat of a unit class name (`SSTypeVIIC`): the first version whose name, up to
    /// a `/`, the class names (`VIIC/41` shares the VIIC's class: the first wins).
    pub fn boat_of_class(&self, class: &str) -> Option<Boat> {
        let class = class.trim().to_ascii_lowercase();
        self.boats.iter().enumerate().find_map(|(t, versions)| {
            versions
                .iter()
                .position(|v| {
                    let stem = v.split('/').next().unwrap_or(v).trim().to_ascii_lowercase();
                    class == format!("sstype{stem}")
                })
                .map(|v| (t, v))
        })
    }

    /// Every set name the tables mention.
    pub fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .items
            .iter()
            .flat_map(|i| {
                i.boats
                    .iter()
                    .map(|b| b.2.clone())
                    .chain(i.fallback_name.clone())
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

/// The parsed `Basic.cfg` (the shared reader), empty with a warning if unreadable.
pub(super) fn basic_or_default(vfs: &Vfs) -> Ini {
    read_basic(vfs)
        .map_err(|e| tracing::warn!("{e}; no equipment tables"))
        .unwrap_or_default()
}
