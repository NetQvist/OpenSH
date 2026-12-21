//! Air cover: the carriers at sea, the bases' squadrons, and one air session as a pure
//! function of the bases, the targets, the strike probabilities and the light.

use super::*;

/// Ship types that are carriers: the cfg `UnitType` of escort carriers (8) and carriers
/// (9) (*data*: the roster's type names; the carriers' cfgs carry `[AirGroup N]` lists).
pub const CARRIER_TYPES: [i32; 2] = [8, 9];
/// Aircraft a catapult ship carries: a ship class whose every dated `[AirGroup N]` list
/// holds this many aircraft in all is a CAM ship (*ours*: no carrier carries one aircraft;
/// the data's CAM classes list one fighter or flying boat).
pub const CAM_AIRCRAFT: u32 = 1;
/// Session keys of carriers start here (land bases count from 0), so a carrier's launch
/// key and rolls never meet a land base's.
pub const CARRIER_KEY: u32 = 1 << 24;

/// A carrier at sea in the tactical bubble, as an air base for the sessions
/// ([`AirPatrols::update_with_carriers`]).
#[derive(Debug, Clone, PartialEq)]
pub struct CarrierAtSea {
    /// The simulation's unit number (`UnitId.0`): the aircraft's home to recover on.
    pub unit: u32,
    /// Unit name.
    pub name: String,
    /// Class (`ClassName`).
    pub class: String,
    /// Country folder.
    pub origin: String,
    /// Side code (1 Allies, 2 Axis, 0 neutral).
    pub side: i64,
    /// Where it is now (map metres).
    pub position: WorldPos,
    /// Crew rating 0..4 (the base rating).
    pub rating: i64,
}

/// The air cover of a campaign: bases, aircraft types and the strike settings.
#[derive(Debug, Clone, Default)]
pub struct AirCover {
    /// Air bases (layer order).
    pub bases: Vec<AirBase>,
    /// Carriers' dated squadron lists by lower-case class name (`data/Sea/*/*.cfg` of
    /// [`CARRIER_TYPES`] with `[AirGroup N]` lists, and the CAM ships of any type,
    /// [`is_cam`]; *data*). A CAM ship launches one aircraft per mission, which does not
    /// land on her ([`AirCover::is_cam_ship`], [`AirPatrols::cam_spent`]).
    pub carriers: BTreeMap<String, Vec<AirGroupList>>,
    /// Aircraft types by lower-case class name.
    pub types: BTreeMap<String, AirType>,
    /// `AirStrike.cfg`.
    pub settings: AirStrikeSettings,
    /// The naval bases (`Type` 407) of the layers: a raid at a target whose side has one
    /// near the player's boat is big ([`AirCover::naval_base_near`]).
    pub naval_bases: Vec<AirBase>,
    /// Cruise speed (m/s) of each aircraft class by lower-case name.
    pub cruise: BTreeMap<String, f64>,
    /// The cfg loadouts (`[Loadout N] Name`, `Type`) of each aircraft class by lower-case
    /// name (*data*): a strike's loadout by its target's kind ([`AirCover::loadout_for`]).
    pub loadouts: BTreeMap<String, Vec<LoadoutEntry>>,
    pub(super) sides: Option<crate::roster::Roster>,
}

