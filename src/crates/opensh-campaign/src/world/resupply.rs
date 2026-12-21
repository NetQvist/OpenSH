//! Resupply at sea and in port:
//!
//! - **U-tankers** (none in stock; OAE and GWX): when the end page's base
//!   ([`end_page_base`]) is a U-tanker and the player picks the end page's "Continue
//!   mission", the boat is supplied at once, with no approach, speed limit or wait
//!   ([`ResupplyState::end_page_tanker`]). A U-tanker is known by its class and type, never
//!   by the text of the dock line ([`DockKind::tanker`]). The packs' amounts and refusals
//!   ([`ResupplyRules`], profile `[RESUPPLY]`): fuel + 30 % of the tanks, the hull + 5..20 %
//!   of its hit points, 1-4 torpedoes into empty places among the first four of the bow
//!   room's store; refused for boats other than types VII and IX, within 14 days of the last
//!   U-tanker supply, in the heaviest fog or a wind above 10 m/s (*data*, `text_ids`
//!   4830..4833: done, weather too bad, repeated supply, not for this type).
//! - **Friendly and supply ports**: lying in a friendly base or a supply port brings up the
//!   dock prompt (stock strings 151 "Dock at: %s", 575 "Continue mission", 576 "Return to
//!   base", *data*): "Dock at" ends the patrol there; "Continue mission" goes on without a
//!   refit. OpenSH's own extra `mid_patrol_refit` (off in Faithful) adds the full refit
//!   (torpedoes, fuel, repairs) at a port or beside a supply ship, the patrol going on.
//!
//! Where the points come from (*data*, our reading of it):
//! - naval bases (`Type` 407) of the land layer whose file `Side` is the player's: the
//!   player's own country's bases ([`DockKind::Base`]) and, of another country, the
//!   secret supply ports ([`DockKind::ForeignPort`]: Cadiz in OAE and GWX, Las Palmas in GWX,
//!   Spain's other ports being side 0);
//! - the scripted layer's units of class `NavalBase` and `Type` 407 (the packs' supply units
//!   at sea and in the secret ports) not of a hostile side ([`DockKind::SupplyShip`]);
//! - U-tankers: submarines of the U-tanker classes ([`is_tanker`]) of the player's side
//!   ([`DockKind::Tanker`]), met as units in the simulation.
//!
//! Docking for the extra's refit (tuned; no data holds a distance or speed: the naval
//! base unit is a 1 x 1 m point at the flotilla's departure point, searched): alongside a
//! supply ship within about 300 m at 2 kn or less, in port inside the harbour
//! (well within 3 km: ours 1.5 km). The refit then takes [`SUPPLY_MINUTES`] (ours) and is
//! interrupted when the boat moves off, dives or the enemy has her detected (the data's
//! crew lines 4607-4611, 4615).
//!
//! What a U-tanker gives by stock's rule (the observer, 2026-12-14; stock has no U-tankers,
//! the rule stands for any set without `[RESUPPLY] PackTanker`): fuel full, the torpedo
//! reserve back to the loadout (the same types), deck and flak ammunition; no repairs, no
//! crew, in any weather. The packs' rule (`PackTanker=true`) as above; the amounts and the
//! refusal order are *reference*, the profile's `[RESUPPLY]` keys (mod-pack documentation,
//! clean-room rewrite, `oae/hsie-patch-v16b1`, `gwx/kc-manual`).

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
    /// A supply unit of the scripted layer (class `NavalBase`, `Type` 407): the packs' supply
    /// ships at sea and in the secret ports.
    SupplyShip,
    /// A U-tanker submarine ([`is_tanker`]).
    Tanker,
}

impl DockKind {
    /// A U-tanker by class and type, never by the dock line's text: a scripted supply unit
    /// ([`DockKind::SupplyShip`]: class `NavalBase`, `Type` 407, outside the land layer) or
    /// a submarine of the U-tanker classes ([`DockKind::Tanker`]). As the end page's base
    /// it supplies the boat ([`ResupplyState::end_page_tanker`]).
    pub fn tanker(self) -> bool {
        matches!(self, DockKind::SupplyShip | DockKind::Tanker)
    }

