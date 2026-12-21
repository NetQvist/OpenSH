//! The after-action map (`documentation/game/maps.md`, "After-action map"): every unit's
//! track over a played replay, the torpedo runs, the depth-charge drops, the hits and the
//! sinkings, drawn up to a time chosen on a slider along the bottom. The battle is over, so
//! it shows the truth (every unit, not the crew's contacts).
//!
//! [`Battle`] is filled from a full-speed run of the replay ([`Battle::sample`] after each
//! tick with the tick's events; the game's `opensh::replay::after_action`), [`Battle::outcome`]
//! sums it up, and [`AfterActionView`] draws it into a [`Canvas`] with its time slider
//! (keys and clicks move the time). The look is ours: the attack map's pale blue paper, the
//! sides' contact colours, torpedo runs dashed.

use glam::DVec2;
use opensh_sim::state::Side;
use opensh_sim::{SimEvent, SimEventKind, SimState, UnitId, UnitKind};

use crate::draw::{Canvas, Rgba};
use crate::palette;
use crate::view::{MapCamera, duration_text, scale_bar};

/// Ticks between two track points (10 s of simulation; *ours*): a 2-hour patrol's tracks
/// are some 720 points a unit. Torpedoes are sampled every [`TORPEDO_SAMPLE_EVERY`].
pub const SAMPLE_EVERY: u64 = 200;
/// Ticks between two points of a torpedo's run (2 s; *ours*: a run lasts minutes).
pub const TORPEDO_SAMPLE_EVERY: u64 = 40;
/// The slider's height and the margin round the chart (pixels at layout scale 1; *ours*).
const SLIDER_H: f64 = 28.0;
const MARGIN: f64 = 24.0;
/// The paper (the attack map's open-sea colour) and the slider's colours (*ours*).
const PAPER: Rgba = [102, 150, 165, 255];
const SLIDER_BACK: Rgba = [20, 28, 32, 220];
const SLIDER_DONE: Rgba = [200, 190, 120, 255];
const INK: Rgba = [240, 240, 230, 255];
/// The player's boat, torpedo runs, charge drops, hits and sinkings (*ours*).
const PLAYER: Rgba = [15, 25, 55, 255];
const TORPEDO: Rgba = [79, 83, 13, 255];
const CHARGE: Rgba = [20, 40, 120, 230];
const HIT: Rgba = [230, 120, 0, 255];
const SUNK: Rgba = [10, 10, 10, 255];

/// One point of a track: seconds of simulated time and the plane position (east, north; m).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackPoint {
    /// Seconds since the scenario's start.
    pub t: f64,
    /// Plane position (m).
    pub at: DVec2,
}

/// A unit's track.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// The unit.
    pub unit: UnitId,
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: UnitKind,
    /// Its side.
    pub side: Side,
    /// The player's boat.
    pub player: bool,
    /// Its points, oldest first.
    pub points: Vec<TrackPoint>,
    /// When it sank, ran out or was taken out of play (seconds).
    pub ended: Option<f64>,
    /// It sank (a ship or boat; a torpedo's end is not a sinking).
    pub sunk: bool,
}

/// Something that happened at a point: a charge dropped, a hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    /// Seconds since the scenario's start.
    pub t: f64,
    /// Plane position (m).
    pub at: DVec2,
}

/// What a replay's battle came to ([`Battle::outcome`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Outcome {
    /// Ships and boats sunk (the player's boat included).
    pub sunk: u32,
    /// The player's boat sank.
    pub boat_sunk: bool,
    /// Torpedoes fired.
    pub torpedoes: u32,
    /// Torpedo hits that went off.
    pub hits: u32,
    /// Depth charges dropped (racks and throwers).
    pub charges: u32,
    /// The player's boat's hull integrity at the end (0..1; 1 undamaged).
    pub boat_integrity: f64,
}

impl Outcome {
    /// The outcome as `name=value` lines, for test output and its comparison.
    pub fn lines(&self) -> Vec<String> {
        vec![
            format!("sunk={}", self.sunk),
            format!("boat_sunk={}", self.boat_sunk),
            format!("torpedoes={}", self.torpedoes),
            format!("hits={}", self.hits),
            format!("charges={}", self.charges),
            format!("boat_integrity={:.3}", self.boat_integrity),
        ]
    }
}

