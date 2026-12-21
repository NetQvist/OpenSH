//! The officers' message text and the contact range classes (`Cfg/Contacts.cfg`
//! `[ContactRange]`), read at load. Lines are string ids only: the set's
//! `Menu/en_menu.txt` (ids in [`id`]) over OpenSH's own table (ids in [`own`]); a line no
//! table has is not shown ([`opensh_formats::lines`]).

use opensh_core::angle::compass_degrees;
use opensh_formats::ini::value_part;
use opensh_formats::lines::LineTable;
use opensh_formats::menu::StringTable;
use opensh_formats::text::decode_cp1252;
use opensh_sim::crew::{Compartment, CrewRefusal};
use opensh_sim::damage::BoatSystem;
use opensh_sim::sensors::acoustic::{
    Aspect, ContactClass, RangeClass, SoundContactView, SpeedChange, SpeedClass,
};
use opensh_vfs::Vfs;

/// Range class limits when `Contacts.cfg` is missing (metres: short, medium, long).
pub const DEFAULT_RANGES: [f64; 3] = [1000.0, 3000.0, 20000.0];

/// String ids in the English string table.
pub mod id {
    /// The weather summary format (clouds, precipitation, fog, wind, direction).
    pub const WEATHER_SUMMARY: u32 = 4128;
    /// Fog level names 0..3 (+0 … +3).
    pub const FOG_LEVELS: u32 = 4100;
    /// Cloud level names 0..2 (+0 … +2).
    pub const CLOUD_LEVELS: u32 = 4110;
    /// Precipitation level names 0..2 (+0 … +2).
    pub const PRECIP_LEVELS: u32 = 4120;
    /// Torpedo hit report.
    pub const TORPEDO_IMPACT: u32 = 597;
    /// Dud torpedo report.
    pub const TORPEDO_DUD: u32 = 710;
    /// Torpedo miss report.
    pub const TORPEDO_MISSED: u32 = 711;
    /// "Not enough crew in %s compartment, sir!" (the diesel or electric room).
    pub const CREW_SHORT: u32 = 716;
    /// The breathing air spent, the crew lost ("Can't breathe!"; stock and GWX word it "No
    /// more oxygen!").
    pub const AIR_SPENT: u32 = 1950;
    /// The chief engineer's warning when Flank is ordered with the diesels running, the packs'
    /// diesel overload rule (the menu table's "Diesel Damages" lines; stock has none, so
    /// nothing is shown).
    pub const DIESEL_OVERLOAD_WARNING: u32 = 4893;
    /// Tube fired (tube number).
    pub const FIRING_TUBE: u32 = 650;
    /// Hull hit report.
    pub const HULL_DAMAGED: u32 = 595;
    /// The player's boat lost.
    pub const BOAT_DESTROYED: u32 = 560;
    /// A unit destroyed: enemy, friendly, neutral (+0, +1, +2).
    pub const UNIT_DESTROYED: u32 = 4140;
    /// Range words: Short, Medium, Long (+0, +1, +2).
    pub const RANGE_WORDS: u32 = 801;
    /// Ship sighted (bearing, range word).
    pub const SHIP_SPOTTED: u32 = 810;
    /// Submarine sighted (bearing, range word).
    pub const SUBMARINE_SPOTTED: u32 = 812;
    /// Telegraph echo, stop (+1 … +5: slow, one third, standard, full, flank ahead).
    pub const ALL_STOP: u32 = 1010;
    /// Telegraph echo astern: slow, half, full, emergency (+0 … +3).
    pub const BACK_SLOW: u32 = 1016;
    /// Ordered depth reached (metres).
    pub const CURRENT_DEPTH: u32 = 1029;
    /// Surfacing order echo.
    pub const SURFACE: u32 = 1031;
    /// Periscope depth order echo.
    pub const PERISCOPE_DEPTH: u32 = 1032;
    /// Blow ballast order echo.
    pub const BLOW_BALLAST: u32 = 1034;
    /// Crash dive order echo.
    pub const CRASH_DIVE: u32 = 1035;
    /// New depth order echo (metres).
    pub const NEW_DEPTH: u32 = 4427;
    /// New course order echo (degrees).
    pub const NEW_COURSE: u32 = 4428;
    /// Silent running on.
    pub const RIG_SILENT: u32 = 1003;
    /// Silent running off.
    pub const SECURE_SILENT: u32 = 1004;
    /// Sound contact (class, speed, aspect, bearing, range word).
    pub const SOUND_CONTACT: u32 = 815;
    /// The sound man back on the all-round sweep.
    pub const SWEEPING: u32 = 4900;
    /// Nearest sound contact (type, speed, aspect, bearing, range).
    pub const NEAREST_SOUND_CONTACT: u32 = 4912;
    /// No sound contact.
    pub const NO_SOUND_CONTACT: u32 = 4913;
    /// The sound room's range phrases, short, medium, long (+0 … +2).
    pub const SONAR_RANGES: u32 = 4916;
    /// Tracking a sound contact (type, bearing, change word, aspect; the third word is one
    /// of the change words, not a speed word: twoteam/crew_reports_spec_two_team.md 6.2).
    pub const FOLLOWING_CONTACT: u32 = 4919;
    /// Change words: slowing down, constant speed, increasing speed (+0 … +2).
    pub const CHANGE_WORDS: u32 = 4230;
    /// A tracked contact's new bearing (type, bearing, speed, aspect).
    pub const CONTACT_NOW_ON: u32 = 4920;
    /// A tracked contact lost (type, bearing).
    pub const CONTACT_LOST: u32 = 4921;
    /// Nearest warship sound contact (as 4912).
    pub const NEAREST_WARSHIP_CONTACT: u32 = 4922;
    /// No warship sound contact.
    pub const NO_WARSHIP_CONTACT: u32 = 4923;
    /// Contact class word: warship.
    pub const WARSHIP: u32 = 821;
    /// Contact class word: merchant.
    pub const MERCHANT: u32 = 822;
    /// Aspect word: constant distance.
    pub const CONSTANT_DISTANCE: u32 = 840;
    /// Aspect word: closing.
    pub const CLOSING: u32 = 841;
    /// Aspect word: opening.
    pub const MOVING_AWAY: u32 = 842;
    /// Speed words, stationary to very fast (+0 … +4).
    pub const SPEED_WORDS: u32 = 4240;
    /// The boat is being pinged.
    pub const PINGING: u32 = 598;
    /// Radar contact (bearing, range word).
    pub const RADAR_CONTACT: u32 = 814;
    /// Radar emissions detected.
    pub const RADAR_SIGNALS: u32 = 817;
    /// A decoy launched (the chief).
    pub const DEPLOYING_DECOYS: u32 = 4413;
    /// Diesels to propulsion (+1: to charging; the chief).
    pub const STANDARD_PROPULSION: u32 = 4406;
    /// Target identification begun (the weapons officer).
    pub const IDENTIFYING_TARGET: u32 = 4500;
    /// Nearest visual contact (bearing, range; +1: nothing in sight; the watch officer).
    pub const NEAREST_VISUAL_CONTACT: u32 = 4616;
    /// No decoys aboard.
    pub const DECOYS_NOT_AVAILABLE: u32 = 4414;
    /// Depth charges dropped.
    pub const DEPTH_CHARGES: u32 = 603;
    /// The boat taking damage.
    pub const TAKING_DAMAGE: u32 = 604;
    /// Flooding: some, heavy, critical (+0 … +2).
    pub const FLOODING: u32 = 592;
    /// An item damaged (its name).
    pub const NAMED_DAMAGED: u32 = 633;
    /// An item destroyed (its name).
    pub const NAMED_DESTROYED: u32 = 634;
    /// Flooding in a named place.
    pub const FLOODING_IN: u32 = 635;
    /// An item repaired (its name).
    pub const NAMED_REPAIRED: u32 = 707;
    /// An item back in service whose voice line says "ready".
    pub const NAMED_READY: u32 = 708;
    /// An item back in service whose voice line says "intact".
    pub const NAMED_INTACT: u32 = 709;
    /// Water under the keel in metres (the navigator).
    pub const DEPTH_UNDER_KEEL: u32 = 4705;
    /// Shallow water warning (the navigator's line and voice clip). The data has no line for
    /// touching the bottom; this is the nearest.
    pub const SHALLOW_WATERS: u32 = 4409;
    /// The flooding cannot be stopped.
    pub const FLOODING_UNCONTROLLED: u32 = 4518;
    /// Equipment names by damage slot (`451 + slot`; `damage::EquipmentDef::name_string`).
    pub const EQUIPMENT_NAMES: u32 = 451;
    /// Compartment names in crew compartment id order: Watch Tower, Radio Room, Command
    /// Room, Diesel Engines, Electric Engines, Bow Torpedo, Bow Quarters, Stern Quarters,
    /// Stern Torpedo, Forward Deck, Flak Gun (+0 … +10).
    pub const COMPARTMENT_NAMES: u32 = 636;
    /// The damage-control team's name.
    pub const DAMAGE_CONTROL: u32 = 423;
    /// A tube ready (tube number).
    pub const TUBE_READY: u32 = 659;
    /// Approaching crush depth.
    pub const CRITICAL_DEPTH: u32 = 514;
    /// Flooding states: No Flooding, Leaking, Light, Serious, Critical Flooding (+0 … +4).
    pub const FLOODING_STATES: u32 = 570;
    /// State word: damaged.
    pub const DAMAGED: u32 = 557;
    /// The crew page's title.
    pub const CREW_TITLE: u32 = 2168;
    /// The hull integrity label (percent).
    pub const HULL_INTEGRITY: u32 = 589;
    /// State word: destroyed.
    pub const DESTROYED: u32 = 559;
    /// System name: hydrophone.
    pub const HYDROPHONE: u32 = 455;
    /// System name: active sonar.
    pub const ACTIVE_SONAR: u32 = 480;
    /// System name: the pump.
    pub const MAIN_PUMP: u32 = 458;
    /// System name: bow planes.
    pub const BOW_PLANES: u32 = 466;
    /// System name: stern planes.
    pub const STERN_PLANES: u32 = 470;
    /// System names: bow, stern tubes (+0, +1).
    pub const BOW_TUBES: u32 = 495;
    /// System name: battery.
    pub const BATTERIES: u32 = 1251;
    /// Crew refusal: the compartment is full.
    pub const COMPARTMENT_FULL: u32 = 107;
    /// Crew refusal: the place cannot be reached.
    pub const NOT_ACCESSIBLE: u32 = 399;
    /// Repair refusal: no live man in the damage-control team.
    pub const NO_REPAIR_TEAM: u32 = 504;
    /// Repair refusal: nothing to repair there.
    pub const NO_DAMAGE_TO_REPAIR: u32 = 41;
    /// Crew refusal: the quarters are flooded (+1: a compartment).
    pub const QUARTERS_FLOODED: u32 = 380;
    /// Repair-team refusal: a dead man (+1: a wounded man) assigned to it.
    pub const DEAD_TO_REPAIR_TEAM: u32 = 409;
    /// Crew refusal: the quarters are destroyed (+1: a compartment).
    pub const QUARTERS_DESTROYED: u32 = 415;
    /// Crew refusal: the quarters are full.
    pub const QUARTERS_FULL: u32 = 401;
    /// Crew refusal: nobody free.
    pub const NO_CREW: u32 = 402;
    /// Crew refusal: a move within one compartment.
    pub const SAME_COMPARTMENT: u32 = 403;
    /// Crew refusal: guns in rough sea.
    pub const ROUGH_WATER: u32 = 404;
    /// Crew refusal: a burial while submerged.
    pub const BURY_SUBMERGED: u32 = 405;
    /// Crew refusal: already in the quarters.
    pub const ALREADY_IN_QUARTERS: u32 = 413;
    /// Crew refusal: bridge watch and gun crews together.
    pub const WATCH_AND_GUNS: u32 = 507;
    /// Crew refusal: bridge or guns manned while submerged.
    pub const OUTSIDE_SUBMERGED: u32 = 715;
    /// Crew refusal: no officer at the helm (GWX words it as an unmanned station); the
    /// next five the other posts' (charts, weapon officer, radioman, sound station, watch
    /// officer), [`post_refusal`](super::post_refusal).
    pub const NO_HELMSMAN: u32 = 4970;
    /// The chief engineer: recharge mode ordered submerged ("We have to surface, sir!").
    pub const MUST_SURFACE: u32 = 4408;
    /// The chief engineer: the snorkel ordered without one or too deep.
    pub const SNORKEL_NOT_AVAILABLE: u32 = 4417;
    /// Too deep to launch (4510 is the voiced line's text, not shown).
    pub const TOO_DEEP_TO_LAUNCH: u32 = 4527;
    /// A tube's door opening (tube number; all sets).
    pub const OPENING_TUBE: u32 = 4528;
    /// Tube doors closing (the packs only; GWX names the tube).
    pub const CLOSING_TUBE: u32 = 4529;
    /// Too few men in a named gun room.
    pub const NOT_ENOUGH_CREW_ON: u32 = 647;
    /// Too few men at the flak to work it.
    pub const FLAK_CREW_SHORT: u32 = 661;
    /// A deck-gun order without a deck gun (+1: a flak order without flak).
    pub const NO_DECK_GUN: u32 = 4522;
    /// The sound man: an active-sonar order without one.
    pub const SONAR_OFF: u32 = 4909;
    /// A named gun not manned.
    pub const NOT_ACTIVE: u32 = 655;
    /// The gun rooms' names in the reports, deck gun and flak (+0, +1).
    pub const FORWARD_DECK: u32 = 645;
    /// Aircraft attacking the boat.
    pub const AIRCRAFT_ATTACKING: u32 = 600;
    /// Aircraft sighted (bearing, range word).
    pub const AIRCRAFT_SPOTTED: u32 = 811;
    /// Casualties on deck.
    pub const MEN_DOWN: u32 = 591;
    /// Ammunition used up.
    pub const NO_AMMUNITION: u32 = 654;
    /// Deck gunner's reply: fire at will (1063 the flak gunner's).
    pub const DECK_FIRING_AT_WILL: u32 = 1054;
    /// Deck gunner's reply: hold fire (1064 the flak gunner's).
    pub const DECK_HOLDING_FIRE: u32 = 1055;
    /// Flak gunner's reply: fire at will.
    pub const FLAK_FIRING_AT_WILL: u32 = 1063;
    /// Flak gunner's reply: hold fire.
    pub const FLAK_HOLDING_FIRE: u32 = 1064;
    /// Sea too rough for the deck gun.
    pub const DECK_ROUGH: u32 = 712;
    /// Sea too rough for the flak.
    pub const FLAK_ROUGH: u32 = 713;
    /// A refused move on the weapons page.
    pub const TRANSFER_NOT_POSSIBLE: u32 = 721;
    /// The packs only: a crash dive refused while deck torpedoes come in, with the wait in
    /// minutes (alarm form).
    pub const DIVE_WAIT_ALARM: u32 = 4822;
    /// The packs only: the wait in minutes before a dive.
    pub const DIVE_WAIT: u32 = 4823;
    /// The packs only: a deck torpedo transfer began.
    pub const DECK_RELOADING: u32 = 4819;
    /// The packs only: the deck transfer finished.
    pub const DECK_RELOADED: u32 = 4820;
    /// The packs only: the sea is too rough for a deck transfer.
    pub const DECK_BAD_WEATHER: u32 = 4821;
    /// The packs only: the deck is secured.
    pub const DECK_CAN_DIVE: u32 = 4824;
    /// The packs only: the watch reports the heaviest fog lifting.
    pub const FOG_LIFTING: u32 = 4814;
    /// The packs only: the watch reports the heaviest fog setting in.
    pub const FOG_SIGHTED: u32 = 4818;
    /// The packs only: the tube work goes on after the sea held it.
    pub const RELOAD_RESUMED: u32 = 4826;
    /// The packs only: the sea holds the tube work near the surface.
    pub const RELOAD_HELD_BY_SEA: u32 = 4827;
    /// The packs only: an aircraft's homing torpedo hit the boat.
    pub const HOMING_TORPEDO_HIT: u32 = 4995;
    /// The packs only: the time-compression minimum switched on (+1: off).
    pub const MINIMUM_COMPRESSION_ON: u32 = 4997;
    /// A radio message arrived (the radio man's log line, observed with the `RA:` prefix).
    pub const RADIO_MESSAGE_RECEIVED: u32 = 4191;
    /// The objectives heading (a newly shown objective's log line).
    pub const MISSION_OBJECTIVES: u32 = 2719;
    /// Objective states: Incomplete, Complete, Failed (+0 … +2; the debriefing's words).
    pub const OBJECTIVE_STATES: u32 = 579;
    /// The main objectives completed (the mission accomplished).
    pub const PRIMARY_COMPLETED: u32 = 4215;
}

