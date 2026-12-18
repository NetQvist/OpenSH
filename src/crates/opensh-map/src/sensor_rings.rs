//! The sensor circles round a clicked ship on the navigation map (twoteam/
//! behaviour_spec_two_team.md 8.9 (A): "her sensor ranges as faint grey circles or arcs").
//!
//! The radii are the unit's sensor ranges from the data (`opensh_sim::sensors::
//! sensor_ranges`: the eye's band, the hydrophone's, the active sonar's and the radar's
//! `MaxRange`). Only the crew's knowledge shows them: a contact whose side the crew has
//! not made out (never fixed) gets none, and with the realism option "no map contact
//! update" nothing is picked at all. The faint grey and the line widths are *ours*
//! (`Maps.cfg` has no colours); the eye is a solid circle, the other sensors dashed, so
//! two with equal ranges still show apart.

use glam::DVec2;

use crate::MapState;
use crate::draw::{Canvas, Rgba};
use crate::palette::SENSOR_RING;
use crate::render::Plot;

/// One sensor of a clicked ship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensorKind {
    /// The lookouts' eye.
    Visual,
    /// The hydrophone.
    Hydrophone,
    /// The active sonar.
    Sonar,
    /// The radar.
    Radar,
}

/// One circle: the sensor and its range in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SensorRing {
    /// Which sensor.
    pub kind: SensorKind,
    /// Its range (m) from the data.
    pub range: f64,
}

impl MapState {
    /// The plane position the map shows contact `id` at, if it knows it.
    pub fn contact_position(&self, id: opensh_sim::UnitId) -> Option<DVec2> {
        self.contacts
            .contacts()
            .into_iter()
            .find(|k| k.id == id)
            .map(|k| k.pos)
    }

    /// The circles of the picked ship: one per sensor she has (range above 0), nothing
    /// while the crew has not made her out or with no picked ship.
    pub fn selected_rings(&self) -> Vec<SensorRing> {
        let Some(k) = self
            .selected
            .and_then(|id| self.contacts.contacts().into_iter().find(|k| k.id == id))
        else {
            return Vec::new();
        };
        if self.no_map_update || !k.alive || !k.side_known() {
            return Vec::new();
        }
        let r = k.ranges;
        [
            (SensorKind::Visual, r.visual),
            (SensorKind::Hydrophone, r.hydrophone),
            (SensorKind::Sonar, r.sonar),
            (SensorKind::Radar, r.radar),
        ]
        .into_iter()
        .filter(|(_, range)| range.is_finite() && *range > 0.0)
        .map(|(kind, range)| SensorRing { kind, range })
        .collect()
    }

    /// Draws the picked ship's circles round her symbol.
    pub(super) fn draw_selected_rings(&self, c: &mut Canvas, p: &Plot) {
        let Some(k) = self
            .selected
            .and_then(|id| self.contacts.contacts().into_iter().find(|k| k.id == id))
        else {
            return;
        };
        let centre = p.cam.to_screen(k.pos, p.size);
        let width = self.layout_scale().max(1.0);
        for ring in self.selected_rings() {
            let radius = ring.range / p.cam.mpp;
            match ring.kind {
                SensorKind::Visual => c.circle(centre, radius, width, SENSOR_RING),
                _ => dashed_circle(c, centre, radius, width, SENSOR_RING),
            }
        }
    }
}

/// A circle of dashes, one dash for every other group of segments.
fn dashed_circle(c: &mut Canvas, centre: DVec2, radius: f64, width: f64, color: Rgba) {
    if !(radius.is_finite() && radius > 0.0) {
        return;
    }
    let segments = ((radius * 0.75).clamp(12.0, 720.0) as usize).next_multiple_of(8);
    let at = |k: usize| {
        let t = k as f64 / segments as f64 * std::f64::consts::TAU;
        centre + DVec2::new(t.cos(), t.sin()) * radius
    };
    let group = (segments / 48).max(1);
    for k in 0..segments {
        if (k / group).is_multiple_of(2) {
            c.line(at(k), at(k + 1), width, color);
        }
    }
}
