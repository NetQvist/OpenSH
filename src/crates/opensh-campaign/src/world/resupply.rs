//! Resupply at sea and in port (the owner, 2026-12-13, `notes/observed/career/campaign-world.md`):
//!
//! - **U-tankers** (none in stock; OAE and GWX): a boat alongside a U-tanker that chooses
//!   "Continue mission" at the dock prompt gets 1–4 torpedoes, some hull repair and fuel
//!   up to 30 % of capacity; only in reasonable weather and again only after about two
//!   weeks. The packs' own lines say so (*data*, `text_ids` 4830..4833: done, weather too
//!   bad, repeated docking, not for types II and XXI).
//! - **Friendly and supply ports**: entering a friendly base or a supply port brings up the
//!   dock prompt (stock strings 151 "Dock at: %s", 575 "Continue mission", 576 "Return to
//!   base", *data*): a full refit (torpedoes, fuel, repairs) and the patrol goes on, or it
//!   ends there. GWX adds secret supply points such as the Spanish ports.
//!
//! Where the points come from (*data*, our reading of it):
//! - naval bases (`Type` 407) of the land layer whose file `Side` is the player's: the
//!   player's own country's bases ([`DockKind::Base`]) and, of another country, the
//!   secret supply ports ([`DockKind::ForeignPort`]: Cadiz in OAE and GWX, Las Palmas in GWX,
//!   Spain's other ports being side 0);
//! - the scripted layer's units of class `NavalBase` (the mods' "U-<ship> Supply Ship"
//!   units at sea) not of a hostile side ([`DockKind::SupplyShip`]);
//! - U-tankers: submarines of the U-tanker classes ([`is_tanker`]) of the player's side
//!   ([`DockKind::Tanker`]), met as units in the simulation.
//!
//! Docking ranges, the speed limit and the weather limit are ours (`open-values.md`).

use opensh_core::coords::WorldPos;

use crate::layers::{Layer, UnitKind};
use crate::rng::{Purpose, Roll};
use crate::spawn::SpawnGroup;
use crate::time::CampaignTime;

use super::{WorldTexts, fill, text_ids};

/// Type code of a naval base (*data*: the roster's 407).
pub const NAVAL_BASE_TYPE: i64 = 407;
/// The class of the scripted layer's supply points (*data*).
pub const SUPPLY_SHIP_CLASS: &str = "NavalBase";
/// The U-tanker classes (*data*: the packs' Type XIV and their supply IX, the only
/// submarine classes named for supply; `notes/content/units/submarines.md`).
pub const TANKER_CLASSES: [&str; 2] = ["SSTypeXIV", "Resupply Uboat"];

/// True for a U-tanker class.
pub fn is_tanker(class: &str) -> bool {
    TANKER_CLASSES
        .iter()
        .any(|c| c.eq_ignore_ascii_case(class.trim()))
}

/// What a supply point is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DockKind {
    /// A naval base of the player's country.
    #[default]
    Base,
    /// A foreign port on the player's side (secret supply point).
    ForeignPort,
    /// A supply ship at sea (the scripted layer's `NavalBase` units).
    SupplyShip,
    /// A U-tanker.
    Tanker,
}

impl DockKind {
    /// A port's full refit (else the U-tanker's top-up).
    pub fn full_refit(self) -> bool {
        self != DockKind::Tanker
    }

    /// The patrol may end here, as at home ("Return to base" at the dock prompt): a naval
    /// base or a foreign port; not a supply ship or a U-tanker (the owner, 2026-12-13).
    pub fn ends_patrol(self) -> bool {
        matches!(self, DockKind::Base | DockKind::ForeignPort)
    }

    /// Docking distance (map metres). *Guess*: alongside a tanker; inside a harbour's
    /// basin for a port (the base point lies in the harbour).
    pub fn range_m(self) -> f64 {
        match self {
            DockKind::Tanker => 500.0,
            DockKind::SupplyShip => 1000.0,
            DockKind::Base | DockKind::ForeignPort => 3000.0,
        }
    }
}

/// A place to dock.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SupplyPoint {
    /// Name (the base's or the unit's).
    pub name: String,
    /// Kind.
    pub kind: DockKind,
    /// Where (map metres).
    pub position: WorldPos,
    /// Country.
    pub origin: String,
}

