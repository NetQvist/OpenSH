//! The dockyard between patrols (`documentation/campaign/careers.md`, "Refits"): what can be bought
//! for renown, when, for which boat, and what a purchase changes.
//!
//! Everything comes from `Basic.cfg` (`notes/content/rules/boats.md`): boat versions with
//! their dates (`[SUBMARINE<n>]`) and yearly prices (`[SUBMARINE_AMMO<n>] Renown<y>`),
//! conning towers (`[CONING_TYPE<i>]`: dates, the boats they fit, their gun positions and
//! default guns, price), the mount choices of each gun position (`[M01]`, `[A01]`..,
//! `[S01]`..) and the guns' dates (`[AMMO_TYPE<i>]`), torpedo types with their supply and
//! prototype dates and price (`[TORPEDO_TYPE<i>]`), and the systems (`[EQUIP0..6]`,
//! `[SPECIAL0..1]`: string id, date, boats, price, model name, speed or energy factor, days
//! in the yard), and the tower emblems (`[SPECIAL2]`'s price and days, the pictures of
//! `crate::emblems`).
//!
//! A purchase ([`Catalogue::buy`]) changes the career's [`BoatFit`] (the same description
//! the simulation reads, `opensh_sim::fit`), its torpedo load or its boat, takes the price
//! from the renown and adds the category's days in the yard to the stay. Rules marked
//! *ours* are not in the data (`documentation/open-values.md`, "Career").

use opensh_formats::ini::{Ini, Section};
pub use opensh_sim::fit::{BoatFit, GunPos, Slot};

use crate::career::{Career, CareerRules, LogEvent};
use crate::flotilla::{year_month, year_month_of};
use crate::time::{CampaignTime, MINUTES_PER_DAY};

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

/// A boat that can be bought.
#[derive(Debug, Clone, PartialEq)]
pub struct BoatOffer {
    /// Type and version.
    pub boat: (usize, usize),
    /// Version name (`VIIC`).
    pub name: String,
    /// Available from (year-month ordinal, `flotilla::year_month`).
    pub from: i32,
    /// Price by year: (year, renown), from the boat's `[SUBMARINE_AMMO<n>]` rows.
    pub prices: Vec<(i32, f64)>,
}

impl BoatOffer {
    /// The price in `year` (the latest row at or before it, else the first).
    pub fn price(&self, year: i32) -> f64 {
        self.prices
            .iter()
            .filter(|(y, _)| *y <= year)
            .max_by_key(|(y, _)| *y)
            .or_else(|| self.prices.first())
            .map_or(0.0, |(_, p)| *p)
    }
}

/// A conning tower.
#[derive(Debug, Clone, PartialEq)]
pub struct TowerOffer {
    /// `[CONING_TYPE<i>] Idx`.
    pub index: u32,
    /// Available from (year-month ordinal).
    pub from: i32,
    /// The boats (type, version) it fits.
    pub fits: Vec<(usize, usize)>,
    /// Its gun positions and their default gun (`[AMMO_TYPE]` index).
    pub guns: Vec<(GunPos, u32)>,
    /// Price.
    pub price: f64,
}

impl TowerOffer {
    /// The menu string of its name.
    pub fn name_string(&self) -> u32 {
        TOWER_NAME_STRING + self.index
    }
}

/// A gun (`[AMMO_TYPE<i>]`).
#[derive(Debug, Clone, PartialEq)]
pub struct GunOffer {
    /// `Idx`.
    pub index: u32,
    /// Available from (year-month ordinal).
    pub from: i32,
    /// Price.
    pub price: f64,
    /// Rounds carried by kind: (`AP`/`HE`/`AA`/`SS`, count).
    pub rounds: Vec<(String, u32)>,
}

impl GunOffer {
    /// The menu string of its name.
    pub fn name_string(&self) -> u32 {
        GUN_NAME_STRING + self.index
    }
}

/// A torpedo type (`[TORPEDO_TYPE<i>]`).
#[derive(Debug, Clone, PartialEq)]
pub struct TorpedoOffer {
    /// `Idx`.
    pub index: usize,
    /// Regular supply from (year-month ordinal).
    pub from: i32,
    /// Prototype from (year-month ordinal; the earliest purchase).
    pub prototype: Option<i32>,
    /// Price per torpedo.
    pub price: f64,
}