impl AirCover {
    /// Reads the bases of the campaign's layers, their classes' squadron lists
    /// (`data/Land/*/*.cfg`), the aircraft classes they name and `AirStrike.cfg`.
    pub fn load(vfs: &Vfs, campaign: &Campaign) -> Self {
        let mut lists: BTreeMap<String, Vec<AirGroupList>> = BTreeMap::new();
        for e in vfs.files_in("data/Land") {
            if e.extension() != "cfg" {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let ini = Ini::parse(&bytes, Comments::Inline);
            let Some(class) = ini.get("Unit", "ClassName") else {
                continue;
            };
            let groups = parse_air_groups(&bytes);
            if !groups.is_empty() {
                lists.insert(class.trim().to_ascii_lowercase(), groups);
            }
        }
        let mut carriers: BTreeMap<String, Vec<AirGroupList>> = BTreeMap::new();
        for e in vfs.files_in("data/Sea") {
            if e.extension() != "cfg" || e.path.split('/').count() != 4 {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let ini = Ini::parse(&bytes, Comments::Inline);
            let (Some(class), Some(kind)) = (
                ini.get("Unit", "ClassName"),
                ini.section("Unit").and_then(|s| s.get_f64("UnitType")),
            ) else {
                continue;
            };
            let groups = parse_air_groups(&bytes);
            let cam = is_cam(&groups);
            if groups.is_empty() || !(cam || CARRIER_TYPES.contains(&(kind as i32))) {
                continue;
            }
            carriers.insert(class.trim().to_ascii_lowercase(), groups);
        }
        let mut bases = Vec::new();
        for g in campaign.land_groups().chain(campaign.scripted_groups()) {
            for su in &g.units {
                let u = &su.unit;
                if u.type_code != AIR_BASE_TYPE {
                    continue;
                }
                bases.push(AirBase {
                    name: u.name.clone(),
                    class: u.class.clone(),
                    origin: u.origin.clone(),
                    file_side: u.side,
                    position: WorldPos::from_mission(u.long, u.lat, 0.0),
                    rating: u.crew_rating,
                    window: su.extras.window,
                    groups: lists
                        .get(&u.class.trim().to_ascii_lowercase())
                        .cloned()
                        .unwrap_or_default(),
                });
            }
        }
        let naval_bases: Vec<AirBase> = campaign
            .land_groups()
            .chain(campaign.scripted_groups())
            .flat_map(|g| g.units.iter())
            .filter(|su| su.unit.type_code == crate::career::NAVAL_BASE_TYPE)
            .map(|su| AirBase {
                name: su.unit.name.clone(),
                class: su.unit.class.clone(),
                origin: su.unit.origin.clone(),
                file_side: su.unit.side,
                position: WorldPos::from_mission(su.unit.long, su.unit.lat, 0.0),
                rating: su.unit.crew_rating,
                window: su.extras.window,
                groups: Vec::new(),
            })
            .collect();
        let mut cruise = BTreeMap::new();
        let mut loadouts = BTreeMap::new();
        let catalog = UnitCatalog::build(vfs);
        let mut types = BTreeMap::new();
        let all_groups = bases
            .iter()
            .flat_map(|b| b.groups.iter())
            .chain(carriers.values().flatten());
        {
            for g in all_groups {
                for s in &g.squadrons {
                    let key = s.class.to_ascii_lowercase();
                    if types.contains_key(&key) {
                        continue;
                    }
                    let Ok(c) = catalog.load(vfs, &s.class) else {
                        tracing::debug!(class = %s.class, "squadron class not loaded");
                        continue;
                    };
                    if let ClassParams::Aircraft(p) = &c.params {
                        let entries = catalog
                            .resolve(vfs, &s.class)
                            .and_then(|e| vfs.read(&e.cfg).ok())
                            .map(|b| parse_loadouts(&b))
                            .unwrap_or_default();
                        loadouts.insert(key.clone(), entries);
                        cruise.insert(key.clone(), p.cruise_speed);
                        types.insert(
                            key,
                            AirType {
                                class: s.class.clone(),
                                unit_type: p.unit_type,
                                radius_m: p.radius,
                                anti_submarine: p
                                    .asw_loadout()
                                    .is_some_and(|l| !l.stores.is_empty()),
                                anti_ship_loadout: p.anti_ship_loadout().map(|l| l.name.clone()),
                            },
                        );
                    }
                }
            }
        }
        tracing::info!(
            bases = bases.len(),
            carriers = carriers.len(),
            cam_ships = carriers.values().filter(|g| is_cam(g)).count(),
            types = types.len(),
            "air cover loaded"
        );
        Self {
            bases,
            carriers,
            types,
            settings: AirStrikeSettings::load(vfs),
            naval_bases,
            cruise,
            loadouts,
            sides: Some(campaign.roster().clone()),
        }
    }

    /// True if ships of class `class` are carriers with squadrons (CAM ships among them).
    pub fn is_carrier(&self, class: &str) -> bool {
        self.carriers
            .contains_key(&class.trim().to_ascii_lowercase())
    }

    /// True if ships of class `class` are CAM ships: carriers whose air groups make them
    /// so ([`is_cam`]).
    pub fn is_cam_ship(&self, class: &str) -> bool {
        self.carriers
            .get(&class.trim().to_ascii_lowercase())
            .is_some_and(|g| is_cam(g))
    }

    /// A carrier at sea as an air base: its class's squadron lists, always in being, at
    /// its present place (`None` for a class that is no carrier).
    pub fn carrier_base(&self, c: &CarrierAtSea) -> Option<AirBase> {
        let groups = self.carriers.get(&c.class.trim().to_ascii_lowercase())?;
        Some(AirBase {
            name: c.name.clone(),
            class: c.class.clone(),
            origin: c.origin.clone(),
            file_side: c.side,
            position: c.position,
            rating: c.rating,
            window: Window {
                entry: CampaignTime(i64::MIN),
                exit: CampaignTime(i64::MAX),
            },
            groups: groups.clone(),
        })
    }

    /// Cruise speed (m/s) of aircraft class `class`; 0 if unknown.
    pub fn cruise_ms(&self, class: &str) -> f64 {
        self.cruise
            .get(&class.to_ascii_lowercase())
            .copied()
            .unwrap_or(0.0)
    }

    /// True if a naval base (`Type` 407) of `side` on `date`, in place at `t`, lies within
    /// [`NAVAL_RAID_RADIUS_M`] of the player's boat at `player_at`: a raid at a target of
    /// that side is 8–12 aircraft ([`large_target::raid_size`]; *reference*: the distance is
    /// the base's from the player's boat, as every other distance of the session).
    pub fn naval_base_near(
        &self,
        player_at: WorldPos,
        side: i64,
        date: u32,
        t: CampaignTime,
    ) -> bool {
        side != 0
            && self.naval_bases.iter().any(|b| {
                self.side_of(b, date) == side
                    && b.window.contains(t)
                    && b.position.distance(player_at) <= NAVAL_RAID_RADIUS_M
            })
    }

    /// The side of a base on `date` (`DefSide.cfg`, else the file's).
    pub fn side_of(&self, base: &AirBase, date: u32) -> i64 {
        self.sides
            .as_ref()
            .and_then(|r| r.side_of(&base.origin, date))
            .unwrap_or(base.file_side)
    }

    /// Every squadron of a base on `date` whose aircraft reach `distance_m` (their radius of
    /// action at least the distance), with its aircraft count: the squadrons a session may
    /// send (*reference*: every class in range, not only those with an anti-submarine
    /// loadout).
    pub fn strikers(&self, base: &AirBase, date: u32, distance_m: f64) -> Vec<(&AirType, u32)> {
        base.squadrons_on(date)
            .iter()
            .filter_map(|s| {
                let t = self.types.get(&s.class.to_ascii_lowercase())?;
                (t.radius_m >= distance_m).then_some((t, s.count))
            })
            .collect()
    }

    /// Whether aircraft class `class` of a base of `origin` may fly at night in `year`: its
    /// roster class's `AppearanceDate` year is not later (*reference*; *data*: the roster
    /// class; a class the roster lacks may).
    pub fn flies_at_night(&self, origin: &str, class: &str, year: u32) -> bool {
        self.sides
            .as_ref()
            .and_then(|r| r.class(origin, class))
            .is_none_or(|c| c.appearance / 10_000 <= year)
    }

    /// The loadout aircraft class `class` takes against a target of `kind`: the first of
    /// its cfg loadouts of the kind the target asks for ([`loadout_kind_for`]), else its
    /// first general one ([`LOADOUT_GENERAL`]); `None` when it has neither (the class's own
    /// default, `opensh_sim::air`).
    pub fn loadout_for(&self, class: &str, kind: TargetKind) -> Option<String> {
        let entries = self.loadouts.get(&class.to_ascii_lowercase())?;
        let want = loadout_kind_for(kind);
        entries
            .iter()
            .find(|l| l.kind == want)
            .or_else(|| entries.iter().find(|l| l.kind == LOADOUT_GENERAL))
            .map(|l| l.name.clone())
    }

    /// Each side's share of the session's candidate bases (index 0 neutral, 1 Allies,
    /// 2 Axis): the bases and carriers in place whose distance from the player's boat is
    /// under `Maximum Aircraft Range`, counted by side over all of them (*reference*).
    pub fn side_shares(&self, input: &SessionInput) -> [f64; 3] {
        let mut count = [0usize; 3];
        for b in input.bases.iter().filter(|b| self.candidate(b.base, input)) {
            count[self.side_of(b.base, input.date).clamp(0, 2) as usize] += 1;
        }
        let total = count.iter().sum::<usize>().max(1) as f64;
        count.map(|n| n as f64 / total)
    }

    fn candidate(&self, base: &AirBase, input: &SessionInput) -> bool {
        base.window.contains(input.t)
            && base.position.distance(input.player_at) < self.settings.max_range_m
    }

    /// The score of one base against one target in a session (*reference*), with `share`
    /// the base side's share ([`Self::side_shares`]). The squadrons that qualify are those
    /// whose aircraft reach the target (radius r ≥ the 3D distance d, d within `Maximum
    /// Aircraft Range`); at night (light under [`NIGHT_LIGHT`]) only classes that fly at
    /// night ([`Self::flies_at_night`]). Sum A = Σ aircraft × base rating modifier ×
    /// (10 km / r)²; sum B = Σ (1 + (r − d) / r); chance = A × B × the strike probability (the
    /// raw percentage, [`SessionInput::percent_against`]) × `share`, × `Night Modifier` at
    /// night and × [`SessionInput::scale`]. A base of no war side, or one of the target's
    /// own side, scores nothing.
    pub fn pair_score(
        &self,
        base: &AirBase,
        target: &AirTarget,
        input: &SessionInput,
        share: f64,
    ) -> PairScore<'_> {
        let d = base.position.distance(target.at);
        let mut score = PairScore {
            distance_m: d,
            sum_a: 0.0,
            sum_b: 0.0,
            chance: 0.0,
            squadrons: Vec::new(),
        };
        let side = self.side_of(base, input.date);
        if !matches!(side, 1 | 2) || target.side != enemy_of(side) || d > self.settings.max_range_m
        {
            return score;
        }
        let night = input.night();
        let year = input.date / 10_000;
        let rating = self.settings.rating_modifier(base.rating);
        score.squadrons = self
            .strikers(base, input.date, d)
            .into_iter()
            .filter(|(t, _)| t.radius_m > 0.0)
            .filter(|(t, _)| !night || self.flies_at_night(&base.origin, &t.class, year))
            .collect();
        for (t, n) in &score.squadrons {
            let r = t.radius_m;
            score.sum_a += f64::from(*n) * rating * (DETECTION_RADIUS / r).powi(2);
            score.sum_b += 1.0 + (r - d) / r;
        }
        let night_factor = if night { self.settings.night } else { 1.0 };
        score.chance = score.sum_a
            * score.sum_b
            * input.percent_against(target.side)
            * share
            * night_factor
            * input.scale;
        score
    }

    /// One air session over a target list: every candidate base ([`Self::side_shares`])
    /// against every target of the opposing side ([`Self::pair_score`]) draws once against
    /// its chance; on success a squadron is drawn evenly among those that qualified, the raid
    /// size by [`large_target::raid_size`], the loadout by the target's kind
    /// ([`Self::loadout_for`]) and a search point in the 10 km around the target. Pure:
    /// `draw(base key, target key, n)` gives the pair's `n`-th uniform draw in `[0, 1)`
    /// (0 the launch, 1 the squadron, 2 the size, 3 and 4 the search point). Strikes in
    /// base order, then target order.
    pub fn air_session(
        &self,
        input: &SessionInput,
        draw: impl Fn(u32, u32, u64) -> f64,
    ) -> Vec<Strike> {
        let shares = self.side_shares(input);
        let mut out = Vec::new();
        for (bi, b) in input.bases.iter().enumerate() {
            if !self.candidate(b.base, input) {
                continue;
            }
            let side = self.side_of(b.base, input.date);
            let share = shares[side.clamp(0, 2) as usize];
            for (ti, target) in input.targets.iter().enumerate() {
                let score = self.pair_score(b.base, target, input, share);
                if score.squadrons.is_empty() || score.chance <= 0.0 {
                    continue;
                }
                let u = |n| draw(b.key, target.key, n);
                if u(0) >= score.chance {
                    continue;
                }
                let k =
                    ((u(1) * score.squadrons.len() as f64) as usize).min(score.squadrons.len() - 1);
                let (ty, available) = score.squadrons[k];
                let raid = large_target::Raid {
                    group: target.group,
                    radius_m: ty.radius_m,
                    distance_m: score.distance_m,
                    rating: self.settings.rating_modifier(b.base.rating),
                    squadron: available,
                    near_naval_base: self.naval_base_near(
                        input.player_at,
                        target.side,
                        input.date,
                        input.t,
                    ),
                    night: input.night().then_some(self.settings.night),
                };
                let radius = DETECTION_RADIUS * u(3).sqrt();
                let angle = std::f64::consts::TAU * u(4);
                let [e, n, _] = target.at.to_mission();
                out.push(Strike {
                    base: bi,
                    target: ti,
                    side,
                    chance: score.chance,
                    class: ty.class.clone(),
                    unit_type: ty.unit_type,
                    count: large_target::raid_size(&raid, u(2)),
                    loadout: self.loadout_for(&ty.class, target.kind),
                    search_at: WorldPos::from_mission(
                        e + radius * angle.sin(),
                        n + radius * angle.cos(),
                        0.0,
                    ),
                });
            }
        }
        out
    }
}

/// Whether a ship class's dated air groups make it a CAM ship: it has some, and each holds
/// [`CAM_AIRCRAFT`] aircraft in all, whatever the class's `UnitType` (a catapult merchant
/// may be typed as an escort carrier so that it launches at all).
pub fn is_cam(groups: &[AirGroupList]) -> bool {
    !groups.is_empty()
        && groups
            .iter()
            .all(|g| g.squadrons.iter().map(|s| s.count).sum::<u32>() == CAM_AIRCRAFT)
}

/// The loadout kind a target asks for (*reference*: by the target's kind): a submarine the
/// anti-submarine kind, a ship of [`HEAVY_TARGET_TYPES`] the heavy kind, anything else the
/// general kind.
pub fn loadout_kind_for(kind: TargetKind) -> i64 {
    match kind {
        TargetKind::Submarine => LOADOUT_ANTI_SUBMARINE,
        TargetKind::Ship(t) if HEAVY_TARGET_TYPES.contains(&t) => LOADOUT_HEAVY,
        TargetKind::Ship(_) => LOADOUT_GENERAL,
    }
}

/// The light (0..1, the sky's own sunlight) under which a session counts as night: its
/// chance and raid size take `Night Modifier` and only classes that fly at night go
/// (*reference*; the measure `opensh_sim::sensors::daylight::night_light` gives).
pub const NIGHT_LIGHT: f64 = 0.21;
/// Units within this distance of the player's boat are the sessions' targets besides her
/// (m; *reference*).
pub const TARGET_RADIUS_M: f64 = 10_000.0;
/// [`AirTarget::key`] of the player's boat.
pub const PLAYER_TARGET: u32 = u32::MAX;
/// [`AirTarget::key`] of the ships of the player's last contact report
/// ([`AirSessionOptions::report_strikes`]).
pub const REPORTED_TARGET: u32 = u32::MAX - 1;

/// What a target is, for the loadout the aircraft take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    /// A submarine: the player's boat or another boat.
    Submarine,
    /// A surface ship of cfg `UnitType` (−1 unknown).
    Ship(i32),
}

