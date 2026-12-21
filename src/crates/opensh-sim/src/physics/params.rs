//! Class parameters of ships and submarines (filled by `data::load_unit_class` from the unit
//! `.cfg` and the `unit_Ship`/`unit_Submarine` trees of the `.sim`; `notes/formats/sim/units.md`,
//! `notes/formats/cfg.md`, `notes/content/units/submarines.md`). SI units throughout.

use crate::command::EngineOrder;

/// One knot in m/s; one nautical mile in metres.
pub use opensh_core::units::{KNOT, NAUTICAL_MILE};
/// One (metric/shaft) horsepower in watts, for `eng_power` (data values match historical
/// horsepower figures, e.g. 3200 for the Type VIIC diesels; Likely).
pub const HORSEPOWER: f64 = 745.7;
/// One long ton in kg: the `.sim`'s tonnes (`mass`, `displacement`) are long tons
/// (twoteam/diving_spec_two_team.md 3.1, 9.5 (A), round 6: "about 1 016 kg").
pub const LONG_TON: f64 = 1016.05;

/// Main hull dimensions for hit boxes, sensors and effects.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HullDims {
    /// Length overall in metres (cfg `Length`).
    pub length: f64,
    /// Beam in metres (cfg `Width`).
    pub beam: f64,
    /// Surfaced draught (keel below the waterline) in metres (cfg `Draft`, else `.sim`
    /// `Surfaced.draught`, else estimated as 6 % of the length).
    pub draught: f64,
}

/// Speed fraction of the maximum per telegraph position (cfg `[EngineProperties]`).
///
/// The ten [`EngineOrder`]s map to the cfg keys `BackEmergency`, `BackFull`,
/// `BackStandard`, `BackSlow`, `AllStop`, `AheadSlow`, `AheadOneThird`, `AheadStandard`,
/// `AheadFull`, `AheadFlank`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Telegraph {
    /// Fractions in [`EngineOrder`] declaration order (emergency astern … flank).
    pub fractions: [f64; 10],
}

impl Telegraph {
    /// The stock table, shared by all eight stock boats; also used for surface ships
    /// (their cfgs have no `[EngineProperties]`).
    pub const STOCK: Telegraph = Telegraph {
        fractions: [-0.66, -0.53, -0.40, -0.26, 0.0, 0.40, 0.57, 0.80, 0.94, 1.0],
    };

    /// The cfg keys in [`EngineOrder`] declaration order.
    pub const KEYS: [&'static str; 10] = [
        "BackEmergency",
        "BackFull",
        "BackStandard",
        "BackSlow",
        "AllStop",
        "AheadSlow",
        "AheadOneThird",
        "AheadStandard",
        "AheadFull",
        "AheadFlank",
    ];

    /// The signed fraction of the maximum speed for `order`.
    pub fn fraction(&self, order: EngineOrder) -> f64 {
        self.fractions[order_index(order)]
    }
}

impl Default for Telegraph {
    fn default() -> Self {
        Self::STOCK
    }
}

/// Index of an order in [`Telegraph::fractions`].
pub fn order_index(order: EngineOrder) -> usize {
    match order {
        EngineOrder::EmergencyAstern => 0,
        EngineOrder::FullAstern => 1,
        EngineOrder::HalfAstern => 2,
        EngineOrder::SlowAstern => 3,
        EngineOrder::Stop => 4,
        EngineOrder::Slow => 5,
        EngineOrder::OneThird => 6,
        EngineOrder::Standard => 7,
        EngineOrder::Full => 8,
        EngineOrder::Flank => 9,
    }
}

/// One propulsion plant: maximum speed and power.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Propulsion {
    /// Maximum speed at `AheadFlank` in m/s.
    pub max_speed: f64,
    /// Engine power in watts (0 = unknown; the default time constant is used).
    pub power: f64,
    /// Propeller revolutions per minute at maximum (raw `eng_rpm`, for sound/animation).
    pub rpm: f64,
}

/// Raw `obj_Hydro` drag lines: `drag.LR` sideways, `drag.UD` up and down, `drag.FR` ahead
/// (twoteam/diving_spec_two_team.md 9.4 (A): each times the boat's mass; `FR` only where an
/// engine's power or top speed is 0).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HydroDrag {
    /// `drag.LR`.
    pub lr: f64,
    /// `drag.UD`.
    pub ud: f64,
    /// `drag.FR`.
    pub fr: f64,
}

