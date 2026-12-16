//! The lobby's values (ADR 0025, "Joining"; `documentation/ui/multiplayer-pages.md`): the
//! hello's checks from the running build and data, the boats a player may pick, the
//! session settings between the pages' models (`opensh_ui::screens::frontend::net`) and
//! the session's messages (`opensh_net`), the session room's rows.

use opensh_net::{Difficulty, GameMode, Hello, PROTOCOL_VERSION, PlayerInfo};
use opensh_ui::screens::frontend::net as ui;
use opensh_ui::settings::Preset;
use opensh_vfs::Vfs;

use super::battle::MultiMission;

/// A boat class a player may pick (the session room's U-boat list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoatClass {
    /// The unit class (`SSTypeVIIC`).
    pub class: String,
    /// The list text: the version's name (`VIIC`).
    pub label: String,
}

/// The playable submarine classes of the data: every version of `Basic.cfg`'s boat list
/// (`opensh_ui::missions::list_boats`) as its unit class, each once, in list order.
pub fn boat_classes(vfs: &Vfs) -> Vec<BoatClass> {
    let mut out: Vec<BoatClass> = Vec::new();
    for b in opensh_ui::missions::list_boats(vfs) {
        let class = opensh_campaign::career::class_of(&b.name);
        if out.iter().any(|c| c.class.eq_ignore_ascii_case(&class)) {
            continue;
        }
        let label = b
            .name
            .split('/')
            .next()
            .unwrap_or(&b.name)
            .trim()
            .to_string();
        out.push(BoatClass { class, label });
    }
    out
}

/// The program's build as the hello carries it: the version and the target, and `no-land`
/// when the world's sea floor is left out (`--no-land` changes the simulation).
pub fn build_id(no_land: bool) -> String {
    format!(
        "{} {}-{}{}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH,
        std::env::consts::OS,
        if no_land { " no-land" } else { "" }
    )
}

/// The hello of this machine: the build, the data profile and layers, the data's
/// fingerprint (`replay::data_fingerprint`); the host refuses any difference.
pub fn hello(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    no_land: bool,
    name: &str,
    password: &str,
) -> Hello {
    let profile = crate::campaign::career::save_profile(vfs, rules.profile);
    Hello {
        protocol: PROTOCOL_VERSION,
        build: build_id(no_land),
        profile: profile.id,
        layers: profile.layers,
        fingerprint: crate::replay::data_fingerprint(vfs),
        name: name.to_string(),
        password: password.to_string(),
    }
}

/// The session's difficulty of the pages' preset.
pub fn difficulty(p: Preset) -> Difficulty {
    match p {
        Preset::Easy => Difficulty::Easy,
        Preset::Normal => Difficulty::Normal,
        Preset::Hard => Difficulty::Hard,
        Preset::Realistic => Difficulty::Realistic,
    }
}

/// The pages' preset of the session's difficulty.
pub fn preset(d: Difficulty) -> Preset {
    match d {
        Difficulty::Easy => Preset::Easy,
        Difficulty::Normal => Preset::Normal,
        Difficulty::Hard => Preset::Hard,
        Difficulty::Realistic => Preset::Realistic,
    }
}

/// The generated battle's choices of the pages' picks (rows of the data's selectors, in
/// `GeneratedField` order): the year is the selector's text (else counted from the
/// generator's first year), the month its row + 1, the rest their rows.
pub fn generated_choices(g: &ui::GeneratedChoices, seed: u64) -> opensh_net::GeneratedChoices {
    use ui::GeneratedField as F;
    let row = |f: F| u8::try_from(g.pick(f)).unwrap_or(u8::MAX);
    let first = opensh_campaign::generated::FIRST_YEAR;
    let year = g
        .year()
        .and_then(|y| u32::try_from(y).ok())
        .unwrap_or(first + g.pick(F::Year) as u32);
    opensh_net::GeneratedChoices {
        year_month: year * 100 + g.pick(F::Month) as u32 + 1,
        time_of_day: row(F::TimeOfDay),
        sea_state: row(F::Sea),
        precipitation: row(F::Precipitation),
        target_type: row(F::TargetType),
        target_size: row(F::TargetSize),
        escort_size: row(F::EscortSize),
        escort_experience: row(F::EscortExperience),
        air_cover: row(F::AirCover),
        range: row(F::Range),
        seed,
    }
}

/// The generator's default battle as the session's choices (headless runs).
pub fn default_generated(seed: u64) -> opensh_net::GeneratedChoices {
    let b = opensh_campaign::generated::BattleChoices::default();
    opensh_net::GeneratedChoices {
        year_month: b.year_month,
        time_of_day: b.time_of_day,
        sea_state: b.sea_state,
        precipitation: b.precipitation,
        target_type: b.target_type,
        target_size: b.target_size,
        escort_size: b.escort_size,
        escort_experience: b.escort_experience,
        air_cover: b.air_cover,
        range: b.range,
        seed,
    }
}

/// The session's settings of the pages' (`missions`: the list the host chose from;
/// Normal without a mission chosen takes the first).
pub fn net_settings(
    s: &ui::SessionSettings,
    missions: &[MultiMission],
    seed: u64,
) -> opensh_net::SessionSettings {
    let mode = match s.mode {
        ui::GameMode::Normal => {
            match s.mission.and_then(|i| missions.get(i)).or(missions.first()) {
                Some(m) => GameMode::Mission(m.name.clone()),
                None => GameMode::Generated(generated_choices(&s.generated, seed)),
            }
        }
        ui::GameMode::Generated => GameMode::Generated(generated_choices(&s.generated, seed)),
    };
    opensh_net::SessionSettings {
        name: s.server_name.clone(),
        password: s.password.clone(),
        max_players: u8::try_from(s.players.clamp(1, u32::from(opensh_net::MAX_PLAYERS)))
            .unwrap_or(opensh_net::MAX_PLAYERS),
        difficulty: difficulty(s.difficulty),
        mode,
        free_chat: s.chat == ui::ChatRule::Free,
        boat_choice: s.allow_boat_choice,
        crew_choice: s.allow_crew_choice,
        unlimited_torpedoes: s.unlimited_torpedoes,
    }
}