/// A replay's battle as the after-action map shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Battle {
    /// Seconds at the first and the last sample.
    pub span: (f64, f64),
    /// Every unit's track, by unit order.
    pub tracks: Vec<Track>,
    /// Depth charges where they entered the water.
    pub charges: Vec<Mark>,
    /// Torpedo hits that went off.
    pub hits: Vec<Mark>,
    /// Torpedoes fired.
    pub torpedoes: u32,
    /// The player's boat's last hull integrity reported.
    boat_integrity: Option<f64>,
}

impl Battle {
    /// A battle beginning at `state` (its units' first points).
    pub fn new(state: &SimState) -> Battle {
        let t = state.tick.seconds();
        let mut b = Battle {
            span: (t, t),
            ..Battle::default()
        };
        b.take_points(state, true);
        b
    }

    /// After a tick: its events, and the units' points when one is due (and at every end:
    /// a sinking, a torpedo's run ending).
    pub fn sample(&mut self, state: &SimState, events: &[SimEvent]) {
        let t = state.tick.seconds();
        let mut ended = false;
        for e in events {
            match &e.kind {
                SimEventKind::TorpedoFired { .. } => self.torpedoes += 1,
                SimEventKind::TorpedoHit { position, .. } => self.hits.push(Mark {
                    t,
                    at: DVec2::new(position.x, -position.z),
                }),
                SimEventKind::DepthChargeLaunched { position, .. } => self.charges.push(Mark {
                    t,
                    at: DVec2::new(position.x, -position.z),
                }),
                SimEventKind::Damaged { unit, integrity }
                    if state.units.get(unit.index()).is_some_and(|u| u.player) =>
                {
                    self.boat_integrity = Some(*integrity);
                }
                SimEventKind::Sunk { unit } => {
                    if let Some(tr) = self.tracks.get_mut(unit.index()) {
                        tr.sunk = true;
                    }
                    ended = true;
                }
                SimEventKind::TorpedoRanOut { .. } => ended = true,
                _ => {}
            }
        }
        let tick = state.tick.0;
        let due = tick.is_multiple_of(SAMPLE_EVERY);
        let torpedoes = tick.is_multiple_of(TORPEDO_SAMPLE_EVERY);
        if due || torpedoes || ended || state.units.len() > self.tracks.len() {
            self.take_points(state, due || ended);
        }
        self.span.1 = t;
    }

    /// Points of the units in play (all when `all`, else the new ones and the torpedoes);
    /// a unit gone gets its end time once.
    fn take_points(&mut self, state: &SimState, all: bool) {
        let t = state.tick.seconds();
        for (i, (u, b)) in state.units.iter().zip(&state.bodies).enumerate() {
            if i >= self.tracks.len() {
                self.tracks.push(Track {
                    unit: UnitId(i as u32),
                    name: u.name.clone(),
                    kind: u.kind,
                    side: u.side,
                    player: u.player,
                    points: Vec::new(),
                    ended: None,
                    sunk: false,
                });
            }
            let tr = &mut self.tracks[i];
            if tr.ended.is_some() {
                continue;
            }
            let fresh = tr.points.is_empty();
            if !(all || fresh || u.kind == UnitKind::Torpedo) {
                continue;
            }
            tr.points.push(TrackPoint {
                t,
                at: DVec2::new(b.position.x, -b.position.z),
            });
            if !u.alive || u.removed {
                tr.ended = Some(t);
            }
        }
    }

    /// What the battle came to.
    pub fn outcome(&self) -> Outcome {
        let boat = self.tracks.iter().find(|t| t.player);
        Outcome {
            sunk: self.tracks.iter().filter(|t| t.sunk).count() as u32,
            boat_sunk: boat.is_some_and(|b| b.sunk),
            torpedoes: self.torpedoes,
            hits: self.hits.len() as u32,
            charges: self.charges.len() as u32,
            boat_integrity: self.boat_integrity.unwrap_or(1.0),
        }
    }

