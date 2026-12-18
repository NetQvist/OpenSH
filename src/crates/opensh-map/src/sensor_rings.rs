//! The sensor shapes round a clicked ship on the navigation map (twoteam/
//! behaviour_spec_two_team.md 8.9 (A): "her sensor ranges as faint grey circles or arcs").
//!
//! One shape per sensor she carries (`opensh_sim::sensors::sensor_ranges`: the eye's band
//! end, the hydrophone's, the active sonar's and the radar's `MaxRange`; a ship without
//! linked eyes the default eyes' 10 km), at the map's scale. The records' bearing limits
//! are angles off the bow, the same on both sides: 0 to 180° a full circle; a lower limit of
//! 0 one arc centred on the bow; an upper limit of 180° one arc centred astern; any other
//! two side arcs. The arcs turn with her heading and are drawn in 5° steps; thin grey lines
//! (grey 0.2) at about 30 % opacity ([`SENSOR_RING`]). Only the eyes' shape unless the map's
//! identification of the contact is her true class (A?: the attack notepad's identified
//! class of the TDC's locked target, [`MapState::set_identification`]); none while the crew
//! has not made her out, and none with "no map contact update" (8.9 (A?): only a contact
//! drawn as a ship symbol; a sound bearing has none to pick). The radar's records' bearing
//! limits are not read: its shape is a full circle.

use glam::DVec2;

use crate::MapState;
use crate::draw::Canvas;
use crate::palette::SENSOR_RING;
use crate::render::Plot;

/// The arcs' step (radians; 8.9 (A): 5°).
const ARC_STEP: f64 = 5.0 * std::f64::consts::PI / 180.0;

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

/// One shape: the sensor, its range in metres and its bearing limits (radians off the bow,
/// both sides).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SensorRing {
    /// Which sensor.
    pub kind: SensorKind,
    /// Its range (m) from the data.
    pub range: f64,
    /// Its bearing limits (`MinBearing`, `MaxBearing`, radians off the bow).
    pub arc: (f64, f64),
}

impl SensorRing {
    /// The arcs to draw, as (from, to) relative bearings clockwise from the bow (radians):
    /// one full turn, one arc over the bow, one over the stern, or one on each side.
    pub fn arcs(&self) -> Vec<(f64, f64)> {
        use std::f64::consts::{PI, TAU};
        let (lo, hi) = (self.arc.0.clamp(0.0, PI), self.arc.1.clamp(0.0, PI));
        let eps = 1e-6;
        if hi <= lo {
            return Vec::new();
        }
        match (lo <= eps, hi >= PI - eps) {
            (true, true) => vec![(0.0, TAU)],
            (true, false) => vec![(-hi, hi)],
            (false, true) => vec![(lo, TAU - lo)],
            (false, false) => vec![(lo, hi), (-hi, -lo)],
        }
    }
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

    /// Notes the map's identification of contact `id`: `true_class` when the class the
    /// player identified her as is her own (8.9 (A?)). The last word holds.
    pub fn set_identification(&mut self, id: opensh_sim::UnitId, true_class: bool) {
        self.identified.insert(id, true_class);
    }

    /// The shapes of the picked ship: one per sensor she has (range above 0), the eyes'
    /// alone unless she is identified as her true class; nothing while the crew has not
    /// made her out or with no picked ship.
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
        let all = self.identified.get(&k.id).copied().unwrap_or(false);
        let round = opensh_sim::sensors::ALL_ROUND;
        [
            (SensorKind::Visual, r.visual, r.visual_arc),
            (SensorKind::Hydrophone, r.hydrophone, r.hydrophone_arc),
            (SensorKind::Sonar, r.sonar, r.sonar_arc),
            (SensorKind::Radar, r.radar, round),
        ]
        .into_iter()
        .filter(|(kind, range, _)| {
            (all || *kind == SensorKind::Visual) && range.is_finite() && *range > 0.0
        })
        .map(|(kind, range, arc)| SensorRing { kind, range, arc })
        .collect()
    }

    /// Draws the picked ship's shapes round her symbol, turned with her heading.
    pub(super) fn draw_selected_rings(&self, c: &mut Canvas, p: &Plot) {
        let Some(k) = self
            .selected
            .and_then(|id| self.contacts.contacts().into_iter().find(|k| k.id == id))
        else {
            return;
        };
        let width = self.layout_scale().max(1.0);
        for ring in self.selected_rings() {
            for (from, to) in ring.arcs() {
                let steps = ((to - from) / ARC_STEP).ceil().max(1.0) as usize;
                let points: Vec<DVec2> = (0..=steps)
                    .map(|i| {
                        let rel = from + (to - from) * i as f64 / steps as f64;
                        let at = k.pos + crate::tools::direction(k.heading + rel) * ring.range;
                        p.cam.to_screen(at, p.size)
                    })
                    .collect();
                c.polyline(&points, width, SENSOR_RING);
            }
        }
    }
}