/// The pages' settings of the session's (a client's rules panel; the generated battle's
/// texts are the host's and stay empty here).
pub fn ui_settings(s: &opensh_net::SessionSettings) -> ui::SessionSettings {
    ui::SessionSettings {
        server_name: s.name.clone(),
        password: String::new(),
        players: u32::from(s.max_players),
        difficulty: preset(s.difficulty),
        mode: match s.mode {
            GameMode::Mission(_) => ui::GameMode::Normal,
            GameMode::Generated(_) => ui::GameMode::Generated,
        },
        chat: if s.free_chat {
            ui::ChatRule::Free
        } else {
            ui::ChatRule::Restricted
        },
        allow_boat_choice: s.boat_choice,
        allow_crew_choice: s.crew_choice,
        unlimited_torpedoes: s.unlimited_torpedoes,
        mission: None,
        generated: ui::GeneratedChoices::default(),
    }
}

/// The crew grade of the session's number.
pub fn grade(n: u8) -> ui::CrewGrade {
    ui::CrewGrade::ALL[usize::from(n.min(2))]
}

/// The session room's rows of the lobby's players (host first).
pub fn room_players(players: &[PlayerInfo], boats: &[BoatClass]) -> Vec<ui::RoomPlayer> {
    players
        .iter()
        .map(|p| ui::RoomPlayer {
            name: p.name.clone(),
            ready: p.ready,
            boat: boats
                .iter()
                .find(|b| b.class.eq_ignore_ascii_case(&p.boat))
                .map_or_else(|| p.boat.clone(), |b| b.label.clone()),
            crew: grade(p.crew),
            ping_ms: (p.id.0 != 0).then_some(u32::from(p.ping_ms)),
            host: p.id.0 == 0,
        })
        .collect()
}

/// Chat may be sent now: free chat always; restricted chat only outside the battle
/// (*our reading* of "Restricted": the lobby and the results, not the fight).
pub fn chat_allowed(free_chat: bool, in_battle: bool) -> bool {
    free_chat || !in_battle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_go_to_the_session_and_back() {
        let missions = vec![
            MultiMission {
                name: "Alpha".into(),
                path: String::new(),
                title: "A".into(),
                briefing: String::new(),
                seats: 8,
            },
            MultiMission {
                name: "Beta".into(),
                path: String::new(),
                title: "B".into(),
                briefing: String::new(),
                seats: 4,
            },
        ];
        let s = ui::SessionSettings {
            server_name: "pack".into(),
            players: 12,
            difficulty: Preset::Hard,
            chat: ui::ChatRule::Free,
            allow_boat_choice: true,
            mission: Some(1),
            ..ui::SessionSettings::default()
        };
        let n = net_settings(&s, &missions, 5);
        assert_eq!(n.max_players, 8);
        assert_eq!(n.difficulty, Difficulty::Hard);
        assert_eq!(n.mode, GameMode::Mission("Beta".into()));
        assert!(n.free_chat && n.boat_choice && !n.crew_choice);
        let back = ui_settings(&n);
        assert_eq!(back.difficulty, Preset::Hard);
        assert_eq!(back.chat, ui::ChatRule::Free);
        // No mission in the data (OAE): the generated battle.
        let n = net_settings(&s, &[], 5);
        assert!(matches!(n.mode, GameMode::Generated(_)));
    }

    #[test]
    fn generated_picks_become_choices() {
        let mut g = ui::GeneratedChoices::default();
        g.picks[ui::GeneratedField::Month as usize] = 5;
        g.picks[ui::GeneratedField::Range as usize] = 2;
        g.labels[ui::GeneratedField::Year as usize] = "1942".into();
        let c = generated_choices(&g, 3);
        assert_eq!(c.year_month, 194_206);
        assert_eq!(c.range, 2);
        assert_eq!(c.seed, 3);
        g.labels[0].clear();
        g.picks[0] = 2;
        assert_eq!(generated_choices(&g, 3).year_month / 100, 1941);
    }

    #[test]
    fn restricted_chat_is_closed_in_battle() {
        assert!(chat_allowed(true, true));
        assert!(chat_allowed(false, false));
        assert!(!chat_allowed(false, true));
    }

    #[test]
    fn room_rows() {
        let boats = vec![BoatClass {
            class: "SSTypeVIIC".into(),
            label: "VIIC".into(),
        }];
        let players = vec![
            PlayerInfo {
                id: opensh_net::PlayerId(0),
                name: "h".into(),
                ready: false,
                boat: String::new(),
                crew: 1,
                ping_ms: 0,
            },
            PlayerInfo {
                id: opensh_net::PlayerId(2),
                name: "c".into(),
                ready: true,
                boat: "SSTypeVIIC".into(),
                crew: 2,
                ping_ms: 40,
            },
        ];
        let rows = room_players(&players, &boats);
        assert!(rows[0].host && rows[0].ping_ms.is_none());
        assert_eq!(rows[1].boat, "VIIC");
        assert_eq!(rows[1].crew, ui::CrewGrade::Veteran);
        assert_eq!(rows[1].ping_ms, Some(40));
    }
}