/// OpenSH's own lines (`opensh-formats/strings/en_opensh.txt`): what only OpenSH reports.
pub mod own {
    /// A torpedo went off early (magnetic pistol).
    pub const TORPEDO_PREMATURE: u32 = 90000;
    /// A torpedo went off under a keel.
    pub const TORPEDO_UNDER_KEEL: u32 = 90001;
    /// A torpedo runs in circles.
    pub const TORPEDO_CIRCLING: u32 = 90002;
    /// The radar warning line (4817's text) growing stronger.
    pub const RADAR_STRONGER: u32 = 90004;
    /// The boat touched a mine.
    pub const MINE_HIT: u32 = 90020;
    /// The boat ran into a net.
    pub const NET_CAUGHT: u32 = 90021;
    /// Survivors in the water.
    pub const SURVIVORS: u32 = 90022;
    /// A star shell in sight.
    pub const STAR_SHELL: u32 = 90023;
    /// A hedgehog salvo near the boat.
    pub const HEDGEHOG: u32 = 90024;
    /// An aircraft shot down.
    pub const AIRCRAFT_SHOT_DOWN: u32 = 90025;
    /// An aircraft's homing torpedo dropped.
    pub const HOMING_TORPEDO: u32 = 90026;
    /// A ship sinking.
    pub const SHIP_SINKING: u32 = 90027;
    /// An active sonar echo (bearing, metres).
    pub const SONAR_ECHO: u32 = 90028;
    /// An enemy torpedo coming in.
    pub const INCOMING_TORPEDO: u32 = 90029;
    /// Smoke on the horizon.
    pub const SMOKE_ON_HORIZON: u32 = 90030;
    /// Deck fittings raised or taken in: aerial up, down, hatches open, shut, flag up, down,
    /// crew on deck, below (+0 … +7).
    pub const FITTINGS: u32 = 90040;
    /// A fitting refused while dived: aerial, hatches, flag, crew (+0 … +3).
    pub const FITTING_REFUSED: u32 = 90048;
    /// A periscope raise refused: too fast, diving, out of action (+0 … +2; the
    /// periscope's name, then the speed limit).
    pub const PERISCOPE_REFUSED: u32 = 90060;
    /// A periscope lowered by a rule, as [`PERISCOPE_REFUSED`] (+0 … +2).
    pub const PERISCOPE_LOWERED: u32 = 90063;
    /// The periscopes' names: attack, observation (+0, +1).
    pub const PERISCOPE_NAMES: u32 = 90066;
    /// The rudder's name.
    pub const RUDDER: u32 = 90080;
    /// The propellers' name.
    pub const PROPELLERS: u32 = 90081;
    /// The mission failed.
    pub const MISSION_FAILED: u32 = 90100;
}

