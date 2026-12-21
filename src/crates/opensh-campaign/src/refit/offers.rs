//! What the dockyard offers: boats, towers, guns, torpedoes and systems, the items bought and the refusals.

use super::*;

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
    /// An emblem the captain's renown gives no right to (`crate::emblems::may_carry`).
    NoEmblemRight,
    /// Its days in the yard would move the departure to the war's last day or later
    /// (`Career::refit_passes_war_end`; `The war ended!`, 1949).
    WarOver,
}

impl Refusal {
    /// The data's menu string for the message, when it has one (`Not enough renown!` 48,
    /// `You already have it!` 1780, `Cannot downgrade the submarine` 1967, `The war ended!`
    /// 1949).
    pub fn string(&self) -> Option<u32> {
        match self {
            Refusal::NotEnoughRenown { .. } => Some(48),
            Refusal::AlreadyFitted => Some(1780),
            Refusal::Downgrade => Some(1967),
            Refusal::WarOver => Some(1949),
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
            Refusal::WarOver => write!(f, "the war ends before the boat could sail"),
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