    /// The boat docks here (lying stopped in the harbour or alongside, [`DockKind::range_m`]):
    /// at a port always (its dock prompt: "Dock at" ends the patrol), beside a supply ship
    /// only under OpenSH's own extra `mid_patrol_refit` (`refit_extra`), beside a U-tanker
    /// submarine never (a U-tanker supplies from the end page).
    pub fn docks(self, refit_extra: bool) -> bool {
        match self {
            DockKind::Base | DockKind::ForeignPort => true,
            DockKind::SupplyShip => refit_extra,
            DockKind::Tanker => false,
        }
    }

    /// Docking here refits the boat in full (torpedoes, fuel, repairs, guns) and the patrol
    /// goes on: only under the extra `mid_patrol_refit` (`refit_extra`), at a port or beside
    /// a supply ship. Without it "Continue mission" at a port goes on unrefitted.
    pub fn refits(self, refit_extra: bool) -> bool {
        refit_extra && self.docks(true)
    }

    /// The patrol may end here, as at home ("Return to base" at the dock prompt): a naval
    /// base or a foreign port; not a supply ship or a U-tanker (the observer, 2026-12-13).
    pub fn ends_patrol(self) -> bool {
        matches!(self, DockKind::Base | DockKind::ForeignPort)
    }

    /// Docking distance for the extra's refit (map metres): alongside a supply ship within
    /// about 300 m (the observer, 2026-12-14, estimate); inside the harbour for a port (the
    /// observer: "well within 3 km"; ours 1.5 km about the base point, which lies in the
    /// harbour).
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
    /// Of the player's side by its layer's `Side` (a supply ship of side 0 is not).
    pub own_side: bool,
    /// Its place in the world's list ([`WorldOrder`]).
    pub order: WorldOrder,
}

/// A unit's place in the world's list, the order the end page searches for the base it
/// names (twoteam/behaviour_spec_two_team.md 4.4 "Which base" (A)): the stand-alone units
/// (`[Unit n]`) of every layer before the units inside groups; then the layer, random,
/// scripted, land; then the record order within the layer's file; then the unit's place in
/// its group (and a random group's instance). The patrol's own file, last in the
/// original's list, holds no naval base in any set and is not searched.
pub type WorldOrder = (bool, u8, u32, u32, usize);

/// The [`WorldOrder`] of unit `unit` of group `g`.
pub fn world_order(g: &SpawnGroup, unit: usize) -> WorldOrder {
    let layer = match g.key.layer {
        Layer::Random => 0,
        Layer::Scripted => 1,
        Layer::Land => 2,
    };
    (!g.standalone, layer, g.key.index, g.key.instance, unit)
}

/// The base the end page offers "Dock at" (string 151) among `points` for a boat at
/// `boat`: the first in the world's list ([`WorldOrder`]), not the nearest, of the naval
/// bases of the player's side within `reach` metres: the land layer's bases (the player's
/// country's and the foreign supply ports), the scripted layer's `NavalBase` units (the
/// packs' U-tankers and supply ships, named before any land base in reach) and the U-tanker
/// submarines (the simulation's units, last). twoteam/behaviour_spec_two_team.md 4.4
/// "Which base" (A); `points` come from units alive on the date
/// ([`crate::Campaign::spawns_in`]). A base that is a U-tanker ([`DockKind::tanker`])
/// supplies the boat ([`ResupplyState::end_page_tanker`]).
pub fn end_page_base(points: &[SupplyPoint], boat: WorldPos, reach: f64) -> Option<&SupplyPoint> {
    points
        .iter()
        .filter(|p| p.own_side)
        .filter(|p| p.position.horizontal_distance(boat) <= reach)
        .min_by_key(|p| p.order)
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
        for (i, u) in g.units.iter().enumerate() {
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
                        && u.type_code == NAVAL_BASE_TYPE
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
                own_side: u.file_side == player_side,
                order: world_order(g, i),
            });
        }
    }
    out
}