/// Surface ship parameters (also the surfaced part of a submarine).
#[derive(Debug, Clone, PartialEq)]
pub struct ShipParams {
    /// Hull dimensions.
    pub hull: HullDims,
    /// Mast height above the waterline in metres (cfg `Mast`; `None` where the cfg has
    /// none, e.g. stock submarines).
    pub mast: Option<f64>,
    /// Mass in kg: the `.sim`'s `mass`, else (also where it is 0) its surfaced displacement,
    /// long tons ([`LONG_TON`]) for ships and submarines alike (twoteam/diving_spec_two_team.md
    /// 9.5 (A); twoteam/answers_round7_dive.md r6dive DIV 9.5 the ships' masses (A)), else
    /// 1 000 long tons (`data::DEFAULT_DISPLACEMENT`); never the cfg's `Displacement`
    /// (twoteam/answers_round9_boat.md r7dive DIV 9.5 (A)).
    pub mass: f64,
    /// Main propulsion (diesels/turbines) with `max_speed` = surfaced flank speed.
    pub propulsion: Propulsion,
    /// Telegraph table.
    pub telegraph: Telegraph,
    /// Largest rudder angle in radians (not in the data; historical Type VIIC value
    /// [`super::model::MAX_RUDDER`]).
    pub max_rudder: f64,
    /// Raw `Rudders.drag`: the rudder's force coefficient of every hull's rudder force law
    /// ([`HullSteer`](super::handling::HullSteer); submarines also the rudder gain of
    /// [`SubmarineHandling`](super::handling::SubmarineHandling)).
    pub rudder_drag: f64,
    /// Raw `Rudders.prop_fact`, signed (submarines 0 or 0.05, ships −10..0.05): the screws'
    /// push on the rudder in the rudder force law, a negative value read as 0
    /// ([`HullSteer`](super::handling::HullSteer)).
    pub rudder_prop_fact: f64,
    /// Raw surfaced `obj_Hydro` drag factors.
    pub drag_surfaced: HydroDrag,
    /// Raw submerged `obj_Hydro` drag factors.
    pub drag_submerged: HydroDrag,
    /// Height of the centre of gravity (`obj_Hydro.gc_height`, metres; Likely).
    pub gc_height: f64,
    /// The `.sim`'s `obj_Hydro.fr_ratio` (0 where it has none): the forward three hull
    /// sections' share of the length, the centre of gravity's place along the hull.
    pub fr_ratio: f64,
    /// Unit type code (cfg `UnitType`; `notes/content/units/README.md`): 0–16 warships and
    /// props, 100–105 merchants/civilian, 200/203 submarines; −1 if missing.
    pub unit_type: i32,
    /// The class is a ship contact: sighted, reported and targeted like a vessel. False for
    /// the data's props without a recognition-manual page (a Sea unit with no
    /// `<folder>_sil.tga`: icebergs, buoys, barriers, the drifting mine; the packs'
    /// `UnitType` 203 wrecks and sea life in the Submarine folder). They stay in the world
    /// (collisions, drawing) but no sensor holds them
    /// (`documentation/game/periscope-and-tdc.md`, "Recognition manual").
    pub contact: bool,
    /// Number of screws: the entries of the `.sim`'s `Propulsion.Propellers` list (`None`
    /// without a `.sim`). The detection rules' speed terms and the enemy's noise read it
    /// (twoteam/ai_escorts_spec_two_team.md 2.5, 2.10 (A)).
    pub propellers: Option<u32>,
    /// The `.sim`'s `Propulsion.max_force`: where it is not 0 each screw's push is held to
    /// it times the hull's weight (0: no cap; twoteam/behaviour_spec_two_team.md 1.13 (A)).
    pub max_force: f64,
    /// The hull's own record (`.zon`, [`HullRecord`]): read for ships at load
    /// (`data::load_unit_class`); `None` without one (a ship's hit points then follow her
    /// size, `damage`). Boats read theirs with their equipment (`damage::load_equipment`).
    pub hull_record: Option<HullRecord>,
}

impl Default for ShipParams {
    fn default() -> Self {
        Self {
            hull: HullDims {
                length: 50.0,
                beam: 8.0,
                draught: 3.0,
            },
            mast: None,
            mass: 1.0e6,
            propulsion: Propulsion {
                max_speed: 10.0 * KNOT,
                power: 0.0,
                rpm: 0.0,
            },
            telegraph: Telegraph::STOCK,
            max_rudder: super::model::MAX_RUDDER,
            rudder_drag: 0.0,
            rudder_prop_fact: 0.0,
            drag_surfaced: HydroDrag::default(),
            drag_submerged: HydroDrag::default(),
            gc_height: 0.0,
            fr_ratio: 0.0,
            unit_type: -1,
            contact: true,
            propellers: None,
            max_force: 0.0,
            hull_record: None,
        }
    }
}