/// Loaded message lines and range classes.
#[derive(Debug, Clone)]
pub struct Messages {
    /// `Menu/en_menu.txt` over OpenSH's own lines.
    lines: LineTable,
    ranges: [f64; 3],
}

impl Default for Messages {
    /// No data: OpenSH's own lines only; default range classes.
    fn default() -> Self {
        Self {
            lines: LineTable::default(),
            ranges: DEFAULT_RANGES,
        }
    }
}

/// `[ContactRange]` Short/Medium/Long of a `Contacts.cfg`.
fn parse_ranges(bytes: &[u8]) -> Option<[f64; 3]> {
    let text = decode_cp1252(bytes);
    let mut in_section = false;
    let mut out = DEFAULT_RANGES;
    let mut found = false;
    for line in text.lines() {
        let line = value_part(line);
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = name.trim().eq_ignore_ascii_case("ContactRange");
        } else if in_section && let Some((key, value)) = line.split_once('=') {
            let slot = ["short", "medium", "long"]
                .iter()
                .position(|k| key.trim().eq_ignore_ascii_case(k));
            if let (Some(slot), Ok(v)) = (slot, value.trim().parse::<f64>()) {
                out[slot] = v;
                found = true;
            }
        }
    }
    found.then_some(out)
}

impl Messages {
    /// Reads the string table of the text language `lang` over OpenSH's own lines
    /// (`opensh_assets::language::load_lines`: a language the set lacks is English) and `Contacts.cfg` from
    /// the data roots (missing files give no lines and default ranges).
    pub fn load(vfs: &Vfs, lang: &str) -> Self {
        let ranges = vfs
            .read("data/Cfg/Contacts.cfg")
            .ok()
            .and_then(|b| parse_ranges(&b))
            .unwrap_or(DEFAULT_RANGES);
        Self {
            lines: opensh_assets::language::load_lines(vfs, lang),
            ranges,
        }
    }