    /// The plane rectangle every track lies in: (south-west, north-east); `None` without
    /// points.
    pub fn bounds(&self) -> Option<(DVec2, DVec2)> {
        let mut points = self
            .tracks
            .iter()
            .flat_map(|t| t.points.iter().map(|p| p.at));
        let first = points.next()?;
        Some(points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }
}

/// Where a track stands at `t`: interpolated between its points; `None` before its first
/// point or after its end.
pub fn position_at(track: &Track, t: f64) -> Option<DVec2> {
    let first = track.points.first()?;
    if t < first.t || track.ended.is_some_and(|e| t > e) {
        return None;
    }
    let i = track.points.partition_point(|p| p.t <= t);
    let a = track.points[i - 1];
    match track.points.get(i) {
        Some(b) if b.t > a.t => Some(a.at.lerp(b.at, (t - a.t) / (b.t - a.t))),
        _ => Some(a.at),
    }
}

/// The after-action map of a battle: the time shown, the view fitted to the tracks, the
/// slider along the bottom.
#[derive(Debug, Clone)]
pub struct AfterActionView {
    /// The battle.
    pub battle: Battle,
    /// The time shown (seconds; within the battle's span).
    time: f64,
}

impl AfterActionView {
    /// The map of `battle`, at its end.
    pub fn new(battle: Battle) -> AfterActionView {
        let time = battle.span.1;
        AfterActionView { battle, time }
    }

    /// The time shown.
    pub fn time(&self) -> f64 {
        self.time
    }

    /// Shows time `t` (kept within the battle).
    pub fn set_time(&mut self, t: f64) {
        let (a, b) = self.battle.span;
        self.time = t.clamp(a, b.max(a));
    }

    /// Moves the time by `seconds` (the keys: Left/Right a minute, with Shift ten; *ours*).
    pub fn step(&mut self, seconds: f64) {
        self.set_time(self.time + seconds);
    }

    /// The slider's track on a `size` screen at layout `scale` (x, y, width, height).
    fn slider_rect(size: DVec2, scale: f64) -> (f64, f64, f64, f64) {
        let h = SLIDER_H * scale;
        let m = MARGIN * scale;
        (m, size.y - h - m / 2.0, (size.x - 2.0 * m).max(1.0), h)
    }

    /// A click at screen point `at`: on the slider it moves the time there (true).
    pub fn click(&mut self, at: DVec2, size: DVec2, scale: f64) -> bool {
        let (x, y, w, h) = Self::slider_rect(size, scale);
        if at.x < x || at.x > x + w || at.y < y || at.y > y + h {
            return false;
        }
        let (a, b) = self.battle.span;
        self.set_time(a + (at.x - x) / w * (b - a));
        true
    }

    /// The camera that fits every track above the slider, north up.
    pub fn camera(&self, size: DVec2, scale: f64) -> MapCamera {
        let (lo, hi) = self
            .battle
            .bounds()
            .unwrap_or((DVec2::splat(-1000.0), DVec2::splat(1000.0)));
        let free = DVec2::new(
            size.x - 2.0 * MARGIN * scale,
            size.y - (SLIDER_H + 3.0 * MARGIN) * scale,
        )
        .max(DVec2::ONE);
        let extent = (hi - lo).max(DVec2::splat(500.0));
        let mpp = (extent.x / free.x).max(extent.y / free.y);
        let centre = (lo + hi) / 2.0 - DVec2::new(0.0, (SLIDER_H + MARGIN) * scale * mpp / 2.0);
        MapCamera { centre, mpp }
    }