/// Why a U-tanker refuses, in the order the checks come ([`ResupplyState::tanker_check`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DockRefusal {
    /// A boat other than a type VII or IX (the packs' line 4833, *data*).
    BoatType,
    /// The last U-tanker supply was too recent (4832).
    Repeated,
    /// The heaviest fog or the wind above the limit (4831).
    Weather,
}

impl DockRefusal {
    /// The data's line (the packs; ours for stock, which has no U-tankers).
    pub fn text(self, texts: &WorldTexts) -> String {
        match self {
            DockRefusal::Weather => texts.text(text_ids::TANKER_WEATHER),
            DockRefusal::Repeated => texts.text(text_ids::TANKER_REPEATED),
            DockRefusal::BoatType => texts.text(text_ids::TANKER_TYPE),
        }
    }
}

/// The boat types (the per-type tables' index: 0 II, 1 VII, 2 IX, 3 XXI; the data's roster,
/// `opensh_sim::supplies::boat_type`) a U-tanker supplies: VII and IX. *Reference.*
pub const TANKER_BOAT_TYPES: [usize; 2] = [1, 2];

/// The weather level from which a U-tanker refuses: the heaviest fog
/// (`opensh_sim::attention::HEAVIEST_FOG_LEVEL`, *data*: the fog table's shortest fog).
pub const TANKER_FOG_LEVEL: i64 = opensh_sim::attention::HEAVIEST_FOG_LEVEL;

/// The resupply rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResupplyRules {
    /// The packs' U-tanker rules (profile `[RESUPPLY] PackTanker`); off: stock's (fuel
    /// full, the reserve back to the loadout, ammunition; no repairs, any weather).
    pub pack_tanker: bool,
    /// Packs: torpedoes a U-tanker hands over, fewest and most, drawn evenly (`[RESUPPLY]
    /// TankerMaxTorpedoes`; 1-4, *reference*).
    pub tanker_torpedoes: (u32, u32),
    /// Packs: hull hit points a U-tanker's crew restores, whole percent of the maximum,
    /// fewest and most, drawn evenly (`[RESUPPLY] TankerHull`; 5-20, *reference*).
    pub tanker_hull: (u32, u32),
    /// Packs: fuel added by a U-tanker, share of the tanks, capped at full (`[RESUPPLY]
    /// TankerFuelShare`; 0.3, *reference*).
    pub tanker_fuel_share: f64,
    /// Packs: calendar days before a boat may be supplied by a U-tanker again
    /// (`[RESUPPLY] TankerMinDays`; 14, *reference*).
    pub tanker_min_days: f64,
    /// Packs: wind (whole m/s) above which a U-tanker cannot supply (`[RESUPPLY]
    /// TankerMaxWind`; 10, *reference*; mod-pack documentation, clean-room rewrite,
    /// `oae/hsie-patch-v16b1`, `gwx/kc-manual`: "wind speed of 10 m/s or less").
    pub max_wind: f64,
    /// Highest speed for docking at a port or beside a supply ship (the extra
    /// `mid_patrol_refit`; knots; the observer, 2026-12-14, estimate: 2 kn or less).
    pub max_speed_kn: f64,
}