/// The supply points among placed groups, for a player of `player_side` and country
/// `player_origin` (`German`).
pub fn supply_points(
    groups: &[SpawnGroup],
    player_side: i64,
    player_origin: &str,
) -> Vec<SupplyPoint> {
    let mut out = Vec::new();
    for g in groups {
        for u in &g.units {
            let kind = match g.key.layer {
                Layer::Land if u.type_code == NAVAL_BASE_TYPE && u.file_side == player_side => {
                    if u.origin.eq_ignore_ascii_case(player_origin) {
                        DockKind::Base
                    } else {
                        DockKind::ForeignPort
                    }
                }
                Layer::Scripted
                    if u.class.eq_ignore_ascii_case(SUPPLY_SHIP_CLASS)
                        && (u.file_side == player_side || u.file_side == 0) =>
                {
                    DockKind::SupplyShip
                }
                _ if u.kind == UnitKind::Submarine
                    && is_tanker(&u.class)
                    && u.side == player_side =>
                {
                    DockKind::Tanker
                }
                _ => continue,
            };
            out.push(SupplyPoint {
                name: u
                    .name
                    .split('#')
                    .next()
                    .unwrap_or(&u.name)
                    .trim()
                    .to_string(),
                kind,
                position: u.position,
                origin: u.origin.clone(),
            });
        }
    }
    out
}

/// Why a U-tanker refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockRefusal {
    /// The wind is above the limit.
    Weather,
    /// The last U-tanker supply was too recent.
    Repeated,
    /// Types II and XXI cannot be supplied (the packs' line 4833, *data*).
    BoatType,
}

impl DockRefusal {
    /// The data's line (the packs; ours for stock, which has no U-tankers).
    pub fn text(self, texts: &WorldTexts) -> String {
        match self {
            DockRefusal::Weather => texts.or(
                text_ids::TANKER_WEATHER,
                "Weather too bad. Docking not possible.",
            ),
            DockRefusal::Repeated => {
                texts.or(text_ids::TANKER_REPEATED, "Repeated docking not possible.")
            }
            DockRefusal::BoatType => texts.or(
                text_ids::TANKER_TYPE,
                "Docking not possible for Uboat types II and XXI.",
            ),
        }
    }
}

/// The resupply rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResupplyRules {
    /// Torpedoes a U-tanker hands over, fewest and most (the owner: 1–4).
    pub tanker_torpedoes: (u32, u32),
    /// Share of the hull damage a U-tanker's crew repairs. *Guess* ("some hull repair").
    pub tanker_repair: f64,
    /// Fuel after a U-tanker supply, at least (share of capacity; the owner: up to 30 %).
    pub tanker_fuel: f64,
    /// Days before a boat may be supplied by a U-tanker again (the owner: about two weeks).
    pub tanker_days: f64,
    /// Wind above which a U-tanker cannot supply (m/s), when the boat has no deck-work limit
    /// of its own. *Guess* (Beaufort 5).
    pub max_wind: f64,
    /// Highest speed for docking (knots). *Guess*.
    pub max_speed_kn: f64,
}

impl Default for ResupplyRules {
    fn default() -> Self {
        ResupplyRules {
            tanker_torpedoes: (1, 4),
            tanker_repair: 0.25,
            tanker_fuel: 0.30,
            tanker_days: 14.0,
            max_wind: 10.0,
            max_speed_kn: 3.0,
        }
    }
}

/// True for the boat types a U-tanker cannot supply (types II and XXI; *data*: the packs'
/// line 4833), by the class name's type (`SSTypeIIB`, `SSTypeXXI`).
pub fn tanker_refuses_type(boat_class: &str) -> bool {
    let c = boat_class.to_ascii_uppercase();
    let Some(i) = c.find("TYPE") else {
        return false;
    };
    let token: String = c[i + 4..]
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric())
        .collect();
    let roman: String = token
        .chars()
        .take_while(|ch| matches!(ch, 'I' | 'V' | 'X'))
        .collect();
    roman == "II" || roman == "XXI"
}

