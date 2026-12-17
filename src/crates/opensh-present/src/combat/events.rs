//! The flashes, bursts and crashes of the simulation's events.

use super::*;

impl CombatTracker {
    /// Starts the flashes, bursts and crashes of `events` (`snap`: the state they belong
    /// to, for aim directions and sizes).
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        for e in events {
            let t = e.tick.seconds();
            match e.kind {
                SimEventKind::GunFired {
                    unit,
                    mount,
                    position,
                    target,
                    ..
                } => {
                    let aim = target
                        .and_then(|t| unit_of(snap, t))
                        .map(|t| t.position - position)
                        .filter(|d| d.length_squared() > 1.0)
                        .or_else(|| {
                            unit_of(snap, unit)
                                .map(|u| DVec3::new(u.heading.sin(), 0.05, -u.heading.cos()))
                        })
                        .unwrap_or(DVec3::NEG_Z);
                    self.flash(Shooter::Unit(unit), mount, position, aim, t);
                }
                // A shore battery or flak site: towards the boat it fires at.
                SimEventKind::LandGunFired {
                    site,
                    gun,
                    position,
                    target,
                } => {
                    let aim = unit_of(snap, target)
                        .map(|t| t.position - position)
                        .filter(|d| d.length_squared() > 1.0)
                        .unwrap_or(DVec3::NEG_Z);
                    self.flash(Shooter::Site(site), gun, position, aim, t);
                }
                SimEventKind::ShellBurst { position, air } => {
                    let size = self.size_at(position, AA_CALIBRE);
                    let seed = self.seed();
                    // A round bursting on land (beside a site, `y` its ground) throws up
                    // earth, not water: a hit's burst where it falls.
                    let ground = !air && position.y > GROUND_BURST_HEIGHT;
                    self.bursts.push(Pending {
                        kind: if air {
                            BurstKind::Flak
                        } else if ground {
                            BurstKind::Hit
                        } else {
                            BurstKind::Splash
                        },
                        position,
                        on_surface: !air && !ground,
                        time: t,
                        size,
                        seed,
                        effect: None,
                    });
                }
                SimEventKind::ShellHit { position, .. }
                | SimEventKind::LandSiteHit { position, .. } => {
                    let size = self.size_at(position, AA_CALIBRE);
                    let seed = self.seed();
                    self.bursts.push(Pending {
                        kind: BurstKind::Hit,
                        position,
                        on_surface: false,
                        time: t,
                        size,
                        seed,
                        effect: None,
                    });
                }
                SimEventKind::AircraftDamaged { unit, health } => {
                    self.splinter(unit, health, t, snap);
                }
                SimEventKind::AircraftDestroyed { unit, .. } => {
                    self.falling.insert(unit);
                    self.splinter(unit, 0.0, t, snap);
                }
                SimEventKind::AircraftCrashed { unit, position } => {
                    self.falling.remove(&unit);
                    self.health.remove(&unit);
                    let size =
                        unit_of(snap, unit).map_or(20.0, |u| u.beam.max(u.length).max(5.0) as f32);
                    let seed = self.seed();
                    let model = unit_of(snap, unit).map_or_else(|| "".into(), |u| u.model.clone());
                    self.crashes.push(Crashed {
                        position,
                        time: t,
                        size,
                        seed,
                        model,
                    });
                }
                SimEventKind::AircraftLanded { unit, .. } => {
                    self.falling.remove(&unit);
                    self.health.remove(&unit);
                }
                // A hedgehog salvo: a ring of small splashes where its bombs went in.
                SimEventKind::HedgehogFired {
                    position, count, ..
                } => self.hedgehog_splashes(snap, position, count, t),
                _ => {}
            }
        }
    }

    /// A hedgehog salvo: a ring of small splashes where its bombs went in (the
    /// snapshot's contact bombs near the aim point, else a ring of the usual size).
    fn hedgehog_splashes(&mut self, snap: &Snapshot, position: DVec3, count: u32, t: f64) {
        let reach = (HEDGEHOG_RING * 4.0).powi(2);
        let mut points: Vec<DVec3> = snap
            .depth_charges
            .iter()
            .filter(|c| c.contact)
            .map(|c| c.position)
            .filter(|p| (p.x - position.x).powi(2) + (p.z - position.z).powi(2) <= reach)
            .collect();
        if points.is_empty() {
            points = (0..count)
                .map(|k| {
                    let a = std::f64::consts::TAU * f64::from(k) / f64::from(count.max(1));
                    position + heading_vector(a) * HEDGEHOG_RING
                })
                .collect();
        }
        let n = points.len().max(1) as f64;
        for (k, p) in points.into_iter().enumerate() {
            let seed = self.seed();
            self.bursts.push(Pending {
                kind: BurstKind::Splash,
                position: DVec3::new(p.x, 0.0, p.z),
                on_surface: true,
                time: t + HEDGEHOG_SPREAD_TIME * k as f64 / n,
                size: HEDGEHOG_SPLASH,
                seed,
                effect: None,
            });
        }
    }
}