    /// Lines from a string table (tests), every missing line shown as its bare id.
    pub fn from_table(strings: StringTable) -> Self {
        Self {
            lines: LineTable::new(strings, StringTable::default()).showing_ids(),
            ranges: DEFAULT_RANGES,
        }
    }

    /// The same lines, every missing one shown as its bare id `#<id>` (tests, debugging).
    pub fn with_ids_shown(mut self) -> Self {
        self.lines = self.lines.showing_ids();
        self
    }

    /// No data, every missing line shown as its bare id `#<id>` (tests, debugging).
    pub fn showing_ids() -> Self {
        Self::from_table(StringTable::default())
    }

    /// The shown text of line `id`; empty (or `#<id>` when ids are shown) if neither the
    /// set nor OpenSH's own table has it ([`LineTable::text`]).
    pub fn text(&self, id: u32) -> &str {
        self.lines.text(id)
    }

    /// The set (or OpenSH's own table) has line `id` (the packs' own lines are absent from
    /// stock).
    pub fn has(&self, id: u32) -> bool {
        self.lines.has(id)
    }

    /// Line `id` with its format specifiers filled from `args`; empty if the line is
    /// missing and ids are not shown.
    pub fn line(&self, id: u32, args: &[&str]) -> String {
        let t = self.text(id);
        if t.is_empty() {
            String::new()
        } else {
            fill(t, args)
        }
    }