impl TorpedoOffer {
    /// The earliest month it can be loaded: the prototype date, else the supply date.
    pub fn earliest(&self) -> i32 {
        self.prototype.map_or(self.from, |p| p.min(self.from))
    }
}

/// A system (`[EQUIP<n>]`, `[SPECIAL<n>]` item).
#[derive(Debug, Clone, PartialEq)]
pub struct EquipOffer {
    /// Section name (`EQUIP4`).
    pub section: String,
    /// Item index in the section.
    pub item: usize,
    /// Its string id (`NameIdx`): the value the fit holds.
    pub string: u32,
    /// The slots it goes into (batteries: fore and aft).
    pub slots: Vec<Slot>,
    /// Available from (year-month ordinal).
    pub from: i32,
    /// Boats it fits: (type, version or `None` for every version).
    pub fits: Vec<(usize, Option<usize>)>,
    /// Price.
    pub price: f64,
    /// Model names: (boat type or `None` for all, name).
    pub models: Vec<(Option<usize>, String)>,
    /// Diesel speed factor (`SpeedBoost`).
    pub speed_boost: Option<f64>,
    /// Battery capacity factor (`Energy`).
    pub energy: Option<f64>,
    /// Days in the yard (the section's `DaysSpent`).
    pub days: u32,
}

impl EquipOffer {
    /// True when it fits boat `(type, version)`.
    pub fn fits(&self, boat: (usize, usize)) -> bool {
        self.fits
            .iter()
            .any(|&(t, v)| t == boat.0 && v.is_none_or(|v| v == boat.1))
    }

    /// The menu string of its category.
    pub fn category_string(&self) -> u32 {
        category_string(&self.section).unwrap_or(0)
    }
}

/// What can be bought.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Item {
    /// A new boat.
    Boat((usize, usize)),
    /// A conning tower (`[CONING_TYPE]` index).
    Tower(u32),
    /// A gun on a position (`[AMMO_TYPE]` index).
    Gun(GunPos, u32),
    /// One torpedo of a type, in place of one of the free load.
    Torpedo(usize),
    /// A system: its string id.
    Equip(u32),
    /// A tower emblem: its index in [`Catalogue::emblems`].
    Emblem(u16),
}

/// Why a purchase is refused.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    /// The career is over or out of base.
    NoCareer,
    /// Not in the catalogue.
    Unknown,
    /// Not available on the date.
    NotYet {
        /// Available from (year, month).
        from: (i32, u32),
    },
    /// Does not fit the boat (or its tower).
    DoesNotFit,
    /// Already fitted.
    AlreadyFitted,
    /// An older boat than the one in use.
    Downgrade,
    /// Renown below the price.
    NotEnoughRenown {
        /// The price.
        price: f64,
    },
    /// No torpedo of the free load left to replace.
    NoRoom,
    /// A boat type the flotilla does not sail (`office`).
    NotInFlotilla,
    /// An emblem the captain has no right to (`crate::emblems::may_carry`).
    NoEmblemRight,
}

impl Refusal {
    /// The data's menu string for the message, when it has one (`Not enough renown!` 48,
    /// `You already have it!` 1780, `Cannot downgrade the submarine` 1967).
    pub fn string(&self) -> Option<u32> {
        match self {
            Refusal::NotEnoughRenown { .. } => Some(48),
            Refusal::AlreadyFitted => Some(1780),
            Refusal::Downgrade => Some(1967),
            _ => None,
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::NoCareer => write!(f, "the career is not in base"),
            Refusal::Unknown => write!(f, "not offered"),
            Refusal::NotYet { from } => write!(f, "available from {:02}/{}", from.1, from.0),
            Refusal::DoesNotFit => write!(f, "does not fit the boat"),
            Refusal::AlreadyFitted => write!(f, "already fitted"),
            Refusal::Downgrade => write!(f, "an older boat"),
            Refusal::NotEnoughRenown { price } => write!(f, "not enough renown ({price:.0})"),
            Refusal::NoRoom => write!(f, "no torpedo of the free load left to replace"),
            Refusal::NotInFlotilla => write!(f, "not a boat of the flotilla"),
            Refusal::NoEmblemRight => write!(f, "no right to this emblem yet"),
        }
    }
}