impl Default for ResupplyRules {
    /// Stock's rules (no pack U-tanker rules), the packs' values standing ready.
    fn default() -> Self {
        ResupplyRules {
            pack_tanker: false,
            tanker_torpedoes: (1, 4),
            tanker_hull: (5, 20),
            tanker_fuel_share: 0.30,
            tanker_min_days: 14.0,
            max_wind: 10.0,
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

/// Minutes the extra's refit takes once docked. *Ours* (no source): a transfer the enemy
/// can break off.
pub const SUPPLY_MINUTES: i64 = 30;
/// Within this distance of a supply ship, but not alongside or too fast, the crew gives the
/// close-the-supply-boat line (4607) once (map metres; the extra `mid_patrol_refit`). *Ours*.
pub const APPROACH_M: f64 = 2000.0;

/// True for the boat types a U-tanker supplies ([`TANKER_BOAT_TYPES`]), by the per-type
/// tables' index of the boat (`opensh_sim::supplies::boat_type`).
pub fn tanker_supplies_type(boat_type: usize) -> bool {
    TANKER_BOAT_TYPES.contains(&boat_type)
}

/// What a U-tanker hands over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TankerSupply {
    /// Torpedoes into the empty places among the first four of the bow room's store (the
    /// packs' 1-4); `None`: the reserve back to the loadout (stock's rule).
    pub torpedoes: Option<u32>,
    /// Fuel added, share of the tanks (capped at full: [`TankerSupply::fuel_after`]); stock:
    /// 1 (full).
    pub fuel: f64,
    /// Hull hit points restored, share of the maximum (capped at the maximum); stock: none.
    pub hull: f64,
    /// Deck and flak ammunition back to the loadout (stock's rule).
    pub ammunition: bool,
}

impl TankerSupply {
    /// The data's line "Repairs and refuelling at U-Tanker finished. %1.0f Torpedoes
    /// loaded." (ours for stock); `loaded` is how many went into the boat.
    pub fn text(&self, texts: &WorldTexts, loaded: u32) -> String {
        fill(&texts.text(text_ids::TANKER_DONE), &[loaded.to_string()])
    }

    /// The fuel share after the supply, from `before`: added, capped at full, never lowered.
    pub fn fuel_after(&self, before: f64) -> f64 {
        (before + self.fuel.max(0.0)).min(1.0).max(before)
    }
}

/// What the end page's U-tanker did at an update ([`ResupplyState::end_page_tanker`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TankerOutcome {
    /// Nothing to say: no U-tanker is the end page's base, it has supplied the boat already
    /// in this reach, or it refuses again for the reason it gave.
    Quiet,
    /// It refuses (a new answer: say its line).
    Refused(DockRefusal),
    /// It supplies the boat: hand this over and say the line.
    Supplied(TankerSupply),
}

/// The resupply state of a patrol.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ResupplyState {
    /// The campaign seed.
    pub seed: u64,
    /// The last U-tanker supply (saved with the patrol, and with the career:
    /// [`Self::carry_last_tanker`]).
    pub last_tanker: Option<CampaignTime>,
    /// Supplies taken (tankers and ports).
    pub supplies: u32,
    /// The U-tanker that is the end page's base now and its last answer: `None` it has
    /// supplied the boat in this reach, else the refusal it gave.
    pub tanker: Option<(String, Option<DockRefusal>)>,
    /// The place the boat is docked at now (its name): no second prompt until it leaves.
    pub docked_at: Option<String>,
    /// The place the boat lies stopped beside and since when: the prompt comes after
    /// [`DOCK_MINUTES`] there.
    pub alongside: Option<(String, CampaignTime)>,
    /// The extra's refit under way: the point and when it is done ([`SUPPLY_MINUTES`]).
    pub operation: Option<(String, CampaignTime)>,
    /// The point the crew last asked to move beside (4607; not saved).
    #[serde(skip)]
    pub asked_beside: Option<String>,
}