impl ShipParams {
    /// True for merchant and civilian types (`UnitType` 100–104: replenishment, tanker,
    /// cargo, troop transport, coastal vessel; 105, the icebergs and buoys, is no kind,
    /// twoteam/ai_escorts_spec_two_team.md 1.1 (A)).
    pub fn is_merchant(&self) -> bool {
        (100..=104).contains(&self.unit_type)
    }

    /// True for warship types (`UnitType` 0–13: patrol craft … auxiliary cruiser).
    pub fn is_warship(&self) -> bool {
        (0..=13).contains(&self.unit_type)
    }

    /// Maximum (flank) surfaced speed in m/s.
    pub fn max_speed(&self) -> f64 {
        self.propulsion.max_speed
    }
}

/// Depths of a submarine, keel depths in metres as the depth gauge shows them
/// (cfg `[Properties]`), and the gauge's datum.
///
/// The gauge reads the keel: its zero lies the surfaced draught [`Depths::keel`] below the
/// reference point (the model origin, at the waterline when surfaced), so a surfaced boat
/// in calm water reads her draught (the observer, 2026-12-13, stock Type VIIC: draws about
/// 4½ m surfaced; at 12 m on the gauge the surfaced waterline mark is about 7½ m under).
/// [`Depths::keel_depth`] and [`Depths::reference_depth`] are the only conversions between
/// gauge and reference depth; physics, the gauge, the orders and the sensors go through
/// them (`documentation/simulation/depth/datum-and-buoyancy.md`, "Depth datum").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Depths {
    /// `SurfaceDepth` (stock VIIC 5.8): the shallowest ordered depth (an order at or above
    /// it surfaces the boat). Not the gauge's surfaced reading ([`Depths::keel`]).
    pub surface: f64,
    /// The gauge's datum: the surfaced draught, keel below the reference point (m): the
    /// `.sim`'s surfaced draught ([`SubmarineParams::surfaced_draught`]; stock VIIC 4.8), so
    /// the band of the hull's buoyancy starts at the gauge's surfaced reading and a boat whose
    /// `.sim` mass is her surfaced displacement rests at the reference point's depth 0
    /// (twoteam/diving_spec_two_team.md 4.1 (A), round 6).
    pub keel: f64,
    /// Periscope depth (`PeriscopeDepth`; stock VIIC 12).
    pub periscope: f64,
    /// Snorkel depth (`SnorkelDepth`).
    pub snorkel: f64,
    /// Crash-dive depth (`CrashDepth`; stock 70, the manual's crash dive to 70 m).
    pub crash: f64,
    /// Deepest depth the helmsman goes to (`MaxDepth`; stock 300).
    pub max: f64,
    /// Deepest torpedo launch (`TorpLaunchMaxDepth`).
    pub torpedo_launch: f64,
}

impl Default for Depths {
    fn default() -> Self {
        Self {
            surface: 5.8,
            keel: 4.5,
            periscope: 12.0,
            snorkel: 10.0,
            crash: 70.0,
            max: 300.0,
            torpedo_launch: 20.0,
        }
    }
}

impl Depths {
    /// The gauge's zero below the reference point (m): the surfaced draught
    /// ([`Depths::keel`]), which the gauge reads surfaced in calm water.
    pub fn datum(&self) -> f64 {
        self.keel
    }

    /// Keel depth (the gauge) of reference-point depth `reference`.
    pub fn keel_depth(&self, reference: f64) -> f64 {
        reference + self.datum()
    }

    /// Reference-point depth of keel (gauge) depth `keel`.
    pub fn reference_depth(&self, keel: f64) -> f64 {
        keel - self.datum()
    }

    /// True if an ordered keel depth `ordered` means "surface".
    pub fn surfaces(&self, ordered: f64) -> bool {
        ordered <= self.surface
    }

    /// True at keel depth `keel` while the radio works: surfaced or about periscope or
    /// snorkel depth, the keel at most [`super::vertical::SNORKEL_DEPTH_MARGIN`] below
    /// the deeper of the two (the observer, 2026-12-14, *estimate*: the radio at surface,
    /// periscope or snorkel depth; the margin *ours*, as the snorkel's).
    pub fn radio_depth(&self, keel: f64) -> bool {
        keel <= self.periscope.max(self.snorkel) + super::vertical::SNORKEL_DEPTH_MARGIN
    }
}

/// Endurance at an economical speed (`Ranges`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Endurance {
    /// Distance in metres.
    pub range: f64,
    /// At this speed in m/s.
    pub speed: f64,
}