/// An offer as shown: what, price and whether it can be bought now.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// The item.
    pub item: Item,
    /// Price now.
    pub price: f64,
    /// Fitted now (or, for torpedoes, loaded).
    pub fitted: bool,
    /// `Ok` when it can be bought now.
    pub status: Result<(), Refusal>,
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
            let prototype = int(s, "PrototypeYear").map(|y| {
                let m = int(s, "PrototypeMonth")
                    .or_else(|| int(s, "PrototypMonth"))
                    .unwrap_or(1);
                year_month(y as i32, m.clamp(1, 12) as u32)
            });
            c.torpedoes.push(TorpedoOffer {
                index: int(s, "Idx").map_or(i, |v| v.max(0) as usize),
                from: ym(s, "Year", "Month"),
                prototype,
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

    /// Every item of the catalogue that fits `career`'s boat (or is a boat), with its price
    /// and state: what the U-boat page lists.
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
                items.extend(self.mounts_of(pos).iter().map(|&g| Item::Gun(pos, g)));
            }
        }
        items.extend(self.torpedoes.iter().map(|t| Item::Torpedo(t.index)));
        items.extend(
            self.equipment
                .iter()
                .filter(|e| e.fits(career.boat))
                .map(|e| Item::Equip(e.string)),
        );
        // The own flotilla's badge first, then the personal emblems (another flotilla's
        // badge is not offered).
        let emblems = |badge: bool| {
            self.emblems
                .iter()
                .enumerate()
                .filter(move |(_, e)| match e.flotilla {
                    Some(f) => badge && f == career.flotilla,
                    None => !badge,
                })
                .filter_map(|(i, _)| u16::try_from(i).ok().map(Item::Emblem))
        };
        items.extend(emblems(true).chain(emblems(false)));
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
                not_yet(o.from)?;
            }
            Item::Torpedo(t) => {
                let o = self.torpedo(t).ok_or(Refusal::Unknown)?;
                not_yet(o.earliest())?;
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
                if !crate::emblems::may_carry(career, o) {
                    return Err(Refusal::NoEmblemRight);
                }
            }
        }
        let price = self.price(career, item);
        if price > 0.0 && career.renown < price {
            return Err(Refusal::NotEnoughRenown { price });
        }
        Ok(())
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
        let days = match item {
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
                rules.new_boat_days(b.0)
            }
            Item::Tower(t) => {
                career.fit.tower = Some(t);
                career.fit.guns = self
                    .tower(t)
                    .map(|o| o.guns.iter().copied().collect())
                    .unwrap_or_default();
                self.days_of("Z01")
            }
            Item::Gun(pos, g) => {
                career.fit.guns.insert(pos, g);
                self.days_of(pos.key())
            }
            Item::Torpedo(t) => {
                if let Some(old) = self.free_torpedo(career, t) {
                    take_one(&mut career.torpedoes, old);
                    match career.torpedoes.iter_mut().find(|(k, _)| *k == t) {
                        Some((_, n)) => *n += 1,
                        None => {
                            career.torpedoes.push((t, 1));
                            career.torpedoes.sort_unstable();
                        }
                    }
                }
                0
            }
            Item::Equip(s) => {
                let o = self.equip(s).ok_or(Refusal::Unknown)?;
                for &slot in &o.slots {
                    career.fit.set(slot, Some(s));
                }
                o.days
            }
            Item::Emblem(e) => {
                career.fit.emblem = self.emblem(e).map(|o| o.path.clone());
                self.emblem_days
            }
        };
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

