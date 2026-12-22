use super::*;

impl Scene3d {
    /// Builds the frame's world: models of units seen for the first time, propellers,
    /// sinking ships, screws, launches, combat, the draw list (units, weapons, hazards,
    /// land sites, crews, land), effects and the sea; the renderer gets each part's frame.
    pub(crate) fn build(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        input: &SceneInput<'_>,
    ) -> FrameInputs {
        let SceneInput {
            snap,
            poses,
            frame,
            time,
            ..
        } = *input;
        let world_perf = crate::perf::scope(crate::perf::Stage::World);
        self.world_skipped = !self.world_seen(input);
        self.stream_models(renderer, vfs, input);
        if let Some(t0) = self.propeller_time {
            self.propellers.advance(&snap.units, time - t0);
        }
        self.propeller_time = Some(time);
        // Charges and stores with their models (bombs without one stay combat streaks).
        // The tables outlive the borrows of `self` below (an `Arc`, not a copy).
        let combat_view = Arc::clone(&self.combat_view);
        let weapons = crate::world::weapon_poses(&snap.depth_charges, &combat_view.stores);
        self.world.stream_weapons(vfs, &weapons);
        let wind = self.sea_state.wind.direction * self.sea_state.wind.speed;
        let (ships, debris) = self.build_ships(renderer, input, wind);
        self.build_marks(renderer, vfs, input, &ships);
        self.build_combat(renderer, input, wind);
        self.world.prepare_pennants(renderer, vfs, &self.pennants);
        let pennants = snap
            .player
            .as_ref()
            .filter(|_| !self.pennants.is_empty())
            .map(|p| crate::world::pennants::PennantsPose {
                unit: p.id,
                names: &self.pennants,
            });
        let scope_turns = snap
            .player
            .as_ref()
            .map(|p| crate::world::masts::ScopeTurns::of(input.view, p.id));
        self.world.draw_list(
            &snap.units,
            poses,
            frame,
            self.sea.latest(),
            &DrawOptions {
                markers: self.markers,
                propellers: &self.propellers,
                weapons: &weapons,
                ships: Some(&ships),
                debris: &debris,
                guns: Some(&self.gun_aims),
                fittings: crate::world::fittings::FittingsPose::of(snap).map(|mut f| {
                    let since = self.pennants_changed.map_or(f64::INFINITY, |t| time - t);
                    f.pennants = (self.pennants_up, since.max(0.0));
                    f
                }),
                pennants,
                scope_turns,
            },
            &mut self.instances,
        );
        // The gull flock steps whether the world is seen or not (`world::gulls`).
        let land = self.land.as_ref();
        let land = land.map(|l| (&l.data().db, l.world_of(glam::DVec3::ZERO)));
        let gulls = crate::world::gulls::GullsInput {
            snap,
            poses,
            time,
            land,
        };
        self.world.update_gulls(renderer, vfs, gulls);
        self.world
            .draw_gulls(frame.origin, time, &mut self.instances);
        // The flags, pennants and figures that wave (`world::morphs`), while a view shows
        // the world (their poses are functions of the time: nothing to catch up).
        if self.world_seen(input) {
            // The harbour pieces' figures, flags and birds (`land`), blended with the units'.
            if let Some(land) = self.land.as_ref() {
                land.pose_morphs(renderer, frame.origin, time);
            }
            self.world.pose_gulls(renderer, time);
            let morphed = self.world.pose_morphs(
                renderer,
                &snap.units,
                poses,
                frame,
                crate::world::morphs::MorphDrive {
                    fittings: crate::world::fittings::FittingsPose::of(snap).as_ref(),
                    aims: Some(&self.gun_aims),
                    now: time,
                },
            );
            if self.log_parts {
                tracing::info!("morphs: {morphed} meshes blended");
            }
        }
        self.draw_more(renderer, vfs, input);
        // The event camera also sees the own boat hidden in a first-person view.
        let hidden_world = (frame.hidden.is_some() && self.event_cam.is_open()).then(|| {
            self.draw_unhidden(
                input,
                &DrawOptions {
                    markers: self.markers,
                    propellers: &self.propellers,
                    weapons: &weapons,
                    ships: Some(&ships),
                    debris: &debris,
                    guns: Some(&self.gun_aims),
                    fittings: crate::world::fittings::FittingsPose::of(snap),
                    pennants: None,
                    scope_turns,
                },
            )
        });
        drop(world_perf);
        self.build_effects(renderer, input, wind);
        self.upload_sea(renderer, frame.origin);
        FrameInputs { hidden_world }
    }

