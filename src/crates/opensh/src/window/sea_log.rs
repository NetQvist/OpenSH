//! The captain's log at sea: the captain's own entries under their date, and the log's own in
//! a mission without a career (its start, each kill). A career patrol writes its own on its
//! board (`crate::campaign::career`; `documentation/campaign/careers/awards-and-office.md`,
//! "Captain's log at sea").

use opensh_campaign::career::sea_log::{self, SeaEntry};
use opensh_campaign::time::CampaignTime;
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_sim::UnitKind;
use opensh_sim::mission::debrief::Debriefing;
use opensh_sim::mission::script::KillRecord;
use opensh_sim::snapshot::Snapshot;
use opensh_ui::recognition::ClassNames;

use super::Game;
use crate::session::MissionInfo;

/// What the log's own entries need in a mission without a career.
#[derive(Debug, Default)]
pub(super) struct MissionLog {
    /// The classes' display names.
    pub(super) names: ClassNames,
    /// The kills written so far; `None` after a load until the first debriefing, whose
    /// kills are in the restored log.
    pub(super) kills: Option<usize>,
}

/// The mission clock `seconds` after the start as a calendar minute.
fn time(info: &MissionInfo, seconds: f64) -> CampaignTime {
    let t = info.time_at(seconds);
    CampaignTime::from_ymd_hm(
        t.year,
        u32::from(t.month),
        u32::from(t.day),
        u32::from(t.hour),
        u32::from(t.minute),
    )
    .unwrap_or_default()
}

/// The place on the globe of a position in the mission's frame.
fn geo(info: &MissionInfo, position: glam::DVec3) -> GeoPos {
    let (lat, lon) = info.origin_lat_lon;
    let origin = WorldPos::from_geo(GeoPos {
        lon,
        lat,
        height: 0.0,
    });
    origin.offset(position).wrapped().to_geo()
}

/// The entries for the player's `kills` after the first `written`.
fn kill_entries(
    words: sea_log::Words<'_>,
    info: &MissionInfo,
    names: &ClassNames,
    kills: &[KillRecord],
    snap: &Snapshot,
    written: usize,
) -> Vec<String> {
    let own = snap.player.as_ref().map(|p| p.id);
    kills
        .iter()
        .skip(written)
        .filter_map(|k| {
            // A unit gone already: where the boat is.
            let at = snap.unit(k.unit).or_else(|| snap.unit(own?))?;
            let place = geo(info, at.position);
            let name = names.name(&k.class);
            let text = if k.kind == UnitKind::Aircraft {
                sea_log::aircraft_down(words, place, name)
            } else {
                sea_log::ship_sunk(words, place, name, k.tonnage)
            };
            let at = time(info, k.tick.seconds());
            (!text.is_empty()).then(|| SeaEntry::dated(at, text).page(words))
        })
        .collect()
}

impl Game {
    /// The first entry of a mission without a career: the boat, the date, where she is.
    pub(super) fn open_captains_log(&mut self, boat: &str, position: glam::DVec3) {
        if self.board.is_some() {
            return;
        }
        let words = |id: u32| self.log.messages().text(id).to_string();
        let at = time(&self.info, 0.0);
        let text = sea_log::mission_started(&words, boat, at, geo(&self.info, position));
        if !text.is_empty() {
            self.hud.captains_log.push(text);
        }
    }

    /// The captain writes `text` into his log.
    pub(super) fn log_note(&mut self, text: String) {
        let now = self.link.latest().map_or(0.0, |s| s.tick.seconds());
        let at = time(&self.info, now);
        if let Some(b) = self.board.as_ref() {
            // The board's next sync brings it.
            b.note(at, text);
        } else {
            let words = |id: u32| self.log.messages().text(id).to_string();
            let entry = SeaEntry::dated(at, text).page(&words);
            self.hud.captains_log.push(entry);
        }
    }

    /// A newer debriefing of the mission: the player's new kills go into the log.
    pub(super) fn log_kills(&mut self, mission: &Debriefing, snap: &Snapshot) {
        let written = self.mission_log.kills.replace(mission.kills.len());
        let Some(written) = written.filter(|_| self.board.is_none()) else {
            return;
        };
        let words = |id: u32| self.log.messages().text(id).to_string();
        let names = &self.mission_log.names;
        let new = kill_entries(&words, &self.info, names, &mission.kills, snap, written);
        self.hud.dirty |= !new.is_empty();
        for text in new {
            self.hud.captains_log.push(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_core::astro::UtcDateTime;
    use opensh_sim::snapshot::UnitView;
    use opensh_sim::{SimState, Tick, UnitId};

    #[test]
    fn a_missions_kills_are_written_once_with_date_and_place() {
        let info = MissionInfo {
            start: UtcDateTime::new(1940, 1, 2, 3, 4, 0.0).unwrap(),
            origin_lat_lon: (56.0, 3.0),
            clock_offset_h: 0,
        };
        let words = |id: u32| {
            match id {
                691 => "January",
                sea_log::ids::SHIP_SUNK => "Sunk!|%s|%s, %d t",
                sea_log::ids::AIRCRAFT_DOWN => "Down!|%s|%s",
                _ => "",
            }
            .to_string()
        };
        let kill = |unit: u32, kind, minutes: u64| KillRecord {
            unit: UnitId(unit),
            class: "KX".into(),
            kind,
            tonnage: 2_000.0,
            tick: Tick(minutes * 60 * u64::from(opensh_sim::TICKS_PER_SECOND)),
            by_player: true,
            ..KillRecord::default()
        };
        let kills = [kill(1, UnitKind::Ship, 5), kill(2, UnitKind::Aircraft, 60)];
        let mut snap = Snapshot::capture(&SimState::new(0));
        snap.units = (0..3)
            .map(|id| UnitView {
                id: UnitId(id),
                ..UnitView::default()
            })
            .collect();
        let entries = |written| {
            kill_entries(
                &words,
                &info,
                &ClassNames::default(),
                &kills,
                &snap,
                written,
            )
        };
        let grid = sea_log::place(&words, geo(&info, glam::DVec3::ZERO));
        assert_eq!(
            entries(0),
            [
                format!("January 2, 1940, 03:09|Sunk!|{grid}|KX, 2000 t"),
                format!("January 2, 1940, 04:04|Down!|{grid}|KX"),
            ]
        );
        assert_eq!(entries(1).len(), 1, "only the new one");
        assert!(entries(2).is_empty());
    }
}
