//! Riding the waves: the sea under each hull sampled once per tick.

use super::*;

/// The waves' tick of the hull of `row` (unit index `i`), or its place in `due` when it
/// is due a sample of the sea (taken by [`sample_waves`]).
pub(super) fn ride_waves(
    row: &mut Row,
    i: usize,
    tick: Tick,
    mode: waves::Mode,
    due: &mut Vec<(usize, waves::Mode, bool)>,
) {
    match row.waves.sample_due(i as u32, tick, mode) {
        Some(fine) => due.push((i, mode, fine)),
        None => row.waves.step(tick, mode, None),
    }
}

/// Takes the samples of the sea the hulls in `scratch.due` are due (one evaluation of each
/// surface for all; the stations of several hulls through the components together,
/// [`waves::sample_stations`], the detailed sea's cold and warm starts in passes of their
/// own) and steps their waves. Each sample is to the bit what a sample of its hull alone
/// gives.
pub(super) fn sample_waves(state: &mut SimState, scratch: &mut WaveScratch) {
    let WaveScratch {
        due,
        samples,
        hulls,
        points,
        heights,
        drawn,
        seconds,
        heights2,
        drawn2,
        ..
    } = scratch;
    if due.is_empty() {
        return;
    }
    let tick = state.tick;
    let rate = |mode: waves::Mode| match mode {
        waves::Mode::Ride(r) => r.rate,
        waves::Mode::Off => 0,
    };
    let clock = waves::SeaClock::new(
        &state.sea,
        tick,
        std::array::from_fn(|r| due.iter().any(|d| !d.2 && rate(d.1) == r)),
        due.iter().any(|d| d.2),
    );
    samples.clear();
    samples.resize(due.len(), None);
    let (rows, bodies) = (&state.physics.rows, &state.bodies);
    // The cheap sea at each rate's time, then the detailed one's cold and warm starts.
    let passes = (0..waves::RATES.len())
        .map(|r| (waves::Pass::Coarse, r))
        .chain([(waves::Pass::Cold, 0), (waves::Pass::Warm, 0)]);
    for (pass, r) in passes {
        let Some(at) = clock.get(pass.fine(), r) else {
            continue;
        };
        hulls.clear();
        hulls.extend(due.iter().enumerate().filter_map(|(j, &(i, mode, fine))| {
            let warm = fine.then(|| rows[i].waves.warm_start(tick)).flatten();
            let this = match (fine, warm) {
                (false, _) => waves::Pass::Coarse,
                (true, None) => waves::Pass::Cold,
                (true, Some(_)) => waves::Pass::Warm,
            };
            (this == pass && (fine || rate(mode) == r))
                .then(|| rows[i].waves.stations(&bodies[i], mode))
                .flatten()
                .map(|st| (j, st, warm.unwrap_or_default()))
        }));
        waves::sample_stations(
            at,
            pass,
            hulls.iter().map(|h| (h.1, h.2)),
            points,
            heights,
            drawn,
        );
        // The hulls in a cross-fade sample the second level too, from the first's warm
        // start.
        seconds.clear();
        seconds.extend(
            hulls
                .iter()
                .enumerate()
                .filter_map(|(k, h)| h.1.second().map(|st| (k, st, h.2))),
        );
        if !seconds.is_empty() {
            waves::sample_stations(
                at,
                pass,
                seconds.iter().map(|h| (h.1, h.2)),
                points,
                heights2,
                drawn2,
            );
        }
        let mut second = seconds.iter().enumerate().peekable();
        for (k, (j, st, _)) in hulls.iter().enumerate() {
            let h = &heights[3 * k..3 * k + 3];
            let h2 = second.next_if(|(_, s)| s.0 == k).map(|(m, _)| {
                let h = &heights2[3 * m..3 * m + 3];
                [h[0], h[1], h[2]]
            });
            let d = pass
                .fine()
                .then(|| [drawn[3 * k], drawn[3 * k + 1], drawn[3 * k + 2]]);
            samples[*j] = Some((st.excitation([h[0], h[1], h[2]], h2), d));
        }
    }
    for (&(i, mode, _), sample) in due.iter().zip(samples.iter()) {
        let waves = &mut state.physics.rows[i].waves;
        if let Some((_, d)) = sample {
            waves.set_drawn(*d);
        }
        waves.step(tick, mode, sample.map(|s| s.0));
    }
}