    /// Models of units that appeared since (e.g. a new class) load on the model loader and
    /// show once they are in (`world::loader`); far ones are let go.
    pub(super) fn stream_models(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        input: &SceneInput<'_>,
    ) {
        let SceneInput { snap, frame, .. } = *input;
        let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
        self.world.set_focus(Some(frame.origin));
        self.world.stream(renderer, vfs, &snap.units);
        self.world.release_far(renderer, &snap.units);
        // Wake strips of classes whose first unit appeared since (once per class).
        self.effects.stream_hull_strips(vfs, &snap.units);
    }

    /// Damage marks where the hulls were hit (their classes' looks read once).
    pub(super) fn build_marks(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        input: &SceneInput<'_>,
        ships: &crate::sinking::ShipsBuffers,
    ) {
        let SceneInput {
            snap, poses, frame, ..
        } = *input;
        self.marks.prepare(renderer, vfs, &snap.units);
        let world = &self.world;
        let shape = |u: &opensh_sim::snapshot::UnitView| world.sink_model(u).map(|m| m.0);
        let marked = self.marks.build(&crate::hull_marks::MarksInput {
            units: &snap.units,
            poses,
            origin: frame.origin,
            ships: Some(ships),
            shape: &shape,
        });
        if self.log_parts {
            tracing::info!(
                "hull marks: {} parts, {} marks",
                marked.sets.len(),
                marked.sets.iter().map(|s| s.marks.len()).sum::<usize>()
            );
        }
        marked.apply(renderer);
    }

    /// Gunfire, bursts, aircraft and searchlights for the renderer: the flashes of new
    /// shots at the muzzles of the posed guns ([`Self::lay_guns`] laid them).
    pub(super) fn build_combat(
        &mut self,
        renderer: &mut Renderer,
        input: &SceneInput<'_>,
        wind: glam::DVec2,
    ) {
        let SceneInput {
            snap,
            poses,
            frame,
            time,
            ..
        } = *input;
        let world = &self.world;
        let view = &*self.combat_view;
        let props = world.prop_discs(&snap.units, poses, frame.origin);
        self.combat.place_flashes(crate::world::guns::flash_muzzles(
            world,
            crate::world::guns::MuzzleInput {
                units: &snap.units,
                poses,
                targets: &view.mount_targets,
                sites: &snap.land,
                site_mounts: &view.site_mounts,
            },
            &self.gun_aims,
        ));
        let combat = self.combat.build(&crate::combat::CombatInput {
            time,
            units: &snap.units,
            poses,
            origin: frame.origin,
            sea: self.sea.latest(),
            wind,
            view,
            props: &props,
            charges: &snap.depth_charges,
            modelled: &|name| world.weapon_modelled(name),
        });
        if self.log_parts {
            tracing::info!(
                "combat: {} flashes, {} shells, {} bursts, {} stores, {} propellers, {} trails, {} crashes, {} searchlights",
                combat.flashes.len(),
                combat.shells.len(),
                combat.bursts.len(),
                combat.stores.len(),
                combat.props.len(),
                combat.trails.len(),
                combat.crashes.len(),
                combat.beams.len()
            );
        }
        combat.with_frame(|f| renderer.set_combat(Some(f)));
    }

