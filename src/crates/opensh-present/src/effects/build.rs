//! Building one frame's effects.

use super::*;

/// One unit's part of a frame ([`EffectsTracker::build`]): what its wakes, hull in the
/// water, streams, bubbles and funnel smoke are built from.
/// The memories [`EffectsTracker::build`] holds locked while it builds a unit.
type UnitLocks<'l> = (
    &'l mut HashMap<UnitId, Exposure>,
    &'l mut crate::hull_streams::StreamMemory,
    &'l mut HashMap<UnitId, cut::TrackedCut>,
);

struct UnitFrame<'f, 'a> {
    tracker: &'f EffectsTracker,
    input: &'f EffectsInput<'a>,
    u: &'f UnitView,
    pose: &'f UnitPose,
    shape: &'f HullShape,
    length: f32,
    beam: f32,
    /// Calm-water depth of the reference point (the wave heave left out).
    depth: f64,
    speed: f64,
    /// The class's wake strips from the data.
    class_strips: ClassStrips,
    /// Its bow spray generators and its registered hull spray.
    class_bow: Option<BowSpray>,
    class_spray: Option<opensh_render::HullSprayId>,
    /// A boat's diesels' exhaust.
    exhaust: f32,
    centre: DVec3,
    /// The part of a boat's hull piercing the sea.
    pierce: Option<Pierce>,
}

impl UnitFrame<'_, '_> {
    /// The samples are of the reference point; the wake sits at `at` (the hull
    /// centre, the periscope): each sample is moved by that offset turned to the
    /// sample's heading, so the track runs through the wake's own point (a model
    /// whose origin is far from its centre otherwise drew the track ahead of it).
    fn trail(&self, at: DVec3, since: f64) -> Vec<TrailPoint> {
        let (tracker, input, pose) = (self.tracker, self.input, self.pose);
        let d = at - pose.position;
        let (sin_now, cos_now) = pose.heading.sin_cos();
        tracker.trails.get(&pose.id).map_or_else(Vec::new, |t| {
            t.iter()
                .filter(|(when, ..)| input.time - when > 0.0 && *when >= since)
                .map(|(when, p, h, (sin_h, cos_h))| {
                    // The turn since the sample, sin and cos of `h − heading`.
                    let s = sin_h * cos_now - cos_h * sin_now;
                    let c = cos_h * cos_now + sin_h * sin_now;
                    let x = p.x + d.x * c - d.z * s;
                    let z = p.z + d.z * c + d.x * s;
                    TrailPoint {
                        position: Vec2::new(
                            (x - input.origin.x) as f32,
                            (z - input.origin.z) as f32,
                        ),
                        age: (input.time - when) as f32,
                        heading: *h as f32,
                    }
                })
                .collect()
        })
    }

    /// The class's wake strips from the data: the hull's for a surface wake of
    /// (nearly) the whole hull, the awash one for a boat's tower alone, a mast's for
    /// a feather (`FEATHER_LENGTH` long).
    fn strip_of(&self, kind: WakeKind, beam: f32, length: f32) -> Option<HullStrip> {
        let (class_strips, unit_beam) = (self.class_strips, self.beam);
        if kind != WakeKind::Hull {
            None
        } else if beam >= 0.8 * unit_beam {
            class_strips.hull
        } else if length <= FEATHER_LENGTH {
            class_strips.mast
        } else {
            class_strips.awash
        }
        .map(|r| r.strip)
    }

    /// Its bow spray generators likewise, placed ahead of the wake's point `at`.
    fn bow_of(&self, kind: WakeKind, at: DVec3, beam: f32) -> Option<opensh_render::BowSpray> {
        let (class_bow, class_spray, exhaust, pose, unit_beam) = (
            self.class_bow,
            self.class_spray,
            self.exhaust,
            self.pose,
            self.beam,
        );
        class_bow
            .filter(|_| kind == WakeKind::Hull && beam >= 0.8 * unit_beam)
            .map(|b| {
                let ahead = |p: DVec3| (p - at).dot(heading_vector(pose.heading)) as f32;
                let mut r = b.to_render(ahead(pose_point(pose, b.position)));
                r.spray = class_spray;
                r.model_ahead = ahead(pose_point(pose, glam::Vec3::ZERO));
                // Where the hull is now (a diving boat's bow goes under before
                // its tower): the origin's height and the rise ahead of it.
                let origin = pose_point(pose, glam::Vec3::ZERO).y;
                let ahead10 = pose_point(pose, glam::Vec3::new(0.0, 0.0, -10.0)).y;
                r.attitude = Some([origin as f32, ((ahead10 - origin) / 10.0) as f32]);
                r.exhaust = exhaust;
                r
            })
    }