/// Submarine parameters (from `unit_Submarine` and the boat `.cfg`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SubmarineParams {
    /// The surface-ship part (diesels, surfaced hull).
    pub ship: ShipParams,
    /// Electric propulsion with `max_speed` = submerged flank speed.
    pub electric: Propulsion,
    /// Submerged mass in kg (the `.sim`'s submerged displacement, long tons).
    pub submerged_mass: f64,
    /// The `.sim`'s surfaced displacement in kg (long tons; 0: [`ShipParams::mass`] stands
    /// in). The band's buoyancy runs from it to [`SubmarineParams::submerged_mass`]
    /// (twoteam/diving_spec_two_team.md 4.1 (A), round 6). Use
    /// [`SubmarineParams::surfaced_displacement`].
    pub surfaced_mass: f64,
    /// The `.sim`'s surfaced draught (`obj_Hydro.Surfaced.draught`, m; 0 when it gives
    /// none). Use [`SubmarineParams::surfaced_draught`].
    pub sim_surfaced_draught: f64,
    /// The `.sim`'s `obj_Hydro.fr_ratio`: the forward three hull sections' share of the
    /// buoyancy and resistance (0: a half; twoteam/diving_spec_two_team.md 4.1 (A), round 6).
    pub fr_ratio: f64,
    /// The `.sim`'s `Propulsion.max_force`: with it each screw's push is capped at it times
    /// the boat's weight over the screws (0: no cap; diving_spec 3.1 (A), round 6).
    pub max_force: f64,
    /// Where each pair of planes sits: [m forward of the centre of gravity (+ forward), m
    /// above the model's origin]: the own offset along the hull of the pair's first part
    /// named in the `.sim` (`Front_diveplane` / `Rear_diveplane` `Objects`) within its node,
    /// less the centre of gravity's place (at `fr_ratio` of the hull part's box from its aft
    /// end). The pair pushes there along the hull at the centre of gravity's height (its
    /// height only tells whether it is out of the water); `None`: at the centre of gravity,
    /// no moment (twoteam/diving_spec_two_team.md 3.1 (A), rounds 6 and 7).
    pub plane_places: [Option<[f64; 2]>; 2],
    /// Where the rudder sits, as [`plane_places`](Self::plane_places) from the `.sim`'s
    /// `Rudders.Objects` (twoteam/answers_round9_boat.md r7dive DIV 9.4 (A), DIV 3.1 (A));
    /// `None`: near the stern ([`step`](super::step)).
    pub rudder_place: Option<[f64; 2]>,
    /// The length of the hull part's own bounding box in the model (m; `None` without a
    /// believable model): the six sections lie at a quarter and three quarters of the way
    /// from the centre of gravity to each end of it (twoteam/diving_spec_two_team.md 4.1 (A),
    /// round 7). Use [`SubmarineParams::section_length`].
    pub hull_length: Option<f64>,
    /// From the model's origin to the reference point (m, [along + aft, up]), added to a
    /// model point to place it on the body: the model is drawn with its hull part's lowest
    /// point at the gauge's datum ([`Depths::keel`]) and its centre of gravity (at
    /// `fr_ratio` of the hull part's box) on the reference point's line, not with its own
    /// waterline at the sea (twoteam/diving_spec_two_team.md 4.1 (A), round 7; A? which
    /// box). The model's masts, tower, snorkel head, screws, tubes and planes' heights are
    /// stored with it added; the snapshot places the drawn model by it
    /// ([`SubmarineParams::model_offset`]). Stock VIIC [0, −0.27]: her model's waterline
    /// 0.27 m under a calm sea surfaced.
    pub model_shift: [f64; 2],
    /// The lowest point of the boat's model hull below the model's origin (m; `None` without
    /// a believable hull). The gauge's datum is the data's surfaced draught
    /// ([`Depths::keel`]); a renderer lowers the model by the difference so its lowest point
    /// lies at the gauge's zero (diving_spec 4.1 (A), round 6: a VIIC model 4.53 m deep is
    /// drawn about a quarter metre deeper than its origin suggests).
    pub model_keel: Option<f64>,
    /// Depths.
    pub depths: Depths,
    /// Surfaced endurance (fuel), e.g. VIIC 6500 nm at 12 kt.
    pub range_surfaced: Endurance,
    /// Submerged endurance (battery), e.g. VIIC 80 nm at 4 kt. The battery's capacity is
    /// set by it: the boat covers this range at this speed on a full battery
    /// (twoteam/behaviour_spec_two_team.md 1.2 (A); `model::battery_energy`).
    pub range_submerged: Endurance,
    /// Number of screws: the `.sim`'s `Propulsion.Propellers` list (0 without the list).
    /// The battery's drain is shared by the screws and the packs' electric floor counts the
    /// first screw only (`model::battery_drain`; 0 counts as two).
    pub screw_count: u32,
    /// The `.sim`'s submerged draught (`obj_Hydro.Submerged.draught`, m; 0 when the file
    /// gives none). Use [`SubmarineParams::engines_line`].
    pub submerged_draught: f64,
    /// The hull's own crush depth and wear (`.zon`, [`HullCrush`]); `None`: the class's
    /// `MaxDepth` stands in (`damage::crush_depth`).
    pub hull_crush: Option<HullCrush>,
    /// Raw `Ballast.ManBT_flood_speed` (*Likely* kg/s into the main tanks).
    pub ballast_flood_speed: f64,
    /// Raw `Front_diveplane.drag` / `Rear_diveplane.drag` (the planes' gain, *guess*).
    pub dive_plane_drag: [f64; 2],
    /// Raw `Front_diveplane.prop_fact` / `Rear_diveplane.prop_fact` (0 or 0.05: authority
    /// with no propeller wash, 0 = no wash term; *Likely*).
    pub dive_plane_prop_fact: [f64; 2],
    /// The museum's `Dive time` (s; the unit's English museum log, `notes/formats/log.md`):
    /// description text only (stock VIIC 27 s); the game does not use it and neither does
    /// the handling.
    pub museum_dive_time: Option<f64>,
    /// Handling terms derived from the values above at load
    /// ([`SubmarineHandling::derive`](super::handling::SubmarineHandling::derive); the
    /// default is the stock VIIC's, which synthetic classes keep; boxed to keep
    /// `ClassParams` small).
    pub handling: Box<super::handling::SubmarineHandling>,
    /// The cfg's `MaxSpeed` / `MaxSpeedSubmerged` (m/s). The physics uses the `.sim`'s
    /// unless these differ by more than half a knot (`documentation/simulation/unit-data.md`, "Unit
    /// data": the stock IXD2).
    pub cfg_speeds: Option<(f64, f64)>,
    /// The attack and observation periscopes' travel, time and housed head, from the boat's
    /// conning tower (`sensors::periscope::load_masts`); `None`: the fallbacks.
    pub masts: Box<[Option<crate::sensors::periscope::MastSpec>; 2]>,
    /// Height of the conning tower's top above the surfaced waterline (m), from the boat's
    /// model (`data::load_unit_class`; stock VIIC 5.72); `None`: [`TOWER_HEIGHT`]. Use
    /// [`SubmarineParams::tower_height`].
    pub tower_top: Option<f64>,
    /// Height of the raised snorkel's head above the surfaced waterline (m), from the
    /// model's snorkel mast fully raised (`data::load_unit_class`,
    /// `opensh_assets::masts::snorkel_mast`): the boat's own (the XXI: its top plus its
    /// travel), or the equipment mounted on her `SNK` mount point (the Type VII and IX: its
    /// foot plus its reach standing upright; twoteam/answers_round9_boat.md confB DIV 6.1
    /// (A)); `None` without one. Use [`SubmarineParams::snorkel_line`] and
    /// [`SubmarineParams::snorkel_line_at`].
    pub snorkel_head: Option<f64>,
    /// The snorkel mast's kind and time from the data's `obj_Snorkel`
    /// (`sensors::periscope::SnorkelSpec`; the same mast as [`Self::snorkel_head`]); `None`:
    /// no snorkel mast (no level, the fixed line).
    pub snorkel_mast: Option<crate::sensors::periscope::SnorkelSpec>,
    /// The screws' hub from the boat's model (`data::load_unit_class`): metres aft of the
    /// model's origin (midships at the surfaced waterline) and height above the surfaced
    /// waterline (negative: below), the mean of the screws; `None` without propeller nodes.
    /// For checks of the hull's attitude (whether the screws leave the water in a dive) and
    /// the thrust of screws out of the water.
    pub screws: Option<[f64; 2]>,
    /// The screws' blade reach (m) from the boat's model (`data::load_unit_class`: half the
    /// propeller nodes' mean height); `None` without propeller nodes.
    pub screw_radius: Option<f64>,
    /// What raises and lowers the boat's fittings besides their own orders, from the
    /// model's state graphs (`data::load_unit_class`; `fittings`).
    pub fittings: crate::fittings::FittingRules,
    /// Where each torpedo tube opens, in the boat's model space (x to starboard, y up, z aft;
    /// the model's origin midships at the waterline), in tube order: the middle of the
    /// tube's cap or shutter from the model's tube doors (`data::load_unit_class`,
    /// `opensh_assets::tube_doors`). `None` for a tube whose door the model lacks (and for
    /// all tubes of a class without a model): a torpedo then starts at the hull's tip.
    pub tube_mouths: Box<[Option<[f64; 3]>]>,
}

