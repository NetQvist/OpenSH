//! Sampling the trails, hull tracks, sites and spills from each snapshot.

use super::*;

impl EffectsTracker {
    /// Samples the trails from a snapshot (call with every published snapshot, or at least
    /// every [`TRAIL_INTERVAL`]); forgets units that are gone and old samples.
    pub fn observe(&mut self, snap: &Snapshot) {
        let now = snap.tick.seconds();
        self.observe_sites(snap, now);
        self.observe_spills(snap, now);
        self.observe_hulls(snap, now);
        self.observe_headings(snap);
        self.observe_spent(snap, now);
        self.observe_trails(snap, now);
        self.bursts.retain(|b| !b.over(now));
        self.observe_zone_fx(snap, now);
        self.observe_launchers(snap, now);
        // A hit no loss followed within the window no longer matters.
        self.hits
            .retain(|_, (t, _)| now >= *t && now - *t <= BREAK_BURST_WINDOW);
    }

    /// The land sites under fire ([`site_fires`]).
    fn observe_sites(&mut self, snap: &Snapshot, now: f64) {
        // Land sites under fire: kept while hurt (a site the snapshot no longer lists,
        // streamed out with its group, is dropped).
        self.sites
            .retain(|k, _| snap.land.iter().any(|s| s.site == *k));
        for s in snap.land.iter().filter(|s| s.destroyed || s.health < 1.0) {
            let e = self.sites.entry(s.site).or_insert(SiteDamage {
                position: s.position,
                health: s.health,
                destroyed_at: None,
            });
            e.position = s.position;
            e.health = s.health;
            if s.destroyed && e.destroyed_at.is_none() {
                e.destroyed_at = Some(now);
            }
        }
    }

    /// The patches of burning oil ([`oil_fires`]).
    fn observe_spills(&mut self, snap: &Snapshot, now: f64) {
        // Burning oil: remembered until its column has drifted off ([`oil_out_for`]).
        // The units in play's and the removed units' (`Snapshot::removed_oil`).
        for (k, o) in snap.burning_oil() {
            self.spills.insert((o.source, o.since.0), (*o, k));
        }
        self.spills
            .retain(|_, (o, _)| oil_out_for(o, now) <= FIRE_SMOKE_LIFE);
    }