    /// A wake whose trail starts at `since` (simulation seconds; `f64::NEG_INFINITY`: all
    /// of it).
    fn wake(
        &self,
        kind: WakeKind,
        at: DVec3,
        beam: f32,
        length: f32,
        since: f64,
        out: &mut EffectsBuffers,
    ) {
        let (input, pose, speed) = (self.input, self.pose, self.speed);
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        // The run at this frame's pose: the last snapshot's and the way made since.
        let tracker = self.tracker;
        let run = tracker.runs.get(&pose.id).copied().unwrap_or(0.0)
            + tracker.seen.get(&pose.id).map_or(0.0, |(_, p, _)| {
                (pose.position - *p).dot(heading_vector(pose.heading))
            });
        out.trails.push(self.trail(at, since));
        out.wakes.push((
            WakeSpec {
                position: rel(at),
                heading: pose.heading as f32,
                speed: speed as f32,
                beam,
                length,
                kind,
                hull_strip: self.strip_of(kind, beam, length),
                bow_spray: self.bow_of(kind, at, beam),
                run,
            },
            out.trails.len() - 1,
        ));
    }
}

impl EffectsTracker {
    /// The effects of a frame.
    pub fn build(&self, input: &EffectsInput<'_>) -> EffectsBuffers {
        let mut out = EffectsBuffers {
            time: input.time,
            wind: Vec3::new(input.wind.x as f32, 0.0, input.wind.y as f32),
            ..EffectsBuffers::default()
        };
        let mut memory = self.exposure.lock();
        let mut streams = self.streams.lock();
        let mut cuts = self.cuts.lock();
        // Only boats have an exposure: a few entries against every pose of the frame.
        if !memory.is_empty() || !cuts.is_empty() {
            let posed: HashSet<UnitId> = input.poses.iter().map(|p| p.id).collect();
            memory.retain(|id, _| posed.contains(id));
            cuts.retain(|id, _| posed.contains(id));
        }
        for pose in input.poses {
            let Some(u) = opensh_sim::snapshot::unit_in(input.units, pose.id) else {
                continue;
            };
            let mut locks = (&mut *memory, &mut *streams, &mut *cuts);
            self.build_unit(input, pose, u, &mut locks, &mut out);
        }
        self.build_spent(input, &mut out);
        self.build_fires(input, &mut out);
        self.build_bursts(input, &mut out);
        self.build_zone_fx(input, &mut out);
        self.build_follow_ons(input, &mut out);
        out
    }

    /// One unit's wakes, hull in the water, streams, bubbles and funnel smoke.
    fn build_unit(
        &self,
        input: &EffectsInput<'_>,
        pose: &UnitPose,
        u: &UnitView,
        (memory, streams, cuts): &mut UnitLocks<'_>,
        out: &mut EffectsBuffers,
    ) {
        let shape = (input.shape)(u);
        let length = if u.length > 0.0 {
            u.length as f32
        } else {
            shape.length
        };
        let beam = if u.beam > 0.0 {
            u.beam as f32
        } else {
            shape.beam
        };
        // Calm-water depth of the reference point (the wave heave left out).
        let depth = u.heave - pose.position.y;
        let speed = u.speed.max(0.0);
        let class_strips = self.hull_strips.strips(&u.class);
        let class_bow = self.hull_strips.bow(&u.class);
        let class_spray = self.hull_strips.spray(&u.class);
        // A boat's diesels: the player's as the boat says, another boat's while under
        // way (a surfaced boat runs on them).
        let exhaust = if u.kind != UnitKind::Submarine || !u.alive {
            0.0
        } else {
            match self.diesels {
                Some((id, on)) if id == u.id => {
                    if on {
                        u.shaft_share.clamp(0.0, 1.0).max(0.1) as f32
                    } else {
                        0.0
                    }
                }
                _ => u.shaft_share.clamp(0.0, 1.0) as f32,
            }
        };
        let centre = pose_point(pose, shape.centre);
        let pierce = if u.kind == UnitKind::Submarine && u.alive {
            piercing_span(pose, shape, length, beam, &|p| surface(input.sea, p))
        } else {
            None
        };
        // The exposed part as it shows: smoothed in time, as wide as the part that is
        // out and as far as it is out.
        let (shown, since) = if u.kind == UnitKind::Submarine && u.alive {
            self.step_exposure(memory, input.time, u, pose, shape, pierce, beam)
        } else {
            (None, f64::NEG_INFINITY)
        };
        let f = UnitFrame {
            tracker: self,
            input,
            u,
            pose,
            shape,
            length,
            beam,
            depth,
            speed,
            class_strips,
            class_bow,
            class_spray,
            exhaust,
            centre,
            pierce,
        };
        self.unit_wakes(&f, shown, since, out);
        self.unit_hull_water(&f, cuts, out);
        self.unit_streams(&f, streams, out);
        self.unit_bubbles(&f, out);
        self.unit_mark(&f, out);
        self.unit_smoke(&f, out);
    }

