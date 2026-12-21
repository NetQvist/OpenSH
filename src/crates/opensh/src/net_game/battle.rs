//! The battle: the multiplayer missions of the data, the
//! host's building of the battle from the session (a multiplayer mission with the
//! occupied seats, or a generated one), the start save every machine rebuilds it from.
//!
//! Every machine runs the battle from the same start: the host loads the mission seated
//! (`opensh_sim::mission::seats`), sets the difficulty's realism, the game rules (fidelity
//! setting and tunable overrides, [`opensh_net::GameRules`]), the crews' grades and the
//! weather, captures the first tick as a patrol save body and sends it with the mission
//! text ([`opensh_net::Start`]); every machine (the host too) then rebuilds the scenario
//! from that text and restores the save into it ([`rebuild`], `crate::saves::Source::Multiplayer`),
//! so every peer runs the host's rules.

use anyhow::{Context, Result, anyhow, bail};
use opensh_campaign::generated::{self, BattleChoices};
use opensh_formats::ini::{Comments, Ini};
use opensh_net::{Difficulty, GameMode, PlayerId, Seat, Start};
use opensh_sim::mission::seats::{self, SeatChoice};
use opensh_sim::mission::{LoadOptions, Scenario};
use opensh_vfs::Vfs;

use crate::saves::Source;
use crate::session::{Loaded, MissionInfo};

/// The folder of the multiplayer missions.
pub const MULTI_MISSIONS: &str = "data/MultiMissions";
/// The data's table of the language folders.
pub const LOCALIZATION: &str = "data/Cfg/Localization.cfg";
/// The section of the multiplayer missions' language folders in [`LOCALIZATION`].
pub const MULTI_SECTION: &str = "MultiMissions";

/// A multiplayer mission of the data.
#[derive(Debug, Clone, PartialEq)]
pub struct MultiMission {
    /// The folder name (the session's choice).
    pub name: String,
    /// The mission file's virtual path.
    pub path: String,
    /// `Title`.
    pub title: String,
    /// `Briefing` (`|` breaks lines).
    pub briefing: String,
    /// Its seats (commander submarines).
    pub seats: usize,
}

/// The language folders of the multiplayer missions in the data's language order (the
/// `[MultiMissions]` entries `0=`, `1=`, ... of `Localization.cfg`: `data\MultiMissions\English\`).
pub fn language_folders(vfs: &Vfs) -> Vec<String> {
    let Ok(bytes) = vfs.read(LOCALIZATION) else {
        return Vec::new();
    };
    let ini = Ini::parse(&bytes, Comments::Inline);
    let Some(s) = ini.section(MULTI_SECTION) else {
        return Vec::new();
    };
    (0..16)
        .map_while(|i| s.get(&i.to_string()))
        .map(|v| {
            v.trim()
                .replace('\\', "/")
                .trim_end_matches('/')
                .to_string()
        })
        .collect()
}