    /// Draws the map at the time shown into `c` (its size is the screen's) at layout
    /// `scale`: the paper, every track up to the time with each unit's place, the torpedo
    /// runs dashed, the charges dropped and the hits so far, the sinkings, a scale bar and
    /// the slider with the time.
    pub fn render(&self, c: &mut Canvas, scale: f64) {
        let size = DVec2::new(f64::from(c.width()), f64::from(c.height()));
        let ls = scale.max(1.0);
        let text_scale = ls.round().max(1.0) as u32;
        c.fill_rect(0, 0, c.width() as i32, c.height() as i32, PAPER);
        let cam = self.camera(size, ls);
        let screen = |p: DVec2| cam.to_screen(p, size);
        let now = self.time;
        for m in self.battle.charges.iter().filter(|m| m.t <= now) {
            c.circle(screen(m.at), 3.0 * ls, ls, CHARGE);
        }
        for tr in &self.battle.tracks {
            let colour = track_colour(tr);
            let mut line: Vec<DVec2> = tr
                .points
                .iter()
                .take_while(|p| p.t <= now)
                .map(|p| screen(p.at))
                .collect();
            let here = position_at(tr, now);
            if let Some(h) = here {
                line.push(screen(h));
            }
            if tr.kind == UnitKind::Torpedo {
                for w in line.windows(2) {
                    c.dashed_line(w[0], w[1], ls, 5.0 * ls, 3.0 * ls, colour);
                }
                continue;
            }
            c.polyline(&line, if tr.player { 2.0 * ls } else { ls }, colour);
            if let Some(h) = here {
                c.disc(screen(h), 3.5 * ls, colour);
            }
            // A sinking: a black cross where the track ends.
            if tr.sunk
                && let (Some(end), Some(last)) = (tr.ended, tr.points.last())
                && end <= now
            {
                let p = screen(last.at);
                let d = 5.0 * ls;
                c.line(p - DVec2::splat(d), p + DVec2::splat(d), 2.0 * ls, SUNK);
                c.line(p + DVec2::new(-d, d), p + DVec2::new(d, -d), 2.0 * ls, SUNK);
            }
        }
        for m in self.battle.hits.iter().filter(|m| m.t <= now) {
            c.disc(screen(m.at), 4.0 * ls, HIT);
        }
        // The scale bar, upper left.
        let (_, px, label) = scale_bar(cam.mpp, 160.0 * ls);
        let (x0, y0) = (MARGIN * ls, MARGIN * ls);
        c.line(
            DVec2::new(x0, y0),
            DVec2::new(x0 + px, y0),
            2.0 * ls,
            palette::SCALE_INK,
        );
        c.text(
            x0 as i32,
            (y0 + 4.0 * ls) as i32,
            &label,
            palette::SCALE_INK,
            text_scale,
        );
        self.draw_slider(c, size, ls, text_scale);
    }