fn take_one(load: &mut Vec<(usize, u32)>, t: usize) {
    if let Some((_, n)) = load.iter_mut().find(|(k, _)| *k == t) {
        *n = n.saturating_sub(1);
    }
    load.retain(|(_, n)| *n > 0);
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

fn equip_items(section: &str, s: &Section) -> Vec<EquipOffer> {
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
fn slots_of(section: &str, string: u32, models: &[(Option<usize>, String)]) -> Vec<Slot> {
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::career::tests::data;
    use opensh_formats::ini::Comments;

    /// A small `Basic.cfg` of our own with the dockyard sections.
    pub(crate) const YARD: &str = "[SUBMARINE0]\nVersion0=0\nName0=IIA\nMonth0=7\nYear0=1939\n\
        Version1=1\nName1=IID\nMonth1=10\nYear1=1939\nNrMaxOff=4\nNrMaxPO=9\nNrMaxSeamen=14\n\
        [SUBMARINE1]\nVersion0=0\nName0=VIIB\nMonth0=10\nYear0=1939\nVersion1=1\nName1=VIIC\n\
        Month1=4\nYear1=1940\nNrMaxOff=5\nNrMaxPO=16\nNrMaxSeamen=30\n\
        [SUBMARINE_AMMO0]\nType=0\nVersion=0\nNbYears=1\nYear0=1939\nZ01_00=0\nA01_00=8\n\
        Batteries_00=1263\nAftBatteries_00=1263\nHydrophone_00=1270\nRenown0=0\n\
        ForeTube00=0\nForeTube01=0\nForeTube02=0\nForeResIntern00=0\nForeResIntern01=2\n\
        [SUBMARINE_AMMO1]\nType=0\nVersion=1\nNbYears=1\nYear0=1939\nZ01_00=1\nA01_00=8\nRenown0=500\n\
        [SUBMARINE_AMMO2]\nType=1\nVersion=1\nNbYears=2\nYear0=1940\nZ01_00=5\nM01_00=1\nA01_00=8\n\
        Hydrophone_00=1270\nRenown0=3000\nYear1=1942\nZ01_10=6\nM01_10=1\nA01_10=7\nA02_10=7\n\
        Hydrophone_10=1270\nRenown1=2500\nForeTube00=2\nForeTube01=2\nForeTube02=2\nForeTube03=2\n\
        ForeTube10=2\nForeTube11=2\nForeTube12=2\nForeTube13=2\n\
        [TORPEDO_TYPE0]\nIdx=0\nYear=1939\nMonth=1\nRenown=0\n\
        [TORPEDO_TYPE2]\nIdx=2\nYear=1939\nMonth=1\nRenown=0\n\
        [TORPEDO_TYPE5]\nIdx=5\nYear=1943\nMonth=7\nPrototypeYear=1942\nPrototypeMonth=11\nRenown=500\n\
        [CONING_TYPE0]\nIdx=0\nYear=1939\nMonth=1\nSubNb=1\nSubType0=0\nSubVersion0=0\nA01=8\nRenown=0\n\
        [CONING_TYPE5]\nIdx=5\nYear=1940\nMonth=4\nSubNb=1\nSubType0=1\nSubVersion0=1\nM01=1\nA01=8\nRenown=0\n\
        [CONING_TYPE6]\nIdx=6\nYear=1942\nMonth=1\nSubNb=1\nSubType0=1\nSubVersion0=1\nM01=1\nA01=7\nA02=7\nRenown=500\n\
        [AMMO_TYPE1]\nIdx=1\nYear=1939\nMonth=1\nAP=40\nHE=160\nRenown=0\n\
        [AMMO_TYPE6]\nIdx=6\nYear=1940\nMonth=7\nAP=2000\nRenown=0\n\
        [AMMO_TYPE7]\nIdx=7\nYear=1943\nMonth=1\nAP=1000\nRenown=0\n\
        [AMMO_TYPE8]\nIdx=8\nYear=1939\nMonth=1\nAP=1000\nRenown=0\n\
        [Z01]\nDaysSpent=21\n[M01]\nDaysSpent=2\nNbGuns=1\nIdx0=1\n\
        [A01]\nDaysSpent=2\nNbGuns=3\nIdx0=6\nIdx1=7\nIdx2=8\n[A02]\nDaysSpent=2\nNbGuns=2\nIdx0=6\nIdx1=7\n\
        [EQUIP0]\nDaysSpent=3\nNb=2\nNameIdx0=1260\nYear0=1940\nMonth0=2\nNbSub0=2\nSub00=0\nSub01=1\n\
        Renown0=500\nName0=Blower\nSpeedBoost0=1.1\nNameIdx1=1262\nYear1=1943\nMonth1=7\nNbSub1=1\n\
        Sub10=1\nRenown1=400\nName10=Boat_SNK\n\
        [EQUIP1]\nDaysSpent=3\nNb=1\nNameIdx0=1263\nYear0=1939\nMonth0=1\nNbSub0=1\nSub00=0\nRenown0=0\nEnergy0=1\n\
        [EQUIP4]\nDaysSpent=1\nNb=2\nNameIdx0=1275\nYear0=1942\nMonth0=2\nNbSub0=1\nSub00=1\nRenown0=250\n\
        Name00=Radar\nNameIdx1=1278\nYear1=1944\nMonth1=3\nNbSub1=1\nSub10=1\nVers10=3\nRenown1=1200\n";

    pub(crate) fn yard() -> (Catalogue, Ini) {
        let ini = Ini::parse_str(YARD, Comments::Inline);
        (Catalogue::parse(&ini), ini)
    }

    /// The test career moved to a VIIC in `date` with `renown`.
    fn viic(date: &str, renown: f64) -> (Career, CareerRules) {
        let d = data();
        let (_, ini) = yard();
        let rules = CareerRules::parse(&ini);
        let mut c = d.new_career("K", 0, 0, Vec::new(), 3).unwrap();
        c.date = CampaignTime::parse(date).unwrap();
        (c.arrived, c.planned) = (c.date, c.date);
        c.orders.as_mut().unwrap().start = c.date;
        c.boat = (1, 1);
        c.fit = BoatFit::year_default(&ini, (1, 1), c.date.ymd_hm().0).unwrap();
        c.torpedoes = rules.default_load((1, 1), 1942);
        c.renown = renown;
        (c, rules)
    }

    #[test]
    fn the_catalogue_reads_the_sections() {
        let (c, _) = yard();
        assert_eq!(c.boats.len(), 4);
        let viic = c.boat((1, 1)).unwrap();
        assert_eq!(
            (viic.name.as_str(), ym_parts(viic.from)),
            ("VIIC", (1940, 4))
        );
        assert_eq!(
            (viic.price(1941), viic.price(1943), viic.price(1930)),
            (3000.0, 2500.0, 3000.0)
        );
        assert_eq!(c.tower(6).unwrap().guns.len(), 3);
        assert_eq!(c.tower(6).unwrap().name_string(), 1226);
        assert_eq!(c.mounts_of(GunPos::A01), &[6, 7, 8]);
        assert_eq!((c.days_of("Z01"), c.days_of("A02")), (21, 2));
        let t5 = c.torpedo(5).unwrap();
        assert_eq!((ym_parts(t5.earliest()), t5.price), ((1942, 11), 500.0));
        let snorkel = c.equip(1262).unwrap();
        assert_eq!(snorkel.slots, vec![Slot::Snorkel]);
        assert_eq!(c.equip(1260).unwrap().speed_boost, Some(1.1));
        assert_eq!(
            c.equip(1263).unwrap().slots,
            vec![Slot::Batteries, Slot::AftBatteries]
        );
        let fumo64 = c.equip(1278).unwrap();
        assert!(fumo64.fits((1, 3)) && !fumo64.fits((1, 1)));
        assert_eq!(fumo64.category_string(), 1254);
        assert_eq!(category_string("SPECIAL1"), Some(1301));
    }

    #[test]
    fn purchases_follow_renown_date_and_boat() {
        let (cat, ini) = yard();
        let (mut c, rules) = viic("1942-03-01T08:00", 600.0);
        // The first tower of the VIIC, as before 1942.
        c.fit.tower = Some(5);
        c.fit.guns.remove(&GunPos::A02);
        // Radar: in 1942-03 for 250.
        assert_eq!(cat.check(&c, &rules, Item::Equip(1275)), Ok(()));
        // Snorkel: not before 1943-07.
        assert_eq!(
            cat.check(&c, &rules, Item::Equip(1262)),
            Err(Refusal::NotYet { from: (1943, 7) })
        );
        // FuMO 64: VIIC/42 only.
        assert_eq!(
            cat.check(&c, &rules, Item::Equip(1278)),
            Err(Refusal::DoesNotFit)
        );
        let planned = c.orders.as_ref().unwrap().start;
        assert_eq!(
            cat.buy(&mut c, &rules, Some(&ini), Item::Equip(1275)),
            Ok(250.0)
        );
        assert_eq!(c.renown, 350.0);
        assert_eq!(c.fit.get(Slot::Radar), Some(1275));
        assert_eq!(c.refit_days, 1);
        assert_eq!(
            cat.check(&c, &rules, Item::Equip(1275)),
            Err(Refusal::AlreadyFitted)
        );
        // The tower VIIC/2 costs 500: not enough renown left.
        let r = cat.check(&c, &rules, Item::Tower(6)).unwrap_err();
        assert_eq!(r, Refusal::NotEnoughRenown { price: 500.0 });
        assert_eq!(r.string(), Some(48));
        c.renown += 1000.0;
        cat.buy(&mut c, &rules, Some(&ini), Item::Tower(6)).unwrap();
        assert_eq!(c.fit.tower, Some(6));
        assert_eq!(c.fit.guns.get(&GunPos::A02), Some(&7));
        // A second light flak position now exists; the twin mount from 1940-07 fits it.
        assert_eq!(cat.check(&c, &rules, Item::Gun(GunPos::A02, 6)), Ok(()));
        assert_eq!(
            cat.check(&c, &rules, Item::Gun(GunPos::S01, 2)),
            Err(Refusal::Unknown)
        );
        // 21 days for the tower, on top of the radar's day: the departure moves by both.
        assert_eq!(c.refit_days, 22);
        assert_eq!(
            c.orders.as_ref().unwrap().start,
            CampaignTime(planned.0 + 22 * MINUTES_PER_DAY)
        );
        // Boats: no downgrade; a newer one only from its date.
        assert_eq!(
            cat.check(&c, &rules, Item::Boat((0, 1))),
            Err(Refusal::Downgrade)
        );
        assert!(
            c.log
                .iter()
                .any(|e| matches!(&e.event, LogEvent::Bought { price, .. } if *price == 250.0))
        );
    }

    #[test]
    fn torpedoes_replace_the_free_load() {
        let (cat, ini) = yard();
        let (mut c, rules) = viic("1942-12-01T08:00", 1200.0);
        let before: u32 = c.torpedoes.iter().map(|(_, n)| n).sum();
        assert!(before > 0);
        cat.buy(&mut c, &rules, Some(&ini), Item::Torpedo(5))
            .unwrap();
        cat.buy(&mut c, &rules, Some(&ini), Item::Torpedo(5))
            .unwrap();
        assert_eq!(c.renown, 200.0);
        assert!(c.torpedoes.contains(&(5, 2)));
        assert_eq!(c.torpedoes.iter().map(|(_, n)| n).sum::<u32>(), before);
        assert!(matches!(
            cat.check(&c, &rules, Item::Torpedo(5)),
            Err(Refusal::NotEnoughRenown { .. })
        ));
        // Not before the prototype date.
        let (c, rules) = viic("1942-06-01T08:00", 5000.0);
        assert!(matches!(
            cat.check(&c, &rules, Item::Torpedo(5)),
            Err(Refusal::NotYet { .. })
        ));
    }

    #[test]
    fn a_new_boat_takes_its_year_fit() {
        let (cat, ini) = yard();
        let d = data();
        let rules = CareerRules::parse(&ini);
        let mut c = d.new_career("K", 0, 0, Vec::new(), 3).unwrap();
        c.date = CampaignTime::parse("1940-06-01T08:00").unwrap();
        c.renown = 3500.0;
        assert_eq!(cat.check(&c, &rules, Item::Boat((1, 1))), Ok(()));
        cat.buy(&mut c, &rules, Some(&ini), Item::Boat((1, 1)))
            .unwrap();
        assert_eq!(
            (c.boat, c.boat_name.as_str(), c.renown),
            ((1, 1), "VIIC", 500.0)
        );
        assert_eq!(c.fit.tower, Some(5));
        assert_eq!(c.orders.as_ref().unwrap().boat, (1, 1));
        assert_eq!(c.crew.seamen, 30);
        assert_eq!(
            parse_item(&describe(Item::Gun(GunPos::A02, 6))),
            Some(Item::Gun(GunPos::A02, 6))
        );
        assert_eq!(
            parse_item(&describe(Item::Boat((1, 1)))),
            Some(Item::Boat((1, 1)))
        );
    }

    #[test]
    fn refits_add_to_the_stay() {
        let t = |s| CampaignTime::parse(s).unwrap();
        let planned = t("1940-03-29T03:10");
        assert_eq!(departure_after_refits(planned, 0), planned);
        assert_eq!(departure_after_refits(planned, 3), t("1940-04-01T03:10"));
    }

    #[test]
    fn a_new_boat_takes_its_types_days_in_the_yard() {
        let (cat, ini) = yard();
        let d = data();
        let mut rules = CareerRules::parse(&ini);
        rules.boats[1].days_in_base = Some(28);
        let mut c = d.new_career("K", 0, 0, Vec::new(), 3).unwrap();
        c.date = CampaignTime::parse("1940-06-01T08:00").unwrap();
        c.planned = c.date;
        c.renown = 3500.0;
        cat.buy(&mut c, &rules, Some(&ini), Item::Boat((1, 1)))
            .unwrap();
        assert_eq!(c.refit_days, 28);
        assert_eq!(c.date, CampaignTime::parse("1940-06-29T08:00").unwrap());
    }

    /// The emblems: the own flotilla's badge at once, another's never, the personal ones
    /// after a patrol that sank a ship; a chosen emblem stays with a new boat.
    #[test]
    fn emblems_follow_the_flotilla_and_the_patrols() {
        use crate::career::{Kill, KillSide, PatrolRecord};
        use crate::emblems::EmblemOffer;
        let (mut cat, ini) = yard();
        let e = |p: &str, f| EmblemOffer {
            path: format!("data/Emblems/SubEmblems/{p}.tga"),
            name: p.to_string(),
            flotilla: f,
        };
        cat.emblems = vec![
            e("Hahn", None),
            e("Flotillas/1st", Some(0)),
            e("Flotillas/7th", Some(1)),
        ];
        cat.emblem_days = 1;
        let (mut c, rules) = viic("1941-06-01T08:00", 3500.0);
        c.flotilla = 0;
        let offered: Vec<Item> = cat.offers(&c, &rules).iter().map(|o| o.item).collect();
        assert!(offered.contains(&Item::Emblem(0)) && offered.contains(&Item::Emblem(1)));
        assert!(
            !offered.contains(&Item::Emblem(2)),
            "another flotilla's badge"
        );
        assert_eq!(
            cat.check(&c, &rules, Item::Emblem(0)),
            Err(Refusal::NoEmblemRight)
        );
        assert_eq!(cat.check(&c, &rules, Item::Emblem(1)), Ok(()));
        cat.buy(&mut c, &rules, Some(&ini), Item::Emblem(1))
            .unwrap();
        assert_eq!(c.fit.emblem.as_deref(), Some(cat.emblems[1].path.as_str()));
        assert!(cat.is_fitted(&c, Item::Emblem(1)));
        assert_eq!(
            cat.check(&c, &rules, Item::Emblem(1)),
            Err(Refusal::AlreadyFitted)
        );
        // A patrol with an own-side ship sunk gives no right; an enemy one does.
        let sunk = |side| PatrolRecord {
            kills: vec![Kill {
                side,
                ..Kill::default()
            }],
            ..PatrolRecord::default()
        };
        c.patrols.push(sunk(KillSide::Axis));
        assert_eq!(
            cat.check(&c, &rules, Item::Emblem(0)),
            Err(Refusal::NoEmblemRight)
        );
        c.patrols.push(sunk(KillSide::Allied));
        assert_eq!(cat.check(&c, &rules, Item::Emblem(0)), Ok(()));
        assert_eq!(
            parse_item(&describe(Item::Emblem(2))),
            Some(Item::Emblem(2))
        );
        // A new boat keeps the emblem.
        let (mut c, rules) = viic("1940-06-01T08:00", 3500.0);
        c.boat = (0, 0);
        c.fit.emblem = Some("x.tga".into());
        cat.buy(&mut c, &rules, Some(&ini), Item::Boat((1, 1)))
            .unwrap();
        assert_eq!(c.fit.emblem.as_deref(), Some("x.tga"));
    }
}