/// A target of the air sessions: the player's boat, or a single unit or a group's leader
/// within [`TARGET_RADIUS_M`] of her, of either side.
#[derive(Debug, Clone, PartialEq)]
pub struct AirTarget {
    /// Identity for the session's draws and the launch's name: the simulation's unit
    /// number; the player's boat [`PLAYER_TARGET`].
    pub key: u32,
    /// Where it is (map metres).
    pub at: WorldPos,
    /// Side code (1 Allies, 2 Axis, 0 neutral: never struck).
    pub side: i64,
    /// What it is.
    pub kind: TargetKind,
    /// Units in its group (1 for a single unit).
    pub group: u32,
}

impl AirTarget {
    /// The player's boat at `at`, of `side`: a single submarine.
    pub fn boat(at: WorldPos, side: i64) -> Self {
        Self {
            key: PLAYER_TARGET,
            at,
            side,
            kind: TargetKind::Submarine,
            group: 1,
        }
    }
}

/// A base taking part in a session: a land base or a carrier at sea.
#[derive(Debug, Clone, Copy)]
pub struct SessionBase<'a> {
    /// Identity for the draws and the launch's key (land bases their layer index, carriers
    /// [`CARRIER_KEY`] + the unit number).
    pub key: u32,
    /// The base.
    pub base: &'a AirBase,
    /// The carrier's simulation unit number, for a carrier.
    pub carrier: Option<u32>,
}