/// Height of a submarine's tower top above its surfaced waterline (m) for a class whose
/// model gives none ([`SubmarineParams::tower_top`]). *Historical*: Type VIIC about 4.7 m
/// (`documentation/simulation/physics-review-submarine.md` item 1; tower top 9.40 m above the keel at a 4.74 m
/// draught, `notes/history/uboat-performance.md`).
pub const TOWER_HEIGHT: f64 = 4.7;

/// The hull's own crush values: the root `ColisionableObject` of the boat's `.zon`
/// (`notes/formats/zon.md`; twoteam/diving_spec_two_team.md 8.2, 8.3 (A)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullCrush {
    /// `CrashDepth` (m): the healthy hull's crush depth (not the cfg's `CrashDepth`).
    pub depth: f64,
    /// `CrashSpeed`: hit points a second the hull loses at its effective crush depth.
    pub speed: f64,
    /// `Hit_Points` of the same object: the scale `speed` is counted in (*our reading*,
    /// A?: the spec counts "hit points" without naming whose).
    pub hit_points: f64,
}

/// A hull's own record: the `ColisionableObject` on the root node of the class's `.zon`
/// (`notes/formats/zon.md`; *data*). A ship's hit points, her armour bar, her crush wear
/// and the crush of her zones follow it (`damage`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullRecord {
    /// `Hit_Points` (the data's damage scale).
    pub hit_points: f64,
    /// `ArmorLevel`.
    pub armour: f64,
    /// `CrashDepth` (m): the healthy hull's crush depth.
    pub crash_depth: f64,
    /// `CrashSpeed`: hit points a second the hull loses at its effective crush depth, and
    /// the pace of her zones' crush.
    pub crash_speed: f64,
}

