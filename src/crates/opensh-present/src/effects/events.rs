//! Bursts from the simulation's events.

use super::*;

impl EffectsTracker {
    fn burst(
        &mut self,
        kind: PointEffectKind,
        position: DVec3,
        on_surface: bool,
        start: f64,
        strength: f32,
    ) {
        self.count = self.count.wrapping_add(1);
        let seed = self.count.wrapping_mul(0x9E37_79B9);
        self.bursts.push(Burst {
            kind,
            position,
            on_surface,
            start,
            strength,
            seed,
        });
        // The launchers of the effect that plays: a burst stands where it started, so the
        // renderer's choice there is the one made here.
        if let PointEffectKind::Data(effect) = kind
            && let Some(PointEffectKind::Data(played) | PointEffectKind::DataChosen(played)) =
                self.start_kind(effect, position.y)
        {
            self.start_launchers(played, launchers::Owner::Effect(seed), start);
        }
    }

    /// Starts the bursts of `events`.
    pub fn on_events(&mut self, events: &[SimEvent]) {
        crate::launch::record(&mut self.launches, events);
        for e in events {
            let t = e.tick.seconds();
            if let SimEventKind::ZoneEffect {
                unit,
                zone,
                position,
                name,
            } = &e.kind
            {
                self.start_zone_effect(*unit, *zone, *position, name, t);
            }
            // A boat room repaired below its lowest effect line: the effect is released and
            // dies away (twoteam/damage_control_spec_two_team.md 2.2 (A)).
            if let SimEventKind::ZoneEffectStopped { unit, zone } = e.kind {
                for fx in &mut self.zone_fx {
                    if fx.unit == unit && fx.zone == zone && fx.end > t {
                        fx.end = t;
                    }
                }
            }
            // A fire's data effect starts its launchers (the renderer draws the fire
            // itself, from the snapshot's fire spots).
            if let SimEventKind::FireStarted {
                unit, zone, kind, ..
            } = e.kind
            {
                self.start_fire_launchers(unit, zone, kind, t);
            }
            if let SimEventKind::CargoExplosionEffect {
                position, effect, ..
            } = &e.kind
            {
                self.start_cargo_explosion(*position, effect, t);
            }
            match e.kind {
                SimEventKind::TorpedoHit {
                    position,
                    target,
                    torpedo,
                } => {
                    // The water is thrown up outside the hull's side, towards where the
                    // torpedo came from (its last heading), so the column stands in front
                    // of the hull as seen from the shooter.
                    let back = self
                        .trails
                        .get(&torpedo)
                        .and_then(|t| t.front())
                        .map_or(DVec3::ZERO, |&(_, _, h, _)| {
                            -heading_vector(h) * IMPACT_STANDOFF
                        });
                    let column = position + back;
                    self.burst(PointEffectKind::WaterColumn, column, true, t, IMPACT_COLUMN);
                    if let Some(&h) = self.headings.get(&target) {
                        for side in [-1.0, 1.0] {
                            let p = column + heading_vector(h) * (side * IMPACT_SPREAD);
                            self.burst(
                                PointEffectKind::WaterColumn,
                                p,
                                true,
                                t,
                                IMPACT_SIDE_COLUMN,
                            );
                        }
                    }
                    // No fireball of its own: the data's torpedo explosion
                    // (`@ref_torp_great_explosion`) is white water and a white splash; the
                    // fire comes with a break (a fire burst there, below) and the fires it
                    // starts. Where a break would burst: a few metres above the waterline.
                    let up = DVec3::new(position.x, position.y.max(0.0) + 3.0, position.z);
                    self.hits.insert(target, (t, up));
                }
                SimEventKind::Sunk { unit } => {
                    if let Some((hit, at)) = self.hits.remove(&unit)
                        && (0.0..=BREAK_BURST_WINDOW).contains(&(t - hit))
                    {
                        self.burst(PointEffectKind::Explosion, at, false, t, BREAK_FIRE);
                        let along = self
                            .headings
                            .get(&unit)
                            .map_or(DVec3::X, |&h| heading_vector(h));
                        for (d, delay, strength) in BREAK_SECONDARIES {
                            let p = at + along * d;
                            self.burst(PointEffectKind::Explosion, p, false, t + delay, strength);
                        }
                        let (d, delay) = BREAK_FLASH;
                        self.burst(
                            PointEffectKind::Flash,
                            at + along * d,
                            false,
                            t + delay,
                            1.0,
                        );
                    }
                }
                SimEventKind::DepthChargeDetonated { position, .. }
                | SimEventKind::MineDetonated { position, .. } => {
                    // At its depth under water, then the sea's answer above it (a mine
                    // goes off like a charge at its depth).
                    for b in depth_charge_bursts(-position.y, self.charges.as_ref()) {
                        self.burst(b.kind, position, b.on_surface, t + b.delay, b.strength);
                    }
                }
                SimEventKind::StoreHit { position, .. } => {
                    self.burst(
                        PointEffectKind::Explosion,
                        position,
                        false,
                        t,
                        BOMB_STRENGTH,
                    );
                    // The blast's shock ring on the sea. A bomb that strikes a hull explodes
                    // there and is not also a charge (the simulation sends the others in as
                    // charges, `DepthChargeDetonated`), so no second ring comes from there.
                    let surface = DVec3::new(position.x, 0.0, position.z);
                    self.burst(PointEffectKind::ShockRing, surface, true, t, BOMB_STRENGTH);
                }
                // A land site destroyed: its magazine or structure goes up (*our choice*:
                // a bomb's explosion, the data has no land unit's).
                SimEventKind::LandSiteDestroyed { position, .. } => {
                    let up = position + DVec3::Y * SITE_FIRE_HEIGHT;
                    self.burst(PointEffectKind::Explosion, up, false, t, BOMB_STRENGTH);
                }
                // An explosive object went off: its record's effect from the particle
                // library, where it stood (the data's; no debris of its own, *ours*).
                SimEventKind::ExplosiveDetonated {
                    position,
                    effect: Some(object),
                    ..
                } => {
                    match self
                        .library_ids
                        .binary_search_by_key(&object, |(i, _)| *i)
                        .ok()
                        .map(|i| self.library_ids[i].1)
                    {
                        Some(id) => self.burst(PointEffectKind::Data(id), position, false, t, 1.0),
                        None => tracing::warn!(
                            "explosive effect {object}: not a registered effect; not shown"
                        ),
                    }
                }
                SimEventKind::DepthChargeLaunched { position, .. } => {
                    match self.charges {
                        // The data's splash, and its bubbles a little under the entry (*our
                        // pairing*: the sinking charge's).
                        Some(c) => {
                            if let Some(id) = c.splash {
                                self.burst(PointEffectKind::Data(id), position, true, t, 1.0);
                            }
                            if let Some(id) = c.bubbles {
                                let below = position - DVec3::Y * CHARGE_BUBBLES_DEPTH;
                                self.burst(PointEffectKind::Data(id), below, false, t, 1.0);
                            }
                        }
                        None => self.burst(PointEffectKind::ShellSplash, position, true, t, 0.02),
                    }
                }
                _ => {}
            }
        }
    }