/// Everything one air session reads besides the air cover.
#[derive(Debug, Clone, Copy)]
pub struct SessionInput<'a> {
    /// The session's time and its date (`YYYYMMDD`).
    pub t: CampaignTime,
    /// `t.date_code()`.
    pub date: u32,
    /// The player's boat: the base list and the naval-base rule measure from her.
    pub player_at: WorldPos,
    /// The player's side (1 Allies, 2 Axis).
    pub player_side: i64,
    /// The current strike probability (percent) of the bases of each side (index 0 neutral,
    /// 1 Allies, 2 Axis): the default plus the increases ([`AirPatrols::percent`]).
    pub percent: [f64; 3],
    /// The default strike probability (percent): the floor for a target of no war side.
    pub default_percent: f64,
    /// The light at the boat (0..1, [`NIGHT_LIGHT`]).
    pub light: f64,
    /// A factor on every chance: 1, or the weather's ([`AirSessionOptions::weather`]).
    pub scale: f64,
    /// The bases and carriers.
    pub bases: &'a [SessionBase<'a>],
    /// The targets.
    pub targets: &'a [AirTarget],
}

impl SessionInput<'_> {
    /// Whether the session is at night ([`NIGHT_LIGHT`]).
    pub fn night(&self) -> bool {
        self.light < NIGHT_LIGHT
    }

    /// The strike probability against a target of `side` (*reference*): a target of the
    /// player's side takes the probability against the player's side (raised by his radio
    /// messages and his detection), one of the other side the player's side's own (raised by
    /// his contact reports), any other the default.
    pub fn percent_against(&self, side: i64) -> f64 {
        let player = self.player_side;
        if !matches!(player, 1 | 2) {
            self.default_percent
        } else if side == player {
            self.percent[enemy_of(player) as usize]
        } else if side == enemy_of(player) {
            self.percent[player as usize]
        } else {
            self.default_percent
        }
    }
}

