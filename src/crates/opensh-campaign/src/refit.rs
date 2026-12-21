//! The dockyard between patrols (`documentation/campaign/careers/dockyard.md`, "Between patrols"):
//! what can be bought for renown, when, for which boat, and what a purchase changes.
//!
//! Everything comes from `Basic.cfg` (`notes/content/rules/boats.md`): boat versions with
//! their dates (`[SUBMARINE<n>]`) and yearly prices (`[SUBMARINE_AMMO<n>] Renown<y>`),
//! conning towers (`[CONING_TYPE<i>]`: dates, the boats they fit, their gun positions and
//! default guns, price), the mount choices of each gun position (`[M01]`, `[A01]`..,
//! `[S01]`..) and the guns' dates (`[AMMO_TYPE<i>]`), torpedo types with their date and price
//! (`[TORPEDO_TYPE<i>]`; how many the flotilla has: [`TorpedoStock`]), and the systems (`[EQUIP0..6]`,
//! `[SPECIAL0..1]`: string id, date, boats, price, model name, speed or energy factor, days
//! in the yard), and the tower emblems (`[SPECIAL2]`'s price and days, the pictures of
//! `crate::emblems`).
//!
//! A purchase ([`Catalogue::buy`]) changes the career's [`BoatFit`] (the same description
//! the simulation reads, `opensh_sim::fit`), its torpedo load or its boat, takes the price
//! from the renown and adds the category's days in the yard to the stay. Rules marked
//! *ours* are not in the data (`documentation/saves.md`, "Career").

mod items;
mod offers;
mod stock;

use opensh_formats::ini::{Ini, Section};
pub use opensh_sim::fit::{BoatFit, GunPos, Slot};

use crate::career::{Career, CareerRules, LogEvent};
use crate::flotilla::{year_month, year_month_of};
use crate::time::{CampaignTime, MINUTES_PER_DAY};

pub use items::*;
pub use offers::*;
pub use stock::*;

/// First menu string of the conning tower names (`IIA/1` = tower 0; strings 1220..1232 in
/// tower order in every set).
pub const TOWER_NAME_STRING: u32 = 1220;
/// First menu string of the gun names (`10.5cm SK C/32` = `[AMMO_TYPE0]`; 1200..1210).
pub const GUN_NAME_STRING: u32 = 1200;
/// Menu strings of the gun position categories: deck gun, heavy flak, light flak.
pub const GUN_CATEGORY_STRINGS: [u32; 3] = [1211, 1212, 1213];
/// The snorkel's string id (`[EQUIP0]`, string 1262 "Snorkel" in every set).
pub const SNORKEL_STRING: u32 = 1262;

/// The menu string of an equipment section's category (`[EQUIP0]` engine upgrade 1250 ..
/// `[EQUIP6]` sonar decoys 1256; `[SPECIAL0]` 1300, `[SPECIAL1]` 1301, `[SPECIAL2]` the
/// emblems 1302).
pub fn category_string(section: &str) -> Option<u32> {
    let n = |p: &str| section.strip_prefix(p)?.parse::<u32>().ok();
    if let Some(i) = n("EQUIP") {
        return (i <= 6).then_some(1250 + i);
    }
    n("SPECIAL").filter(|i| *i <= 2).map(|i| 1300 + i)
}

/// The dockyard's catalogue of one data set.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalogue {
    /// Boats.
    pub boats: Vec<BoatOffer>,
    /// Conning towers.
    pub towers: Vec<TowerOffer>,
    /// Guns.
    pub guns: Vec<GunOffer>,
    /// Mount choices of each gun position (`[M01]`..: `[AMMO_TYPE]` indices).
    pub mounts: Vec<(GunPos, Vec<u32>)>,
    /// The guns the standard fits name, by boat type: (type, `[AMMO_TYPE]` index)
    /// ([`Catalogue::gun_suits`]).
    pub standard_guns: Vec<(usize, u32)>,
    /// Torpedo types.
    pub torpedoes: Vec<TorpedoOffer>,
    /// Systems.
    pub equipment: Vec<EquipOffer>,
    /// Days in the yard per refit kind: `Z01` (tower), `M01`.. (guns).
    pub days: Vec<(String, u32)>,
    /// Tower emblems (`crate::emblems`; the files, so only [`Catalogue::load`] fills it).
    pub emblems: Vec<crate::emblems::EmblemOffer>,
    /// `[SPECIAL2]` (emblems): price (`Renown0`) and days in the yard (`DaysSpent`).
    pub emblem_price: f64,
    pub emblem_days: u32,
}