impl HullRecord {
    /// The values a record takes for a key it lacks (*reference*): 120 hit points, armour
    /// 0, crush depth 300 m, crush speed 1.
    pub const DEFAULT: HullRecord = HullRecord {
        hit_points: 120.0,
        armour: 0.0,
        crash_depth: 300.0,
        crash_speed: 1.0,
    };

    /// The record of a `ColisionableObject` whose values `get(key)` gives; a key missing,
    /// not finite or out of range (hit points not above 0, the others below 0) takes
    /// [`Self::DEFAULT`]'s.
    pub fn from_values(get: impl Fn(&str) -> Option<f64>) -> Self {
        let d = Self::DEFAULT;
        let value = |k: &str, positive: bool, or: f64| {
            get(k)
                .filter(|v| v.is_finite() && if positive { *v > 0.0 } else { *v >= 0.0 })
                .unwrap_or(or)
        };
        Self {
            hit_points: value("Hit_Points", true, d.hit_points),
            armour: value("ArmorLevel", false, d.armour),
            crash_depth: value("CrashDepth", false, d.crash_depth),
            crash_speed: value("CrashSpeed", false, d.crash_speed),
        }
    }
}

/// Depth below the submerged draught at which the engines' line lies (m;
/// twoteam/diving_spec_two_team.md 4.1 (A)).
pub const ENGINES_LINE_MARGIN: f64 = 1.5;

/// A hinged snorkel's raised share counts as fully up within this of 1 (the sum of the
/// mast's steps; [`SubmarineParams::snorkel_line_at`]). *Ours.*
pub const SNORKEL_UP_TOLERANCE: f64 = 1e-9;

impl SubmarineParams {
    /// The deepest keel depth (the gauge) at which the snorkel works with its mast raised:
    /// its head still above the calm sea (the crew's refusal; the physics uses
    /// [`Self::snorkel_line_at`] the mast's state). The higher (deeper) of the normal line
    /// ([`Self::engines_line`]) and the gauge's datum plus the head's height
    /// ([`SubmarineParams::snorkel_head`]: from the model that carries the snorkel's mast
    /// entry, the boat's own or the mounted equipment's; twoteam/diving_spec_two_team.md
    /// 6.1 (A); twoteam/answers_round9_boat.md confB DIV 6.1 (A; A? for each boat's
    /// figure)). Without a head we found, the cfg's `SnorkelDepth` +
    /// [`super::vertical::SNORKEL_DEPTH_MARGIN`] (*ours*, A?: not the rule, which gives the
    /// normal line to a boat with no snorkel entry, but GWX's VIIC and IX mount snorkel
    /// equipment that carries no `obj_Snorkel`, and a boat without a snorkel cannot raise
    /// one, `crew::posts`).
    pub fn snorkel_line(&self) -> f64 {
        let normal = self.engines_line();
        match self.snorkel_head {
            Some(head) => normal.max(self.depths.datum() + head.max(0.0)),
            None => normal.max(self.depths.snorkel + super::vertical::SNORKEL_DEPTH_MARGIN),
        }
    }

