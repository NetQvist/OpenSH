use super::*;

impl World {
    /// True if `unit` is within `range` of the focus (always without one).
    pub(super) fn near(&self, unit: &UnitView, range: f64) -> bool {
        self.focus.is_none_or(|f| {
            let d = unit.position - f;
            d.x * d.x + d.z * d.z <= range * range
        })
    }

    /// The key `unit`'s model is stored under ([`PreparedModel::with_key`] builds one for it).
    pub fn model_key(&self, unit: &UnitView) -> String {
        self.unit_key(unit)
    }

    /// The slot of `key`, made (unloaded) when new.
    pub(super) fn slot_of(&mut self, key: &str, kind: SlotKind) -> ModelHandle {
        if let Some(&h) = self.by_key.get(key) {
            return h;
        }
        let h = ModelHandle(self.slots.len() as u32);
        self.slots.push(ModelSlot {
            key: key.to_string(),
            kind,
            state: SlotState::Unloaded,
            released: None,
        });
        self.by_key.insert(key.to_string(), h);
        h
    }

    /// The slot of `unit`'s model (a torpedo: its class's library model), resolved once
    /// per unit; `None` for a unit drawn without a model.
    pub(super) fn resolve(&mut self, vfs: &Vfs, unit: &UnitView) -> Option<ModelHandle> {
        if unit.model.is_empty() {
            return None;
        }
        if let Some(Some(r)) = self.units.get(unit.id.index())
            && r.of(unit)
        {
            return Some(r.slot);
        }
        if unit.fit_date.is_some() && !self.fit_days.contains_key(&unit.model) {
            let days = vfs
                .companion(&unit.model, "eqp")
                .and_then(|p| vfs.read(&p).ok())
                .map(|b| opensh_assets::unit::equipment_days(&b));
            self.fit_days
                .insert(unit.model.clone(), days.unwrap_or_default());
        }
        let slot = if unit.kind == UnitKind::Torpedo {
            self.slot_of(&torpedo_key(unit), SlotKind::Weapon)
        } else {
            let key = self.unit_key(unit);
            self.slot_of(&key, SlotKind::Unit)
        };
        let i = unit.id.index();
        if self.units.len() <= i {
            self.units.resize(i + 1, None);
        }
        self.units[i] = Some(UnitModel {
            id: unit.id,
            model: unit.model.clone(),
            class: unit.class.clone(),
            slot,
        });
        Some(slot)
    }

    /// The slot of `unit`'s model if it has one: the resolved one, else by key.
    pub(super) fn handle(&self, unit: &UnitView) -> Option<ModelHandle> {
        if let Some(Some(r)) = self.units.get(unit.id.index())
            && r.of(unit)
        {
            return Some(r.slot);
        }
        if unit.kind == UnitKind::Torpedo {
            self.by_key.get(&torpedo_key(unit)).copied()
        } else if self.fit_of(unit).is_some()
            || unit.deck_cargo.is_some()
            || self.own_date(unit).is_some()
        {
            self.by_key.get(&self.unit_key(unit)).copied()
        } else {
            self.by_key.get(&*unit.model).copied()
        }
    }

    /// Fits the player's boat ([`fitted::PlayerFit`], a career patrol): its model loads in
    /// its own slot with the fitted tower and guns. Call before the first
    /// [`World::prepare`] / [`World::stream`].
    pub fn set_player_fit(&mut self, fit: Option<fitted::PlayerFit>) {
        self.player_fit = fit;
    }

    /// The fit of `unit` when it is the fitted player's boat.
    pub(super) fn fit_of(&self, unit: &UnitView) -> Option<&fitted::PlayerFit> {
        self.player_fit
            .as_ref()
            .filter(|f| f.id == unit.id && unit.kind != UnitKind::Torpedo)
    }

    /// The slot key of a unit's model: its `.dat` path, the fitted player's boat its own,
    /// a ship with deck cargo one per cargo model ([`cargo_key`]), a unit fitted for a date
    /// other than the world's one per fit ([`date_key`]).
    pub(super) fn unit_key(&self, unit: &UnitView) -> String {
        let key = match (self.fit_of(unit), &unit.deck_cargo) {
            (Some(fit), _) => fit.key(&unit.model),
            (None, Some(cargo)) => cargo_key(&unit.model, cargo),
            (None, None) => unit.model.to_string(),
        };
        match self.own_date(unit) {
            Some(date) => date_key(&key, date),
            None => key,
        }
    }

    /// The date `unit`'s model is assembled for when her equipment then is not the world's
    /// date's: the first day ([`fit_day`]) of the fit of an AI unit's own date
    /// (`UnitView::fit_date`; `documentation/simulation/missions.md`, "Fit date"). The fitted
    /// player's boat keeps her own fit.
    pub(super) fn own_date(&self, unit: &UnitView) -> Option<u32> {
        let date = unit.fit_date.filter(|_| self.fit_of(unit).is_none())?;
        let Some(days) = self.fit_days.get(&unit.model) else {
            // Not resolved yet.
            return Some(date).filter(|d| Some(*d) != self.options.date);
        };
        let day = fit_day(days, date);
        (self.options.date.map(|d| fit_day(days, d)) != Some(day)).then_some(day)
    }

    /// The assembly options of `unit`'s model: the world's, with the fitted equipment of
    /// the player's boat.
    pub(super) fn unit_options(&self, unit: &UnitView) -> UnitOptions {
        let mut options = self.options.clone();
        if let Some(date) = self.own_date(unit) {
            options.date = Some(date);
        }
        if let Some(fit) = self.fit_of(unit) {
            options.fitted = fit.links.clone();
            options.emblem = fit.emblem.clone();
        } else {
            options.deck_cargo = unit.deck_cargo.as_deref().map(str::to_string);
        }
        options
    }

    /// The state of `unit`'s model (`None`: never asked for).
    pub(super) fn state(&self, unit: &UnitView) -> Option<&SlotState> {
        self.handle(unit).map(|h| &self.slots[h.index()].state)
    }

    /// `unit`'s model when it is on the GPU.
    pub(super) fn loaded(&self, unit: &UnitView) -> Option<&LoadedModel> {
        match self.state(unit) {
            Some(SlotState::Ready(m)) => Some(m),
            _ => None,
        }
    }

    /// The slot of the charge or store `name`, resolved once per name.
    pub(super) fn weapon_slot(&mut self, name: &str) -> ModelHandle {
        if let Some(&h) = self.weapon_names.get(name) {
            return h;
        }
        let h = self.slot_of(&weapon_key(name), SlotKind::Weapon);
        self.weapon_names.insert(name.to_string(), h);
        h
    }

    /// The state of the charge or store `name`'s model (`None`: never asked for).
    pub(super) fn weapon_state(&self, name: &str) -> Option<&SlotState> {
        let h = match self.weapon_names.get(name) {
            Some(&h) => h,
            None => *self.by_key.get(&weapon_key(name))?,
        };
        Some(&self.slots[h.index()].state)
    }

    /// Stores a loaded (or failed) model in its slot; a failure is logged.
    pub(super) fn store(&mut self, slot: ModelHandle, label: &str, loaded: Result<LoadedModel>) {
        let s = &mut self.slots[slot.index()];
        s.state = match loaded {
            Ok(m) => SlotState::Ready(Box::new(m)),
            Err(e) => {
                match s.kind {
                    SlotKind::Unit => tracing::warn!("{e:#}; drawing a placeholder"),
                    SlotKind::Weapon => tracing::warn!("{label}: {e:#}; drawing a placeholder"),
                }
                SlotState::Failed
            }
        };
    }
}