    /// The sea shown this frame to the renderer (its costs counted for the exit report).
    pub(super) fn upload_sea(&mut self, renderer: &mut Renderer, origin: glam::DVec3) {
        let Some(g) = self.sea.latest() else {
            return;
        };
        let _perf = crate::perf::scope(crate::perf::Stage::Sea);
        match self.sea_upload.apply(renderer, g, origin) {
            Ok(d) if !d.is_zero() => {
                self.sea_stats.uploads += 1;
                self.sea_stats.upload += d;
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("sea upload: {e:#}"),
        }
    }

    /// Sinking ships (and their debris), screws and torpedo launches for the renderer.
    pub(super) fn build_ships(
        &self,
        renderer: &mut Renderer,
        input: &SceneInput<'_>,
        wind: glam::DVec2,
    ) -> (
        crate::sinking::ShipsBuffers,
        Vec<opensh_render::sinking::DebrisPiece>,
    ) {
        let SceneInput {
            snap,
            poses,
            frame,
            time,
            ..
        } = *input;
        let wind3 = glam::Vec3::new(wind.x as f32, 0.0, wind.y as f32);
        let world = &self.world;
        let sink_model = |u: &opensh_sim::snapshot::UnitView| world.sink_model(u);
        let ships = self.ships.build(&crate::sinking::ShipsInput {
            time,
            units: &snap.units,
            poses,
            origin: frame.origin,
            wind: wind3,
            model: &sink_model,
        });
        let debris = ships.debris(self.world.debris_kinds());
        ships.with_frame(|f| renderer.set_ships(Some(f)));
        let screws = self.world.screws(
            &snap.units,
            poses,
            frame.origin,
            &self.propellers,
            Some(&ships),
        );
        renderer.set_screws((!screws.is_empty()).then_some(&opensh_render::ScrewsFrame {
            time,
            screws: &screws,
        }));
        let launches =
            crate::launch::visuals(&self.effects, time, &snap.units, poses, frame.origin, world);
        renderer.set_launches(Some(&launches.frame()));
        if self.log_parts {
            tracing::info!(
                "ships: {} damaged or sinking ({} broken), {} debris pieces; screws: {} with wash; launches: {} under way",
                ships.ships.len(),
                ships.ships.iter().filter(|s| s.broken()).count(),
                debris.len(),
                screws.len(),
                launches.launches.len()
            );
        }
        (ships, debris)
    }

    /// The frame's world with the own boat a first-person view hides (for the event
    /// camera): the units, the mines, nets and survivors, the land sites and the land.
    pub(super) fn draw_unhidden(
        &self,
        input: &SceneInput<'_>,
        options: &DrawOptions<'_>,
    ) -> Vec<DrawInstance> {
        let SceneInput {
            snap, poses, frame, ..
        } = *input;
        let all = ViewFrame {
            hidden: None,
            ..*frame
        };
        let mut world = Vec::new();
        self.world.draw_list(
            &snap.units,
            poses,
            &all,
            self.sea.latest(),
            options,
            &mut world,
        );
        // The hazards and land sites are drawn once the main frame loaded their models
        // (`draw_more` runs first).
        self.world
            .draw_hazards(&snap.hazards, &all, self.sea.latest(), &mut world);
        self.world
            .draw_land_sites(&snap.land, &all, Some(&self.gun_aims), &mut world);
        if let Some(land) = self.land.as_ref() {
            land.draw(frame.origin, &mut world);
        }
        world
    }

    /// The rest of the frame's draw list after the units: mines, nets and survivors, the
    /// land defences, the player's bridge watch and gun crews, the land.
    pub(super) fn draw_more(&mut self, renderer: &mut Renderer, vfs: &Vfs, input: &SceneInput<'_>) {
        let SceneInput {
            snap,
            poses,
            frame,
            time,
            ..
        } = *input;
        // Mines, nets and survivors (`hazards`).
        crate::memory::with_tag(crate::memory::Tag::MODELS, || {
            self.world.prepare_hazards(renderer, vfs, &snap.hazards)
        });
        self.world
            .draw_hazards(&snap.hazards, frame, self.sea.latest(), &mut self.instances);
        // The land defences (`land::SiteModels`).
        crate::memory::with_tag(crate::memory::Tag::MODELS, || {
            self.world.prepare_land_sites(renderer, vfs, &snap.land)
        });
        self.world
            .draw_land_sites(&snap.land, frame, Some(&self.gun_aims), &mut self.instances);
        // The player's bridge watch and gun crews (`world::crew`): while no view shows
        // the world they only record the game (no posing or mesh writes).
        if self.world_seen(input) {
            let at = crate::world::crew::PlayerFrame {
                snap,
                poses,
                guns: &self.gun_aims,
                time,
            };
            self.crews
                .draw_player(renderer, vfs, &self.world, at, frame, &mut self.instances);
        } else {
            self.crews.record_player(snap, poses, &self.gun_aims, time);
        }
        let seen = self.world_seen(input);
        if let Some(land) = self.land.as_mut() {
            let _tag = crate::memory::scope(crate::memory::Tag::LAND);
            let _perf = crate::perf::scope(crate::perf::Stage::Land);
            if let Err(e) = land.update(renderer, frame, UploadCap::FRAME) {
                tracing::warn!("land: {e:#}");
            }
            // The stream follows the eye while hidden (no tiles missing when the world
            // shows again); the harbour pieces are listed only for a view of the world.
            if seen {
                land.draw(frame.origin, &mut self.instances);
            }
        }
    }

    /// Wakes, bursts, smoke and the water on the hulls for the renderer.
    pub(super) fn build_effects(
        &mut self,
        renderer: &mut Renderer,
        input: &SceneInput<'_>,
        wind: glam::DVec2,
    ) {
        let SceneInput {
            snap,
            poses,
            frame,
            view,
            time,
            ..
        } = *input;
        let world = &self.world;
        let shape = |u: &opensh_sim::snapshot::UnitView| world.shape(u);
        let effects_perf = crate::perf::scope(crate::perf::Stage::Effects);
        let effects_tag = crate::memory::scope(crate::memory::Tag::EFFECTS);
        let effects_input = EffectsInput {
            time,
            units: &snap.units,
            removed_oil: &snap.removed_oil,
            poses,
            origin: frame.origin,
            sea: self.sea.latest(),
            wind,
            periscope: snap.player.as_ref().map(|p| (p.id, view.periscope_height)),
            shape: &shape,
        };
        // No view shows the world (a room, a full-screen page): nothing to build, the
        // renderer draws none of it; only the state the next build goes on from.
        if !self.world_seen(input) {
            self.effects.record_hidden(&effects_input);
            return;
        }
        // The player's diesels (its exhaust) and the classes' spray generators (handed to
        // the renderer when a class was added).
        self.effects
            .set_player_diesels(snap.player.as_ref().map(|p| (p.id, p.on_diesels)));
        self.effects.set_mark_hidden(
            snap.player
                .as_ref()
                .filter(|_| input.mark_hidden)
                .map(|p| p.id),
        );
        self.effects.apply_hull_sprays(renderer);
        let effects = self.effects.build(&effects_input);
        drop(effects_tag);
        drop(effects_perf);
        if self.log_parts {
            tracing::info!(
                "effects: {} wakes, {} bursts, {} smoke sources",
                effects.wakes.len(),
                effects.points.len(),
                effects.smoke.len()
            );
        }
        effects.with_frame(|f| renderer.set_effects(Some(f)));
        renderer.set_hull_water(Some(&opensh_render::HullWaterFrame {
            hulls: &effects.hulls,
        }));
        renderer.set_hull_streams(&effects.streams, &effects.streamed_hulls);
        renderer.set_hull_bubbles(&effects.bubbles);
        renderer.set_surface_marks(&effects.marks);
    }
}