/// The multiplayer missions of text language `lang` (`en`, `de`, `fr`): the folder of its
/// `[MultiMissions]` entry, else the first entry's (English), else
/// `data/MultiMissions/English`; one per mission folder, sorted by name.
pub fn list_missions(vfs: &Vfs, lang: &str) -> Vec<MultiMission> {
    let folders = language_folders(vfs);
    let index = opensh_formats::language::code(lang)
        .and_then(|c| opensh_formats::language::CODES.iter().position(|&x| x == c))
        .unwrap_or(0);
    let fallback = format!(
        "{MULTI_MISSIONS}/{}",
        opensh_ui::missions::language_folder("en")
    );
    let candidates = folders
        .get(index)
        .into_iter()
        .chain(folders.first())
        .cloned()
        .chain(std::iter::once(fallback));
    for folder in candidates {
        let found = missions_in(vfs, &folder);
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

/// The missions of one language folder.
fn missions_in(vfs: &Vfs, folder: &str) -> Vec<MultiMission> {
    let depth = folder.split('/').count();
    let mut out: Vec<MultiMission> = Vec::new();
    for e in vfs.files_in(folder) {
        if e.extension() != "mis" {
            continue;
        }
        // `<folder>/<Mission>/<file>.mis`
        let parts: Vec<&str> = e.path.split('/').collect();
        if parts.len() != depth + 2 {
            continue;
        }
        let name = parts[depth];
        if out.iter().any(|m| m.name.eq_ignore_ascii_case(name)) {
            continue;
        }
        let Ok(bytes) = vfs.read(&e.path) else {
            continue;
        };
        let Some(entry) = opensh_ui::missions::read_entry(name, &e.path, &bytes) else {
            continue;
        };
        let text = opensh_formats::text::decode_cp1252(&bytes);
        out.push(MultiMission {
            name: name.to_string(),
            path: e.path.clone(),
            title: entry.title,
            briefing: entry.briefing,
            seats: seats::seat_count(&text),
        });
    }
    out.sort_by_key(|m| m.name.to_lowercase());
    out
}

/// One player of the battle, in seat order: the host first, then the others in join order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    /// The player.
    pub id: PlayerId,
    /// The boat class chosen (`None`: the seat's own).
    pub class: Option<String>,
    /// The crew grade chosen (0 recruit, 1 regular, 2 veteran; `None`: the mission's).
    pub crew: Option<u8>,
}

/// What the host builds the battle from.
#[derive(Debug, Clone, PartialEq)]
pub struct BattleSpec {
    /// The mission or the generated battle.
    pub mode: GameMode,
    /// The realism preset.
    pub difficulty: Difficulty,
    /// The text language (the missions' folder).
    pub lang: String,
    /// The simulation's seed.
    pub seed: u64,
    /// The players in seat order.
    pub players: Vec<Player>,
    /// The session's "unlimited torpedoes": the player boats' reloads never run out.
    pub unlimited_torpedoes: bool,
    /// The host's game rules: the fidelity setting and the tunable overrides.
    pub rules: opensh_net::GameRules,
}

/// The crew rating of a grade (recruit, regular, veteran: the rosters' tiers 1 to 3).
pub fn crew_rating(grade: u8) -> i64 {
    i64::from(grade.min(2)) + 1
}

/// The realism preset's row in the data's preset table (`crate::menu::realism_model`).
pub fn preset_index(d: Difficulty) -> usize {
    match d {
        Difficulty::Easy => 0,
        Difficulty::Normal => 1,
        Difficulty::Hard => 2,
        Difficulty::Realistic => 3,
    }
}

/// The generator's choices of the session's.
pub fn battle_choices(c: &opensh_net::GeneratedChoices) -> BattleChoices {
    BattleChoices {
        year_month: c.year_month,
        time_of_day: c.time_of_day,
        sea_state: c.sea_state,
        precipitation: c.precipitation,
        target_type: c.target_type,
        target_size: c.target_size,
        escort_size: c.escort_size,
        escort_experience: c.escort_experience,
        air_cover: c.air_cover,
        range: c.range,
        seed: c.seed,
    }
}

/// The seats chosen: player *n* takes seat *n* with their class.
pub fn seat_choices(players: &[Player]) -> Vec<SeatChoice> {
    players
        .iter()
        .enumerate()
        .map(|(seat, p)| SeatChoice {
            seat,
            class: p.class.clone().filter(|c| !c.is_empty()),
        })
        .collect()
}

/// The mission text of the session's mode for `players` seats, before the seats are
/// applied, and its title; a generated battle by `composition`.
fn mission_text(
    vfs: &Vfs,
    spec: &BattleSpec,
    composition: generated::Composition,
) -> Result<(String, String)> {
    match &spec.mode {
        GameMode::Mission(name) => {
            let m = list_missions(vfs, &spec.lang)
                .into_iter()
                .find(|m| m.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| anyhow!("no multiplayer mission `{name}` in the data"))?;
            if m.seats < spec.players.len() {
                bail!(
                    "mission `{name}` has {} seats for {} players",
                    m.seats,
                    spec.players.len()
                );
            }
            let bytes = vfs.read(&m.path).with_context(|| m.path.clone())?;
            Ok((opensh_formats::text::decode_cp1252(&bytes), m.title))
        }
        GameMode::Generated(c) => {
            let choices = battle_choices(c);
            let campaign = opensh_campaign::Campaign::load(vfs)?;
            let first = spec.players.first().and_then(|p| p.class.clone());
            let classes = first
                .into_iter()
                .chain(super::lobby::boat_classes(vfs).into_iter().map(|b| b.class));
            let mut last = None;
            for class in classes {
                let seats = spec.players.len();
                match generated::generate_by(vfs, &campaign, composition, &choices, seats, &class) {
                    Ok(b) => return Ok((b.mis_text, b.title)),
                    Err(e) => last = Some(e),
                }
            }
            Err(match last {
                Some(e) => anyhow!("generating the battle: {e}"),
                None => anyhow!("generating the battle: no boat class in the data"),
            })
        }
    }
}

/// The scenario of a multiplayer mission text (its seats applied): every commander
/// submarine a crewed player boat (`LoadOptions::seated`), with the data the simulation
/// takes from other files.
pub fn scenario_of(vfs: &Vfs, text: &str, seed: u64) -> Result<Scenario> {
    if text.is_empty() {
        bail!("a multiplayer battle is rebuilt only from its mission text");
    }
    let catalog = opensh_sim::data::UnitCatalog::build(vfs);
    let mut scenario = opensh_sim::mission::load_mission_bytes(
        vfs,
        &catalog,
        "multiplayer battle",
        &seats::mission_bytes(text),
        seed,
        LoadOptions {
            player: None,
            seated: true,
        },
    )
    .context("loading the multiplayer battle")?;
    crate::session::hand_over_data(vfs, &mut scenario.state);
    Ok(scenario)
}

/// The host builds the battle: the mission text with the players' seats, loaded seated
/// with the session's seed; the difficulty's realism, the game rules, the crews' grades and
/// the start's weather set; its first tick captured as a save ([`Start`]).
pub fn build(vfs: &Vfs, rules: &crate::profile::SetRules, spec: &BattleSpec) -> Result<Start> {
    if spec.players.is_empty() {
        bail!("a battle needs a player");
    }
    let (fidelity, tunables) =
        super::lobby::outcome_of(&spec.rules).context("the session's game rules")?;
    let composition = generated::Composition::of(&fidelity);
    let (text, title) = mission_text(vfs, spec, composition)?;
    let choices = seat_choices(&spec.players);
    let seated = seats::apply_seats(&text, &choices).context("the battle's seats")?;
    let mut scenario = scenario_of(vfs, &seated, spec.seed)?;
    let state = &mut scenario.state;
    let units = seats::seat_units(state, &choices).context("the battle's boats")?;
    let realism = crate::menu::realism_model(vfs).presets[preset_index(spec.difficulty)];
    state.set_realism(opensh_sim::Realism::from_flags(realism));
    start_rules(state, fidelity, tunables);
    for (p, (_, unit)) in spec.players.iter().zip(&units) {
        if let Some(grade) = p.crew {
            opensh_sim::crew::load_boat_crew(vfs, state, *unit, crew_rating(grade))
                .with_context(|| format!("the crew of player {}", p.id.0))?;
        }
    }
    scenario.state.weapons.unlimited_torpedoes = spec.unlimited_torpedoes;
    start_weather(vfs, &mut scenario)?;
    let body = crate::saves::capture(&scenario.state, None)
        .map_err(|e| anyhow!("capturing the battle's start: {e}"))?;
    let profile = crate::campaign::career::save_profile(vfs, rules.profile);
    let save = crate::saves::compose(&Source::Multiplayer(String::new()), &title, &body, &profile);
    let seats = spec
        .players
        .iter()
        .zip(&units)
        .map(|(p, (_, u))| Seat {
            player: p.id,
            unit: u.0,
        })
        .collect();
    tracing::info!(
        "multiplayer: battle `{title}` built, {} players, {} units",
        spec.players.len(),
        scenario.state.units.len()
    );
    Ok(Start {
        mission: seated,
        save,
        tick: scenario.state.tick.0,
        seats,
    })
}

/// Sets the battle's fidelity setting and tunable overrides before its first tick; the
/// start save carries them to every machine (`opensh_sim::save`).
pub fn start_rules(
    state: &mut opensh_sim::SimState,
    fidelity: opensh_sim::fidelity::Fidelity,
    tunables: opensh_sim::tunables::Tunables,
) {
    tracing::info!(
        "multiplayer: rules {}{}",
        fidelity.describe(),
        if tunables.is_empty() {
            String::new()
        } else {
            format!(
                ", tunables {}",
                tunables.to_string().trim().replace('\n', ", ")
            )
        }
    );
    state.set_fidelity(fidelity);
    state.set_tunables(tunables);
}

/// The mission's weather started in the state as a single mission's is at its start
/// (`crate::window` `Game::new`): drawn from the mission's, with the sensors' visibility.
fn start_weather(vfs: &Vfs, scenario: &mut Scenario) -> Result<()> {
    let weather = crate::sea::scenario_weather(scenario.weather, true, None);
    let info = MissionInfo::of(scenario)?;
    let sea_type = crate::sky::sea_type(vfs, &info);
    crate::sky::start_weather(&mut scenario.state, weather, &info, sea_type);
    scenario.state.sensors.environment.visibility =
        crate::sky::sensor_visibility(&weather, &info, sea_type);
    Ok(())
}

/// Rebuilds the battle from the mission text and a save of it (the start, or a resync's
/// save) on any machine: the scenario as a loaded patrol save.
pub fn rebuild(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    mission: &str,
    save: &str,
) -> Result<Loaded> {
    rebuild_as(vfs, rules, mission, save, false)
}

/// [`rebuild`] of a resync's save: the state exactly as the host saved it, nothing a loaded
/// game re-makes re-made (`crate::saves::rebuild_in_step`), so the client is in step again.
fn rebuild_as(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    mission: &str,
    save: &str,
    in_step: bool,
) -> Result<Loaded> {
    let profile = crate::campaign::career::save_profile(vfs, rules.profile);
    let mut file = crate::saves::parse(save, &profile).context("the battle's save")?;
    file.source = Source::Multiplayer(mission.to_string());
    if in_step {
        crate::saves::rebuild_in_step(vfs, rules, &file)
    } else {
        crate::saves::rebuild(vfs, rules, None, &file)
    }
}

/// The rebuilt battle ready to run on a machine without the window (headless runs, a
/// resync): the preparation the window's game does for a loaded save
/// (`crate::replay::prepare`).
pub fn rebuild_prepared(prep: &Prep, mission: &str, save: &str) -> Result<Loaded> {
    let mut loaded = rebuild(&prep.vfs, &prep.rules, mission, save)?;
    crate::replay::prepare(&prep.vfs, &prep.profile, &mut loaded, prep.floor.as_ref())?;
    Ok(loaded)
}

/// [`rebuild_prepared`] of a resync's save, in step with the host ([`rebuild_as`]).
pub fn rebuild_resync(prep: &Prep, mission: &str, save: &str) -> Result<Loaded> {
    let mut loaded = rebuild_as(&prep.vfs, &prep.rules, mission, save, true)?;
    crate::replay::prepare(&prep.vfs, &prep.profile, &mut loaded, prep.floor.as_ref())?;
    Ok(loaded)
}

/// What a machine prepares a rebuilt battle with: the data, its rules and profile, the
/// world's sea floor (`None`: `--no-land`).
#[derive(Debug, Clone)]
pub struct Prep {
    /// The data.
    pub vfs: Vfs,
    /// The data set's rules.
    pub rules: crate::profile::SetRules,
    /// The data set's profile.
    pub profile: crate::profile::GameProfile,
    /// The sea floor.
    pub floor: Option<std::sync::Arc<crate::land::LandData>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_n_takes_seat_n_with_their_class() {
        let players = [
            Player {
                id: PlayerId(0),
                class: None,
                crew: None,
            },
            Player {
                id: PlayerId(3),
                class: Some("SSTypeIXB".into()),
                crew: Some(2),
            },
            Player {
                id: PlayerId(5),
                class: Some(String::new()),
                crew: None,
            },
        ];
        let seats = seat_choices(&players);
        assert_eq!(
            seats,
            [
                SeatChoice {
                    seat: 0,
                    class: None
                },
                SeatChoice {
                    seat: 1,
                    class: Some("SSTypeIXB".into())
                },
                SeatChoice {
                    seat: 2,
                    class: None
                },
            ]
        );
        assert_eq!(crew_rating(0), 1);
        assert_eq!(crew_rating(2), 3);
        assert_eq!(crew_rating(9), 3);
        assert_eq!(preset_index(Difficulty::Realistic), 3);
    }

    #[test]
    fn the_rules_reach_the_start_save_of_every_machine() {
        use opensh_sim::fidelity::{EscortDoctrine, Fidelity, Profile, Switch};
        use opensh_sim::tunables::Tunables;
        let mut fidelity = Fidelity::new(Profile::OpenShPlus);
        fidelity.escorts = EscortDoctrine::Hard;
        fidelity.set(Switch::MerchantFlight, false);
        let tunables = Tunables::parse("guns.ai_ranging_volleys = 20\n").unwrap();
        let rules = super::super::lobby::game_rules(&fidelity, &tunables);
        let (f, t) = super::super::lobby::outcome_of(&rules).unwrap();
        let mut state = opensh_sim::SimState::new(3);
        start_rules(&mut state, f, t);
        // The start save as the host sends it, read back by a client.
        let body = crate::saves::capture(&state, None).unwrap();
        let mut back = opensh_sim::SimState::new(3);
        opensh_sim::save::restore(&mut back, &body, None).unwrap();
        assert_eq!(back.fidelity, fidelity);
        assert_eq!(back.tunables, tunables);
    }

    #[test]
    fn a_peers_mission_name_only_picks_from_this_machines_list() {
        // The session's mission is a name each machine looks up in its own list of the
        // data's multiplayer missions; a name that reads as a path picks nothing and
        // nothing is opened by it (no file of a battle is ever named by a peer: the start
        // carries the mission as text, and a battle writes no file).
        let vfs = Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        let rules = opensh_net::GameRules::default();
        let (fidelity, _) = super::super::lobby::outcome_of(&rules).unwrap();
        for name in [
            "../../Campaign/Campaign",
            "data/Cfg/Main.cfg",
            "C:/Windows/x",
            "..\\x",
        ] {
            let spec = BattleSpec {
                mode: GameMode::Mission(name.into()),
                difficulty: Difficulty::Normal,
                lang: "en".into(),
                seed: 1,
                players: vec![Player {
                    id: PlayerId(0),
                    class: None,
                    crew: None,
                }],
                unlimited_torpedoes: false,
                rules: rules.clone(),
            };
            let err = mission_text(&vfs, &spec, generated::Composition::of(&fidelity))
                .unwrap_err()
                .to_string();
            assert!(err.contains("no multiplayer mission"), "{name}: {err}");
        }
        assert!(
            scenario_of(&vfs, "", 1).is_err(),
            "no battle without its text"
        );
    }

    #[test]
    fn generated_choices_carry_over() {
        let c = opensh_net::GeneratedChoices {
            year_month: 194_103,
            range: 2,
            seed: 9,
            ..Default::default()
        };
        let b = battle_choices(&c);
        assert_eq!((b.year_month, b.range, b.seed), (194_103, 2, 9));
    }
}
