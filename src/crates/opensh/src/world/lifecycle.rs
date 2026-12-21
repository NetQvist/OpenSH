use super::*;

impl World {
    /// Frees everything this world uploaded (a mission ends).
    pub fn release(self, renderer: &mut Renderer) {
        if let Some(b) = self.batch {
            b.cancel(renderer);
        }
        for s in self.slots {
            if let SlotState::Ready(mut m) = s.state {
                m.morphs.release(renderer);
                renderer.release_scene(m.scene);
            }
        }
        for d in self.debris.into_iter().flatten() {
            renderer.release_scene(d);
        }
        for (m, _) in self.debris_men.1.into_iter().flatten() {
            renderer.release_scene(m);
        }
        self.hazards.release(renderer);
        self.land_sites.release(renderer);
        self.pennants.release(renderer);
        self.gulls.release(renderer);
        for s in [
            self.torpedo,
            self.fallback,
            self.depth_charge,
            self.torpedo_marker,
            self.boat_marker,
        ] {
            renderer.release_scene(s);
        }
    }

    /// The pennant a kill of `kind` and `tonnage` flies (`None`: the data has none).
    pub fn pennant_for(
        &mut self,
        vfs: &Vfs,
        kind: opensh_assets::pennants::PennantKind,
        tonnage: f64,
    ) -> Option<String> {
        self.pennants.choose(vfs, &mut self.cache, kind, tonnage)
    }

    /// Loads the pennant models of `names` not loaded yet.
    pub fn prepare_pennants(&mut self, renderer: &mut Renderer, vfs: &Vfs, names: &[String]) {
        self.pennants.prepare(renderer, vfs, &mut self.cache, names);
    }

    /// Number of distinct models loaded successfully.
    pub fn model_count(&self) -> usize {
        self.count(SlotKind::Unit)
    }

    /// The crew sockets of a unit's model (`None` while its model is not loaded).
    pub fn crew_sockets(&self, unit: &UnitView) -> Option<Arc<crew::CrewSockets>> {
        self.loaded(unit)
            .filter(|_| unit.kind != UnitKind::Torpedo)
            .map(|m| m.crew.clone())
    }

    /// The hull shape of a unit: its model's (kept when the model was released for
    /// distance), or the placeholder's.
    pub fn shape(&self, unit: &UnitView) -> &HullShape {
        let slot = self.handle(unit).map(|h| &self.slots[h.index()]);
        match (unit.kind, slot) {
            (
                _,
                Some(ModelSlot {
                    state: SlotState::Ready(m),
                    ..
                }),
            ) => &m.shape,
            (UnitKind::Torpedo, _) => &self.torpedo_shape,
            (
                _,
                Some(ModelSlot {
                    released: Some((shape, _)),
                    ..
                }),
            ) => shape,
            _ => &self.fallback_shape,
        }
    }

    /// The hull shape and sinking setup of a unit drawn with a model.
    pub fn sink_model(&self, unit: &UnitView) -> Option<(HullShape, SinkModel)> {
        self.loaded(unit)
            .filter(|_| unit.kind != UnitKind::Torpedo)
            .map(|m| (m.shape.clone(), m.sink))
    }
}
