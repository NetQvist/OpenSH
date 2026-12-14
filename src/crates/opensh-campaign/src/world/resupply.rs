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
//! Docking (the owner, 2026-12-14, estimates; no data holds a distance or speed: the naval
//! base unit is a 1 × 1 m point at the flotilla's departure point, searched): alongside a
//! U-tanker or supply ship within about 300 m at 2 kn or less, in port inside the harbour
//! (well within 3 km: ours 1.5 km). The supply then takes [`SUPPLY_MINUTES`] (ours) and is
//! interrupted when the boat moves off, dives or the enemy has her detected (the data's
//! crew lines 4607–4611, 4615).
//!
//! What a U-tanker gives: stock's rule (the owner, 2026-12-14; stock has no U-tankers, the
//! rule stands for any set without its own): fuel full, the torpedo reserve back to the
//! loadout (the same types), deck and flak ammunition; no repairs, no crew, in any weather.
//! The packs' documented rules (profile `[RESUPPLY] PackTanker`, [`ResupplyRules::pack`]):
//! 1–4 air torpedoes into the first four places of the bow room's reserve, some hull
//! repair, fuel up to 30 %, not in wind above 10 m/s or heavy fog, again after two weeks,
//! not for types II and XXI (mod-pack documentation, clean-room rewrite,
//! `oae/hsie-patch-v16b1`, `gwx/kc-manual`).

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

    /// Docking distance (map metres): alongside a U-tanker or supply ship within about
    /// 300 m (the owner, 2026-12-14, estimate); inside the harbour for a port (the owner:
    /// "well within 3 km"; ours 1.5 km about the base point, which lies in the harbour).
    pub fn range_m(self) -> f64 {
        match self {
            DockKind::Tanker | DockKind::SupplyShip => 300.0,
            DockKind::Base | DockKind::ForeignPort => 1500.0,
        }
    }

    /// A supply point at sea (the crew asks to move beside it when near).
    pub fn at_sea(self) -> bool {
        matches!(self, DockKind::Tanker | DockKind::SupplyShip)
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
    /// The packs' U-tanker rules (profile `[RESUPPLY] PackTanker`); off: stock's (fuel
    /// full, the reserve back to the loadout, ammunition; no repairs, any weather).
    pub pack_tanker: bool,
    /// Packs: torpedoes a U-tanker hands over, fewest and most (mod-pack documentation:
    /// 1–4 air torpedoes into the first four places of the bow room's reserve).
    pub tanker_torpedoes: (u32, u32),
    /// Packs: share of the hull damage a U-tanker's crew repairs. *Guess* ("some hull
    /// repair"; the documents: hull integrity, not equipment).
    pub tanker_repair: f64,
    /// Packs: fuel after a U-tanker supply, at least (share of capacity; the documents: up
    /// to 30 %).
    pub tanker_fuel: f64,
    /// Packs: days before a boat may be supplied by a U-tanker again (the documents: two
    /// weeks).
    pub tanker_days: f64,
    /// Packs: wind above which a U-tanker cannot supply (m/s; mod-pack documentation,
    /// clean-room rewrite, `oae/hsie-patch-v16b1`, `gwx/kc-manual`: "wind speed of 10 m/s
    /// or less").
    pub max_wind: f64,
    /// Packs: highest mission fog level at which a U-tanker supplies (0 none .. 3 heavy;
    /// the documents: not in heavy fog).
    pub max_fog_level: i64,
    /// Highest speed for docking (knots; the owner, 2026-12-14, estimate: 2 kn or less).
    pub max_speed_kn: f64,
}

impl Default for ResupplyRules {
    /// Stock's rules.
    fn default() -> Self {
        ResupplyRules {
            pack_tanker: false,
            tanker_torpedoes: (1, 4),
            tanker_repair: 0.25,
            tanker_fuel: 0.30,
            tanker_days: 14.0,
            max_wind: 10.0,
            max_fog_level: 2,
            max_speed_kn: 2.0,
        }
    }
}

impl ResupplyRules {
    /// The packs' U-tanker rules.
    pub fn pack() -> Self {
        ResupplyRules {
            pack_tanker: true,
            ..Self::default()
        }
    }
}

