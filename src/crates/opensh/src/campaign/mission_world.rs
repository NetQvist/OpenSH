//! The campaign's world around a single mission (`documentation/simulation/missions.md`,
//! "The world around a single mission"): a mission sails among the campaign's traffic,
//! harbours, defences, minefields and air bases of its date, as a patrol does, with its own
//! file's units, script, clock and weather. Many missions' files hold little more than the
//! boat: their targets are the campaign's.

use std::sync::{Arc, Mutex};

use super::*;

/// Folders of missions that stand alone: the academy's courses, the museum, the menus'.
const ALONE: [&str; 3] = ["data/navalacademy/", "data/museum/", "data/menu/"];

/// Whether the mission file `path` sails in the campaign's world (*reference*: every
/// mission but the academy's courses, the museum and the menus' backgrounds).
pub fn has_world(path: &str) -> bool {
    let path = path.replace('\\', "/").to_ascii_lowercase();
    !ALONE.iter().any(|folder| path.starts_with(folder))
}

/// The mission's start on its own clock, which the campaign's entry times are on.
fn start_time(scenario: &Scenario) -> Option<CampaignTime> {
    let (year, month, day, hour, minute, _) = scenario.start_utc;
    CampaignTime::from_ymd_hm(year, month, day, hour, minute)
        .map(|t| t.plus_minutes(f64::from(scenario.clock_offset_h) * 60.0))
}

/// Puts the campaign's world around the boat of the mission `scenario`: its minefields and
/// nets, then the first streaming update's groups, and gives the streamer that goes on with
/// it. Headquarters orders no intercepts and the boat docks nowhere (both are a patrol's).
/// `None` (logged)
/// without a boat or a campaign: the mission runs alone.
pub fn attach(
    vfs: &Vfs,
    scenario: &mut Scenario,
    seed: u64,
    rules: opensh_campaign::world::WorldRules,
) -> Result<Option<PatrolStreamer>> {
    let (Some(player), Some(time)) = (scenario.state.player(), start_time(scenario)) else {
        tracing::warn!("no boat or date: the mission runs without the campaign's world");
        return Ok(None);
    };
    let state = &mut scenario.state;
    let campaign =
        match crate::memory::with_tag(crate::memory::Tag::CAMPAIGN, || Campaign::load(vfs)) {
            Ok(c) => c.with_head_start(time),
            Err(e) => {
                tracing::warn!("{e}; the mission runs without the campaign's world");
                return Ok(None);
            }
        };
    let _tag = crate::memory::scope(crate::memory::Tag::SIM);
    let body = state.bodies[player.index()];
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let start = PatrolStart {
        time,
        at: origin.offset(body.position).wrapped().to_geo(),
        boat: state.class_of(player).name.clone(),
        radius_m: crate::menu::CAREER_RADIUS_M,
        heading_deg: compass_degrees(body.heading),
    };
    crate::hazards::add_campaign_fields(state, &campaign, time);
    let catalog = UnitCatalog::build(vfs);
    // Read before the ticks: the ships streaming in take their deck cargo from it.
    catalog.cargo_def(vfs);
    let rules = opensh_campaign::world::WorldRules {
        intercept_orders: false,
        ..rules
    };
    let mut streamer = PatrolStreamer::new(vfs, campaign, catalog, start, seed, rules)?;
    streamer.radio = Some(SharedRadio::default());
    streamer.world.docks = false;
    streamer.update(state);
    scenario.report.spawned += streamer.stats.units_spawned;
    tracing::info!(
        "the campaign's world around the mission at {time}: {} groups ({} units)",
        streamer.stats.groups_entered,
        streamer.stats.units_spawned,
    );
    Ok(Some(streamer))
}

/// What a mission's radio has for the window since it was last taken: a career patrol has
/// its board ([`career::PatrolBoard`]) instead.
#[derive(Debug, Default)]
pub struct WorldRadio {
    /// Lines heard (time, text), oldest first.
    lines: Vec<(CampaignTime, String)>,
    /// The radio contact plot, when it changed.
    plot: Option<Vec<opensh_map::contacts::RadioReport>>,
}

/// The radio shared between the simulation thread and the window.
pub type SharedRadio = Arc<Mutex<WorldRadio>>;

/// Adds the world's new `lines` to the radio.
pub(super) fn heard(radio: &SharedRadio, lines: &[(CampaignTime, String)]) {
    if !lines.is_empty()
        && let Ok(mut r) = radio.lock()
    {
        r.lines.extend(lines.iter().cloned());
    }
}

/// The radio contact plot changed.
pub(super) fn plotted(radio: &SharedRadio, plot: Vec<opensh_map::contacts::RadioReport>) {
    if let Ok(mut r) = radio.lock() {
        r.plot = Some(plot);
    }
}

/// The window's end of a mission's radio.
#[derive(Debug)]
pub struct RadioReader {
    radio: SharedRadio,
    requests: std::sync::mpsc::Sender<crate::sim_thread::SimControl>,
}

impl RadioReader {
    /// A reader of `radio` whose requests go to the simulation thread.
    pub fn new(
        radio: SharedRadio,
        requests: std::sync::mpsc::Sender<crate::sim_thread::SimControl>,
    ) -> Self {
        RadioReader { radio, requests }
    }

    /// The lines heard since the last call: hour and minute, and the text.
    pub fn take_lines(&self) -> Vec<((u8, u8), String)> {
        let lines = self
            .radio
            .lock()
            .map(|mut r| std::mem::take(&mut r.lines))
            .unwrap_or_default();
        lines
            .iter()
            .map(|(t, line)| {
                let (_, _, _, h, m) = t.ymd_hm();
                let text = opensh_campaign::world::plain(line).to_string();
                ((h as u8, m as u8), text)
            })
            .collect()
    }

    /// The radio contact plot when it changed since the last call.
    pub fn take_plot(&self) -> Option<Vec<opensh_map::contacts::RadioReport>> {
        self.radio.lock().ok()?.plot.take()
    }

    /// Asks the radio man for `request` (a contact report, the nearest radio contact):
    /// carried out after the next tick.
    pub fn request(&self, request: opensh_hud::game_hud::PatrolRequest) {
        let _ = self
            .requests
            .send(crate::sim_thread::SimControl::Patrol(request));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_missions_have_the_campaigns_world_and_courses_stand_alone() {
        assert!(has_world("data/SingleMissions/English/Raid/Raid.mis"));
        assert!(!has_world("data/NavalAcademy/Torpedoes/English/T/T.mis"));
        assert!(!has_world("data\\Museum\\Museum.mis"));
    }

    #[test]
    fn the_radio_gives_its_lines_and_plot_once() {
        let radio = SharedRadio::default();
        let (tx, _rx) = std::sync::mpsc::channel();
        let reader = RadioReader::new(Arc::clone(&radio), tx);
        let t = CampaignTime::from_ymd_hm(1941, 5, 3, 14, 7).unwrap();
        heard(&radio, &[(t, "A convoy".into())]);
        plotted(&radio, Vec::new());
        assert_eq!(reader.take_lines(), [((14, 7), "A convoy".to_string())]);
        assert!(reader.take_lines().is_empty());
        assert_eq!(reader.take_plot().map(|p| p.len()), Some(0));
        assert!(reader.take_plot().is_none());
    }
}