/// What a U-tanker hands over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TankerSupply {
    /// Torpedoes.
    pub torpedoes: u32,
    /// Share of the hull damage repaired.
    pub repair: f64,
    /// Fuel after, at least (share of capacity).
    pub fuel: f64,
}

impl TankerSupply {
    /// The data's line "Repairs and refuelling at U-Tanker finished. %1.0f Torpedoes
    /// loaded." (ours for stock); `loaded` is how many went into the boat.
    pub fn text(&self, texts: &WorldTexts, loaded: u32) -> String {
        fill(
            &texts.or(
                text_ids::TANKER_DONE,
                "Repairs and refuelling at U-Tanker finished. %1.0f Torpedoes loaded.",
            ),
            &[loaded.to_string()],
        )
    }
}

/// The resupply state of a patrol.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResupplyState {
    /// The campaign seed.
    pub seed: u64,
    /// The last U-tanker supply.
    pub last_tanker: Option<CampaignTime>,
    /// Supplies taken (tankers and ports).
    pub supplies: u32,
    /// The place the boat is docked at now (its name): no second prompt until it leaves.
    pub docked_at: Option<String>,
    /// The place the boat lies stopped beside and since when: the prompt comes after
    /// [`DOCK_MINUTES`] there.
    pub alongside: Option<(String, CampaignTime)>,
}

/// Minutes stopped beside a supply point before the dock prompt. *Guess* (one streaming
/// update: a boat passing slowly is not docked).
pub const DOCK_MINUTES: i64 = 1;

impl ResupplyState {
    /// The boat lies stopped beside `name` at `t` (`None`: beside nothing): true when the
    /// dock prompt is due (beside it for [`DOCK_MINUTES`], not docked there yet).
    pub fn beside(&mut self, name: Option<&str>, t: CampaignTime) -> bool {
        let Some(name) = name else {
            self.alongside = None;
            self.docked_at = None;
            return false;
        };
        if self.docked_at.as_deref() == Some(name) {
            return false;
        }
        match &self.alongside {
            Some((n, since)) if n == name => t.minutes_since(*since) >= DOCK_MINUTES,
            _ => {
                self.alongside = Some((name.to_string(), t));
                false
            }
        }
    }
}

impl ResupplyState {
    /// A state with the campaign seed.
    pub fn new(seed: u64) -> Self {
        ResupplyState {
            seed,
            ..Self::default()
        }
    }

    /// Whether a U-tanker supplies the boat of `boat_class` at `t` in `wind` m/s, with the
    /// boat's deck-work wind limit `deck_limit` (its `StormConditions`, *data*) if any.
    pub fn tanker_check(
        &self,
        rules: &ResupplyRules,
        t: CampaignTime,
        wind: f64,
        deck_limit: Option<f64>,
        boat_class: &str,
    ) -> Result<(), DockRefusal> {
        if tanker_refuses_type(boat_class) {
            return Err(DockRefusal::BoatType);
        }
        if wind > deck_limit.unwrap_or(rules.max_wind) {
            return Err(DockRefusal::Weather);
        }
        if self
            .last_tanker
            .is_some_and(|last| (t.minutes_since(last) as f64) < rules.tanker_days * 24.0 * 60.0)
        {
            return Err(DockRefusal::Repeated);
        }
        Ok(())
    }

    /// Takes a U-tanker supply at `t`: what it hands over (the torpedoes rolled, 1–4).
    pub fn take_tanker(&mut self, rules: &ResupplyRules, t: CampaignTime) -> TankerSupply {
        let (lo, hi) = rules.tanker_torpedoes;
        let span = u64::from(hi.saturating_sub(lo)) + 1;
        let roll = Roll::new(self.seed, Purpose::Tanker, &[t.0 as u64]);
        self.last_tanker = Some(t);
        self.supplies += 1;
        TankerSupply {
            torpedoes: lo + (roll.u64(0) % span) as u32,
            repair: rules.tanker_repair,
            fuel: rules.tanker_fuel,
        }
    }

    /// Takes a port's full refit.
    pub fn take_port(&mut self) {
        self.supplies += 1;
    }
}