    /// The snorkel's line at the mast's state `mast` (its kind and raised share; `None`: no
    /// snorkel mast, or none known): the keel depth to which she counts as above water on
    /// the snorkel. Without a snorkel mast or head, the fixed [`Self::snorkel_line`]. With
    /// one, the boat's own line without it ([`Self::engines_line`]) until the mast stands:
    /// a hinged mast only once fully up, a vertical one as soon as it is not fully down
    /// (*reference*); then the deeper of that and the datum plus the raised head, the
    /// [`Self::snorkel_line`]. It does not follow the head while the mast moves.
    pub fn snorkel_line_at(&self, mast: Option<(opensh_assets::masts::SnorkelKind, f64)>) -> f64 {
        use opensh_assets::masts::SnorkelKind;
        let (Some(_), Some((kind, level))) = (self.snorkel_head, mast) else {
            return self.snorkel_line();
        };
        let stands = match kind {
            SnorkelKind::Hinged => level >= 1.0 - SNORKEL_UP_TOLERANCE,
            SnorkelKind::Vertical => level > 0.0,
        };
        if stands {
            self.snorkel_line()
        } else {
            self.engines_line()
        }
    }

    /// Height of the tower's top above the surfaced waterline (m): the model's
    /// ([`SubmarineParams::tower_top`]), else [`TOWER_HEIGHT`]. Collisions (the boat's box
    /// reaches up to it), shell hits on the tower and the boat's silhouette and eye height
    /// (`damage::HullProfile`) use it.
    pub fn tower_height(&self) -> f64 {
        self.tower_top
            .filter(|t| t.is_finite() && *t > 0.0)
            .unwrap_or(TOWER_HEIGHT)
    }

    /// The boat's submerged draught (m): the `.sim`'s, or where that is 0 the hull's full
    /// height, keel to the top of the tower (twoteam/diving_spec_two_team.md 1.5 (A)).
    pub fn submerged_depth(&self) -> f64 {
        if self.submerged_draught > 0.0 {
            self.submerged_draught
        } else {
            self.ship.hull.draught + self.tower_height()
        }
    }

    /// The engines' line (keel depth, m): deeper than this the boat counts as submerged
    /// and the diesels hand over to the motors, shallower as surfaced; the submerged
    /// draught plus [`ENGINES_LINE_MARGIN`] (twoteam/diving_spec_two_team.md 4.1 (A)).
    pub fn engines_line(&self) -> f64 {
        self.submerged_depth() + ENGINES_LINE_MARGIN
    }

    /// The boat's surfaced draught (m): the `.sim`'s `Surfaced.draught`, else the hull's
    /// (cfg `Draft`); one at or deeper than the submerged draught is cut to half of that
    /// (twoteam/diving_spec_two_team.md 1.5, 3.3 (A), round 6).
    pub fn surfaced_draught(&self) -> f64 {
        let surfaced = if self.sim_surfaced_draught > 0.0 {
            self.sim_surfaced_draught
        } else {
            self.ship.hull.draught
        };
        let submerged = self.submerged_depth();
        if surfaced >= submerged {
            0.5 * submerged
        } else {
            surfaced
        }
    }

    /// The surfaced displacement (kg): the `.sim`'s, else the boat's mass.
    pub fn surfaced_displacement(&self) -> f64 {
        if self.surfaced_mass > 0.0 {
            self.surfaced_mass
        } else {
            self.ship.mass
        }
    }

    /// The submerged displacement (kg): the `.sim`'s, else
    /// [`super::vertical::RESERVE_SHARE`] over the surfaced one.
    pub fn submerged_displacement(&self) -> f64 {
        let surfaced = self.surfaced_displacement();
        if self.submerged_mass > surfaced {
            self.submerged_mass
        } else {
            surfaced * (1.0 + super::vertical::RESERVE_SHARE)
        }
    }