    /// The unit's wakes: a torpedo's, a ship's, the part of a boat piercing the sea or its
    /// masts' feathers.
    fn unit_wakes(
        &self,
        f: &UnitFrame<'_, '_>,
        shown: Option<Pierce>,
        since: f64,
        out: &mut EffectsBuffers,
    ) {
        let (input, u, pose, shape) = (f.input, f.u, f.pose, f.shape);
        let (length, beam, depth, speed, centre) = (f.length, f.beam, f.depth, f.speed, f.centre);
        let class_strips = f.class_strips;
        match u.kind {
            UnitKind::Torpedo if u.alive => {
                f.wake(
                    self.torpedo_wake(&u.class, depth as f32),
                    pose.position,
                    2.0 * TORPEDO_HALF.x,
                    2.0 * TORPEDO_HALF.z,
                    f64::NEG_INFINITY,
                    out,
                );
            }
            UnitKind::Torpedo => {}
            UnitKind::Ship if u.alive && speed > 0.1 => {
                f.wake(WakeKind::Hull, centre, beam, length, f64::NEG_INFINITY, out);
            }
            UnitKind::Submarine if u.alive && speed > 0.1 => {
                // Only the part of the hull piercing the sea makes a surface wake: as the
                // boat dives its front retreats aft with the waterline, the tower's own
                // when only the tower is out, none once it is under.
                match shown {
                    Some(span) => f.wake(
                        WakeKind::Hull,
                        span.centre,
                        span.width.max(FEATHER_BEAM),
                        span.length,
                        since,
                        out,
                    ),
                    // With the data's strips: none is laid once the hull and tower
                    // are under (their height bands end above periscope depth; only
                    // the masts' feathers below). Without: the older pale band.
                    None if !class_strips.any() && depth <= SUBMERGED_WAKE_DEPTH => f.wake(
                        WakeKind::Submerged {
                            depth: depth as f32,
                        },
                        centre,
                        beam,
                        length,
                        f64::NEG_INFINITY,
                        out,
                    ),
                    None => {}
                }
                if shown.is_none() {
                    // Each mast whose head is above the water leaves its own feather:
                    // a narrow hull whose stem is at the head (a little behind its
                    // front), nothing ahead of it.
                    for (head, width) in mast_heads(u, pose, shape, input.periscope) {
                        if head.y > surface(input.sea, head) {
                            let fwd = heading_vector(pose.heading);
                            let at = DVec3::new(head.x, 0.0, head.z)
                                - fwd * (0.5 * f64::from(FEATHER_LENGTH) + FEATHER_SET_BACK);
                            let beam = width.max(FEATHER_BEAM);
                            f.wake(
                                WakeKind::Hull,
                                at,
                                beam,
                                FEATHER_LENGTH,
                                f64::NEG_INFINITY,
                                out,
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// The hull in the water; with its model's profile, cut against the sea (its last cut
    /// kept in `cuts`).
    fn unit_hull_water(
        &self,
        f: &UnitFrame<'_, '_>,
        cuts: &mut HashMap<UnitId, cut::TrackedCut>,
        out: &mut EffectsBuffers,
    ) {
        let (input, u, pose, shape) = (f.input, f.u, f.pose, f.shape);
        let (length, beam, depth, speed) = (f.length, f.beam, f.depth, f.speed);
        let (centre, pierce) = (f.centre, f.pierce);
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        if u.alive && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine) {
            let deck = if u.kind == UnitKind::Ship {
                Some(SHIP_DECK)
            } else {
                (depth <= HULL_WATER_DEPTH).then(|| deck_height(f64::from(beam), -depth) as f32)
            };
            if let Some(deck) = deck {
                let track = self.hulls.get(&u.id);
                let freeboard = (FREEBOARD_PER_BEAM * f64::from(beam)) as f32;
                // A boat partly under: the waves and the white water of the part that
                // still pierces the sea (not of the whole hull out to the drowned bow).
                let (wet_centre, wet_length, wet_z) = match pierce {
                    Some(span) => (span.centre, span.length, span.local_z),
                    None => (centre, length, shape.centre.z),
                };
                let tower = shape.watch.map_or(0.0, |w| wet_z - w.z);
                let mut hull = HullWater {
                    position: rel(DVec3::new(wet_centre.x, 0.0, wet_centre.z)),
                    heading: pose.heading as f32,
                    speed: speed as f32,
                    length: wet_length,
                    beam,
                    deck,
                    rise_rate: track.map_or(0.0, |t| t.rate as f32),
                    crossing_age: track
                        .and_then(|t| t.crossed)
                        .map_or(f32::INFINITY, |c| (input.time - c).max(0.0) as f32),
                    tower,
                    tower_height: if u.kind == UnitKind::Submarine {
                        (shape.top - freeboard).clamp(0.0, 8.0)
                    } else {
                        0.0
                    },
                    seed: u.id.0.wrapping_mul(2_654_435_761),
                    wash: waterline_wash(input.sea, wet_centre, pose.heading, wet_length, beam),
                    pitch: pose.pitch as f32,
                    roll: pose.roll as f32,
                    cut: None,
                };
                if let Some(profile) = shape.profile.as_deref().filter(|p| p.is_complete()) {
                    self.cut_hull_water(f, profile, cuts, &mut hull);
                }
                out.hulls.push(hull);
            }
        }
    }

    /// `hull` (drawn from the reference point) on its model's `profile`: framed on the
    /// profile, its plan the cut's breadth where the drawn sea meets it, its steady waves on
    /// the part piercing the sea, each station's deck, vertical speed and crossing against
    /// the calm sea level; the tower's height over its deck from the profile.
    fn cut_hull_water(
        &self,
        f: &UnitFrame<'_, '_>,
        profile: &opensh_render::HullProfile,
        cuts: &mut HashMap<UnitId, cut::TrackedCut>,
        hull: &mut HullWater,
    ) {
        let (input, u, pose, shape) = (f.input, f.u, f.pose, f.shape);
        let boat = u.kind == UnitKind::Submarine;
        let calm = if boat { self.calm.get(&u.id) } else { None };
        let heave_rate = self.hulls.get(&u.id).map_or(0.0, |t| t.rate);
        let pitch_rate = calm.map_or(0.0, cut::CalmHistory::pitch_rate);
        let tracked = cuts.entry(u.id).or_default();
        let drawn = &mut tracked.cut;
        cut::cut_against(
            profile,
            pose,
            (heave_rate, pitch_rate),
            f.speed,
            input.origin,
            input.sea,
            drawn,
        );
        if drawn.slices.is_empty() {
            return;
        }
        let now = cut::CalmSample::at(u, pose, input.time);
        let wet = if boat { f.pierce.map(|p| p.ends) } else { None };
        let water = input.sea.map(|sea| {
            let right =
                opensh_sim::pose::pose_rotation(pose.heading, pose.pitch, pose.roll) * Vec3::X;
            (sea, input.origin, right.as_dvec3())
        });
        let stations = cut::stations(
            profile,
            drawn,
            &now,
            calm.map(|c| (c, heave_rate)),
            wet,
            water,
        );
        let middle = profile.middle();
        let centre = pose_point(pose, Vec3::new(profile.centre_x, 0.0, middle));
        hull.position = (DVec3::new(centre.x, 0.0, centre.z) - input.origin).as_vec3();
        hull.length = profile.length();
        hull.cut = Some(stations);
        if boat {
            tracked.water.advance(input.time, hull);
            let tower = profile.tower.map(|t| 0.5 * (t.front + t.back));
            hull.tower = middle - shape.watch.map(|w| w.z).or(tower).unwrap_or(middle);
            if let Some(t) = profile.tower {
                hull.tower_height =
                    (t.top - profile.deck_at(0.5 * (t.front + t.back))).clamp(0.0, 8.0);
            }
        }
        drawn.water = Some(*hull);
    }

    /// The water its stream set pours out of the hull after its nodes crossed the sea.
    fn unit_streams(
        &self,
        f: &UnitFrame<'_, '_>,
        streams: &mut crate::hull_streams::StreamMemory,
        out: &mut EffectsBuffers,
    ) {
        let (input, u, pose, depth) = (f.input, f.u, f.pose, f.depth);
        if u.kind == UnitKind::Submarine
            && u.alive
            && depth <= HULL_WATER_DEPTH
            && let Some(set) = self.hull_strips.stream_set(&u.class)
        {
            // The boat's own water as drawn (pushed just above, if any; its seed is the
            // unit's).
            let hull = out
                .hulls
                .last()
                .filter(|h| h.seed == u.id.0.wrapping_mul(2_654_435_761))
                .copied();
            // Its data draws the water off its casing: none of ours.
            if let Some(h) = hull {
                out.streamed_hulls.push(h.position);
            }
            streams.step(
                input.time,
                u,
                pose,
                set,
                input.origin,
                &|p| surface(input.sea, p),
                input.sea,
                hull.as_ref(),
                &mut out.streams,
            );
        }
    }

    /// The bubbles rising off its casing while under the sea (the renderer shows only
    /// the nodes under it).
    fn unit_bubbles(&self, f: &UnitFrame<'_, '_>, out: &mut EffectsBuffers) {
        let (input, u, pose) = (f.input, f.u, f.pose);
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        if u.kind == UnitKind::Submarine
            && u.alive
            && let Some(set) = self.hull_strips.bubble_set(&u.class)
        {
            let turn = opensh_sim::pose::pose_rotation(pose.heading, pose.pitch, pose.roll);
            let velocity = (heading_vector(pose.heading) * u.speed).as_vec3();
            for (i, n) in set.nodes.iter().enumerate() {
                out.bubbles.push(opensh_render::HullBubble {
                    spray: set.spray,
                    emitter: n.emitter,
                    position: rel(pose_point(pose, n.position)),
                    basis: glam::Mat3::from_quat(turn * n.rotation),
                    velocity,
                    seed: u.id.0.wrapping_mul(2_654_435_761) ^ (i as u32).wrapping_mul(97),
                });
            }
        }
    }

    /// The mark on the sea over a boat whose data has one (the renderer shows it by her
    /// depth and the eye's place). A lost boat has none (*ours*).
    fn unit_mark(&self, f: &UnitFrame<'_, '_>, out: &mut EffectsBuffers) {
        let (u, pose) = (f.u, f.pose);
        if u.kind != UnitKind::Submarine || !u.alive || self.mark_hidden == Some(u.id) {
            return;
        }
        if let Some(mark) = self.hull_strips.mark(&u.class) {
            out.marks.push(opensh_render::SurfaceMark {
                position: (pose.position - f.input.origin).as_vec3(),
                heading: pose.heading as f32,
                size: mark.size,
                keel: f.depth as f32 - f.shape.bottom,
                depth: mark.depth,
                velocity: (heading_vector(pose.heading) * u.speed).as_vec3(),
            });
        }
    }

    /// Funnel smoke: by the engines, not the hull's speed (a ship working up from
    /// rest smokes at once, one drifting with her engines stopped does not).
    fn unit_smoke(&self, f: &UnitFrame<'_, '_>, out: &mut EffectsBuffers) {
        let (input, u, pose, shape, beam) = (f.input, f.u, f.pose, f.shape, f.beam);
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        if u.kind != UnitKind::Ship || !u.alive || u.shaft_share <= SMOKE_IDLE_SHARE {
            return;
        }
        let top = shape.top.max(2.0);
        let velocity = (heading_vector(pose.heading) * u.speed).as_vec3();
        let seed = u.id.0.wrapping_mul(7919);
        let density = (0.25 + 0.75 * u.shaft_share).clamp(0.2, 1.0) as f32;
        let size = (0.22 * beam).clamp(1.5, 6.0);
        let midships = [Vec3::new(shape.centre.x, 0.7 * top, shape.centre.z)];
        let outlets: &[Vec3] = if shape.funnels.is_empty() {
            &midships
        } else {
            &shape.funnels
        };
        for (i, o) in outlets.iter().enumerate() {
            out.smoke.push(SmokeEmitter {
                position: rel(pose_point(pose, *o)),
                velocity,
                size,
                density,
                kind: SmokeKind::Funnel,
                seed: seed.wrapping_add(i as u32),
                out_for: 0.0,
            });
        }
    }

    /// Spent torpedoes' trails, fading from their oldest end (the renderer drops points
    /// past the lifetime; the end point itself is as old as the torpedo's end).
    fn build_spent(&self, input: &EffectsInput<'_>, out: &mut EffectsBuffers) {
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        let mut spent: Vec<(&UnitId, &SpentTrail)> = self.spent.iter().collect();
        spent.sort_by_key(|(id, _)| **id);
        for (_, s) in spent {
            let gone = input.time - s.end;
            if !(0.0..=TORPEDO_TRAIL_LIFETIME).contains(&gone) {
                continue;
            }
            out.trails.push(
                s.samples
                    .iter()
                    .filter(|(when, ..)| input.time - when > gone)
                    .map(|(when, p, h, _)| TrailPoint {
                        position: Vec2::new(
                            (p.x - input.origin.x) as f32,
                            (p.z - input.origin.z) as f32,
                        ),
                        age: (input.time - when) as f32,
                        heading: *h as f32,
                    })
                    .collect(),
            );
            out.wakes.push((
                WakeSpec {
                    position: rel(s.position),
                    heading: s.heading as f32,
                    speed: 0.0,
                    beam: 2.0 * TORPEDO_HALF.x,
                    length: 2.0 * TORPEDO_HALF.z,
                    kind: s.kind,
                    hull_strip: None,
                    bow_spray: None,
                    run: 0.0,
                },
                out.trails.len() - 1,
            ));
        }
    }

    /// Land sites under fire: smouldering or burning.
    fn build_fires(&self, input: &EffectsInput<'_>, out: &mut EffectsBuffers) {
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        for (k, d) in &self.sites {
            out.smoke.extend(site_fires(*k, d, input.time, rel));
        }
        // Burning oil on the sea: fires at the surface over the patch, and the columns
        // of patches the simulation has put out, still drifting off.
        let on_sea = |p: DVec3| rel(DVec3::new(p.x, surface(input.sea, p), p.z));
        let mut shown = HashSet::new();
        for (k, o) in opensh_sim::snapshot::burning_oil(input.units, input.removed_oil) {
            shown.insert((o.source, o.since.0));
            out.smoke
                .extend(oil_fires(o, o.source.0, k, input.time, on_sea));
        }
        let mut gone: Vec<_> = self
            .spills
            .iter()
            .filter(|(key, _)| !shown.contains(*key))
            .collect();
        gone.sort_by_key(|(key, _)| **key);
        for (_, (o, k)) in gone {
            let out_for = oil_out_for(o, input.time);
            if out_for > 0.0 && out_for <= FIRE_SMOKE_LIFE {
                out.smoke
                    .extend(oil_fires(o, o.source.0, *k, input.time, on_sea));
            }
        }
    }

    /// The running bursts.
    fn build_bursts(&self, input: &EffectsInput<'_>, out: &mut EffectsBuffers) {
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        for b in &self.bursts {
            let age = input.time - b.start;
            if age < 0.0 || b.over(input.time) {
                continue;
            }
            let mut p = b.position;
            if b.on_surface {
                p.y = surface(input.sea, p);
            }
            out.points.push(PointEffect {
                kind: b.kind,
                position: rel(p),
                age: age as f32,
                strength: b.strength,
                seed: b.seed,
            });
        }
    }

    /// The damage zones' named effects, carried with their ships.
    fn build_zone_fx(&self, input: &EffectsInput<'_>, out: &mut EffectsBuffers) {
        for z in &self.zone_fx {
            let age = input.time - z.start;
            if age < 0.0 || z.over(input.time) {
                continue;
            }
            let mut p = z.position;
            if let (Some(offset), Some(pose)) =
                (z.offset, opensh_sim::pose::pose_in(input.poses, z.unit))
            {
                p = pose_point(pose, offset);
            }
            out.points.push(PointEffect {
                kind: z.kind,
                position: (p - input.origin).as_vec3(),
                age: age as f32,
                strength: 1.0,
                seed: z.seed,
            });
        }
    }
}