    /// A ship's cargo explosion plays the cargo's own effect (`Zones.cfg` `AmmoExplosion` /
    /// `FuelExplosion`, `twoteam/behaviour_spec_two_team.md` 6.8 (A)) at the zone, once at its
    /// library size, unscaled (the zone's size sets the blast's strength and reach in the
    /// simulation, not the picture). A name the library lacks is logged once.
    fn start_cargo_explosion(&mut self, position: DVec3, name: &str, t: f64) {
        let Some(effect) = self
            .zone_names
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, id)| *id)
        else {
            if self.zone_unknown.insert(name.to_ascii_lowercase()) {
                tracing::warn!("cargo effect {name}: not in the particle library; not shown");
            }
            return;
        };
        self.burst(PointEffectKind::Data(effect), position, false, t, 1.0);
    }

    /// A damage zone's named effect starts: the data's effect of that name, at the zone on
    /// the ship. The zone's earlier effect ends (a higher line takes over, no dice;
    /// `twoteam/behaviour_spec_two_team.md` 6.6 (A)); a name the particle library lacks is
    /// logged once.
    fn start_zone_effect(&mut self, unit: UnitId, zone: u16, position: DVec3, name: &str, t: f64) {
        let Some(effect) = self
            .zone_names
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, id)| *id)
        else {
            if self.zone_unknown.insert(name.to_ascii_lowercase()) {
                tracing::warn!("zone effect {name}: not in the particle library; not shown");
            }
            return;
        };
        for old in &mut self.zone_fx {
            if old.unit == unit && old.zone == zone && old.end > t {
                old.end = t;
            }
        }
        // Chosen where it starts: the zone's height above the sea then.
        let Some(kind) = self.start_kind(effect, position.y) else {
            return;
        };
        let (PointEffectKind::Data(effect) | PointEffectKind::DataChosen(effect)) = kind else {
            return;
        };
        self.count = self.count.wrapping_add(1);
        let seed = self.count.wrapping_mul(0x9E37_79B9);
        self.zone_fx.push(ZoneFx {
            unit,
            zone,
            kind,
            position,
            offset: None,
            start: t,
            end: f64::INFINITY,
            seed,
        });
        self.start_launchers(effect, launchers::Owner::Effect(seed), t);
    }
}