fn int(s: &Section, key: &str) -> Option<i64> {
    s.num(key).map(|v| v as i64)
}

fn ym(s: &Section, year: &str, month: &str) -> i32 {
    let y = int(s, year).unwrap_or(1938) as i32;
    let m = int(s, month).unwrap_or(1).clamp(1, 12) as u32;
    year_month(y, m)
}

/// The guns named by the standard fits of `boats` (`[SUBMARINE_AMMO<n>]`, every year row):
/// (boat type, `[AMMO_TYPE]` index), each once.
fn standard_guns(basic: &Ini, boats: &[BoatOffer]) -> Vec<(usize, u32)> {
    let mut all: Vec<(usize, u32)> = boats
        .iter()
        .filter_map(|b| Some((b.boat.0, opensh_sim::fit::ammo_section(basic, b.boat)?)))
        .flat_map(|(t, s)| {
            (0..32)
                .filter(|y| int(s, &format!("Year{y}")).is_some())
                .flat_map(|y| BoatFit::from_row(s, y).guns.into_values())
                .map(move |g| (t, g))
        })
        .collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// The (year, month) of a year-month ordinal.
pub fn ym_parts(ym: i32) -> (i32, u32) {
    (ym.div_euclid(12), ym.rem_euclid(12) as u32 + 1)
}

impl Catalogue {
    /// Reads the catalogue from `Basic.cfg`.
    pub fn parse(basic: &Ini) -> Catalogue {
        let mut c = Catalogue::default();
        for t in 0..16 {
            let Some(s) = basic.section(&format!("SUBMARINE{t}")) else {
                break;
            };
            for v in 0..16 {
                let Some(name) = s.value(&format!("Name{v}")) else {
                    break;
                };
                let version = int(s, &format!("Version{v}")).unwrap_or(v as i64) as usize;
                let prices = opensh_sim::fit::ammo_section(basic, (t, version))
                    .map(|a| {
                        (0..32)
                            .filter_map(|y| {
                                let year = int(a, &format!("Year{y}"))? as i32;
                                Some((year, a.num(&format!("Renown{y}")).unwrap_or(0.0)))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                c.boats.push(BoatOffer {
                    boat: (t, version),
                    name: name.to_string(),
                    from: ym(s, &format!("Year{v}"), &format!("Month{v}")),
                    prices,
                });
            }
        }
        c.standard_guns = standard_guns(basic, &c.boats);
        for i in 0..64 {
            let Some(s) = basic.section(&format!("CONING_TYPE{i}")) else {
                continue;
            };
            let fits = (0..int(s, "SubNb").unwrap_or(0).clamp(0, 16))
                .filter_map(|k| {
                    Some((
                        usize::try_from(int(s, &format!("SubType{k}"))?).ok()?,
                        usize::try_from(int(s, &format!("SubVersion{k}"))?).ok()?,
                    ))
                })
                .collect();
            c.towers.push(TowerOffer {
                index: int(s, "Idx").map_or(i, |v| v.max(0) as u32),
                from: ym(s, "Year", "Month"),
                fits,
                guns: GunPos::ALL
                    .into_iter()
                    .filter_map(|p| Some((p, u32::try_from(int(s, p.key())?).ok()?)))
                    .collect(),
                price: s.num("Renown").unwrap_or(0.0),
            });
        }
        for i in 0..64 {
            let Some(s) = basic.section(&format!("AMMO_TYPE{i}")) else {
                continue;
            };
            c.guns.push(GunOffer {
                index: int(s, "Idx").map_or(i, |v| v.max(0) as u32),
                from: ym(s, "Year", "Month"),
                price: s.num("Renown").unwrap_or(0.0),
                rounds: ["AP", "HE", "AA", "SS"]
                    .into_iter()
                    .filter_map(|k| Some((k.to_string(), int(s, k)?.max(0) as u32)))
                    .collect(),
            });
        }
        for p in GunPos::ALL {
            let Some(s) = basic.section(p.key()) else {
                continue;
            };
            let n = int(s, "NbGuns").unwrap_or(0).clamp(0, 32);
            let guns = (0..n)
                .filter_map(|k| u32::try_from(int(s, &format!("Idx{k}"))?).ok())
                .collect();
            c.mounts.push((p, guns));
            if let Some(d) = int(s, "DaysSpent") {
                c.days.push((p.key().to_string(), d.max(0) as u32));
            }
        }
        if let Some(d) = basic.section("Z01").and_then(|s| int(s, "DaysSpent")) {
            c.days.push(("Z01".into(), d.max(0) as u32));
        }
        for i in 0..32 {
            let Some(s) = basic.section(&format!("TORPEDO_TYPE{i}")) else {
                continue;
            };
            c.torpedoes.push(TorpedoOffer {
                index: int(s, "Idx").map_or(i, |v| v.max(0) as usize),
                from: ym(s, "Year", "Month"),
                price: s.num("Renown").unwrap_or(0.0),
            });
        }
        if let Some(s) = basic.section("SPECIAL2") {
            c.emblem_price = s.num("Renown0").unwrap_or(0.0).max(0.0);
            c.emblem_days = int(s, "DaysSpent").unwrap_or(0).max(0) as u32;
        }
        for (prefix, count) in [("EQUIP", 7), ("SPECIAL", 2)] {
            for n in 0..count {
                let name = format!("{prefix}{n}");
                if let Some(s) = basic.section(&name) {
                    c.equipment.extend(equip_items(&name, s));
                }
            }
        }
        c
    }

    /// Reads `Basic.cfg` of a data set (empty when missing).
    pub fn load(vfs: &opensh_vfs::Vfs) -> Catalogue {
        let mut c = match vfs.read(crate::career::BASIC_CFG) {
            Ok(b) => Catalogue::parse(&Ini::parse(&b, opensh_formats::ini::Comments::Inline)),
            Err(e) => {
                tracing::warn!(%e, "dockyard catalogue not read");
                Catalogue::default()
            }
        };
        c.emblems = crate::emblems::load(vfs);
        c
    }

    /// Days in the yard of a refit kind (`Z01`, `M01`..), 0 when the data has none.
    pub fn days_of(&self, key: &str) -> u32 {
        self.days
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map_or(0, |(_, d)| *d)
    }

    /// A boat offer.
    pub fn boat(&self, boat: (usize, usize)) -> Option<&BoatOffer> {
        self.boats.iter().find(|b| b.boat == boat)
    }

    /// A tower.
    pub fn tower(&self, index: u32) -> Option<&TowerOffer> {
        self.towers.iter().find(|t| t.index == index)
    }

    /// A gun.
    pub fn gun(&self, index: u32) -> Option<&GunOffer> {
        self.guns.iter().find(|g| g.index == index)
    }

    /// A torpedo type.
    pub fn torpedo(&self, index: usize) -> Option<&TorpedoOffer> {
        self.torpedoes.iter().find(|t| t.index == index)
    }

    /// A system by string id.
    pub fn equip(&self, string: u32) -> Option<&EquipOffer> {
        self.equipment.iter().find(|e| e.string == string)
    }

    /// An emblem by index.
    pub fn emblem(&self, index: u16) -> Option<&crate::emblems::EmblemOffer> {
        self.emblems.get(usize::from(index))
    }

    /// The index of the emblem whose picture is `path` (any case).
    pub fn emblem_index(&self, path: &str) -> Option<u16> {
        self.emblems
            .iter()
            .position(|e| e.path.eq_ignore_ascii_case(path))
            .and_then(|i| u16::try_from(i).ok())
    }

    /// The mount choices of a position.
    pub fn mounts_of(&self, pos: GunPos) -> &[u32] {
        self.mounts
            .iter()
            .find(|(p, _)| *p == pos)
            .map_or(&[], |(_, g)| g.as_slice())
    }

    /// Whether gun `g` is one for boats of `boat_type`: a gun the standard fits give to other
    /// types only is theirs (the Type VII's and IX's deck guns, the Type XXI's turret and,
    /// aboard her, every other light flak gun); a gun no standard fit names goes on any boat
    /// with the position. The rule is *reference*, which gun is whose *data*.
    pub fn gun_suits(&self, g: u32, boat_type: usize) -> bool {
        let of = |t: Option<usize>| {
            self.standard_guns
                .iter()
                .any(|&(k, n)| n == g && t.is_none_or(|t| t == k))
        };
        of(Some(boat_type)) || !of(None)
    }

    /// Every item of the catalogue that fits `career`'s boat (or is a boat), with its price
    /// and state: what the U-boat page lists. Of the torpedoes only the types the flotilla has
    /// for sale ([`Career::stock`]) and those loaded.
    pub fn offers(&self, career: &Career, rules: &CareerRules) -> Vec<Offer> {
        let mut items: Vec<Item> = self.boats.iter().map(|b| Item::Boat(b.boat)).collect();
        items.extend(
            self.towers
                .iter()
                .filter(|t| t.fits.contains(&career.boat))
                .map(|t| Item::Tower(t.index)),
        );
        if let Some(tower) = career.fit.tower.and_then(|t| self.tower(t)) {
            for &(pos, _) in &tower.guns {
                let shown = |&g: &u32| {
                    self.gun_suits(g, career.boat.0) || fitted(career, Item::Gun(pos, g))
                };
                let guns = self.mounts_of(pos).iter().copied().filter(shown);
                items.extend(guns.map(|g| Item::Gun(pos, g)));
            }
        }
        items.extend(
            self.torpedoes
                .iter()
                .map(|t| (career.stock.of(t.index), Item::Torpedo(t.index)))
                .filter(|&(left, i)| left > 0 || fitted(career, i))
                .map(|(_, i)| i),
        );
        items.extend(
            self.equipment
                .iter()
                .filter(|e| e.fits(career.boat))
                .map(|e| Item::Equip(e.string)),
        );
        // The emblems the earned renown gives the right to (`emblems::may_carry`): the
        // current flotilla's badge first, then the personal emblems (the other flotillas'
        // badges are never offered).
        let emblems = |rank: u8| {
            self.emblems
                .iter()
                .enumerate()
                .filter(move |(_, e)| match e.flotilla {
                    Some(f) if f == career.flotilla => rank == 0,
                    Some(_) => rank == 2,
                    None => rank == 1,
                })
                .filter(|(_, e)| crate::emblems::may_carry(career, rules, e))
                .filter_map(|(i, _)| u16::try_from(i).ok().map(Item::Emblem))
        };
        items.extend(emblems(0).chain(emblems(1)).chain(emblems(2)));
        items
            .into_iter()
            .map(|item| Offer {
                item,
                price: self.price(career, item),
                fitted: self.is_fitted(career, item),
                status: self.check(career, rules, item),
            })
            .collect()
    }

    /// [`fitted`], with the emblems (which need the catalogue's pictures).
    pub fn is_fitted(&self, career: &Career, item: Item) -> bool {
        match item {
            Item::Emblem(e) => self.emblem(e).is_some_and(|o| {
                career
                    .fit
                    .emblem
                    .as_deref()
                    .is_some_and(|p| p.eq_ignore_ascii_case(&o.path))
            }),
            _ => fitted(career, item),
        }
    }

    /// The price of an item for `career` now.
    pub fn price(&self, career: &Career, item: Item) -> f64 {
        let (year, ..) = career.date.ymd_hm();
        match item {
            Item::Boat(b) => self.boat(b).map_or(0.0, |o| o.price(year)),
            Item::Tower(t) => self.tower(t).map_or(0.0, |o| o.price),
            Item::Gun(_, g) => self.gun(g).map_or(0.0, |o| o.price),
            Item::Torpedo(t) => self.torpedo(t).map_or(0.0, |o| o.price),
            Item::Equip(s) => self.equip(s).map_or(0.0, |o| o.price),
            Item::Emblem(_) => self.emblem_price,
        }
    }

    /// Whether `career` can buy `item` now.
    pub fn check(&self, career: &Career, rules: &CareerRules, item: Item) -> Result<(), Refusal> {
        if career.ended.is_some() || career.orders.is_none() {
            return Err(Refusal::NoCareer);
        }
        let now = year_month_of(career.date);
        let not_yet = |from: i32| {
            if now < from {
                Err(Refusal::NotYet {
                    from: ym_parts(from),
                })
            } else {
                Ok(())
            }
        };
        match item {
            Item::Boat(b) => {
                let o = self.boat(b).ok_or(Refusal::Unknown)?;
                if b == career.boat {
                    return Err(Refusal::AlreadyFitted);
                }
                if b < career.boat {
                    return Err(Refusal::Downgrade);
                }
                if rules.boats.get(b.0).is_none() {
                    return Err(Refusal::Unknown);
                }
                not_yet(o.from)?;
            }
            Item::Tower(t) => {
                let o = self.tower(t).ok_or(Refusal::Unknown)?;
                if !o.fits.contains(&career.boat) {
                    return Err(Refusal::DoesNotFit);
                }
                if career.fit.tower == Some(t) {
                    return Err(Refusal::AlreadyFitted);
                }
                not_yet(o.from)?;
            }
            Item::Gun(pos, g) => {
                let o = self.gun(g).ok_or(Refusal::Unknown)?;
                let has_pos = career
                    .fit
                    .tower
                    .and_then(|t| self.tower(t))
                    .is_some_and(|t| t.guns.iter().any(|(p, _)| *p == pos));
                if !has_pos || !self.mounts_of(pos).contains(&g) {
                    return Err(Refusal::DoesNotFit);
                }
                if career.fit.guns.get(&pos) == Some(&g) {
                    return Err(Refusal::AlreadyFitted);
                }
                if !self.gun_suits(g, career.boat.0) {
                    return Err(Refusal::DoesNotFit);
                }
                not_yet(o.from)?;
            }
            Item::Torpedo(t) => {
                let o = self.torpedo(t).ok_or(Refusal::Unknown)?;
                not_yet(o.from)?;
                if career.stock.of(t) == 0 {
                    return Err(Refusal::OutOfStock);
                }
                if self.free_torpedo(career, t).is_none() {
                    return Err(Refusal::NoRoom);
                }
            }
            Item::Equip(s) => {
                let o = self.equip(s).ok_or(Refusal::Unknown)?;
                if !o.fits(career.boat) {
                    return Err(Refusal::DoesNotFit);
                }
                if o.slots.iter().all(|&slot| career.fit.get(slot) == Some(s)) {
                    return Err(Refusal::AlreadyFitted);
                }
                not_yet(o.from)?;
            }
            Item::Emblem(e) => {
                let o = self.emblem(e).ok_or(Refusal::Unknown)?;
                if career
                    .fit
                    .emblem
                    .as_deref()
                    .is_some_and(|p| p.eq_ignore_ascii_case(&o.path))
                {
                    return Err(Refusal::AlreadyFitted);
                }
                if !crate::emblems::may_carry(career, rules, o) {
                    return Err(Refusal::NoEmblemRight);
                }
            }
        }
        if career.refit_passes_war_end(self.days_for(rules, item)) {
            return Err(Refusal::WarOver);
        }
        let price = self.price(career, item);
        if price > 0.0 && career.renown < price {
            return Err(Refusal::NotEnoughRenown { price });
        }
        Ok(())
    }

    /// The days in the yard buying `item` adds to the stay: a boat its type's
    /// ([`CareerRules::new_boat_days`]), a tower `[Z01]`, a gun its position's section, a
    /// system its section's `DaysSpent`, an emblem `[SPECIAL2]`'s; a torpedo none.
    pub fn days_for(&self, rules: &CareerRules, item: Item) -> u32 {
        match item {
            Item::Boat(b) => rules.new_boat_days(b.0),
            Item::Tower(_) => self.days_of("Z01"),
            Item::Gun(pos, _) => self.days_of(pos.key()),
            Item::Torpedo(_) => 0,
            Item::Equip(s) => self.equip(s).map_or(0, |o| o.days),
            Item::Emblem(_) => self.emblem_days,
        }
    }

    /// A torpedo type of the load that costs nothing and is not `t` (the one a bought
    /// torpedo replaces): the most numerous one.
    fn free_torpedo(&self, career: &Career, t: usize) -> Option<usize> {
        career
            .torpedoes
            .iter()
            .filter(|(k, n)| *k != t && *n > 0 && self.torpedo(*k).is_none_or(|o| o.price <= 0.0))
            .max_by_key(|(_, n)| *n)
            .map(|(k, _)| *k)
    }

    /// Buys `item` for `career`: checks it ([`Catalogue::check`]), takes the price, changes
    /// the fit, the load or the boat, adds the days in the yard and logs it. Returns the
    /// price paid.
    pub fn buy(
        &self,
        career: &mut Career,
        rules: &CareerRules,
        basic: Option<&Ini>,
        item: Item,
    ) -> Result<f64, Refusal> {
        self.check(career, rules, item)?;
        let price = self.price(career, item);
        let (year, ..) = career.date.ymd_hm();
        let days = self.days_for(rules, item);
        match item {
            Item::Boat(b) => {
                career.boat = b;
                career.boat_name = rules.boat_name(b);
                // A new boat restarts the fit; the captain's emblem goes with him (*ours*).
                let emblem = career.fit.emblem.take();
                career.fit = basic
                    .and_then(|ini| BoatFit::year_default(ini, b, year))
                    .unwrap_or_default();
                career.fit.emblem = emblem;
                career.torpedoes = rules.default_load(b, year);
                if let Some(t) = rules.boats.get(b.0) {
                    career.crew = t.crew_max;
                }
                if let Some(o) = career.orders.as_mut() {
                    o.boat = b;
                    o.boat_name = career.boat_name.clone();
                }
            }
            Item::Tower(t) => {
                career.fit.tower = Some(t);
                career.fit.guns = self
                    .tower(t)
                    .map(|o| o.guns.iter().copied().collect())
                    .unwrap_or_default();
            }
            Item::Gun(pos, g) => {
                career.fit.guns.insert(pos, g);
            }
            Item::Torpedo(t) => {
                if let Some(old) = self.free_torpedo(career, t) {
                    take_one(&mut career.torpedoes, old);
                    add_one(&mut career.torpedoes, t);
                    // The one taken out goes back to the flotilla's stock.
                    take_one(&mut career.stock.left, t);
                    add_one(&mut career.stock.left, old);
                }
            }
            Item::Equip(s) => {
                let o = self.equip(s).ok_or(Refusal::Unknown)?;
                for &slot in &o.slots {
                    career.fit.set(slot, Some(s));
                }
            }
            Item::Emblem(e) => {
                career.fit.emblem = self.emblem(e).map(|o| o.path.clone());
            }
        }
        career.renown -= price;
        career.refit_days += days;
        career.reschedule_departure();
        career.log(LogEvent::Bought {
            item: describe(item),
            price,
        });
        Ok(price)
    }
}

#[cfg(test)]
pub(crate) mod tests;
