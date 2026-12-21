use super::*;

impl World {
    /// Propeller discs of the flying aircraft (render frame): one per propeller of the
    /// model, the axis along the aircraft's nose.
    pub fn prop_discs(
        &self,
        units: &[UnitView],
        poses: &[UnitPose],
        origin: DVec3,
    ) -> Vec<PropDisc> {
        let mut out = Vec::new();
        for pose in poses {
            let Some(u) =
                unit_in(units, pose.id).filter(|u| u.kind == UnitKind::Aircraft && u.alive)
            else {
                continue;
            };
            let Some(m) = self.loaded(u) else {
                continue;
            };
            let rot = pose_rotation(pose.heading, pose.pitch, pose.roll);
            for p in &m.propellers {
                out.push(PropDisc {
                    hub: (pose_point(pose, p.hub) - origin).as_vec3(),
                    axis: rot * Vec3::NEG_Z,
                    radius: p.radius.max(0.5),
                    strength: 1.0,
                });
            }
        }
        out
    }

    /// The propeller wash input (`Renderer::set_screws`): every turning screw of a live
    /// ship or submarine within `SCREW_WASH_RANGE` of the render origin (not of a ship
    /// broken in two): hub and thrust axis (forward along the shaft) in the render frame,
    /// radius from the node mesh, the unit's velocity, signed rpm from the shaft speed
    /// ([`PropellerPhases::turns_per_second`]) and the load.
    pub fn screws(
        &self,
        units: &[UnitView],
        poses: &[UnitPose],
        origin: DVec3,
        phases: &PropellerPhases,
        ships: Option<&ShipsBuffers>,
    ) -> Vec<opensh_render::ScrewVisual> {
        let mut out = Vec::new();
        for pose in poses {
            let Some(u) = unit_in(units, pose.id)
                .filter(|u| u.alive && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine))
            else {
                continue;
            };
            if (pose.position - origin).length() > SCREW_WASH_RANGE
                || ships.and_then(|s| s.get(u.id)).is_some_and(|s| s.broken())
            {
                continue;
            }
            let rpm = (PropellerPhases::turns_per_second(u) * 60.0) as f32;
            if rpm == 0.0 {
                continue;
            }
            let Some(m) = self.loaded(u) else {
                continue;
            };
            let rot = pose_rotation(pose.heading, pose.pitch, pose.roll);
            let (s, c) = pose.heading.sin_cos();
            let velocity = (DVec3::new(s, 0.0, -c) * u.speed).as_vec3();
            let mut seen: Vec<Vec3> = Vec::new();
            for (k, p) in m.propellers.iter().enumerate() {
                // A screw with several parts is one screw.
                if seen.contains(&p.hub) {
                    continue;
                }
                seen.push(p.hub);
                out.push(opensh_render::ScrewVisual {
                    hub: (pose_point(pose, p.hub) - origin).as_vec3(),
                    axis: rot * -p.axis,
                    radius: p.radius,
                    velocity,
                    rpm,
                    load: phases.load(u.id),
                    throttle: u.shaft_share as f32,
                    seed: u.id.0.wrapping_mul(16).wrapping_add(k as u32),
                });
            }
        }
        out
    }

    /// The draw list for a frame: every unit of `units` at its pose in `poses` (live
    /// torpedoes only; ships stay as wrecks) with its propellers at their angle, the
    /// charges and stores of `options.weapons` with their models, and with `options.markers` a marker pole standing on the waves of
    /// `sea` (flat sea level without) over every running torpedo and every live submarine
    /// deeper than [`MARKER_DEPTH`].
    pub fn draw_list(
        &self,
        units: &[UnitView],
        poses: &[UnitPose],
        frame: &ViewFrame,
        sea: Option<&SeaGrids>,
        options: &DrawOptions<'_>,
        out: &mut Vec<DrawInstance>,
    ) {
        out.clear();
        for pose in poses {
            let Some(unit) = unit_in(units, pose.id) else {
                continue;
            };
            if frame.hidden == Some(unit.id) {
                continue;
            }
            let transform = pose_transform(pose, frame.origin);
            let angle = options.propellers.angle(unit.id);
            match unit.kind {
                UnitKind::Torpedo if !unit.alive => continue,
                UnitKind::Torpedo => match self.state(unit) {
                    Some(SlotState::Ready(m)) => push_spinning(out, m, transform, None, angle),
                    // On its way from the model loader: nothing until it is in.
                    Some(SlotState::Pending) => {}
                    _ => push_scene(out, &self.torpedo, transform),
                },
                _ => match self.state(unit) {
                    Some(SlotState::Ready(m)) => {
                        self.push_posed(out, m, unit, transform, angle, options);
                    }
                    // On its way from the model loader: nothing until it is in.
                    Some(SlotState::Pending) => {}
                    // Not loaded because it is far from the focus: not drawn.
                    None | Some(SlotState::Unloaded) if !self.near(unit, MODEL_LOAD_RANGE) => {}
                    _ => push_scene(out, &self.fallback, transform),
                },
            }
            if !options.markers {
                continue;
            }
            self.push_marker(out, pose, unit, frame, sea);
        }
        for w in options.weapons {
            let transform = Mat4::from_rotation_translation(
                w.rotation(),
                (w.position - frame.origin).as_vec3(),
            );
            match self.weapon_state(w.name) {
                Some(SlotState::Ready(m)) => push_scene(out, &m.scene, transform),
                Some(SlotState::Pending) => {}
                _ if w.kind == WeaponKind::Drum => push_scene(out, &self.depth_charge, transform),
                // Bombs without a model are the combat pass's streaks.
                _ => {}
            }
        }
        let debris = self.debris.as_deref().unwrap_or(&[]);
        for piece in options.debris {
            let Some(scene) = debris.get(piece.kind) else {
                continue;
            };
            let at = piece.transform.w_axis;
            let world = frame.origin + at.truncate().as_dvec3();
            let wave = sea.map_or(0.0, |s| s.height(DVec2::new(world.x, world.z)));
            let lift = Mat4::from_translation(Vec3::Y * wave as f32);
            push_scene(out, scene, lift * piece.transform);
            if piece.afloat > 0.0 {
                self.push_debris_men(piece, frame.origin, sea, out);
            }
        }
    }

    /// A loaded unit model at its pose: the propellers, guns, masts, rudders, doors, aerials,
    /// fittings and the pennant line each in place.
    fn push_posed(
        &self,
        out: &mut Vec<DrawInstance>,
        m: &LoadedModel,
        unit: &UnitView,
        transform: Mat4,
        angle: f32,
        options: &DrawOptions<'_>,
    ) {
        let ship = options.ships.and_then(|s| s.get(unit.id));
        let first = out.len();
        push_spinning(out, m, transform, ship, angle);
        let lays = options.guns.and_then(|g| g.of(unit.id));
        let whole = !ship.is_some_and(|s| s.broken());
        let rest = &m.scene.instances;
        if let Some(lays) = lays.filter(|_| whole) {
            guns::pose_instances(out, first, rest, &m.guns, lays, transform);
        }
        if whole && m.morphs.has_gun_crew_instances() {
            let laid = lays.map(|l| (m.guns.as_slice(), l));
            m.morphs.pose_gun_crew_instances(out, first, rest, laid);
        }
        if m.guns.iter().any(guns::GunRig::has_wreck_or_drop) {
            let sunk = options.guns.and_then(|g| g.sunk_of(unit.id));
            guns::pose_wrecks(out, first, rest, &m.guns, (lays, sunk), whole, transform);
        }
        let turns = masts::ScopeTurns::for_unit(options.scope_turns, unit.id);
        if whole && !m.masts.is_empty() {
            let ext = masts::MastStates::of(unit);
            let rigs = &m.masts;
            masts::pose_instances(out, first, rest, rigs, ext, turns, transform);
        }
        if whole && !m.surfaces.is_empty() {
            let s = &m.surfaces;
            surfaces::pose_instances(out, first, rest, s, unit, transform);
        }
        if whole && !m.doors.is_empty() {
            let (d, open) = (&m.doors, &unit.tube_doors);
            doors::pose_instances(out, first, rest, d, open, transform);
        }
        if whole && !m.aerials.is_empty() {
            let clock = options.propellers.aerial_time(unit.id);
            let a = &m.aerials;
            aerials::pose_instances(out, first, rest, a, unit, clock, transform);
        }
        if whole && !m.fittings.is_empty() {
            let f = options.fittings.filter(|f| f.unit == unit.id);
            if let Some(f) = &f {
                m.fittings.pose_instances(out, first, rest, f);
                m.morphs.pose_deck_instances(out, first, rest, f);
            }
            // Stowed fittings are not drawn (another unit's are all stowed).
            m.fittings.hide_stowed(out, first, f.as_ref());
        }
        if let Some(p) = options.pennants.filter(|p| whole && p.unit == unit.id) {
            let f = options.fittings.filter(|f| f.unit == unit.id);
            // The pennant line rides on the attack periscope.
            let ext = masts::MastStates::of(unit);
            let motion = |node| {
                masts::lift_of(&m.masts, ext, turns, node)
                    * f.map_or(Mat4::IDENTITY, |f| m.fittings.pennant_motion(node, &f))
            };
            self.pennants
                .push(out, &m.pennant_points, p.names, transform, motion);
        }
    }

    /// The debug marker pole over a running torpedo or a deep boat.
    fn push_marker(
        &self,
        out: &mut Vec<DrawInstance>,
        pose: &UnitPose,
        unit: &UnitView,
        frame: &ViewFrame,
        sea: Option<&SeaGrids>,
    ) {
        let marker = match unit.kind {
            UnitKind::Torpedo if pose.position.y < 0.0 => {
                Some((&self.torpedo_marker, TORPEDO_MARKER_HALF.y))
            }
            UnitKind::Submarine if unit.alive && pose.position.y < -MARKER_DEPTH => {
                Some((&self.boat_marker, BOAT_MARKER_HALF.y))
            }
            _ => None,
        };
        if let Some((scene, half_height)) = marker {
            let wave = sea.map_or(0.0, |s| {
                s.height(DVec2::new(pose.position.x, pose.position.z))
            });
            // A third of the pole below the local surface.
            let foot = DVec3::new(
                pose.position.x,
                wave + f64::from(half_height) / 3.0,
                pose.position.z,
            );
            push_scene(
                out,
                scene,
                Mat4::from_translation((foot - frame.origin).as_vec3()),
            );
        }
    }

    /// The men in the water a landed debris piece put out: at their place round the piece
    /// (turned with it about the vertical), on the waves.
    pub(super) fn push_debris_men(
        &self,
        piece: &DebrisPiece,
        origin: DVec3,
        sea: Option<&SeaGrids>,
        out: &mut Vec<DrawInstance>,
    ) {
        let (per_kind, models) = &self.debris_men;
        let Some(men) = per_kind.get(piece.kind) else {
            return;
        };
        let ahead = piece.transform.transform_vector3(Vec3::NEG_Z);
        let yaw = Quat::from_rotation_y((-ahead.x).atan2(-ahead.z));
        let centre = piece.transform.w_axis.truncate();
        for man in men {
            let Some((scene, lift)) = models
                .get(usize::from(man.variant))
                .and_then(Option::as_ref)
            else {
                continue;
            };
            let at = centre + yaw * man.offset;
            let world = origin + at.as_dvec3();
            let wave = sea.map_or(0.0, |s| s.height(DVec2::new(world.x, world.z))) as f32;
            // On the sea (the piece's own height is its float or its sinking).
            let sea_level = -origin.y as f32;
            let place = Vec3::new(at.x, sea_level + wave + lift, at.z);
            push_scene(out, scene, Mat4::from_rotation_translation(yaw, place));
        }
    }
}