/// Minutes a supply takes once docked. *Ours* (no source): a transfer the enemy can break off.
pub const SUPPLY_MINUTES: i64 = 30;
/// Within this distance of a supply point at sea, but not alongside or too fast, the crew
/// says "We should move beside the supply boat!" (4607) once (map metres). *Ours*.
pub const APPROACH_M: f64 = 2000.0;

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
    /// Torpedoes (the packs' 1–4 into the bow places); `None`: the reserve back to the
    /// loadout (stock's rule).
    pub torpedoes: Option<u32>,
    /// Share of the hull damage repaired.
    pub repair: f64,
    /// Fuel after, at least (share of capacity).
    pub fuel: f64,
    /// Deck and flak ammunition back to the loadout.
    pub ammunition: bool,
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
    /// The supply under way: the point and when it is done ([`SUPPLY_MINUTES`]).
    pub operation: Option<(String, CampaignTime)>,
    /// The point the crew last asked to move beside (4607; not saved).
    pub asked_beside: Option<String>,
}

/// How a supply under way goes on ([`ResupplyState::operation_step`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationStep {
    /// None under way.
    Idle,
    /// Still going.
    Going,
    /// Done: hand over now (the point's name).
    Completed(String),
    /// Broken off (the boat moved off, dived, or the enemy has her).
    Interrupted,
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

    /// Whether a U-tanker supplies the boat of `boat_class` at `t` in `wind` m/s and at
    /// mission fog level `fog_level` (0..3).
    pub fn tanker_check(
        &self,
        rules: &ResupplyRules,
        t: CampaignTime,
        wind: f64,
        fog_level: i64,
        boat_class: &str,
    ) -> Result<(), DockRefusal> {
        if !rules.pack_tanker {
            return Ok(());
        }
        if tanker_refuses_type(boat_class) {
            return Err(DockRefusal::BoatType);
        }
        if wind > rules.max_wind || fog_level > rules.max_fog_level {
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

    /// Takes a U-tanker supply at `t`: what it hands over (the packs: the torpedoes
    /// rolled, 1–4; stock: everything back to the loadout but repairs).
    pub fn take_tanker(&mut self, rules: &ResupplyRules, t: CampaignTime) -> TankerSupply {
        if !rules.pack_tanker {
            self.last_tanker = Some(t);
            self.supplies += 1;
            return TankerSupply {
                torpedoes: None,
                repair: 0.0,
                fuel: 1.0,
                ammunition: true,
            };
        }
        let (lo, hi) = rules.tanker_torpedoes;
        let span = u64::from(hi.saturating_sub(lo)) + 1;
        let roll = Roll::new(self.seed, Purpose::Tanker, &[t.0 as u64]);
        self.last_tanker = Some(t);
        self.supplies += 1;
        TankerSupply {
            torpedoes: Some(lo + (roll.u64(0) % span) as u32),
            repair: rules.tanker_repair,
            fuel: rules.tanker_fuel,
            ammunition: false,
        }
    }

    /// Takes a port's full refit.
    pub fn take_port(&mut self) {
        self.supplies += 1;
    }

    /// Starts the supply at the docked point `name` at `t`.
    pub fn start_operation(&mut self, name: &str, t: CampaignTime) {
        self.operation = Some((name.to_string(), t.plus_minutes(SUPPLY_MINUTES as f64)));
    }

    /// The supply under way at `t`, with the boat still beside `beside` (stopped,
    /// surfaced) and `threatened` (the enemy has her detected).
    pub fn operation_step(
        &mut self,
        beside: Option<&str>,
        threatened: bool,
        t: CampaignTime,
    ) -> OperationStep {
        let Some((name, done)) = self.operation.clone() else {
            return OperationStep::Idle;
        };
        if threatened || beside != Some(name.as_str()) {
            self.operation = None;
            // A new prompt once the boat lies beside a point again.
            self.docked_at = None;
            self.alongside = None;
            return OperationStep::Interrupted;
        }
        if t >= done {
            self.operation = None;
            return OperationStep::Completed(name);
        }
        OperationStep::Going
    }

    /// The crew's "We should move beside the supply boat!" (4607): true once per point when
    /// the boat comes near one at sea (`near`) without lying beside it.
    pub fn ask_beside(&mut self, near: Option<&str>, beside: bool) -> bool {
        match near {
            Some(n) if !beside && self.asked_beside.as_deref() != Some(n) => {
                self.asked_beside = Some(n.to_string());
                true
            }
            Some(_) => false,
            None => {
                self.asked_beside = None;
                false
            }
        }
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
    fn stock_tankers_refill_everything_but_repair_in_any_weather() {
        let rules = ResupplyRules::default();
        let mut s = ResupplyState::new(5);
        let t = CampaignTime::from_codes(19420601, 1200).unwrap();
        assert_eq!(s.tanker_check(&rules, t, 20.0, 3, "SSTypeIIB"), Ok(()));
        let got = s.take_tanker(&rules, t);
        assert_eq!(
            got,
            TankerSupply {
                torpedoes: None,
                repair: 0.0,
                fuel: 1.0,
                ammunition: true
            }
        );
        assert_eq!(
            s.tanker_check(&rules, t.plus_minutes(60.0), 0.0, 0, "SSTypeVIIC"),
            Ok(())
        );
        assert_eq!(
            (DockKind::Tanker.range_m(), rules.max_speed_kn),
            (300.0, 2.0)
        );
    }

    #[test]
    fn a_supply_takes_its_time_and_is_interrupted() {
        let mut s = ResupplyState::new(1);
        let t = CampaignTime::from_codes(19420601, 1200).unwrap();
        assert_eq!(
            s.operation_step(Some("UT-1"), false, t),
            OperationStep::Idle
        );
        s.docked_at = Some("UT-1".into());
        s.start_operation("UT-1", t);
        assert_eq!(
            s.operation_step(Some("UT-1"), false, t.plus_minutes(10.0)),
            OperationStep::Going
        );
        assert_eq!(
            s.operation_step(Some("UT-1"), false, t.plus_minutes(SUPPLY_MINUTES as f64)),
            OperationStep::Completed("UT-1".into())
        );
        s.start_operation("UT-1", t);
        assert_eq!(
            s.operation_step(None, false, t.plus_minutes(5.0)),
            OperationStep::Interrupted
        );
        assert!(s.docked_at.is_none());
        s.start_operation("UT-1", t);
        assert_eq!(
            s.operation_step(Some("UT-1"), true, t.plus_minutes(5.0)),
            OperationStep::Interrupted,
            "an enemy breaks it off"
        );
        assert!(s.ask_beside(Some("UT-1"), false));
        assert!(!s.ask_beside(Some("UT-1"), false), "once");
        assert!(!s.ask_beside(None, false));
        assert!(s.ask_beside(Some("UT-1"), false));
    }

    #[test]
    fn tanker_rules() {
        let rules = ResupplyRules::pack();
        let mut s = ResupplyState::new(5);
        let t = CampaignTime::from_codes(19420601, 1200).unwrap();
        assert_eq!(s.tanker_check(&rules, t, 4.0, 0, "SSTypeVIIC"), Ok(()));
        assert_eq!(
            s.tanker_check(&rules, t, 11.0, 0, "SSTypeVIIC"),
            Err(DockRefusal::Weather)
        );
        assert_eq!(
            s.tanker_check(&rules, t, 10.5, 0, "SSTypeVIIC"),
            Err(DockRefusal::Weather)
        );
        assert_eq!(
            s.tanker_check(&rules, t, 2.0, 3, "SSTypeVIIC"),
            Err(DockRefusal::Weather),
            "heavy fog"
        );
        assert_eq!(s.tanker_check(&rules, t, 10.0, 2, "SSTypeVIIC"), Ok(()));
        assert_eq!(
            s.tanker_check(&rules, t, 0.0, 0, "SSTypeIIB"),
            Err(DockRefusal::BoatType)
        );
        assert_eq!(
            s.tanker_check(&rules, t, 0.0, 0, "SSTypeXXI"),
            Err(DockRefusal::BoatType)
        );
        assert_eq!(s.tanker_check(&rules, t, 0.0, 0, "SSTypeXXIII"), Ok(()));
        assert_eq!(s.tanker_check(&rules, t, 0.0, 0, "SSTypeIXC"), Ok(()));
        let got = s.take_tanker(&rules, t);
        assert!((1..=4).contains(&got.torpedoes.unwrap()));
        assert_eq!((got.repair, got.fuel), (0.25, 0.30));
        let later = t.plus_minutes(13.0 * 24.0 * 60.0);
        assert_eq!(
            s.tanker_check(&rules, later, 0.0, 0, "SSTypeVIIC"),
            Err(DockRefusal::Repeated)
        );
        assert_eq!(
            s.tanker_check(&rules, t.plus_minutes(14.0 * 1440.0), 0.0, 0, "SSTypeVIIC"),
            Ok(())
        );
        // The torpedoes over many supplies cover 1..=4.
        let mut seen = [false; 5];
        for k in 0..64 {
            seen[s
                .take_tanker(&rules, t.plus_minutes(k as f64))
                .torpedoes
                .unwrap() as usize] = true;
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
            torpedoes: Some(3),
            repair: 0.25,
            fuel: 0.3,
            ammunition: false,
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
