use super::*;

impl World {
    /// Frees the models of units no longer near the focus: a model goes when no unit using
    /// it is within [`MODEL_KEEP_RANGE`]; it loads again when one comes within
    /// [`MODEL_LOAD_RANGE`]. Its hull shape stays. Returns the models released.
    pub fn release_far(&mut self, renderer: &mut Renderer, units: &[UnitView]) -> usize {
        if self.focus.is_none() {
            return 0;
        }
        let mut keep = std::mem::take(&mut self.keep);
        keep.clear();
        keep.resize(self.slots.len(), false);
        for u in units {
            if !u.removed
                && u.kind != UnitKind::Torpedo
                && self.near(u, MODEL_KEEP_RANGE)
                && let Some(h) = self.handle(u)
            {
                keep[h.index()] = true;
            }
        }
        let mut released = 0;
        for (slot, kept) in self.slots.iter_mut().zip(&keep) {
            if *kept || slot.kind != SlotKind::Unit || !matches!(slot.state, SlotState::Ready(_)) {
                continue;
            }
            if let SlotState::Ready(mut m) = std::mem::replace(&mut slot.state, SlotState::Unloaded)
            {
                tracing::debug!("model released (far): {}", slot.key);
                m.morphs.release(renderer);
                renderer.release_scene(m.scene);
                slot.released = Some((m.shape, m.sink));
                released += 1;
            }
        }
        self.keep = keep;
        released
    }

    /// Loads and uploads every model of `units` not loaded yet (a torpedo: its class's
    /// library model, [`weapons::torpedo_model`]), on this thread: the loading screen's
    /// path. Failures are logged once and drawn as a placeholder.
    pub fn prepare(&mut self, renderer: &mut Renderer, vfs: &Vfs, units: &[UnitView]) {
        for u in units {
            let Some(slot) = self.resolve(u) else {
                continue;
            };
            if self.is_prepared(u) {
                continue;
            }
            if u.kind == UnitKind::Torpedo {
                let start = Instant::now();
                let label = format!("torpedo {}", u.class);
                let loaded = weapons::torpedo_model(vfs, &mut self.cache, &u.model, &u.class)
                    .and_then(|m| upload(renderer, build_weapon(&m, &label, start)));
                self.store(slot, &label, loaded);
                continue;
            }
            if u.kind == UnitKind::Ship && self.debris.is_none() && !self.debris_pending {
                self.load_debris(renderer, vfs);
            }
            let options = self.unit_options(u);
            let loaded = load_model(vfs, &mut self.cache, &u.model, &options)
                .and_then(|m| upload(renderer, m));
            self.store(slot, &u.model, loaded);
        }
        let missing = self.cache.textures.missing();
        if !missing.is_empty() {
            tracing::debug!("missing textures: {missing:?}");
        }
    }

    /// The frame's model streaming: puts one model the loader finished on the GPU, and
    /// hands the loader every model of `units` not asked for yet (a torpedo: its class's
    /// library model; the debris library with the first ship). A unit whose model is on
    /// its way is not drawn ([`World::draw_list`]); the frame never waits for a load.
    pub fn stream(&mut self, renderer: &mut Renderer, vfs: &Vfs, units: &[UnitView]) {
        self.take_loaded(renderer);
        for u in units {
            // Every unit resolves its model once (the frame's lookups use the slot).
            let Some(slot) = self.resolve(u) else {
                continue;
            };
            if self.is_prepared(u) || !matches!(self.slots[slot.index()].state, SlotState::Unloaded)
            {
                continue;
            }
            if u.kind == UnitKind::Ship {
                self.prefetch_debris(vfs);
            }
            let job = self.job_for(u, slot);
            self.request(vfs, slot, job);
        }
    }

    /// The build job of `unit`'s model in `slot`.
    pub(super) fn job_for(&self, unit: &UnitView, slot: ModelHandle) -> loader::Job {
        if unit.kind == UnitKind::Torpedo {
            loader::Job::Torpedo {
                slot,
                model: unit.model.to_string(),
                class: unit.class.to_string(),
            }
        } else {
            loader::Job::Unit {
                slot,
                path: unit.model.to_string(),
                fitted: self
                    .fit_of(unit)
                    .map(|f| f.links.clone())
                    .unwrap_or_default(),
                deck_cargo: self
                    .fit_of(unit)
                    .is_none()
                    .then(|| unit.deck_cargo.as_deref().map(str::to_string))
                    .flatten(),
                date: self.own_date(unit),
            }
        }
    }

    /// Hands the debris library to the model loader (once): it builds in the background
    /// and is uploaded when in (a sinking needs it, not the start).
    pub(super) fn prefetch_debris(&mut self, vfs: &Vfs) {
        if self.debris.is_none() && !self.debris_pending {
            self.debris_pending = self.send(vfs, loader::Job::Debris);
        }
    }