    fn draw_slider(&self, c: &mut Canvas, size: DVec2, ls: f64, text_scale: u32) {
        let (x, y, w, h) = Self::slider_rect(size, ls);
        c.fill_rect(x as i32, y as i32, w as i32, h as i32, SLIDER_BACK);
        let (a, b) = self.battle.span;
        let f = if b > a {
            (self.time - a) / (b - a)
        } else {
            1.0
        };
        let done = (w * f).round();
        c.fill_rect(
            x as i32,
            (y + h * 0.75) as i32,
            done as i32,
            (h * 0.25).max(1.0) as i32,
            SLIDER_DONE,
        );
        c.fill_rect(
            (x + done - 2.0 * ls) as i32,
            y as i32,
            (4.0 * ls) as i32,
            h as i32,
            SLIDER_DONE,
        );
        let label = format!(
            "{} / {}",
            duration_text(self.time - a),
            duration_text(b - a)
        );
        c.text(
            (x + 6.0 * ls) as i32,
            (y + 4.0 * ls) as i32,
            &label,
            INK,
            text_scale,
        );
    }
}

/// A track's ink: the player's boat dark, torpedoes olive, else the side's contact colour.
fn track_colour(t: &Track) -> Rgba {
    if t.player {
        return PLAYER;
    }
    if t.kind == UnitKind::Torpedo {
        return TORPEDO;
    }
    match t.side {
        Side::Axis => palette::SIDE_OWN,
        Side::Allies => palette::SIDE_ENEMY,
        Side::Neutral => palette::SIDE_NEUTRAL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use opensh_sim::{Body, Tick, UnitClass};

    /// A boat and a merchant 3 km apart, the merchant steaming east.
    fn state() -> SimState {
        let mut s = SimState::new(3);
        let class = s.add_class(UnitClass {
            name: "c".into(),
            model: String::new(),
            params: opensh_sim::state::ClassParams::Ship(Default::default()),
        });
        s.spawn(
            "Boat",
            UnitKind::Submarine,
            Side::Axis,
            class,
            true,
            Body::default(),
        );
        s.spawn(
            "Merchant",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position: DVec3::new(0.0, 0.0, -3000.0),
                ..Body::default()
            },
        );
        s
    }

    fn ev(tick: u64, kind: SimEventKind) -> SimEvent {
        SimEvent {
            tick: Tick(tick),
            kind,
        }
    }

    /// The merchant moved 10 m east a tick for `ticks`, a charge and a hit on the way, the
    /// merchant sunk at the end.
    fn battle(ticks: u64) -> Battle {
        let mut s = state();
        let mut b = Battle::new(&s);
        for _ in 0..ticks {
            s.tick = Tick(s.tick.0 + 1);
            s.bodies[1].position.x += 10.0;
            let mut events = Vec::new();
            if s.tick.0 == 100 {
                events.push(ev(
                    100,
                    SimEventKind::DepthChargeLaunched {
                        escort: UnitId(1),
                        position: DVec3::new(500.0, 0.0, -2000.0),
                        depth: 50.0,
                    },
                ));
                events.push(ev(
                    100,
                    SimEventKind::Damaged {
                        unit: UnitId(0),
                        integrity: 0.8,
                    },
                ));
            }
            if s.tick.0 == ticks {
                events.push(ev(
                    ticks,
                    SimEventKind::TorpedoHit {
                        torpedo: UnitId(9),
                        target: UnitId(1),
                        position: DVec3::new(4000.0, 0.0, -3000.0),
                    },
                ));
                events.push(ev(ticks, SimEventKind::Sunk { unit: UnitId(1) }));
                s.units[1].alive = false;
            }
            b.sample(&s, &events);
        }
        b
    }

    #[test]
    fn a_battle_keeps_tracks_marks_and_its_outcome() {
        let b = battle(400);
        assert_eq!(b.tracks.len(), 2);
        let m = &b.tracks[1];
        // The start, every 10 s and the sinking.
        let times: Vec<f64> = m.points.iter().map(|p| p.t).collect();
        assert_eq!(times, [0.0, 10.0, 20.0]);
        assert_eq!(m.ended, Some(20.0));
        assert!(m.sunk);
        assert_eq!(b.span, (0.0, 20.0));
        let o = b.outcome();
        assert_eq!((o.sunk, o.boat_sunk, o.hits, o.charges), (1, false, 1, 1));
        assert!((o.boat_integrity - 0.8).abs() < 1e-12);
        assert_eq!(o.lines()[0], "sunk=1");
        // Halfway between two points.
        let at = position_at(m, 5.0).unwrap();
        assert!((at.x - 1000.0).abs() < 1e-9 && (at.y - 3000.0).abs() < 1e-9);
        assert_eq!(position_at(m, 25.0), None, "gone after its end");
    }

    #[test]
    fn the_map_draws_up_to_the_time_on_its_slider() {
        let mut v = AfterActionView::new(battle(400));
        let size = DVec2::new(400.0, 300.0);
        let draw = |v: &AfterActionView| {
            let mut c = Canvas::new(400, 300, [0, 0, 0, 255]);
            v.render(&mut c, 1.0);
            c
        };
        let px = |c: &Canvas, p: DVec2| {
            let i = (p.y as usize * 400 + p.x as usize) * 4;
            let px = &c.image().pixels[i..i + 4];
            [px[0], px[1], px[2], px[3]]
        };
        let cam = v.camera(size, 1.0);
        let hit = cam.to_screen(DVec2::new(4000.0, 3000.0), size);
        let end = draw(&v);
        assert_eq!(px(&end, hit), HIT, "the hit at the end");
        // The slider: a click a quarter along shows a quarter of the battle.
        let (x, y, w, h) = AfterActionView::slider_rect(size, 1.0);
        assert!(v.click(DVec2::new(x + w / 4.0, y + h / 2.0), size, 1.0));
        assert!((v.time() - 5.0).abs() < 1e-9);
        assert!(!v.click(DVec2::new(5.0, 5.0), size, 1.0), "off the slider");
        let early = draw(&v);
        assert_eq!(px(&early, hit), PAPER, "no hit yet");
        v.step(-60.0);
        assert_eq!(v.time(), 0.0, "kept within the battle");
        v.step(600.0);
        assert_eq!(v.time(), 20.0);
    }
}
