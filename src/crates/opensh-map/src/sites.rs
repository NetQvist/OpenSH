//! Land sites on the maps and target designation (`documentation/game/maps.md`, "Land
//! targets"): the snapshot's land sites (batteries, flak, searchlights, structures) are
//! marked on both maps, and a click on one with no tool in hand orders the deck gun to
//! engage it (`GunCommand::TargetSite`, then fire at will), as aiming the gun view at it and
//! giving the target order does (`crate::guns_ui`). The mark and the pick are *ours*: the original's
//! way of designating a land target is not observed.

use glam::DVec2;
use opensh_sim::guns::{FireMode, GunCommand, GunStation};
use opensh_sim::land::{LandSiteView, SiteKind};
use opensh_sim::state::Side;
use opensh_sim::{Command, Snapshot};

use super::draw::Canvas;
use super::render::Plot;
use super::symbols::{fade, side_color};
use super::{MapOutput, MapState, PICK_PX, plane};

/// A land site as the maps show it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct MapSite {
    /// Index in the simulation's land table.
    pub(super) site: u32,
    pub(super) pos: DVec2,
    pub(super) kind: SiteKind,
    pub(super) side: Side,
    pub(super) destroyed: bool,
}

impl MapSite {
    fn of(v: &LandSiteView) -> Self {
        Self {
            site: v.site,
            pos: plane(v.position),
            kind: v.kind,
            side: v.side,
            destroyed: v.destroyed,
        }
    }
}

/// The site among `sites` nearest plane point `at` within `radius` (m) that can be ordered
/// as a target: not destroyed and not of the own side (Axis).
pub(super) fn pick(sites: &[MapSite], at: DVec2, radius: f64) -> Option<u32> {
    sites
        .iter()
        .filter(|s| !s.destroyed && s.side != Side::Axis)
        .map(|s| (s.site, s.pos.distance(at)))
        .filter(|(_, d)| *d <= radius)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(site, _)| site)
}

impl MapState {
    /// Takes the land sites of `snap` (every snapshot; the order stays the snapshot's).
    pub(super) fn update_sites(&mut self, snap: &Snapshot) {
        self.sites.clear();
        self.sites.extend(snap.land.iter().map(MapSite::of));
        if self
            .target_site
            .is_some_and(|t| !self.sites.iter().any(|s| s.site == t && !s.destroyed))
        {
            self.target_site = None;
        }
    }

    /// A click with no tool in hand at plane point `at`: a land site there becomes the deck
    /// gun's target, to be fired at. `None` when there is no site under the pointer.
    pub(super) fn pick_site(&mut self, at: DVec2, mpp: f64) -> Option<MapOutput> {
        let site = pick(&self.sites, at, SITE_PICK_PX * mpp)?;
        self.target_site = Some(site);
        Some(MapOutput {
            commands: vec![
                Command::Guns(GunCommand::TargetSite {
                    station: GunStation::Deck,
                    site: Some(site),
                }),
                Command::Guns(GunCommand::Mode {
                    station: GunStation::Deck,
                    mode: FireMode::FireAtWill,
                }),
            ],
            reports: vec![self.messages.text(crate::text_ids::LAND_TARGET).into()],
        })
    }

    /// The land sites: a small square in the side's colour (a ring for a searchlight, a
    /// hollow square for a structure, faded once destroyed), the designated one circled.
    pub(super) fn draw_sites(&self, c: &mut Canvas, p: &Plot) {
        let ls = self.layout_scale();
        let half = (3.0 * ls).max(2.0);
        for s in &self.sites {
            let at = p.cam.to_screen(s.pos, p.size);
            if at.x < -half || at.y < -half || at.x > p.size.x + half || at.y > p.size.y + half {
                continue;
            }
            let color = fade(side_color(s.side, true), !s.destroyed);
            let (x, y, w) = (
                (at.x - half) as i32,
                (at.y - half) as i32,
                (2.0 * half) as i32,
            );
            match s.kind {
                SiteKind::Searchlight => c.circle(at, half, 1.5, color),
                SiteKind::Structure => c.rect_outline(x, y, w, w, color),
                SiteKind::Battery | SiteKind::Flak => c.fill_rect(x, y, w, w, color),
            }
            if self.target_site == Some(s.site) {
                c.circle(at, 3.0 * half, 2.0, color);
            }
        }
    }
}

/// Pick radius for a land site (pixels): a little larger than the eraser's.
const SITE_PICK_PX: f64 = PICK_PX * 1.5;

#[cfg(test)]
mod tests {
    use super::*;

    fn site(i: u32, x: f64, side: Side, destroyed: bool) -> MapSite {
        MapSite {
            site: i,
            pos: DVec2::new(x, 0.0),
            kind: SiteKind::Battery,
            side,
            destroyed,
        }
    }

    #[test]
    fn a_click_picks_the_nearest_live_enemy_site() {
        let sites = [
            site(0, 0.0, Side::Allies, true),
            site(1, 30.0, Side::Allies, false),
            site(2, 5.0, Side::Axis, false),
            site(3, 80.0, Side::Neutral, false),
        ];
        assert_eq!(pick(&sites, DVec2::ZERO, 50.0), Some(1));
        assert_eq!(pick(&sites, DVec2::new(70.0, 0.0), 50.0), Some(3));
        assert_eq!(pick(&sites, DVec2::new(500.0, 0.0), 50.0), None);
    }

    #[test]
    fn a_click_on_a_site_orders_the_deck_gun_to_engage_it() {
        use opensh_player::messages::Messages;
        let info = opensh_sim::mission_info::MissionInfo {
            start: opensh_core::astro::UtcDateTime::new(1941, 6, 1, 12, 0, 0.0).unwrap(),
            origin_lat_lon: (50.0, -20.0),
            clock_offset_h: 0,
        };
        let mut m = MapState::new(&info, None, Messages::showing_ids());
        m.sites = vec![site(4, 30.0, Side::Allies, false)];
        assert_eq!(m.pick_site(DVec2::new(900.0, 0.0), 1.0), None);
        let out = m.pick_site(DVec2::new(28.0, 0.0), 1.0).unwrap();
        let station = GunStation::Deck;
        let (site, mode) = (Some(4), FireMode::FireAtWill);
        assert_eq!(
            out.commands,
            [
                Command::Guns(GunCommand::TargetSite { station, site }),
                Command::Guns(GunCommand::Mode { station, mode }),
            ]
        );
        assert_eq!(out.reports.len(), 1);
    }
}