    /// The loading screen's model build: every model of `units` not loaded yet (as
    /// [`World::prepare`] would load them, slots assigned in the units' order) starts
    /// building on worker threads ([`batch`]); [`World::step_batch`] uploads them. The
    /// debris library goes to the model loader in the background. Once per world.
    pub fn start_batch(&mut self, vfs: &Vfs, units: &[UnitView]) {
        if self.batch.is_some() {
            return;
        }
        let (mut slots, mut jobs) = (Vec::new(), Vec::new());
        for u in units {
            let Some(slot) = self.resolve(u) else {
                continue;
            };
            if self.is_prepared(u) || !matches!(self.slots[slot.index()].state, SlotState::Unloaded)
            {
                continue;
            }
            if u.kind == UnitKind::Ship {
                self.prefetch_debris(vfs);
            }
            jobs.push(self.job_for(u, slot));
            slots.push(slot);
            self.slots[slot.index()].state = SlotState::Pending;
        }
        self.batch = Some(batch::Batch::start(
            vfs.roots().to_vec(),
            self.options.clone(),
            slots,
            jobs,
        ));
    }

    /// Uploads the models [`World::start_batch`] built, in order, for about `budget`; also
    /// takes what the model loader finished (the debris library). `false` once every model
    /// of the batch is in (or there is none).
    pub fn step_batch(&mut self, renderer: &mut Renderer, budget: Duration) -> bool {
        self.take_loaded(renderer);
        let Some(mut b) = self.batch.take() else {
            return false;
        };
        let more = b.step(self, renderer, budget);
        // Kept (finished) so a second start does nothing.
        self.batch = Some(b);
        more
    }

    /// Stores a model the batch built, unless the slot was loaded meanwhile (then the
    /// upload goes).
    pub(super) fn store_built(
        &mut self,
        renderer: &mut Renderer,
        slot: ModelHandle,
        label: &str,
        loaded: Result<LoadedModel>,
    ) {
        if matches!(self.slots[slot.index()].state, SlotState::Pending) {
            self.store(slot, label, loaded);
        } else if let Ok(mut m) = loaded {
            m.morphs.release(renderer);
            renderer.release_scene(m.scene);
        }
    }

    /// Hands `job` (the model of `slot`) to the loader; without one the slot fails.
    pub(super) fn request(&mut self, vfs: &Vfs, slot: ModelHandle, job: loader::Job) {
        let sent = self.send(vfs, job);
        let s = &mut self.slots[slot.index()];
        s.state = if sent {
            SlotState::Pending
        } else {
            tracing::warn!("{}: no model loader; drawing a placeholder", s.key);
            SlotState::Failed
        };
    }

    /// Queues `job` on the loader (started on first use); false without a loader.
    pub(super) fn send(&mut self, vfs: &Vfs, job: loader::Job) -> bool {
        if self.loader.is_none() {
            self.loader = loader::Loader::spawn(vfs.roots().to_vec(), self.options.clone());
        }
        self.loader.as_ref().is_some_and(|l| l.send(job))
    }

    /// Uploads one model the loader finished (or the debris library), if any.
    pub(super) fn take_loaded(&mut self, renderer: &mut Renderer) {
        let Some(l) = &self.loader else {
            return;
        };
        match l.try_take() {
            Ok(Some(loader::Done::Model { slot, label, built })) => {
                // Loaded meanwhile on the loading screen: keep that one.
                if matches!(self.slots[slot.index()].state, SlotState::Pending) {
                    let loaded = built.and_then(|m| upload_prepared(renderer, *m));
                    self.store(slot, &label, loaded);
                }
            }
            Ok(Some(loader::Done::Debris {
                scenes,
                sprites,
                men,
            })) => {
                self.debris_pending = false;
                if self.debris.is_none() {
                    let scenes: Vec<UploadedScene> = scenes
                        .into_iter()
                        .filter_map(|mut s| {
                            renderer
                                .step_scene_upload(&mut s, Duration::MAX)
                                .inspect_err(|e| tracing::warn!("debris upload failed: {e}"))
                                .ok()
                                .and_then(|(scene, _)| scene)
                        })
                        .collect();
                    tracing::info!(
                        "sinking: {} debris kinds, {} data sprites (model loader)",
                        scenes.len(),
                        sprites.len()
                    );
                    self.debris = Some(scenes);
                    self.set_debris_men(renderer, men);
                    self.set_sprites(renderer, sprites);
                }
            }
            Ok(None) => {}
            Err(()) => {
                // The worker died: what it had is lost; those models fail.
                tracing::warn!("model loader stopped");
                self.loader = None;
                self.debris_pending = false;
                for s in &mut self.slots {
                    if matches!(s.state, SlotState::Pending) {
                        s.state = SlotState::Failed;
                    }
                }
            }
        }
    }
}
