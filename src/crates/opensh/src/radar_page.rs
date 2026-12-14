//! The radar station page (the data's `Radar_view`, key R; `Radar_toggle_range`): a plan
//! position indicator over the 3D view, fed by the boat's radar (`PlayerView::radar`,
//! `documentation/simulation/sensors.md`, "Radar, warning receivers and decoys").
//!
//! The data has no layout for the page (the command names the radio room's view and its
//! title string), so the scope is OpenSH's own, in the map's style: heading up, rings
//! at a quarter of the range, the beam, and the echoes as squares. The range scales are
//! the set's range, a half and a quarter of it (*guess*, `documentation/open-values.md`).

use crate::map::draw::{Canvas, Rgba};
use crate::text_ids as tx;
use glam::DVec2;
use opensh_gamesound::messages::Messages;
use opensh_render::RgbaImage;
use opensh_sim::Snapshot;

/// The range scales as shares of the set's range: the switch steps through them.
pub const SCALES: [f64; 3] = [1.0, 0.5, 0.25];

const BACKGROUND: Rgba = [4, 22, 8, 235];
const RING: Rgba = [40, 150, 60, 160];
const BEAM: Rgba = [90, 255, 120, 230];
const BLIP: Rgba = [170, 255, 130, 255];
const TEXT: Rgba = [140, 255, 150, 255];
const DIM: Rgba = [90, 160, 100, 255];

/// The next range scale after `index`.
pub fn next_scale(index: usize) -> usize {
    (index + 1) % SCALES.len()
}

/// The page at range scale `scale` (an index of [`SCALES`]) on a `width` × `height`
/// screen; `None` without a player boat.
pub fn draw(
    snap: &Snapshot,
    m: &Messages,
    scale: usize,
    width: u32,
    height: u32,
) -> Option<RgbaImage> {
    let player = snap.player.as_ref()?;
    let heading = snap
        .units
        .iter()
        .find(|u| u.id == player.id)
        .map_or(0.0, |u| u.heading);
    let mut c = Canvas::new(width, height, [0, 0, 0, 0]);
    let centre = DVec2::new(f64::from(width) * 0.5, f64::from(height) * 0.5);
    let radius = f64::from(width.min(height)) * 0.42;
    c.disc(centre, radius, BACKGROUND);
    for k in 1..=4 {
        c.circle(centre, radius * f64::from(k) / 4.0, 1.0, RING);
    }
    for k in 0..12 {
        let a = f64::from(k) * std::f64::consts::TAU / 12.0;
        let d = DVec2::new(a.sin(), -a.cos());
        let long = k % 3 == 0;
        c.line(
            centre + d * radius * if long { 0.0 } else { 0.94 },
            centre + d * radius,
            1.0,
            RING,
        );
    }
    let text_scale = if height >= 700 { 2 } else { 1 };
    let top = (centre.y - radius) as i32 - Canvas::text_height(text_scale) * 2;
    let Some(radar) = player.radar.as_ref() else {
        centred(
            &mut c,
            centre.x,
            top,
            m.text(tx::NO_RADAR),
            TEXT,
            text_scale,
        );
        return Some(c.into_image());
    };
    let range = radar.max_range * SCALES[scale % SCALES.len()];
    let state = m.text(match (radar.on, radar.working) {
        (false, _) => tx::RADAR_OFF,
        (true, false) => tx::NOT_WORKING,
        (true, true) => match radar.mode {
            opensh_sim::sensors::radar::RadarMode::Sweep => tx::SWEEP,
            opensh_sim::sensors::radar::RadarMode::Focus { .. } => tx::FOCUS,
        },
    });
    let km = format!("{:.1}", range / 1000.0);
    let title = m.line(tx::RADAR_TITLE, &[&radar.name, state, &km]);
    centred(&mut c, centre.x, top, &title, TEXT, text_scale);
    for k in 1..=4 {
        let label = format!("{:.1}", range * f64::from(k) / 4000.0);
        let at = centre + DVec2::new(3.0, -radius * f64::from(k) / 4.0 + 2.0);
        c.text(at.x as i32, at.y as i32, &label, DIM, 1);
    }
    c.text(
        centre.x as i32 - 4,
        (centre.y - radius) as i32 + 4,
        "N",
        DIM,
        1,
    );
    if radar.on && radar.working {
        let b = radar.beam;
        c.line(
            centre,
            centre + DVec2::new(b.sin(), -b.cos()) * radius,
            2.0,
            BEAM,
        );
        for rc in &radar.contacts {
            let r = rc.range / range;
            if r > 1.0 {
                continue;
            }
            let a = rc.bearing - heading;
            let at = centre + DVec2::new(a.sin(), -a.cos()) * radius * r;
            c.fill_rect(at.x as i32 - 3, at.y as i32 - 3, 7, 7, BLIP);
        }
        let held = format!("{} CONTACTS", radar.contacts.len());
        centred(
            &mut c,
            centre.x,
            (centre.y + radius) as i32 + 6,
            &held,
            TEXT,
            text_scale,
        );
    }
    Some(c.into_image())
}

/// Text centred on `x`.
fn centred(c: &mut Canvas, x: f64, y: i32, text: &str, color: Rgba, scale: u32) {
    let w = Canvas::text_width(text, scale);
    c.text(x as i32 - w / 2, y, text, color, scale);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_range_switch_cycles() {
        let mut i = 0;
        for _ in 0..SCALES.len() {
            i = next_scale(i);
        }
        assert_eq!(i, 0);
    }
}
