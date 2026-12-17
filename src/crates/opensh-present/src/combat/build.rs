//! Building one frame's combat effects.

use super::*;

impl CombatTracker {
    /// The combat effects of a frame.
    pub fn build(&self, input: &CombatInput<'_>) -> CombatBuffers {
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        let now = input.time;
        let mut out = CombatBuffers {
            time: now,
            wind: Vec3::new(input.wind.x as f32, 0.0, input.wind.y as f32),
            props: input.props.to_vec(),
            ..CombatBuffers::default()
        };
        out.flashes = self
            .flashes
            .iter()
            .filter(|f| f.fired <= now && now - f.fired <= f64::from(FLASH_LIFE))
            .map(|f| MuzzleFlash {
                position: rel(f.position),
                direction: f.direction.as_vec3(),
                fired: f.fired,
                calibre: f.calibre,
                seed: f.seed,
                effect: self
                    .data
                    .as_ref()
                    .and_then(|(roles, _)| roles.gun_fire(f.calibre)),
            })
            .collect();
        // Star shells: a small dot rising, then a soft white glow slowly sinking (no smoke).
        out.star_shells = input
            .view
            .flares
            .iter()
            .map(|f| {
                let (height, burn) = flare_height(f.left);
                StarShell {
                    position: rel(DVec3::new(f.position.x, height, f.position.z)),
                    burn,
                }
            })
            .collect();
        out.beams = input
            .view
            .searchlights
            .iter()
            .map(|b| SearchBeam {
                origin: rel(b.origin),
                direction: b.direction.as_vec3(),
                reach: b.reach as f32,
                spread: b.cone_deg.to_radians() as f32,
                color: if b.color == 0 {
                    Vec3::ZERO
                } else {
                    Vec3::new(
                        ((b.color >> 16) & 0xFF) as f32 / 255.0,
                        ((b.color >> 8) & 0xFF) as f32 / 255.0,
                        (b.color & 0xFF) as f32 / 255.0,
                    )
                },
            })
            .collect();
        out.shells = input
            .view
            .shells
            .iter()
            .filter(|s| s.fired <= now && now < s.impact)
            .map(|s| ShellVisual {
                origin: rel(self.round_origin(s)),
                end: rel(s.end),
                fired: s.fired,
                impact: s.impact,
                calibre: s.calibre,
                tracer: s.tracer,
                seed: (mix(s.shooter.key(), s.fired.to_bits()) & 0xFFFF_FFFF) as u32,
                trace: self
                    .data
                    .as_ref()
                    .and_then(|(roles, _)| roles.shell(s.calibre))
                    .and_then(|e| e.trace),
            })
            .collect();
        out.bursts = self
            .bursts
            .iter()
            .filter(|b| b.time <= now && now - b.time <= self.burst_life(b))
            .map(|b| {
                let mut p = b.position;
                if b.on_surface {
                    p.y = surface(input.sea, p);
                }
                Burst {
                    kind: b.kind,
                    position: rel(p),
                    time: b.time,
                    size: b.size,
                    seed: b.seed,
                    effect: self.pending_effect(b),
                }
            })
            .collect();
        out.stores = falling_stores(input);
        self.aircraft_trails(input, &mut out);
        out.crashes = self
            .crashes
            .iter()
            .filter(|c| c.time <= now && now - c.time <= f64::from(CRASH_LIFE))
            .map(|c| {
                let mut p = c.position;
                p.y = surface(input.sea, p);
                Crash {
                    position: rel(p),
                    time: c.time,
                    size: c.size,
                    seed: c.seed,
                    effect: self.air().and_then(|a| a.crash_for(&c.model)),
                }
            })
            .collect();
        out
    }

    /// The aircraft trailing smoke or fire: damaged, burning or falling.
    fn aircraft_trails(&self, input: &CombatInput<'_>, out: &mut CombatBuffers) {
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        for pose in input.poses {
            let Some(u) = opensh_sim::snapshot::unit_in(input.units, pose.id)
                .filter(|u| u.kind == UnitKind::Aircraft)
            else {
                continue;
            };
            let falling = self.falling.contains(&u.id)
                || input
                    .view
                    .aircraft(u.id)
                    .is_some_and(|a| a.mode == AirMode::Down);
            let health = if falling { 0.0 } else { u.integrity };
            if falling && pose.position.y <= 0.0 {
                continue;
            }
            // The data's trail for the damage (its zones' starts), else OpenSH's smoke.
            let data = self
                .air()
                .filter(|a| !a.trails.is_empty())
                .map(|a| a.trail((1.0 - health) as f32));
            let (effect, burning) = match data {
                Some(Some(t)) => (Some(t.effect), t.burning || falling),
                Some(None) => continue,
                None if falling || health < SMOKE_HEALTH => (None, falling || health < BURN_HEALTH),
                None => continue,
            };
            out.trails.push(SmokeTrail {
                position: rel(pose.position),
                velocity: (pose_forward(pose) * u.speed).as_vec3(),
                size: u.beam.max(u.length).max(5.0) as f32,
                density: (1.0 - health / SMOKE_HEALTH).clamp(0.3, 1.0) as f32,
                burning,
                falling,
                seed: u.id.0.wrapping_mul(7919),
                effect,
            });
        }
    }
}

/// The stores falling (the world draws those it has a model for), and the hedgehog bombs
/// sinking.
fn falling_stores(input: &CombatInput<'_>) -> Vec<FallingStore> {
    let rel = |p: DVec3| (p - input.origin).as_vec3();
    let mut stores: Vec<FallingStore> = input
        .view
        .stores
        .iter()
        .filter(|s| !(input.modelled)(&s.name))
        .map(|s| {
            let (length, diameter) = if s.bomb { BOMB_SIZE } else { AIR_CHARGE_SIZE };
            FallingStore {
                kind: if s.bomb {
                    StoreKind::Bomb
                } else {
                    StoreKind::DepthCharge
                },
                position: rel(s.position),
                velocity: s.velocity.as_vec3(),
                length,
                diameter,
            }
        })
        .collect();
    // Hedgehog bombs sinking (the world draws the drums, and the bombs it has a model for).
    stores.extend(
        input
            .charges
            .iter()
            .filter(|c| c.contact && !(input.modelled)(&c.name))
            .map(|c| FallingStore {
                kind: StoreKind::Bomb,
                position: rel(c.position),
                velocity: Vec3::new(0.0, -c.fall_speed as f32, 0.0),
                length: HEDGEHOG_SIZE.0,
                diameter: HEDGEHOG_SIZE.1,
            }),
    );
    stores
}
