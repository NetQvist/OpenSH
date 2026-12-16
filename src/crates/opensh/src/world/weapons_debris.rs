use super::*;

impl World {
    /// Uploads a model built on a worker ([`PreparedModel::build`]) unless the unit's model
    /// is loaded already; a failure is logged and drawn as a placeholder.
    pub fn add_prepared(&mut self, renderer: &mut Renderer, prepared: PreparedModel) {
        let PreparedModel { path, built } = prepared;
        let slot = self.slot_of(&path, SlotKind::Unit);
        if matches!(
            self.slots[slot.index()].state,
            SlotState::Ready(_) | SlotState::Failed
        ) {
            return;
        }
        let loaded = built.and_then(|m| upload(renderer, m));
        self.store(slot, &path, loaded);
    }

    /// Hands the data's particle sprites (smoke, flames, bubbles; [`data_sprites`] on a
    /// worker) to the renderer, once.
    pub fn set_sprites(&mut self, renderer: &mut Renderer, sprites: Vec<DataSprite>) {
        if self.sprites.is_empty() {
            apply_sprites(renderer, &sprites);
            self.sprites = sprites;
        }
    }

    /// Loads and uploads the model of every charge and store in `weapons` not tried yet
    /// ([`weapons::weapon_model`]) on this thread; failures are logged once (drums then use
    /// the placeholder, bombs the combat pass's streak).
    pub fn prepare_weapons(&mut self, renderer: &mut Renderer, vfs: &Vfs, weapons: &[WeaponPose]) {
        for w in weapons {
            let slot = self.weapon_slot(w.name);
            if !matches!(self.slots[slot.index()].state, SlotState::Unloaded) {
                continue;
            }
            let start = Instant::now();
            let label = format!("weapon {}", w.name);
            let loaded = weapons::weapon_model(vfs, &mut self.cache, w.kind, w.name)
                .and_then(|m| upload(renderer, build_weapon(&m, &label, start)));
            self.store(slot, &label, loaded);
        }
    }

    /// [`World::prepare_weapons`] through the model loader: the charges and stores not
    /// asked for yet are built off the frame and drawn once they are in.
    pub fn stream_weapons(&mut self, vfs: &Vfs, weapons: &[WeaponPose]) {
        for w in weapons {
            let slot = self.weapon_slot(w.name);
            if matches!(self.slots[slot.index()].state, SlotState::Unloaded) {
                let job = loader::Job::Weapon {
                    slot,
                    kind: w.kind,
                    name: w.name.to_string(),
                };
                self.request(vfs, slot, job);
            }
        }
    }

    /// True when the charge or store `name` is drawn with its model (loaded by
    /// [`World::prepare_weapons`]) or will be (its model on the way: nothing shows until it
    /// is in).
    pub fn weapon_modelled(&self, name: &str) -> bool {
        matches!(
            self.weapon_state(name),
            Some(SlotState::Ready(_) | SlotState::Pending)
        )
    }

    /// Weapon models loaded successfully (torpedo classes, charges, stores).
    pub fn weapon_model_count(&self) -> usize {
        self.count(SlotKind::Weapon)
    }

    pub(super) fn count(&self, kind: SlotKind) -> usize {
        self.slots
            .iter()
            .filter(|s| s.kind == kind && matches!(s.state, SlotState::Ready(_)))
            .count()
    }

    /// Loads the debris library's pieces and the data's particle sprites (once).
    pub(super) fn load_debris(&mut self, renderer: &mut Renderer, vfs: &Vfs) {
        let start = Instant::now();
        let mut scenes = Vec::new();
        let kinds = debris_kinds(vfs, &mut self.cache, &crate::hazards::SWIMMER_NODES);
        for d in &kinds.models {
            let mut importer = SceneImporter::new();
            importer.add_model(d, Mat4::IDENTITY);
            match renderer.upload_scene(&importer.finish()) {
                Ok(s) => scenes.push(s),
                Err(e) => tracing::warn!("debris upload failed: {e}"),
            }
        }
        self.sprites = data_sprites(vfs, &mut self.cache);
        apply_sprites(renderer, &self.sprites);
        let men = crate::hazards::DebrisMen::with_links(vfs, &mut self.cache, kinds.swimmers);
        self.set_debris_men(renderer, men);
        tracing::info!(
            "sinking: {} debris kinds, {} data sprites in {:.2?}",
            scenes.len(),
            self.sprites.len(),
            start.elapsed()
        );
        self.debris = Some(scenes);
    }

    /// Uploads the men in the water of the debris kinds.
    pub(super) fn set_debris_men(
        &mut self,
        renderer: &mut Renderer,
        men: crate::hazards::DebrisMen,
    ) {
        let models = men
            .models
            .iter()
            .map(|m| {
                let (scene, lift) = m.as_ref()?;
                renderer
                    .upload_scene(scene)
                    .inspect_err(|e| tracing::warn!("man in the water upload failed: {e}"))
                    .ok()
                    .map(|s| (s, *lift))
            })
            .collect();
        if men.links() > 0 {
            tracing::info!(
                "sinking: {} men in the water on the debris pieces",
                men.links()
            );
        }
        self.debris_men = (men.per_kind, models);
    }

    /// Debris kinds loaded.
    pub fn debris_kinds(&self) -> usize {
        self.debris.as_ref().map_or(0, Vec::len)
    }

    /// True when `unit` needs no model loading (loaded or failed before, or drawn without
    /// a model); the loading screen prepares the others one by one.
    pub fn is_prepared(&self, unit: &UnitView) -> bool {
        unit.removed
            || unit.model.is_empty()
            || !self.near(unit, MODEL_LOAD_RANGE)
            || (unit.kind == UnitKind::Torpedo && !unit.alive)
            || matches!(
                self.state(unit),
                Some(SlotState::Ready(_) | SlotState::Failed)
            )
    }

    /// Distinct models of `units` still to load.
    pub fn models_to_load(&self, units: &[UnitView]) -> usize {
        let mut models: Vec<String> = units
            .iter()
            .filter(|u| !self.is_prepared(u))
            .map(|u| self.unit_key(u))
            .collect();
        models.sort_unstable();
        models.dedup();
        models.len()
    }
}