/// The dock prompt's line: "Dock at: <name>" with its choices (*data*: strings 151, 575,
/// 576).
pub fn dock_prompt(texts: &WorldTexts, name: &str) -> String {
    format!(
        "{} ({} / {})",
        fill(
            &texts.or(text_ids::DOCK_AT, "Dock at: %s"),
            &[name.to_string()]
        ),
        texts.or(text_ids::CONTINUE, "Continue mission"),
        texts.or(text_ids::RETURN, "Return to base"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tanker_rules() {
        let rules = ResupplyRules::default();
        let mut s = ResupplyState::new(5);
        let t = CampaignTime::from_codes(19420601, 1200).unwrap();
        assert_eq!(s.tanker_check(&rules, t, 4.0, None, "SSTypeVIIC"), Ok(()));
        assert_eq!(
            s.tanker_check(&rules, t, 11.0, None, "SSTypeVIIC"),
            Err(DockRefusal::Weather)
        );
        assert_eq!(
            s.tanker_check(&rules, t, 8.0, Some(7.0), "SSTypeVIIC"),
            Err(DockRefusal::Weather)
        );
        assert_eq!(
            s.tanker_check(&rules, t, 0.0, None, "SSTypeIIB"),
            Err(DockRefusal::BoatType)
        );
        assert_eq!(
            s.tanker_check(&rules, t, 0.0, None, "SSTypeXXI"),
            Err(DockRefusal::BoatType)
        );
        assert_eq!(s.tanker_check(&rules, t, 0.0, None, "SSTypeXXIII"), Ok(()));
        assert_eq!(s.tanker_check(&rules, t, 0.0, None, "SSTypeIXC"), Ok(()));
        let got = s.take_tanker(&rules, t);
        assert!((1..=4).contains(&got.torpedoes));
        assert_eq!((got.repair, got.fuel), (0.25, 0.30));
        let later = t.plus_minutes(13.0 * 24.0 * 60.0);
        assert_eq!(
            s.tanker_check(&rules, later, 0.0, None, "SSTypeVIIC"),
            Err(DockRefusal::Repeated)
        );
        assert_eq!(
            s.tanker_check(
                &rules,
                t.plus_minutes(14.0 * 1440.0),
                0.0,
                None,
                "SSTypeVIIC"
            ),
            Ok(())
        );
        // The torpedoes over many supplies cover 1..=4.
        let mut seen = [false; 5];
        for k in 0..64 {
            seen[s.take_tanker(&rules, t.plus_minutes(k as f64)).torpedoes as usize] = true;
        }
        assert_eq!(seen, [false, true, true, true, true]);
        assert!(is_tanker("Resupply Uboat") && is_tanker("sstypexiv") && !is_tanker("SSTypeVIIC"));
    }

    #[test]
    fn the_prompt_comes_after_a_minute_beside_and_once() {
        let mut s = ResupplyState::new(1);
        let t = CampaignTime::from_codes(19420601, 1200).unwrap();
        assert!(!s.beside(Some("UT-461"), t));
        assert!(
            !s.beside(Some("U-461"), t),
            "another point starts the wait again"
        );
        assert!(!s.beside(Some("UT-461"), t));
        assert!(s.beside(Some("UT-461"), t.plus_minutes(1.0)));
        s.docked_at = Some("UT-461".into());
        assert!(!s.beside(Some("UT-461"), t.plus_minutes(5.0)));
        assert!(!s.beside(None, t.plus_minutes(6.0)));
        assert!(s.docked_at.is_none() && s.alongside.is_none());
    }

    #[test]
    fn texts_use_the_data_or_ours() {
        let texts = WorldTexts::default();
        assert_eq!(
            dock_prompt(&texts, "Cadiz"),
            "Dock at: Cadiz (Continue mission / Return to base)"
        );
        let s = TankerSupply {
            torpedoes: 3,
            repair: 0.25,
            fuel: 0.3,
        };
        assert_eq!(
            s.text(&texts, 2),
            "Repairs and refuelling at U-Tanker finished. 2 Torpedoes loaded."
        );
        assert_eq!(
            DockRefusal::Repeated.text(&texts),
            "Repeated docking not possible."
        );
    }
}