    /// The weather summary (string 4128: a format with the cloud, precipitation and fog
    /// level names, a `|` line break, the wind in m/s and its direction; each set words it
    /// its own way) with the set's level names (strings 4100–4103 fog, 4110–4112 clouds,
    /// 4120–4122 precipitation). The `|` line break becomes a space.
    pub fn weather_summary(
        &self,
        fog: u8,
        clouds: u8,
        precip: u8,
        wind: u32,
        heading: u32,
    ) -> String {
        let line = self.line(
            id::WEATHER_SUMMARY,
            &[
                self.text(id::CLOUD_LEVELS + u32::from(clouds.min(2))),
                self.text(id::PRECIP_LEVELS + u32::from(precip.min(2))),
                self.text(id::FOG_LEVELS + u32::from(fog.min(3))),
                &wind.to_string(),
                &format!("{:3}", heading % 360),
            ],
        );
        line.replace('|', " ")
    }

    /// The line of the time-compression minimum key switching the minimum `on` or off: the
    /// set's own line (4997 on, 4998 off) where it has it, else OpenSH's own line with the
    /// minimum (`minimum`, e.g. 128) and the state word.
    pub fn minimum_compression(&self, on: bool, minimum: u32) -> String {
        use crate::text_ids as tx;
        let data = id::MINIMUM_COMPRESSION_ON + u32::from(!on);
        if self.has(data) {
            return self.text(data).to_string();
        }
        let state = self.text(if on { tx::ON } else { tx::OFF });
        self.line(tx::COMPRESSION_MINIMUM, &[&minimum.to_string(), state])
    }

    /// The range word (short, medium, long) for a range in metres.
    pub fn range_word(&self, metres: f64) -> &str {
        self.range_class_word(self.range_class(metres))
    }

    /// The range class of a first report (a sighting, a radar contact): fixed limits, not
    /// `[ContactRange]` (twoteam/crew_reports_spec_two_team.md 3.3 (A)).
    pub fn first_range_class(&self, metres: f64) -> RangeClass {
        opensh_sim::sensors::acoustic::first_report_class(metres)
    }

    /// The range class of a range in metres by `Contacts.cfg [ContactRange]`: the sound
    /// man's reports on request (twoteam/crew_reports_spec_two_team.md 6.7 (D/A)).
    pub fn range_class(&self, metres: f64) -> RangeClass {
        if metres < self.ranges[0] {
            RangeClass::Short
        } else if metres < self.ranges[1] {
            RangeClass::Medium
        } else {
            RangeClass::Long
        }
    }