/// The score of a base against a target ([`AirCover::pair_score`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PairScore<'a> {
    /// 3D distance from the base to the target (m).
    pub distance_m: f64,
    /// Sum A.
    pub sum_a: f64,
    /// Sum B.
    pub sum_b: f64,
    /// The chance the pair's draw is made against (may exceed 1: a sure launch).
    pub chance: f64,
    /// The squadrons that qualified, with their aircraft counts.
    pub squadrons: Vec<(&'a AirType, u32)>,
}

/// A strike a session decided ([`AirCover::air_session`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Strike {
    /// Index into [`SessionInput::bases`].
    pub base: usize,
    /// Index into [`SessionInput::targets`].
    pub target: usize,
    /// The base's side.
    pub side: i64,
    /// The chance drawn against.
    pub chance: f64,
    /// Aircraft class.
    pub class: String,
    /// Its cfg `UnitType`.
    pub unit_type: i32,
    /// Aircraft in the raid.
    pub count: u32,
    /// The loadout by the target's kind (`None`: the class's default).
    pub loadout: Option<String>,
    /// Where the raid heads: a point within 10 km of the target.
    pub search_at: WorldPos,
}

/// The other side of a war side (1 Allies, 2 Axis); 0 stays 0.
pub(super) fn enemy_of(side: i64) -> i64 {
    match side {
        1 => 2,
        2 => 1,
        _ => 0,
    }
}

/// Whether it is night at a place and time (sun more than 6° below the horizon: nautical
/// twilight and darker, when aircraft could not see a boat by eye; OpenSH choice).
pub fn is_night(t: CampaignTime, at: GeoPos) -> bool {
    let (y, mo, d, h, mi) = t.ymd_hm();
    let Some(utc) = UtcDateTime::new(y, mo as u8, d as u8, h as u8, mi as u8, 0.0) else {
        return false;
    };
    let sky = sky_state(
        utc.julian_day(),
        &Observer::sea_level(at.lat, at.lon),
        Refraction::Standard,
    );
    matches!(
        sky.day_phase,
        DayPhase::Night | DayPhase::AstronomicalTwilight | DayPhase::NauticalTwilight
    )
}
