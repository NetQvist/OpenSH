//! The radar station page (the data's `Radar_view`, key R; `Radar_toggle_range`): a plan
//! position indicator over the 3D view, fed by the boat's radar (`PlayerView::radar`,
//! `documentation/simulation/sensors-radar.md`, "Radar, warning receivers and decoys").
//!
//! The data has no layout for the page (the command names the radio room's view and its
//! title string), so the scope is OpenSH's own, in the map's style: heading up, rings
//! at a quarter of the range, the beam, and the echoes as squares. The range scales are
//! the set's range, a half and a quarter of it (*guess*, `documentation/open-values.md`).
//! The weather's clutter at the set (`opensh_sim::sensors::clutter`) shows as speckle:
//! the sea's thick round the centre and thinning out to its reach, the rain's over the
//! whole scope; it changes once a second of game time (*our choice*).

use glam::DVec2;
use opensh_gamesound::messages::Messages;
use opensh_map::draw::{Canvas, Rgba};
use opensh_player::text_ids as tx;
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
const SPECKLE: Rgba = [80, 200, 100, 150];
/// Speckle dots of a full sea's clutter and of the heaviest rain. *Our choice.*
const SEA_SPECKLE: f64 = 400.0;
/// See [`SEA_SPECKLE`].
const RAIN_SPECKLE: f64 = 160.0;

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
        let second = snap.tick.0 / u64::from(opensh_sim::time::TICKS_PER_SECOND);
        for (at, r) in speckle(radar, range, second) {
            let p = centre + at * radius * r;
            c.fill_rect(p.x as i32, p.y as i32, 2, 2, SPECKLE);
        }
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

/// The clutter's speckle on a scope of range `range` (m) in game second `second`: unit
/// directions and radii as shares of the scope (≤ 1). The sea's dots fall off as its
/// clutter does (radius `R·√(−ln u)` for the sea's reach `R`), the rain's spread evenly.
fn speckle(
    radar: &opensh_sim::sensors::radar::RadarView,
    range: f64,
    second: u64,
) -> impl Iterator<Item = (DVec2, f64)> {
    use opensh_core::rng::{splitmix64, unit_f64};
    let sea = (SEA_SPECKLE * radar.clutter.sea).round() as u64;
    let rain = (RAIN_SPECKLE * radar.clutter.rain).round() as u64;
    let reach = radar.clutter_range / range.max(1.0);
    (0..sea + rain).filter_map(move |k| {
        let h = splitmix64(second.wrapping_mul(0x9E37) ^ k);
        let (u, v) = (unit_f64(h), unit_f64(splitmix64(h)));
        let r = if k < sea {
            reach * (-(1.0 - u).ln()).sqrt()
        } else {
            u.sqrt()
        };
        let a = v * std::f64::consts::TAU;
        (r <= 1.0).then(|| (DVec2::new(a.sin(), -a.cos()), r))
    })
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

    #[test]
    fn the_clutter_speckles_the_scope_near_the_set_and_in_rain() {
        use opensh_sim::sensors::clutter::Clutter;
        let mut radar = opensh_sim::sensors::radar::RadarView {
            name: String::new(),
            on: true,
            working: true,
            beam: 0.0,
            beam_width: 0.1,
            mode: opensh_sim::sensors::radar::RadarMode::Sweep,
            max_range: 10_000.0,
            windows: Vec::new(),
            revolving: true,
            contacts: Vec::new(),
            clutter: Clutter::NONE,
            clutter_range: 3000.0,
        };
        assert_eq!(speckle(&radar, 10_000.0, 7).count(), 0, "calm and dry");
        radar.clutter = Clutter::of(6.0, 0.0);
        let sea: Vec<f64> = speckle(&radar, 10_000.0, 7).map(|(_, r)| r).collect();
        let near = sea.iter().filter(|&&r| r < 0.45).count();
        assert!(near > sea.len() * 3 / 4, "{near} of {}", sea.len());
        // It changes from one second to the next, and is the same within one.
        let again: Vec<f64> = speckle(&radar, 10_000.0, 7).map(|(_, r)| r).collect();
        let next: Vec<f64> = speckle(&radar, 10_000.0, 8).map(|(_, r)| r).collect();
        assert_eq!(sea, again);
        assert_ne!(sea, next);
        // Rain covers the whole scope.
        radar.clutter = Clutter::of(0.0, 1.0);
        let far = speckle(&radar, 10_000.0, 7)
            .filter(|(_, r)| *r > 0.7)
            .count();
        assert!(far > 30, "{far}");
    }
}