    /// The range word of a sound contact's range class.
    pub fn range_class_word(&self, r: RangeClass) -> &str {
        self.text(id::RANGE_WORDS + range_slot(r))
    }

    /// The sound man's report: class, speed, aspect, bearing and range word.
    pub fn sound_contact(&self, c: &SoundContactView) -> String {
        self.line(
            id::SOUND_CONTACT,
            &[
                self.contact_class(c.class),
                self.contact_speed(c.speed),
                self.contact_aspect(c.aspect),
                &bearing_digits(c.bearing),
                self.range_class_word(c.range),
            ],
        )
    }

    /// The contact class word (warship or merchant).
    pub fn contact_class(&self, class: ContactClass) -> &str {
        match class {
            ContactClass::Warship => self.text(id::WARSHIP),
            ContactClass::Merchant => self.text(id::MERCHANT),
        }
    }

    /// The change word of a followed contact's first report (4230 to 4232).
    pub fn contact_change(&self, change: SpeedChange) -> &str {
        self.text(
            id::CHANGE_WORDS
                + match change {
                    SpeedChange::Slowing => 0,
                    SpeedChange::Constant => 1,
                    SpeedChange::Increasing => 2,
                },
        )
    }

    /// The speed words (stationary to very fast).
    pub fn contact_speed(&self, speed: SpeedClass) -> &str {
        let slot = match speed {
            SpeedClass::Stationary => 0,
            SpeedClass::Slow => 1,
            SpeedClass::Medium => 2,
            SpeedClass::Fast => 3,
            SpeedClass::VeryFast => 4,
        };
        self.text(id::SPEED_WORDS + slot)
    }

    /// The aspect word (840–842).
    pub fn contact_aspect(&self, aspect: Aspect) -> &str {
        self.text(match aspect {
            Aspect::Closing => id::CLOSING,
            Aspect::MovingAway => id::MOVING_AWAY,
            Aspect::Constant => id::CONSTANT_DISTANCE,
        })
    }

    /// The sound room's range phrases (strings 4916–4918).
    pub fn sonar_range(&self, r: RangeClass) -> &str {
        self.text(id::SONAR_RANGES + range_slot(r))
    }

    /// A crew compartment's name.
    pub fn compartment(&self, c: Compartment) -> &str {
        match c {
            Compartment::DamageControl => self.text(id::DAMAGE_CONTROL),
            _ => self.text(id::COMPARTMENT_NAMES + c.id() as u32),
        }
    }

    /// The name of a damage zone of the boat (`damage::BOAT_COMPARTMENTS` names), as the
    /// crew compartment it lies in.
    pub fn zone(&self, zone: &str) -> String {
        match zone_compartment(zone) {
            Some(c) => self.compartment(c).to_string(),
            None => zone.to_string(),
        }
    }

    /// A boat system's name; the rudder and the propellers have no data string of their
    /// own (the data names the port and starboard parts): OpenSH's own lines.
    pub fn system(&self, s: BoatSystem) -> &str {
        match s {
            BoatSystem::Hydrophone => self.text(id::HYDROPHONE),
            BoatSystem::Sonar => self.text(id::ACTIVE_SONAR),
            BoatSystem::Diesels => self.compartment(Compartment::DieselEngines),
            BoatSystem::ElectricMotors => self.compartment(Compartment::ElectricEngines),
            BoatSystem::Batteries => self.text(id::BATTERIES),
            BoatSystem::Pumps => self.text(id::MAIN_PUMP),
            BoatSystem::BowPlanes => self.text(id::BOW_PLANES),
            BoatSystem::SternPlanes => self.text(id::STERN_PLANES),
            BoatSystem::Rudder => self.text(own::RUDDER),
            BoatSystem::Propellers => self.text(own::PROPELLERS),
            BoatSystem::BowTubes => self.text(id::BOW_TUBES),
            BoatSystem::SternTubes => self.text(id::BOW_TUBES + 1),
        }
    }