impl WaveSea {
    pub(super) fn new(state: &SimState) -> Self {
        let config = state.sea.config();
        let viewers = state
            .players()
            .map(|id| {
                let p = state.bodies[id.index()].position;
                let visibility = crate::weather::visibility_at(state, p) * waves::SIGHT_MARGIN;
                let sight = if visibility > 0.0 {
                    visibility.min(waves::DETAIL_RANGE)
                } else {
                    waves::DETAIL_RANGE
                };
                (p, sight)
            })
            .collect();
        Self {
            waves: state.sea.has_waves(),
            hs: state.sea.significant_height(),
            peak_period: state.sea.peak_period(),
            direction: state.sea.wave_direction(),
            config,
            viewers,
        }
    }

    /// Share of the maximum speed kept in this sea (surface hulls; `scale`: the field's
    /// height scale where the hull is, `weather::local_sea`).
    pub(super) fn speed_factor(&self, p: &ShipParams, body: &Body, scale: f64) -> f64 {
        model::wave_speed_factor(self.hs * scale, p.hull.length, body.heading, self.direction)
    }

    /// How the floating hull at `body` rides: it follows the drawn sea in full (the
    /// reference point's depth factor is about 1 afloat).
    pub(super) fn mode(&self, body: &Body, player: bool, scale: f64) -> waves::Mode {
        let gain = self.config.depth_factor_in(body.depth(), self.peak_period);
        let ride = waves::Ride {
            scale,
            ..waves::Ride::surface(gain)
        };
        self.sampled(body, player, ride)
    }

    /// [`WaveSea::mode`] of a boat: the surface ride by the share of its waterplane out of
    /// the water, none once dived (the observer: submerged, the boat is not affected by the
    /// waves). A dived boat shallow enough for its periscopes or tower to reach the waves
    /// ([`waves::sensing_depth`]) still has the water over it sampled, for its sensors.
    pub(super) fn mode_submarine(
        &self,
        p: &SubmarineParams,
        body: &Body,
        player: bool,
        scale: f64,
    ) -> waves::Mode {
        let depth = body.depth();
        let waterplane =
            waves::waterplane_share(depth, model::SURFACED_TOLERANCE, p.tower_height());
        if waterplane >= 1.0 {
            return self.mode(body, player, scale);
        }
        let gain = self.config.depth_factor_in(depth, self.peak_period) * waterplane;
        let ride = waves::Ride {
            gain,
            waterplane,
            sense: depth <= waves::sensing_depth(p, self.hs * scale),
            fine: false,
            scale,
            rate: 0,
        };
        self.sampled(body, player, ride)
    }

    /// `ride` when in a player boat's sight and the motion (gain × `H_s`) is visible or
    /// the hull senses the water, sampled less often the farther it is from the nearest
    /// player boat ([`waves::RATES`]); otherwise idle (not sampled).
    pub(super) fn sampled(&self, body: &Body, player: bool, ride: waves::Ride) -> waves::Mode {
        let (distance, near) = if player || self.viewers.is_empty() {
            (0.0, true)
        } else {
            self.viewers
                .iter()
                .fold((f64::INFINITY, false), |(d, n), &(p, sight)| {
                    let dp = waves::horizontal_distance(p, body.position);
                    (d.min(dp), n || dp <= sight)
                })
        };
        // A player boat rides the detailed sea (every hull when there is no player): its
        // periscopes and the bridge meet the very waves drawn. Other hulls ride the cheap
        // one (a quarter of the components; `documentation/simulation/sea.md`).
        let ride = waves::Ride {
            fine: player || self.viewers.is_empty(),
            rate: waves::rate_at(distance),
            ..ride
        };
        let ride = if !self.waves || !near {
            ride.idle()
        } else if ride.gain * ride.scale * self.hs < waves::MIN_MOTION {
            waves::Ride { gain: 0.0, ..ride }
        } else {
            ride
        };
        waves::Mode::Ride(ride)
    }
}