    /// The reserve of buoyancy (kg): submerged less surfaced displacement, the main
    /// ballast's water when full (twoteam/diving_spec_two_team.md 2.1 (A)).
    pub fn reserve(&self) -> f64 {
        self.submerged_displacement() - self.surfaced_displacement()
    }

    /// [`SubmarineParams::model_shift`] as a body-frame offset (engine frame: +Y up, +Z aft).
    pub fn model_offset(&self) -> glam::DVec3 {
        glam::DVec3::new(0.0, self.model_shift[1], self.model_shift[0])
    }

    /// The length the hull's six sections are spread over (m): the hull part's box in the
    /// model ([`SubmarineParams::hull_length`]), else the cfg's `Length`.
    pub fn section_length(&self) -> f64 {
        self.hull_length
            .filter(|l| l.is_finite() && *l > 0.0)
            .unwrap_or(self.ship.hull.length)
            .max(1.0)
    }

    /// The forward sections' share ([`SubmarineParams::fr_ratio`], a half when the data gives
    /// none or an odd value).
    pub fn forward_share(&self) -> f64 {
        if self.fr_ratio > 0.0 && self.fr_ratio < 1.0 {
            self.fr_ratio
        } else {
            0.5
        }
    }

    /// The share of full the main ballast is ordered to for an ordered keel depth `ordered`
    /// (m): (ordered − surfaced draught) / (1.2 × submerged draught − surfaced draught),
    /// between empty and full (twoteam/diving_spec_two_team.md 2.3 (A); the reading of
    /// twoteam/answers_round6_hull.md r4test2 (A): Class600's 12 m gives (12 − 5.4) /
    /// (1.2 × 14 − 5.4), about 0.58): deep orders fill it, orders not much deeper than the
    /// hull leave it part full, one shallower than the surfaced draught empties it.
    pub fn ballast_share(&self, ordered: f64) -> f64 {
        let (surfaced, submerged) = (self.surfaced_draught(), self.submerged_depth());
        let span = BALLAST_SHARE_SPAN * submerged - surfaced;
        if span <= 0.0 {
            return if ordered > surfaced { 1.0 } else { 0.0 };
        }
        ((ordered - surfaced) / span).clamp(0.0, 1.0)
    }

    /// An order at or shallower than the submerged draught is dropped once the keel's
    /// highest point (the keel depth `keel` less 0.4 of the length times the sine of the
    /// pitch `pitch`, rad, + = bow up) is shallower than the submerged draught: the depth
    /// order no longer steers, the planes go to level, the dive tank back to half and no
    /// depth keeping runs; the main ballast keeps the order's share
    /// (twoteam/diving_spec_two_team.md 1.5 (A), round 4).
    pub fn at_hull_order(&self, ordered: f64, keel: f64, pitch: f64) -> bool {
        let line = self.submerged_depth();
        let highest = keel - HULL_HIGH_POINT * self.ship.hull.length * pitch.sin();
        ordered <= line && highest < line
    }
}

/// The main ballast's ordered share is full at this many times the submerged draught
/// ([`SubmarineParams::ballast_share`]; twoteam/diving_spec_two_team.md 2.3 (A)).
pub const BALLAST_SHARE_SPAN: f64 = 1.2;

/// The keel's highest point lies this share of the length from midships for a pitched
/// hull ([`SubmarineParams::at_hull_order`]; twoteam/diving_spec_two_team.md 1.5 (A)).
pub const HULL_HIGH_POINT: f64 = 0.4;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{handling::SUBMARINE_ASTERN_SPEED, model::SpeedDynamics};

    /// All four astern orders have their own step, and emergency astern drives hardest.
    #[test]
    fn four_astern_orders_emergency_fastest() {
        let t = Telegraph::STOCK;
        let astern = [
            EngineOrder::SlowAstern,
            EngineOrder::HalfAstern,
            EngineOrder::FullAstern,
            EngineOrder::EmergencyAstern,
        ];
        let mut d = SpeedDynamics::new(
            &Propulsion {
                max_speed: 17.0 * KNOT,
                power: 6400.0 * HORSEPOWER,
                rpm: 0.0,
            },
            770_000.0,
        );
        d.astern_speed = SUBMARINE_ASTERN_SPEED;
        let steady = |o: EngineOrder| {
            let mut v = 0.0;
            for _ in 0..20_000 {
                v = d.step(v, t.fraction(o), 0.05);
            }
            v
        };
        let speeds = astern.map(steady);
        for w in speeds.windows(2) {
            assert!(w[1] < w[0] && w[0] < 0.0, "{speeds:?}");
        }
        assert_eq!(t.fraction(EngineOrder::EmergencyAstern), -0.66);
    }
}