    /// The message of a refused crew order.
    pub fn refusal(&self, r: CrewRefusal) -> String {
        let id = match r {
            CrewRefusal::CompartmentFull => id::COMPARTMENT_FULL,
            CrewRefusal::QuartersFull => id::QUARTERS_FULL,
            CrewRefusal::NoCrewAvailable => id::NO_CREW,
            CrewRefusal::SameCompartment => id::SAME_COMPARTMENT,
            CrewRefusal::AlreadyInQuarters => id::ALREADY_IN_QUARTERS,
            CrewRefusal::Submerged => id::OUTSIDE_SUBMERGED,
            CrewRefusal::RoughWater => id::ROUGH_WATER,
            CrewRefusal::DeckGunRoughSea => id::DECK_ROUGH,
            CrewRefusal::FlakRoughSea => id::FLAK_ROUGH,
            CrewRefusal::WatchAndGuns => id::WATCH_AND_GUNS,
            CrewRefusal::BuryWhileSubmerged => id::BURY_SUBMERGED,
            CrewRefusal::NotAccessible => id::NOT_ACCESSIBLE,
            CrewRefusal::PostEmpty(p) => post_refusal(p),
            CrewRefusal::RechargeSubmerged => id::MUST_SURFACE,
            CrewRefusal::SnorkelNotAvailable => id::SNORKEL_NOT_AVAILABLE,
            CrewRefusal::TooDeepToLaunch => id::TOO_DEEP_TO_LAUNCH,
            CrewRefusal::FlakCrewShort => id::FLAK_CREW_SHORT,
            CrewRefusal::NoDeckGun => id::NO_DECK_GUN,
            CrewRefusal::NoFlakGun => id::NO_DECK_GUN + 1,
            CrewRefusal::SonarOff => id::SONAR_OFF,
            CrewRefusal::NoRepairTeam => id::NO_REPAIR_TEAM,
            CrewRefusal::NoDamageToRepair => id::NO_DAMAGE_TO_REPAIR,
            CrewRefusal::QuartersFlooded => id::QUARTERS_FLOODED,
            CrewRefusal::CompartmentFlooded => id::QUARTERS_FLOODED + 1,
            CrewRefusal::QuartersDestroyed => id::QUARTERS_DESTROYED,
            CrewRefusal::CompartmentDestroyed => id::QUARTERS_DESTROYED + 1,
            CrewRefusal::DeadToRepairTeam => id::DEAD_TO_REPAIR_TEAM,
            CrewRefusal::WoundedToRepairTeam => id::DEAD_TO_REPAIR_TEAM + 1,
            // A crash dive refused in shallow water: the watch officer's "We're in shallow
            // waters, sir!" (twoteam/diving_spec_two_team.md 4.6 (A); was the depth under the
            // keel, 4705).
            CrewRefusal::ShallowCrashDive { .. } => id::SHALLOW_WATERS,
            // The gun rooms' reports (the observer, 2026-12-13, screenshot).
            CrewRefusal::DeckGunNotCrewed => {
                let room = self.text(id::FORWARD_DECK);
                return self.line(id::NOT_ENOUGH_CREW_ON, &[room]);
            }
            CrewRefusal::FlakNotActive => {
                let gun = self.text(id::FORWARD_DECK + 1);
                return self.line(id::NOT_ACTIVE, &[gun]);
            }
        };
        self.text(id).to_string()
    }

    /// The flooding state word of a compartment.
    pub fn flooding_state(&self, level: FloodLevel) -> &str {
        self.text(id::FLOODING_STATES + level as u32)
    }
}

/// The line of a post's man missing (strings 4970–4975, one per post: helm, charts,
/// weapon officer, radioman, sound station, watch officer; the observer, 2026-12-14: each
/// post its matching line).
pub fn post_refusal(post: opensh_sim::crew::Post) -> u32 {
    use opensh_sim::crew::Post;
    id::NO_HELMSMAN
        + match post {
            Post::Helm => 0,
            Post::Navigation => 1,
            Post::Weapons => 2,
            Post::Radio => 3,
            Post::Sonar => 4,
            Post::Watch => 5,
        }
}

/// The slot of a range class in the data's three-word lists.
fn range_slot(r: RangeClass) -> u32 {
    match r {
        RangeClass::Short => 0,
        RangeClass::Medium => 1,
        RangeClass::Long => 2,
    }
}

/// Flooding states of a compartment, as the data's status words name them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FloodLevel {
    /// Dry and tight.
    #[default]
    None,
    /// Water coming in, little in the compartment yet.
    Leaking,
    /// Up to a third of the floodable volume.
    Light,
    /// Up to two thirds.
    Serious,
    /// More.
    Critical,
}

impl FloodLevel {
    /// The state of a compartment from its water share and leak flag. *(Thresholds are
    /// ours: thirds of the floodable volume; "Leaking" below 2 %.)*
    pub fn of(flooding: f64, leaking: bool) -> Self {
        if flooding > 2.0 / 3.0 {
            Self::Critical
        } else if flooding > 1.0 / 3.0 {
            Self::Serious
        } else if flooding > 0.02 {
            Self::Light
        } else if leaking || flooding > 0.0 {
            Self::Leaking
        } else {
            Self::None
        }
    }
}

/// The crew compartment a damage zone of the boat lies in (`damage::BOAT_COMPARTMENTS`
/// and the zones outside the pressure hull, `damage::OUTER_ZONES`).
pub fn zone_compartment(zone: &str) -> Option<Compartment> {
    Some(match zone {
        "TowerWatch" => Compartment::Bridge,
        "DeckGun" => Compartment::DeckGun,
        "Flak" => Compartment::Flak,
        "TorpedoRoomStern" => Compartment::SternTorpedo,
        "ElectricEngineRoom" => Compartment::ElectricEngines,
        "DieselEngineRoom" => Compartment::DieselEngines,
        "Quarters2" => Compartment::SternQuarters,
        "CommandRoom" => Compartment::CommandRoom,
        "CommunicationsRoom" => Compartment::RadioRoom,
        "Quarters1" => Compartment::BowQuarters,
        "TorpedoRoomFront" => Compartment::BowTorpedo,
        _ => return None,
    })
}

/// A compass bearing (radians) as three digits ("014").
pub fn bearing_digits(bearing: f64) -> String {
    format!("{:03}", compass_degrees(bearing).round() as u32 % 360)
}