/// How a refit under way goes on ([`ResupplyState::operation_step`]).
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

    /// Whether a U-tanker supplies a boat of type `boat_type` (the per-type tables' index,
    /// [`tanker_supplies_type`]) at `t` in `wind` m/s and at weather level `fog_level`
    /// (0..3). The packs' checks in their order (*reference*): the boat's type, the days
    /// since the last U-tanker supply (calendar days), the heaviest fog or the wind rounded
    /// to whole m/s above the limit. Stock's rule refuses nothing.
    pub fn tanker_check(
        &self,
        rules: &ResupplyRules,
        t: CampaignTime,
        wind: f64,
        fog_level: i64,
        boat_type: usize,
    ) -> Result<(), DockRefusal> {
        if !rules.pack_tanker {
            return Ok(());
        }
        if !tanker_supplies_type(boat_type) {
            return Err(DockRefusal::BoatType);
        }
        let min_minutes = rules.tanker_min_days * 24.0 * 60.0;
        if self
            .last_tanker
            .is_some_and(|last| (t.minutes_since(last) as f64) < min_minutes)
        {
            return Err(DockRefusal::Repeated);
        }
        if fog_level >= TANKER_FOG_LEVEL || wind.round() > rules.max_wind {
            return Err(DockRefusal::Weather);
        }
        Ok(())
    }

    /// Takes a U-tanker supply at `t`: what it hands over (the packs: the torpedoes and the
    /// hull share drawn, the fuel share; stock: everything back to the loadout but repairs).
    /// The supply's time is kept for the days rule.
    pub fn take_tanker(&mut self, rules: &ResupplyRules, t: CampaignTime) -> TankerSupply {
        self.last_tanker = Some(t);
        self.supplies += 1;
        if !rules.pack_tanker {
            return TankerSupply {
                torpedoes: None,
                fuel: 1.0,
                hull: 0.0,
                ammunition: true,
            };
        }
        let roll = Roll::new(self.seed, Purpose::Tanker, &[t.0 as u64]);
        let even = |(lo, hi): (u32, u32), n: u64| {
            let span = u64::from(hi.saturating_sub(lo)) + 1;
            lo + (roll.u64(n) % span) as u32
        };
        TankerSupply {
            torpedoes: Some(even(rules.tanker_torpedoes, 0)),
            fuel: rules.tanker_fuel_share,
            hull: f64::from(even(rules.tanker_hull, 1)) / 100.0,
            ammunition: false,
        }
    }

    /// The end page's base at `t` is the U-tanker `tanker` (`None`: no U-tanker is, which
    /// ends the reach): when the player continues the patrol (the end page's "Continue
    /// mission") it supplies the boat at once, once in each reach, unless it refuses
    /// ([`Self::tanker_check`]); the same refusal is not said twice in a row (the game
    /// clears it at each Continue, so the player hears it again), and the checks run again
    /// at each call (the weather may clear).
    pub fn end_page_tanker(
        &mut self,
        rules: &ResupplyRules,
        tanker: Option<&str>,
        t: CampaignTime,
        (wind, fog_level): (f64, i64),
        boat_type: usize,
    ) -> TankerOutcome {
        let Some(name) = tanker else {
            self.tanker = None;
            return TankerOutcome::Quiet;
        };
        let last = match &self.tanker {
            Some((n, None)) if n == name => return TankerOutcome::Quiet,
            Some((n, Some(why))) if n == name => Some(*why),
            _ => None,
        };
        match self.tanker_check(rules, t, wind, fog_level, boat_type) {
            Err(why) => {
                self.tanker = Some((name.to_string(), Some(why)));
                if last == Some(why) {
                    TankerOutcome::Quiet
                } else {
                    TankerOutcome::Refused(why)
                }
            }
            Ok(()) => {
                self.tanker = Some((name.to_string(), None));
                TankerOutcome::Supplied(self.take_tanker(rules, t))
            }
        }
    }

    /// Keeps the later of this patrol's last U-tanker supply and the career's `career`
    /// (`Career::last_tanker`) in both, so the days between two supplies run across patrols
    /// and saves.
    pub fn carry_last_tanker(&mut self, career: &mut Option<CampaignTime>) {
        let last = self.last_tanker.max(*career);
        self.last_tanker = last;
        *career = last;
    }

    /// Takes a port's or supply ship's full refit (the extra `mid_patrol_refit`).
    pub fn take_port(&mut self) {
        self.supplies += 1;
    }

    /// Starts the extra's refit at the docked point `name` at `t`.
    pub fn start_operation(&mut self, name: &str, t: CampaignTime) {
        self.operation = Some((name.to_string(), t.plus_minutes(SUPPLY_MINUTES as f64)));
    }

    /// The refit under way at `t`, with the boat still beside `beside` (stopped,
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

    /// The crew's close-the-supply-boat line (4607): true once per point when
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

/// The dock prompt's line: "Dock at: `<name>`" with its choices (*data*: strings 151, 575,
/// 576).
pub fn dock_prompt(texts: &WorldTexts, name: &str) -> String {
    format!(
        "{} ({} / {})",
        fill(&texts.text(text_ids::DOCK_AT), &[name.to_string()]),
        texts.text(text_ids::CONTINUE),
        texts.text(text_ids::RETURN),
    )
}

#[cfg(test)]
mod tests;