    /// The boats' stream nodes and vertical motion, their decks' crossings of the sea level.
    fn observe_hulls(&mut self, snap: &Snapshot, now: f64) {
        self.hulls
            .retain(|id, _| snap.unit(*id).is_some_and(|u| u.alive));
        self.calm
            .retain(|id, _| snap.unit(*id).is_some_and(|u| u.alive));
        // The stream sets' nodes crossing the calm sea as the boats dive and surface.
        {
            let streams = self.streams.0.get_mut().unwrap_or_else(|e| e.into_inner());
            streams.retain(|id| snap.unit(id).is_some_and(|u| u.alive));
            for u in snap
                .units
                .iter()
                .filter(|u| u.kind == UnitKind::Submarine && u.alive)
            {
                if let Some(set) = self.hull_strips.stream_set(&u.class) {
                    streams.observe(now, u, set);
                }
            }
        }
        for u in snap
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::Submarine && u.alive)
        {
            // The calm-water height: a surfaced boat riding the waves neither dives nor
            // surfaces with every crest (the wave heave is not a crossing).
            let calm_y = u.position.y - u.heave;
            self.calm
                .entry(u.id)
                .or_default()
                .push(cut::CalmSample::of(u, now));
            let above = deck_height(u.beam, calm_y) > 0.0;
            let track = self.hulls.entry(u.id).or_insert(HullTrack {
                t: now,
                y: calm_y,
                rate: 0.0,
                above,
                crossed: None,
            });
            let dt = now - track.t;
            if dt < 0.0 {
                // A restart: forget the history.
                *track = HullTrack {
                    t: now,
                    y: calm_y,
                    rate: 0.0,
                    above,
                    crossed: None,
                };
            } else if dt > 0.0 {
                let rate = (calm_y - track.y) / dt;
                let k = (dt / 2.0).min(1.0);
                track.rate += (rate - track.rate) * k;
                if above != track.above {
                    track.crossed = Some(now);
                }
                *track = HullTrack {
                    t: now,
                    y: calm_y,
                    above,
                    ..*track
                };
            }
        }
    }

    /// The ships' headings.
    fn observe_headings(&mut self, snap: &Snapshot) {
        self.headings.retain(|id, _| snap.unit(*id).is_some());
        for u in snap
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::Ship && u.alive)
        {
            self.headings.insert(u.id, u.heading);
        }
    }

    /// The spent torpedoes' trails.
    fn observe_spent(&mut self, snap: &Snapshot, now: f64) {
        // A torpedo that is gone leaves its trail to fade; units no longer reported, or
        // stopped, free theirs.
        for u in &snap.units {
            let spent = u.kind == UnitKind::Torpedo && !u.alive;
            if spent && let Some(samples) = self.trails.remove(&u.id).filter(|t| !t.is_empty()) {
                let kind = self.torpedo_wake(&u.class, u.position.y.min(0.0).abs() as f32);
                self.spent.entry(u.id).or_insert(SpentTrail {
                    end: now,
                    position: u.position,
                    heading: u.heading,
                    kind,
                    samples,
                });
            }
        }
        self.spent
            .retain(|_, s| now >= s.end && now - s.end <= TORPEDO_TRAIL_LIFETIME);
    }

    /// The moving units' trails, sampled on the lattice of simulation time.
    fn observe_trails(&mut self, snap: &Snapshot, now: f64) {
        let present = |id: &UnitId| snap.unit(*id).is_some();
        self.trails.retain(|id, _| present(id));
        self.seen.retain(|id, _| present(id));
        self.runs.retain(|id, _| present(id));
        for u in &snap.units {
            let moving = u.alive && u.speed.abs() > 0.1;
            if !moving {
                self.trails.remove(&u.id);
                self.seen.remove(&u.id);
                self.runs.remove(&u.id);
                continue;
            }
            let trail = self.trails.entry(u.id).or_default();
            let seen = self.seen.insert(u.id, (now, u.position, u.heading));
            // A sample from the future (a restart) or one the unit cannot have come from
            // (a teleport, a slot taken by another unit) starts a new trail: kept, it would
            // draw a foam band from the old place to the new, ahead of the bow too.
            let jumped = trail.front().is_some_and(|(t, p, ..)| {
                let dt = now - t;
                dt < 0.0 || (u.position - *p).length() > TRAIL_JUMP_M + 2.0 * u.speed.abs() * dt
            });
            if jumped {
                trail.clear();
            }
            let from = seen.filter(|(t, _, _)| *t < now && !jumped && !trail.is_empty());
            let Some((t0, p0, h0)) = from else {
                if trail.is_empty() {
                    trail.push_front(trail_sample(now, u.position, u.heading));
                }
                continue;
            };
            // The way run ahead since the last snapshot (astern: back).
            *self.runs.entry(u.id).or_default() += (u.position - p0).dot(heading_vector(u.heading));
            // Every TRAIL_INTERVAL, and more often while the unit turns (a hard-over boat,
            // a torpedo's gyro turn), so the renderer's curve keeps the arc; on the lattice
            // of simulation time between the last snapshot and this one.
            let turn = wrap_pi_shifted(u.heading - h0);
            let start = t0.max(now - TRAIL_LIFETIME);
            let mut k = (start / TRAIL_LATTICE).floor() + 1.0;
            while k * TRAIL_LATTICE <= now {
                let tau = k * TRAIL_LATTICE;
                k += 1.0;
                let a = (tau - t0) / (now - t0);
                let heading = h0 + turn * a;
                if trail.front().is_none_or(|(t, _, h, _)| {
                    tau - t >= TRAIL_INTERVAL
                        || (tau - t >= TRAIL_TURN_MIN_INTERVAL
                            && wrap_pi_shifted(heading - h).abs() >= TRAIL_TURN_STEP)
                }) {
                    trail.push_front(trail_sample(tau, p0.lerp(u.position, a), heading));
                }
            }
            while trail.back().is_some_and(|(t, ..)| now - t > TRAIL_LIFETIME)
                || trail.len() > MAX_TRAIL_POINTS
            {
                trail.pop_back();
            }
        }
    }
}

impl EffectsTracker {
    /// Ties each new zone effect to its ship (its place in the ship's own frame from the
    /// first snapshot that has the ship) and drops the finished ones and those of ships
    /// that are gone.
    fn observe_zone_fx(&mut self, snap: &Snapshot, now: f64) {
        self.zone_fx
            .retain(|z| !z.over(now) && snap.unit(z.unit).is_some());
        for z in self.zone_fx.iter_mut().filter(|z| z.offset.is_none()) {
            if let Some(u) = snap.unit(z.unit) {
                let rot = opensh_sim::pose::pose_rotation(u.heading, u.pitch, u.roll);
                z.offset = Some(rot.inverse() * (z.position - u.position).as_vec3());
            }
        }
    }
}