/// The set's line naming engine order `t` (the telegraph echo, [`id::ALL_STOP`] and
/// [`id::BACK_SLOW`]).
pub fn telegraph_id(t: opensh_sim::EngineOrder) -> u32 {
    use opensh_sim::EngineOrder as E;
    match t {
        E::Stop => id::ALL_STOP,
        E::Slow => id::ALL_STOP + 1,
        E::OneThird => id::ALL_STOP + 2,
        E::Standard => id::ALL_STOP + 3,
        E::Full => id::ALL_STOP + 4,
        E::Flank => id::ALL_STOP + 5,
        E::SlowAstern => id::BACK_SLOW,
        E::HalfAstern => id::BACK_SLOW + 1,
        E::FullAstern => id::BACK_SLOW + 2,
        E::EmergencyAstern => id::BACK_SLOW + 3,
    }
}

/// Replaces `%d`, `%03d`, `%s`, `%.0f`-style specifiers with `args` in order.
pub fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut chars = template.chars().peekable();
    let mut next = args.iter();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        // A `%` not starting a specifier (`50 %`, end of text) is literal.
        if !chars
            .peek()
            .is_some_and(|n| n.is_ascii_alphanumeric() || matches!(n, '.' | '-' | '%'))
        {
            out.push('%');
            continue;
        }
        let mut spec = String::new();
        while let Some(&n) = chars.peek() {
            chars.next();
            if n.is_ascii_alphabetic() {
                let arg = next.next().copied().unwrap_or("");
                // Zero padding: `%03d`, `%03.0f` (width before the precision).
                let width = spec
                    .strip_prefix('0')
                    .and_then(|w| w.split('.').next())
                    .and_then(|w| w.parse::<usize>().ok())
                    .unwrap_or(0);
                for _ in arg.len()..width {
                    out.push('0');
                }
                out.push_str(arg);
                break;
            }
            if n == '%' {
                out.push('%');
                break;
            }
            spec.push(n);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_specifiers() {
        assert_eq!(
            fill("Ship at %03d, %s range", &["5", "short"]),
            "Ship at 005, short range"
        );
        assert_eq!(fill("Depth %.0f m", &["10"]), "Depth 10 m");
        assert_eq!(fill("Course %03.0f", &["5"]), "Course 005");
        assert_eq!(fill("Battery %d%%", &["50"]), "Battery 50%");
        assert_eq!(fill("HULL %s %", &["80"]), "HULL 80 %");
    }

    /// A value with the authors' argument comment after `;` (the form of the hydrophone
    /// lines 4919–4921) shows and fills without it; a line no table has shows its id here.
    #[test]
    fn strips_value_comments() {
        let m = Messages::from_table(StringTable::parse(
            b"[STRINGS]\r\n4919=Tracking %s! Bearing %03.0f! %s! %s;   type,bearing,speed,aspect\r\n",
        ));
        assert_eq!(
            m.line(4919, &["Warship", "014", "Fast", "closing"]),
            "Tracking Warship! Bearing 014! Fast! closing"
        );
        assert_eq!(m.text(4920), "#4920");
        assert!(m.has(own::MINE_HIT), "OpenSH's own line");
    }

    /// The minimum key's line is the set's own (4997 on, 4998 off) where it has it, else
    /// OpenSH's own line with the minimum and the state word.
    #[test]
    fn the_minimum_compression_line_is_the_sets_where_it_has_one() {
        let packs = Messages::from_table(StringTable::parse(
            b"[STRINGS]\r\n4997=minimum on\r\n4998=minimum off\r\n",
        ));
        assert_eq!(packs.minimum_compression(true, 128), "minimum on");
        assert_eq!(packs.minimum_compression(false, 128), "minimum off");
        let stock = Messages::from_table(StringTable::default());
        let on = stock.minimum_compression(true, 128);
        let off = stock.minimum_compression(false, 128);
        assert!(on.contains("128") && !on.starts_with('#'), "{on}");
        assert_ne!(on, off);
        assert_eq!(
            off,
            stock.line(
                crate::text_ids::COMPRESSION_MINIMUM,
                &["128", stock.text(crate::text_ids::OFF)]
            )
        );
    }

    #[test]
    fn parses_tables() {
        let m = Messages::from_table(StringTable::parse(
            b"[STRINGS]\r\nMaxStrings=5\r\n;c\r\n7=Hi there \r\n8=\r\n802=Mid\r\n",
        ));
        assert_eq!(m.text(7), "Hi there");
        assert!(m.has(8));
        let r = parse_ranges(b"[ContactRange]\nShort=500 ;x\nMedium=2000\nLong=9000\n").unwrap();
        assert_eq!(r, [500.0, 2000.0, 9000.0]);
        let msgs = Messages { ranges: r, ..m };
        assert_eq!(msgs.range_word(1500.0), "Mid");
        // A first report ignores `[ContactRange]` (fixed 1 / 3 km), a request follows it.
        assert_eq!(msgs.first_range_class(2500.0), RangeClass::Medium);
        assert_eq!(msgs.range_class(2500.0), RangeClass::Long);
        assert_eq!(Messages::showing_ids().range_word(25000.0), "#803");
    }
}
